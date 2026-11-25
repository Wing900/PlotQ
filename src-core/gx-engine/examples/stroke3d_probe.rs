//! Synchronized frame-latency probe through the resident offscreen product API.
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
    const SIDE: u32 = 512;
    const WARMUP: usize = 48;
    const FRAMES: usize = 240;
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        antialiasing: Antialiasing::None,
        ..RendererConfig::new(SIDE, SIDE, [0, 0, 0, 255])
    })
    .unwrap();
    println!("renderer={:?}", renderer.info());
    println!("target={SIDE}x{SIDE} warmup={WARMUP} samples={FRAMES} AA=off width_px=2");
    println!("edges,p50_ms,p95_ms,resident_buffer_bytes");
    for n in [4000, 10_000, 100_000] {
        let points = (0..=n)
            .map(|i| {
                let t = f64::from(i) / f64::from(n);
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
        let mut samples = Vec::with_capacity(FRAMES);
        let mut bytes = 0;
        for i in 0..WARMUP + FRAMES {
            let request = Camera3dRequest {
                limits: [[-1., 1.]; 3],
                box_aspect: [4., 4., 3.],
                zoom: 1.,
                elev_deg: 30.,
                azim_deg: 1.5 * (i as f64 - WARMUP as f64),
                roll_deg: 0.,
                distance: 10.,
                projection: Projection3d::Perspective { focal_length: 1. },
            };
            let start = Instant::now();
            let receipt = renderer.draw_line3d(request, 0.25).unwrap();
            renderer
                .wait_for_last_draw(Duration::from_secs(10))
                .unwrap();
            let ms = start.elapsed().as_secs_f64() * 1000.;
            assert_eq!(
                (receipt.geometry_upload_bytes, receipt.camera_upload_bytes),
                (0, 80)
            );
            bytes = receipt.resident_buffer_bytes;
            if i >= WARMUP {
                samples.push(ms);
            }
        }
        samples.sort_unstable_by(f64::total_cmp);
        println!("{n},{:.3},{:.3},{bytes}", samples[119], samples[227]);
    }
}
