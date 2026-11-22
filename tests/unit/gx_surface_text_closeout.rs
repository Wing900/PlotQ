//! Paired sampling and pixel evidence on the actual swapchain.

use super::*;
use matplotlib_gx_core::render::RenderImage;
use matplotlib_gx_core::render::primitives::text::{
    GlyphonPlacement, TextBatchRequest, TextLabelSpec,
};
use matplotlib_gx_core::text::ShapedText;
use std::path::Path;

const SCENES: [&str; 7] = [
    "static",
    "pan-quarter",
    "pan-integer",
    "update-1",
    "update-10",
    "update-100",
    "zoom",
];

fn frame_labels(
    labels: &mut [OverlayLabel],
    digits: &[Vec<Arc<ShapedText>>],
    scene: &str,
    frame: usize,
) {
    let phase = frame % 32;
    let wave = phase.min(32 - phase) as f64 - 8.0;
    let (dx, scale, font, change) = match scene {
        "pan-quarter" => (wave / 4.0, 1.0, 0, 0),
        "pan-integer" => (wave, 1.0, 0, 0),
        "update-1" => (0.0, 1.0, 0, 50),
        "update-10" => (0.0, 1.0, 0, 500),
        "update-100" => (0.0, 1.0, 0, LABELS),
        "zoom" => (0.0, 1.0 + wave / 100.0, frame / 8 % 4, 0),
        _ => (0.0, 1.0, 0, 0),
    };
    for (i, label) in labels[..LABELS].iter_mut().enumerate() {
        label.pen_x = 15.0 + (i % 66) as f64 * 16.0 * scale + dx;
        label.baseline_y = 30.0 + (i / 66) as f64 * 11.0 * scale;
        label.shaped = digits[font][(i + if i < change { frame } else { 0 }) % 10].clone();
    }
}

fn request(labels: &[OverlayLabel], size: PhysicalSize<u32>) -> TextBatchRequest {
    TextBatchRequest {
        target_width_px: size.width,
        target_height_px: size.height,
        labels: labels
            .iter()
            .map(|l| TextLabelSpec {
                id: l.id,
                shaped: l.shaped.clone(),
                placement: GlyphonPlacement::from_gx_baseline(
                    l.pen_x,
                    l.baseline_y,
                    l.shaped.metrics.ascent_px,
                    size.height,
                ),
                color: l.color,
                rotation_degrees: f64::from(l.turn) * 90.0,
                visible: true,
                clip: l.clip,
                painter_rank: l.painter_rank,
            })
            .collect(),
    }
}

fn save(output: &Path, name: &str, image: &RenderImage) {
    let mut ppm =
        std::io::BufWriter::new(std::fs::File::create(output.join(format!("{name}.ppm"))).unwrap());
    write!(ppm, "P6\n{} {}\n255\n", image.width, image.height).unwrap();
    let rgb: Vec<_> = image
        .rgba
        .chunks_exact(4)
        .flat_map(|p| p[..3].iter().copied())
        .collect();
    ppm.write_all(&rgb).unwrap();
    ppm.flush().unwrap();
}

fn compare(
    name: &str,
    candidate: &RenderImage,
    reference: &RenderImage,
    failures: &mut Vec<String>,
) {
    assert_eq!(
        (candidate.width, candidate.height),
        (reference.width, reference.height)
    );
    let ink = reference
        .rgba
        .chunks_exact(4)
        .filter(|p| p[..3] != [255; 3])
        .count();
    let differences = candidate
        .rgba
        .chunks_exact(4)
        .zip(reference.rgba.chunks_exact(4))
        .filter(|(a, b)| a != b)
        .count();
    println!("pixels {name}: reference_ink={ink} differing={differences}");
    if ink == 0 || differences != 0 {
        failures.push(format!(
            "pixels {name}: reference_ink={ink} differing={differences}"
        ));
    }
}

