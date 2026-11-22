//! Visible-window acceptance. Opt-in separately from the hidden contract test.

use super::*;
use matplotlib_gx_core::render::Antialiasing;
#[cfg(feature = "gpu-text")]
#[path = "gx_surface_text_closeout.rs"]
mod closeout;
use matplotlib_gx_core::render::primitives::text::ClipRect;
use std::io::Write;
use std::time::{Duration, Instant};
use winit::dpi::PhysicalSize;

const SIZE: PhysicalSize<u32> = PhysicalSize::new(1160, 900);
const LABELS: usize = 5000;

#[derive(Default)]
struct Visible {
    window: Option<Arc<Window>>,
}

impl ApplicationHandler for Visible {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        if self.window.is_none() {
            self.window = Some(Arc::new(
                el.create_window(
                    Window::default_attributes()
                        .with_title("GX text acceptance: 5000 labels")
                        .with_inner_size(SIZE),
                )
                .expect("visible window"),
            ));
        }
    }
    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

fn wait(el: &mut EventLoop<()>, host: &mut Visible, condition: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        let _ = el.pump_app_events(Some(Duration::from_millis(15)), host);
        if condition() {
            return true;
        }
    }
    false
}

pub(super) fn run(el: &mut EventLoop<()>) {
    let mut host = Visible::default();
    let _ = el.pump_app_events(Some(Duration::from_millis(50)), &mut host);
    let window = host.window.clone().expect("visible window opened");
    assert!(wait(el, &mut host, || window.is_visible() == Some(true)));
    let size = window.inner_size();
    let mut renderer = SurfaceRenderer::new(
        window.clone(),
        RendererConfig {
            width: size.width,
            height: size.height,
            background_srgb8: [255; 4],
            antialiasing: Antialiasing::None,
            ..RendererConfig::default()
        },
    )
    .expect("visible surface");
    renderer
        .set_vsync(false)
        .expect("configure window present mode");
    renderer
        .init_resident_text(5010, 512, 2048, 8)
        .expect("resident overlay");
    println!(
        "visible surface {:?}; initial size={size:?}",
        renderer.present_mode()
    );
    let mut service = service();
    let digits: Vec<_> = [10.0, 10.5, 11.0, 11.5]
        .into_iter()
        .map(|font_size_pt| {
            (0..10)
                .map(|n| {
                    service
                        .measure(
                            &format!("{n}{n}"),
                            TextStyle {
                                font_size_pt,
                                ..style()
                            },
                        )
                        .unwrap()
                        .shaped
                })
                .collect::<Vec<_>>()
        })
        .collect();
    let mut labels: Vec<_> = (0..LABELS)
        .map(|i| label(&mut service, i as u32, 0, "00", 0.0, 0.0, [0, 0, 0, 255]))
        .collect();
    let mut title = label(
        &mut service,
        LABELS as u32,
        0,
        "GX Atlas",
        1136.0,
        300.0,
        [20, 60, 120, 255],
    );
    title.turn = 1;
    title.clip = Some(ClipRect {
        left_px: 1100.0,
        top_px: 378.0,
        width_px: 55.0,
        height_px: 88.0,
    });
    labels.push(title);
    let output = std::path::PathBuf::from(
        std::env::var_os("GX_TEXT_ACCEPTANCE_OUT").expect("set GX_TEXT_ACCEPTANCE_OUT"),
    );
    std::fs::create_dir_all(&output).unwrap();
    #[cfg(feature = "gpu-text")]
    if std::env::var("GX_TEXT_CLOSEOUT").is_ok_and(|v| v == "1") {
        closeout::run(el, &mut host, &window, renderer, labels, &digits, &output);
        return;
    }
    let mut raw = std::io::BufWriter::new(
        std::fs::File::create(output.join("surface-resident.csv")).unwrap(),
    );
    writeln!(raw, "scene,round,frame,cpu_ns,glyph_rewrites,instance_bytes,descriptor_bytes,label_bytes,order_bytes,mask_bytes,upload_calls,published").unwrap();
    let mut failures = Vec::new();
    for round in 0..3 {
        for (scene, change) in [
            ("static", 0),
            ("pan-quarter", 0),
            ("pan-integer", 0),
            ("update-1", 50),
            ("update-10", 500),
            ("update-100", LABELS),
            ("zoom", 0),
        ] {
            let mut times = Vec::with_capacity(300);
            for frame in 0..420 {
                let _ = el.pump_app_events(Some(Duration::ZERO), &mut host);
                let wave = frame % 32;
                let wave = wave.min(32 - wave) as f64 - 8.0;
                let dx = match scene {
                    "pan-quarter" => wave * 0.25,
                    "pan-integer" => wave,
                    _ => 0.0,
                };
                let scale = if scene == "zoom" {
                    1.0 + wave / 100.0
                } else {
                    1.0
                };
                // Keep the right-most label and the rotated title distinct.
                let font = if scene == "zoom" {
                    (frame / 8 % 4) as usize
                } else {
                    0
                };
                for (i, item) in labels[..LABELS].iter_mut().enumerate() {
                    item.pen_x = 15.0 + ((i % 66) as f64 * 16.0) * scale + dx;
                    item.baseline_y = 30.0 + ((i / 66) as f64 * 11.0) * scale;
                    item.shaped =
                        digits[font][(i + if i < change { frame } else { 0 }) % 10].clone();
                }
                let before = renderer.resident_text().unwrap().stats();
                let input = labels.clone();
                let start = Instant::now();
                let outcome = renderer
                    .draw_frame_with_resident_text(&[], input, &mut service)
                    .expect("draw visible frame");
                let cpu = start.elapsed().as_nanos();
                let after = renderer.resident_text().unwrap().stats();
                let published = outcome == PresentOutcome::Submitted
                    && after.submissions > before.submissions
                    && renderer
                        .last_resident_receipt()
                        .is_some_and(|r| r.published);
                let instance = after.instance_bytes - before.instance_bytes;
                let label = after.label_bytes - before.label_bytes;
                let order = after.order_bytes - before.order_bytes;
                let mask = after.mask_bytes - before.mask_bytes;
                let calls = after.upload_calls - before.upload_calls;
                let (rewrites, descriptor) =
                    renderer.resident_frame_work_for_test().unwrap_or_default();
                if frame >= 120 {
                    writeln!(raw, "{scene},{round},{frame},{cpu},{rewrites},{instance},{descriptor},{label},{order},{mask},{calls},{published}").unwrap();
                    times.push(cpu);
                    let traffic_ok = match scene {
                        "static" => {
                            rewrites == 0
                                && descriptor == 0
                                && instance == 0
                                && label == 0
                                && order == 0
                                && mask == 0
                                && calls == 0
                        }
                        "pan-quarter" | "pan-integer" => {
                            rewrites == 0
                                && descriptor == 0
                                && instance == 0
                                && order == 0
                                && mask == 0
                                && calls <= u64::from(label != 0)
                        }
                        "update-1" | "update-10" | "update-100" => {
                            // Each label occupies a four-row chunk. The upload planner may
                            // include padding between the first and last dirty rows.
                            rewrites == change * 2
                                && descriptor == 0
                                && ((change * 2 * 16) as u64..=((change * 4 - 2) * 16) as u64)
                                    .contains(&instance)
                                && label == 0
                                && mask == 0
                                && order == 0
                        }
                        _ => true,
                    };
                    if (!published || !traffic_ok) && failures.len() < 20 {
                        failures.push(format!("{scene} round={round} frame={frame}: published={published} rewrites={rewrites} descriptor={descriptor} instance={instance} label={label} order={order} mask={mask} calls={calls}"));
                    }
                }
            }
            times.sort_unstable();
            println!(
                "surface {scene} #{round}: CPU p50={:.3} ms p95={:.3} ms",
                times[149] as f64 / 1e6,
                times[284] as f64 / 1e6
            );
            raw.flush().unwrap();
        }
    }
    let mut cycles = 0;
    for cycle in 0..20 {
        let current = window.inner_size();
        let next = if cycle % 2 == 0 {
            PhysicalSize::new(1020, 760)
        } else {
            SIZE
        };
        let _ = window.request_inner_size(next);
        assert!(
            wait(el, &mut host, || window.inner_size() != current),
            "window resize {cycle}"
        );
        let resized = window.inner_size();
        renderer
            .resize(resized.width, resized.height)
            .expect("surface resize");
        window.set_minimized(true);
        assert!(
            wait(el, &mut host, || window.is_minimized() == Some(true)),
            "OS minimize {cycle}"
        );
        renderer.resize(0, 0).expect("suspend minimized window");
        assert_eq!(
            draw_text_frame(&mut renderer, labels.clone(), &mut service),
            PresentOutcome::Skipped
        );
        assert!(
            renderer.last_resident_receipt().is_none(),
            "minimized frame must clear the prior receipt"
        );
        assert!(
            renderer.resident_frame_work_for_test().is_none(),
            "minimized frame stages no work"
        );
        window.set_minimized(false);
        assert!(
            wait(el, &mut host, || window.is_minimized() == Some(false)),
            "OS restore {cycle}"
        );
        let restored = window.inner_size();
        assert_eq!(restored, resized, "OS restored the resized client area");
        renderer
            .resize(restored.width, restored.height)
            .expect("surface restore");
        assert!(wait(el, &mut host, || window.is_visible() == Some(true)));
        assert_eq!(
            draw_text_frame(&mut renderer, labels.clone(), &mut service),
            PresentOutcome::Submitted
        );
        assert_published(&renderer, "visible frame after restore");
        cycles += 1;
    }
    println!("visible lifecycle: {cycles}/20 OS resize/minimize/restore cycles");
    assert!(
        failures.is_empty(),
        "visible scheduling failures:\n{}",
        failures.join("\n")
    );
}
