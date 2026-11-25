//! Release diagnostic: sparse source update and rendered frame, without presentation.
use matplotlib_gx_core::{
    render::{Antialiasing, OffscreenRenderer, RendererConfig, Scatter3dPoint},
    solve::camera3d::{Camera3dRequest, Projection3d},
};
use std::time::{Duration, Instant};

#[path = "c10_drag_probe/lifecycle.rs"]
mod lifecycle;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().nth(1).as_deref() == Some("--lifecycle") {
        return lifecycle::run();
    }
    let mut gx = OffscreenRenderer::new(RendererConfig {
        antialiasing: Antialiasing::None,
        ..RendererConfig::new(960, 720, [13, 20, 34, 255])
    })?;
    let wait = Duration::from_secs(20);
    let camera = Camera3dRequest {
        limits: [[-1., 1.]; 3],
        box_aspect: [1.; 3],
        zoom: 2.3,
        elev_deg: 26.,
        azim_deg: -65.,
        roll_deg: 0.,
        distance: 10.,
        projection: Projection3d::Orthographic,
    };
    println!(
        "points,batch,workload,submit_p50_ms,submit_p95_ms,complete_p50_ms,complete_p95_ms,source_bytes,index_bytes,uniform_bytes,sorts"
    );
    for n in [2, 10_000, 100_000, 1_000_000] {
        let mut seed = 42_u64;
        let mut sample = || {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            f64::from((seed >> 32) as u32) / f64::from(u32::MAX) * 1.8 - 0.9
        };
        let points: Vec<_> = (0..n)
            .map(|_| Scatter3dPoint {
                xyz: [sample(), sample(), sample()],
                rgba: [0.7, 0.8, 1., 1.],
            })
            .collect();
        gx.set_scatter3d(&points, 22.)?;
        gx.draw_scatter3d(camera)?;
        gx.wait_for_last_draw(wait)?;
        for batch in 1..=3 {
            for orbit in [false, true] {
                let mut submit = Vec::with_capacity(120);
                let mut complete = Vec::with_capacity(120);
                let mut delta = Default::default();
                for i in 0..132 {
                    let before = gx.scatter3d_transfer_stats();
                    let start = Instant::now();
                    let mut point = points[n / 2];
                    let view = if orbit {
                        Camera3dRequest {
                            azim_deg: camera.azim_deg + 1. + f64::from(i) * 0.25,
                            ..camera
                        }
                    } else {
                        point.xyz[0] += if i % 2 == 0 { 0.125 } else { -0.125 };
                        gx.update_scatter3d_points(&[(n / 2, point)])?;
                        camera
                    };
                    gx.draw_scatter3d(view)?;
                    let submitted = start.elapsed().as_secs_f64() * 1000.;
                    gx.wait_for_last_draw(wait)?;
                    let completed = start.elapsed().as_secs_f64() * 1000.;
                    delta = gx
                        .scatter3d_transfer_stats()
                        .delta_since(before)
                        .ok_or("transfer counters regressed")?;
                    assert_eq!(
                        (delta.source_bytes, delta.index_bytes, delta.uniform_bytes),
                        (if orbit { 0 } else { 32 }, 4 * n as u64, 80)
                    );
                    assert_eq!(
                        (
                            delta.buffer_creations,
                            delta.bind_group_creations,
                            delta.sort_rebuilds
                        ),
                        (0, 0, 1)
                    );
                    if i >= 12 {
                        submit.push(submitted);
                        complete.push(completed);
                    }
                }
                submit.sort_unstable_by(f64::total_cmp);
                complete.sort_unstable_by(f64::total_cmp);
                println!(
                    "{n},{batch},{},{:.3},{:.3},{:.3},{:.3},{},{},{},{}",
                    if orbit { "orbit" } else { "drag" },
                    submit[59],
                    submit[113],
                    complete[59],
                    complete[113],
                    delta.source_bytes,
                    delta.index_bytes,
                    delta.uniform_bytes,
                    delta.sort_rebuilds
                );
            }
        }
    }
    Ok(())
}