pub(super) fn run(
    el: &mut EventLoop<()>,
    host: &mut Visible,
    window: &Window,
    mut owned_renderer: SurfaceRenderer<'static>,
    mut labels: Vec<OverlayLabel>,
    digits: &[Vec<Arc<ShapedText>>],
    output: &Path,
) {
    let renderer = &mut owned_renderer;
    let mut resident_service = service();
    let mut t3_service = service();
    let mut failures = Vec::new();
    let size = window.inner_size();
    let snapshot_resident = |renderer: &mut SurfaceRenderer<'static>,
                             service: &mut TextService,
                             labels: &[OverlayLabel]| {
        renderer.request_snapshot_for_acceptance();
        assert_eq!(
            draw_text_frame(renderer, labels.to_vec(), service),
            PresentOutcome::Submitted
        );
        assert_published(renderer, "snapshot");
        renderer
            .take_snapshot_for_acceptance()
            .expect("resident snapshot")
    };
    let snapshot_t3 = |renderer: &mut SurfaceRenderer<'static>,
                       service: &mut TextService,
                       labels: &[OverlayLabel],
                       size| {
        renderer.request_snapshot_for_acceptance();
        assert_eq!(
            renderer
                .draw_t3_for_acceptance(request(labels, size), service)
                .unwrap(),
            PresentOutcome::Submitted
        );
        renderer
            .take_snapshot_for_acceptance()
            .expect("T3 snapshot")
    };
    if std::env::var("GX_TEXT_DIAGNOSE").is_ok_and(|v| v == "1") {
        let mut pair =
            |name: &str, renderer: &mut SurfaceRenderer<'static>, labels: &[OverlayLabel], size| {
                let r = snapshot_resident(renderer, &mut resident_service, labels);
                let t = snapshot_t3(renderer, &mut t3_service, labels, size);
                for (arm, image) in [("resident", &r), ("t3", &t)] {
                    save(output, &format!("diagnose-{name}-{arm}"), image);
                }
                compare(name, &r, &t, &mut failures);
                (r, t)
            };
        let mut title = labels[LABELS].clone();
        pair("title-clipped", renderer, &[title.clone()], size);
        title.clip = None;
        pair("title-open", renderer, &[title], size);
        frame_labels(&mut labels, digits, "static", 0);
        labels.pop();
        let base = labels.clone();
        for axis in ["fractional-x", "fractional-y", "font-only", "zoom-combined"] {
            labels.clone_from_slice(&base);
            for (i, item) in labels.iter_mut().enumerate() {
                if matches!(axis, "fractional-x" | "zoom-combined") {
                    item.pen_x = 15.0 + (item.pen_x - 15.0) * 0.93;
                }
                if matches!(axis, "fractional-y" | "zoom-combined") {
                    item.baseline_y = 30.0 + (item.baseline_y - 30.0) * 0.93;
                }
                if axis == "font-only" {
                    item.shaped = digits[1][i % 10].clone();
                }
            }
            pair(axis, renderer, &labels, size);
        }
        let smaller = PhysicalSize::new(size.width, size.height - 80);
        let _ = window.request_inner_size(smaller);
        assert!(wait(el, host, || window.inner_size() == smaller));
        renderer.resize(smaller.width, smaller.height).unwrap();
        let resized = pair("resized-small", renderer, &base, smaller);
        drop(owned_renderer);
        let mut cold = SurfaceRenderer::new(
            host.window.clone().unwrap(),
            RendererConfig {
                width: smaller.width,
                height: smaller.height,
                background_srgb8: [255; 4],
                antialiasing: Antialiasing::None,
                ..RendererConfig::default()
            },
        )
        .unwrap();
        cold.init_resident_text(5010, 512, 2048, 8).unwrap();
        let fresh = pair("cold-small", &mut cold, &base, smaller);
        compare(
            "resize-vs-cold-resident",
            &resized.0,
            &fresh.0,
            &mut failures,
        );
        compare("resize-vs-cold-t3", &resized.1, &fresh.1, &mut failures);
        return;
    }
    let cache_control = std::env::var("GX_TEXT_BIND_CACHE_CONTROL").as_deref() == Ok("1");
    let control =
        cache_control || std::env::var("GX_TEXT_FULL_UPDATE_CONTROL").as_deref() == Ok("1");
    let groups: &[(&str, bool, usize)] = if cache_control {
        &[
            ("cache-1", false, 0),
            ("cache-2", false, 1),
            ("cache-3", false, 0),
            ("cache-4", false, 1),
        ]
    } else if control {
        &[
            ("ab-1", false, 0),
            ("aa-1", true, 0),
            ("aa-2", true, 1),
            ("ab-2", false, 1),
            ("aa-3", true, 0),
            ("ab-3", false, 0),
            ("ab-4", false, 1),
            ("aa-4", true, 1),
        ]
    } else {
        &[("", false, 0)]
    };
    for &(group, aa, flip) in groups {
        let group_out = output.join(group);
        std::fs::create_dir_all(&group_out).unwrap();
        let arms = if cache_control {
            ["cached", "uncached"]
        } else if aa {
            ["t3-a", "t3-b"]
        } else {
            ["resident", "t3"]
        };
        let scenes: &[&str] = if control { &["update-100"] } else { &SCENES };
        let mut raw = std::io::BufWriter::new(
            std::fs::File::create(group_out.join("surface-paired.csv")).unwrap(),
        );
        writeln!(raw, "scene,round,arm,frame,cpu_ns,submitted").unwrap();
        let mut phases = (std::env::var("GX_TEXT_PHASES").as_deref() == Ok("1")).then(|| {
        let mut csv = std::io::BufWriter::new(
            std::fs::File::create(group_out.join("surface-phases.csv")).unwrap(),
        );
        writeln!(
            csv,
            "scene,round,arm,frame,acquire_ns,pack_ns,submit_ns,present_ns,total_ns,text_prepare_ns,text_upload_ns,text_draw_ns"
        )
        .unwrap();
        csv
    });
        for &scene in scenes {
            let mut ratios = Vec::new();
            for round in 0..3 {
                let mut percentiles = [[0u128; 2]; 2];
                let first = (round + flip) % 2;
                for arm in [first, 1 - first] {
                    if cache_control {
                        renderer
                            .resident_text_mut()
                            .unwrap()
                            .bypass_binding_cache_for_test(arm != 0);
                    }
                    let mut samples = Vec::with_capacity(300);
                    for frame in 0..420 {
                        let _ = el.pump_app_events(Some(Duration::ZERO), host);
                        if control {
                            assert_eq!(window.inner_size(), size);
                        }
                        frame_labels(&mut labels, digits, scene, frame);
                        let start;
                        let timed = phases.is_some() && scene == "update-100";
                        let (outcome, timing) = if cache_control || (arm == 0 && !aa) {
                            let input = labels.clone();
                            start = Instant::now();
                            if timed {
                                renderer
                                    .draw_resident_timed_for_acceptance(
                                        input,
                                        &mut resident_service,
                                    )
                                    .map(|(outcome, timing)| (outcome, Some(timing)))
                            } else {
                                renderer
                                    .draw_frame_with_resident_text(
                                        &[],
                                        input,
                                        &mut resident_service,
                                    )
                                    .map(|outcome| (outcome, None))
                            }
                        } else {
                            let service = if arm == 0 {
                                &mut resident_service
                            } else {
                                &mut t3_service
                            };
                            let input = request(&labels, size);
                            start = Instant::now();
                            if timed {
                                renderer
                                    .draw_t3_timed_for_acceptance(input, service)
                                    .map(|(outcome, timing)| (outcome, Some(timing)))
                            } else {
                                renderer
                                    .draw_t3_for_acceptance(input, service)
                                    .map(|outcome| (outcome, None))
                            }
                        }
                        .expect("paired draw");
                        let ns = start.elapsed().as_nanos();
                        let submitted = outcome == PresentOutcome::Submitted
                            && (aa
                                || (!cache_control && arm != 0)
                                || renderer
                                    .last_resident_receipt()
                                    .is_some_and(|r| r.published));
                        if frame >= 120 {
                            if let (Some(csv), Some(timing)) = (&mut phases, timing) {
                                writeln!(
                                    csv,
                                    "{scene},{round},{},{frame},{},{},{},{},{},{},{},{}",
                                    arms[arm],
                                    timing.acquire.as_nanos(),
                                    timing.cpu.pack.as_nanos(),
                                    timing.cpu.submit.as_nanos(),
                                    timing.present.as_nanos(),
                                    timing.total.as_nanos(),
                                    timing.text_phases[0].as_nanos(),
                                    timing.text_phases[1].as_nanos(),
                                    timing.text_phases[2].as_nanos()
                                )
                                .unwrap();
                            }
                            writeln!(
                                raw,
                                "{scene},{round},{},{frame},{ns},{submitted}",
                                arms[arm]
                            )
                            .unwrap();
                            if submitted {
                                samples.push(ns);
                            }
                        }
                    }
                    raw.flush().unwrap();
                    if let Some(csv) = &mut phases {
                        csv.flush().unwrap();
                    }
                    assert_eq!(
                        samples.len(),
                        300,
                        "{scene}, round {round}, arm {arm}: every sample must publish"
                    );
                    samples.sort_unstable();
                    percentiles[arm] = [samples[149], samples[284]];
                    println!(
                        "paired {group} {scene} #{round} {}: p50={:.3} p95={:.3} ms",
                        arms[arm],
                        samples[149] as f64 / 1e6,
                        samples[284] as f64 / 1e6
                    );
                }
                ratios.push([
                    percentiles[0][0] as f64 / percentiles[1][0] as f64,
                    percentiles[0][1] as f64 / percentiles[1][1] as f64,
                ]);
            }
            let median = |k: usize| {
                let mut values = [ratios[0][k], ratios[1][k], ratios[2][k]];
                values.sort_by(f64::total_cmp);
                values[1]
            };
            let (p50, p95) = (median(0), median(1));
            println!(
                "paired {group} {scene}: median {}/{} p50={p50:.3} p95={p95:.3}",
                arms[0], arms[1]
            );
            let limit = match scene {
                "pan-quarter" | "pan-integer" => Some(0.80),
                "update-100" => Some(1.10),
                _ => None,
            };
            if !control && limit.is_some_and(|p50_limit| p50 > p50_limit || p95 > 1.10) {
                failures.push(format!("performance {scene}: p50={p50:.3} p95={p95:.3}"));
            }
        }
        if control {
            frame_labels(&mut labels, digits, "update-100", 8);
            if cache_control {
                renderer
                    .resident_text_mut()
                    .unwrap()
                    .bypass_binding_cache_for_test(false);
            }
            let a = if aa {
                snapshot_t3(renderer, &mut resident_service, &labels, size)
            } else {
                snapshot_resident(renderer, &mut resident_service, &labels)
            };
            let b = if cache_control {
                renderer
                    .resident_text_mut()
                    .unwrap()
                    .bypass_binding_cache_for_test(true);
                snapshot_resident(renderer, &mut resident_service, &labels)
            } else {
                snapshot_t3(renderer, &mut t3_service, &labels, size)
            };
            compare(group, &a, &b, &mut failures);
            save(&group_out, "a", &a);
            save(&group_out, "b", &b);
        }
    }
    if control {
        assert!(failures.is_empty(), "control parity failed: {failures:?}");
        return;
    }
    for scene in SCENES {
        for frame in [1, 8, 15] {
            let name = format!("{scene}-{frame:02}");
            frame_labels(&mut labels, digits, scene, frame);
            let resident = snapshot_resident(renderer, &mut resident_service, &labels);
            let reference = snapshot_t3(renderer, &mut t3_service, &labels, size);
            compare(&name, &resident, &reference, &mut failures);
            if frame == 8 {
                save(output, &format!("surface-{name}-resident"), &resident);
                save(output, &format!("surface-{name}-t3"), &reference);
            }
        }
    }
    frame_labels(&mut labels, digits, "static", 0);
    let steady = snapshot_resident(renderer, &mut resident_service, &labels);
    for n in 0..12 {
        let image = snapshot_resident(renderer, &mut resident_service, &labels);
        compare(&format!("steady-{n:02}"), &image, &steady, &mut failures);
    }
    let smaller = PhysicalSize::new(size.width, size.height - 80);
    let mut reduced = None;
    for cycle in 0..20 {
        let target = if cycle % 2 == 0 { smaller } else { size };
        let _ = window.request_inner_size(target);
        assert!(wait(el, host, || window.inner_size() == target));
        renderer.resize(target.width, target.height).unwrap();
        window.set_minimized(true);
        assert!(wait(el, host, || window.is_minimized() == Some(true)));
        renderer.resize(0, 0).unwrap();
        assert_eq!(
            draw_text_frame(renderer, labels.clone(), &mut resident_service),
            PresentOutcome::Skipped
        );
        assert!(renderer.last_resident_receipt().is_none());
        window.set_minimized(false);
        assert!(wait(el, host, || window.is_minimized() == Some(false)
            && window.inner_size() == target));
        renderer.resize(target.width, target.height).unwrap();
        let restored = snapshot_resident(renderer, &mut resident_service, &labels);
        assert_eq!(
            (restored.width, restored.height),
            (target.width, target.height)
        );
        let reference = if target == size {
            &steady
        } else {
            reduced.get_or_insert_with(|| snapshot_t3(renderer, &mut t3_service, &labels, target))
        };
        let name = format!("restore-{cycle:02}");
        compare(&name, &restored, reference, &mut failures);
        if cycle < 2 {
            save(output, &format!("surface-{name}-resident"), &restored);
        }
    }
    assert!(
        failures.is_empty(),
        "closeout gates failed:\n{}",
        failures.join("\n")
    );
}
