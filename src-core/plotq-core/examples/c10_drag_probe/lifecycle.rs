//! Release lifecycle diagnostic: renderer recreation plus repeated resident retirement.
use super::*;
use std::io::{self, Write};

pub(super) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let camera = Camera3dRequest {
        limits: [[-1., 1.]; 3],
        box_aspect: [1.; 3],
        zoom: 1.,
        elev_deg: 26.,
        azim_deg: -65.,
        roll_deg: 0.,
        distance: 10.,
        projection: Projection3d::Orthographic,
    };
    let timeout = Duration::from_secs(20);
    let begin = Instant::now();
    println!(
        "cycle,warmup,renderer,points,elapsed_ms,cycle_ms,source_bytes,index_bytes,uniform_bytes,buffers,bindings,sorts"
    );
    for group in 0..5 {
        let mut gx = OffscreenRenderer::new(RendererConfig {
            antialiasing: Antialiasing::None,
            ..RendererConfig::new(960, 720, [13, 20, 34, 255])
        })?;
        for i in 0..8 {
            let start = Instant::now();
            let n = if i % 2 == 0 { 10_000 } else { 100_000 };
            let points: Vec<_> = (0..n)
                .map(|k| Scatter3dPoint {
                    xyz: [
                        (k % 271) as f64 / 271. - 0.5,
                        (k % 307) as f64 / 307. - 0.5,
                        (k % 331) as f64 / 331. - 0.5,
                    ],
                    rgba: [0.3, 0.5, 0.9, 1.],
                })
                .collect();
            let before = gx.scatter3d_transfer_stats();
            gx.set_scatter3d(&points, 8.)?;
            gx.draw_scatter3d(camera)?;
            gx.wait_for_last_draw(timeout)?;
            let installed = gx.scatter3d_transfer_stats();
            let mut point = points[n / 2];
            point.xyz[0] += 0.125;
            gx.update_scatter3d_points(&[(n / 2, point)])?;
            gx.draw_scatter3d(camera)?;
            gx.wait_for_last_draw(timeout)?;
            let drawn = gx.scatter3d_transfer_stats();
            let patch = drawn
                .delta_since(installed)
                .ok_or("patch counters regressed")?;
            assert_eq!(
                (
                    patch.source_bytes,
                    patch.index_bytes,
                    patch.uniform_bytes,
                    patch.buffer_creations,
                    patch.bind_group_creations,
                    patch.sort_rebuilds
                ),
                (32, 4 * n as u64, 80, 0, 0, 1)
            );
            assert!(gx.remove_scatter3d());
            assert!(!gx.remove_scatter3d());
            assert!(gx.update_scatter3d_points(&[(n / 2, point)]).is_err());
            assert_eq!(gx.scatter3d_transfer_stats(), drawn);
            let all = drawn
                .delta_since(before)
                .ok_or("lifecycle counters regressed")?;
            assert_eq!(
                (
                    all.source_bytes,
                    all.index_bytes,
                    all.buffer_creations,
                    all.bind_group_creations,
                    all.sort_rebuilds
                ),
                (32 * n as u64 + 32, 8 * n as u64, 3, 1, 2)
            );
            println!(
                "{},{},{group},{n},{:.3},{:.3},{},{},{},{},{},{}",
                group * 8 + i + 1,
                group == 0,
                begin.elapsed().as_secs_f64() * 1000.,
                start.elapsed().as_secs_f64() * 1000.,
                all.source_bytes,
                all.index_bytes,
                all.uniform_bytes,
                all.buffer_creations,
                all.bind_group_creations,
                all.sort_rebuilds
            );
            io::stdout().flush()?;
        }
        drop(gx);
    }
    Ok(())
}
