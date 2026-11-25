//! Same-target A/B for the two GPU polyline compaction and draw paths.
use std::{
    f64::consts::TAU,
    time::{Duration, Instant},
};

use matplotlib_gx_core::{
    render::{
        Antialiasing, OffscreenRenderer, RendererConfig,
        primitives::stroke::{LineAppearance, projected3d::Stroke3dStyle},
    },
    solve::camera3d::{Camera3dRequest, Projection3d},
};

fn main() {
    const N: u32 = 4000;
    const WARMUP: usize = 48;
    const FRAMES: usize = 240;
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        antialiasing: Antialiasing::None,
        ..RendererConfig::new(512, 512, [0, 0, 0, 255])
    })
    .unwrap();
    println!("renderer={:?}", renderer.info());
    println!("edges={N}, warmup={WARMUP}, frames_per_path={FRAMES}, paired at each angle");
    let points = (0..=N)
        .map(|i| {
            let t = f64::from(i) / f64::from(N);
            let (y, x) = (TAU * 4. * t).sin_cos();
            [0.8 * x, 0.8 * y, 1.6 * t - 0.8]
        })
        .collect::<Vec<_>>();
    renderer
        .set_line3d(
            &points,
            Stroke3dStyle {
                width_px: 2.,
                rgb_srgb: [1.; 3],
                appearance: LineAppearance::default(),
                projected_bounds: [[-0.125, 0.125]; 2],
            },
        )
        .unwrap();
    let camera = |azim_deg| Camera3dRequest {
        limits: [[-1., 1.]; 3],
        box_aspect: [4., 4., 3.],
        zoom: 1.,
        elev_deg: 30.,
        azim_deg,
        roll_deg: 0.,
        distance: 10.,
        projection: Projection3d::Perspective { focal_length: 1. },
    };
    for angle in [0., 37.5, 90., 180., 270.] {
        renderer
            .draw_line3d_direct_probe(camera(angle), 0.25)
            .unwrap();
        let direct = renderer.readback().unwrap().rgba;
        assert!(
            direct.chunks_exact(4).any(|pixel| pixel[0] != 0),
            "blank control"
        );
        renderer.draw_line3d(camera(angle), 0.25).unwrap();
        assert_eq!(
            direct,
            renderer.readback().unwrap().rgba,
            "pixel divergence at azimuth {angle}"
        );
    }
    println!("pixel comparison: 5/5 byte-identical and nonblank");
    println!("batch,route,p50_ms,p95_ms");
    for batch in 0..3 {
        let mut samples = [Vec::with_capacity(FRAMES), Vec::with_capacity(FRAMES)];
        for i in 0..WARMUP + FRAMES {
            let camera = camera(1.5 * (i as f64 - WARMUP as f64));
            let first = (i + batch) % 2;
            for route in [first, 1 - first] {
                let start = Instant::now();
                let receipt = match route {
                    0 => renderer.draw_line3d_direct_probe(camera, 0.25),
                    _ => renderer.draw_line3d(camera, 0.25),
                }
                .unwrap();
                renderer
                    .wait_for_last_draw(Duration::from_secs(10))
                    .unwrap();
                let millis = start.elapsed().as_secs_f64() * 1000.;
                assert_eq!(
                    (receipt.geometry_upload_bytes, receipt.camera_upload_bytes),
                    (0, 80)
                );
                if i >= WARMUP {
                    samples[route].push(millis);
                }
            }
        }
        for (label, values) in ["direct", "indirect"].into_iter().zip(&mut samples) {
            values.sort_unstable_by(f64::total_cmp);
            println!(
                "{},{label},{:.3},{:.3}",
                batch + 1,
                values[119],
                values[227]
            );
        }
    }
}
