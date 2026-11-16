//! Surface (present) endpoint for the pre-C05/C06 baseline.
//!
//! Drives the product `SurfaceRenderer` through a hidden winit window and
//! measures the display submit path with no pixel readback:
//!
//! | phase | meaning |
//! |---|---|
//! | `acquire` | `Surface::get_current_texture` |
//! | `cpu.pack` | line prepare, upload and plan construction |
//! | `cpu.submit` | `Queue::submit` |
//! | `present` | `Queue::present` |
//! | `total` | the whole `draw_frame_timed` call |
//!
//! This endpoint is separate from the offscreen readback endpoint and is never
//! merged with it. `PresentMode::Fifo` bounds the submit rate at the display
//! refresh; that bound is reported, not hidden.

#![allow(clippy::expect_used)]

use std::time::Instant;

use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle};
use matplotlib_gx_core::render::primitives::stroke::{LineAppearance, LineRenderRequest, LineView};
use matplotlib_gx_core::render::{
    Antialiasing, LineInstancing, RendererConfig, StorageStrategy, SurfaceRenderer,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;
const DPI: f64 = 100.0;
const WARMUP: usize = 8;
const FRAMES: usize = 120;
const DEADLINE_SECS: u64 = 60;

/// One measured surface frame.
struct Frame {
    scenario: &'static str,
    mode: &'static str,
    frame: usize,
    acquire_ns: u128,
    pack_ns: u128,
    submit_ns: u128,
    present_ns: u128,
    total_ns: u128,
    skipped: bool,
}

/// The scenarios this runner covers, matching the offscreen stroke set.
struct Scene {
    name: &'static str,
    lines: Vec<Line2D>,
    base: Vec<Vec<[f64; 2]>>,
}

fn sine(count: usize, phase: f64, amplitude: f64, offset: f64) -> Vec<[f64; 2]> {
    (0..count)
        .map(|index| {
            let t = index as f64 / (count.max(2) - 1) as f64;
            [0.02 + 0.96 * t, offset + 0.45 + amplitude * (t * 24.0 + phase).sin()]
        })
        .collect()
}

fn scenes() -> Vec<Scene> {
    let one: Vec<Vec<[f64; 2]>> = vec![sine(16_384, 0.0, 0.35, 0.0)];
    let hundred: Vec<Vec<[f64; 2]>> = (0..100)
        .map(|index| {
            sine(
                1024,
                f64::from(index) * 0.31,
                0.02 + 0.001 * f64::from(index),
                0.1 + 0.008 * f64::from(index),
            )
        })
        .collect();
    let short: Vec<Vec<[f64; 2]>> = (0..5000)
        .map(|index| {
            let column = f64::from(index % 100) / 100.0;
            let row = f64::from(index / 100) / 50.0;
            let x0 = 0.02 + column * 0.96;
            let y0 = 0.02 + row * 0.96;
            vec![[x0, y0], [x0 + 0.004, y0 + 0.004]]
        })
        .collect();
    vec![
        build("A1-stroke-1x16k", one),
        build("A2-stroke-100x1k", hundred),
        build("A3-stroke-5000x2", short),
    ]
}

fn build(name: &'static str, raw: Vec<Vec<[f64; 2]>>) -> Scene {
    let base = raw.clone();
    let lines = raw
        .into_iter()
        .enumerate()
        .map(|(index, points)| {
            Line2D::new(
                LineId::new(index as u64 + 1),
                LineData::from_points(points),
                LineStyle {
                    color: [0.1, 0.3, 0.8, 1.0],
                    width_points: 1.5,
                    visible: true,
                },
            )
            .expect("line")
        })
        .collect();
    Scene { name, lines, base }
}

fn view() -> LineView {
    LineView::from_ranges(
        [0.0, 1.0],
        [0.0, 1.0],
        [f64::from(WIDTH), f64::from(HEIGHT)],
        DPI,
    )
    .expect("view")
}

struct App {
    output: std::path::PathBuf,
    started: Instant,
    window: Option<std::sync::Arc<Window>>,
    renderer: Option<SurfaceRenderer<'static>>,
    scenes: Vec<Scene>,
    scene_index: usize,
    modes: Vec<&'static str>,
    mode_index: usize,
    frame: usize,
    frames: Vec<Frame>,
    error: Option<String>,
    adapter: String,
    backend: String,
}

impl ApplicationHandler for App {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let window = std::sync::Arc::new(
                event_loop.create_window(
                    Window::default_attributes()
                        .with_title("GX pre-C05/C06 surface endpoint")
                        .with_visible(false)
                        .with_inner_size(winit::dpi::PhysicalSize::new(WIDTH, HEIGHT)),
                )?,
            );
            let renderer = SurfaceRenderer::new(
                window.clone(),
                RendererConfig {
                    width: WIDTH,
                    height: HEIGHT,
                    background_srgb8: [255, 255, 255, 255],
                    antialiasing: Antialiasing::Msaa4,
                    storage: StorageStrategy::SharedArena,
                    instancing: LineInstancing::On,
                },
            )?;
            self.adapter = "SurfaceRenderer (DX12, forced by the product)".to_string();
            self.window = Some(window);
            self.renderer = Some(renderer);
            Ok(())
        })();
        if let Err(error) = result {
            self.error = Some(error.to_string());
            event_loop.exit();
        }
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            self.error = Some("surface window closed before completion".into());
            event_loop.exit();
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        if self.error.is_some() {
            event_loop.exit();
            return;
        }
        if self.started.elapsed().as_secs() > DEADLINE_SECS {
            self.error = Some("surface endpoint timed out".into());
            event_loop.exit();
            return;
        }
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        if self.scene_index >= self.scenes.len() {
            event_loop.exit();
            return;
        }
        let mode = self.modes[self.mode_index];
        let scene = &mut self.scenes[self.scene_index];
        // Apply the mode's update before the frame is drawn.
        if mode == "update" {
            let shift = self.frame as f64 * 1e-4;
            for (line, base) in scene.lines.iter_mut().zip(&scene.base) {
                let points: Vec<[f64; 2]> = base.iter().map(|p| [p[0], p[1] + shift]).collect();
                let revision = line.revisions().commit;
                line.commit(
                    matplotlib_gx_core::model::LineUpdate::new(revision)
                        .with_data(LineData::from_points(points)),
                )
                .expect("commit");
            }
        }
        let requests: Vec<LineRenderRequest<'_>> = scene
            .lines
            .iter()
            .map(|line| LineRenderRequest {
                line,
                view: view(),
                appearance: LineAppearance::default(),
                dash: None,
            })
            .collect();
        match renderer.draw_frame_timed(&requests) {
            Ok((outcome, timing)) => {
                let skipped = matches!(outcome, matplotlib_gx_core::render::PresentOutcome::Skipped);
                if self.frame >= WARMUP && !skipped {
                    self.frames.push(Frame {
                        scenario: scene.name,
                        mode,
                        frame: self.frame - WARMUP,
                        acquire_ns: timing.acquire.as_nanos(),
                        pack_ns: timing.cpu.pack.as_nanos(),
                        submit_ns: timing.cpu.submit.as_nanos(),
                        present_ns: timing.present.as_nanos(),
                        total_ns: timing.total.as_nanos(),
                        skipped,
                    });
                }
            }
            Err(error) => {
                self.error = Some(error.to_string());
                event_loop.exit();
                return;
            }
        }
        self.frame += 1;
        if self.frame >= WARMUP + FRAMES {
            self.frame = 0;
            self.mode_index += 1;
            if self.mode_index >= self.modes.len() {
                self.mode_index = 0;
                self.scene_index += 1;
            }
        }
    }
}

fn percentiles(values: &mut [u128]) -> serde_json::Value {
    if values.is_empty() {
        return json!(null);
    }
    values.sort_unstable();
    let at = |p: f64| {
        let rank = ((p / 100.0) * values.len() as f64).ceil() as usize;
        values[rank.saturating_sub(1).min(values.len() - 1)]
    };
    json!({
        "p50": at(50.0), "p95": at(95.0), "p99": at(99.0),
        "min": values[0], "max": values[values.len() - 1], "count": values.len()
    })
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let output = std::path::PathBuf::from(
        std::env::args().nth(1).ok_or("output JSON required")?,
    );
    if output.exists() {
        return Err(format!("{} already exists", output.display()).into());
    }
    let scenes = scenes();
    let mut input_hashes = serde_json::Map::new();
    for scene in &scenes {
        let mut hasher = Sha256::new();
        hasher.update(scene.name.as_bytes());
        for line in &scene.base {
            for point in line {
                hasher.update(point[0].to_le_bytes());
                hasher.update(point[1].to_le_bytes());
            }
            hasher.update([0xff]);
        }
        input_hashes.insert(
            scene.name.to_string(),
            json!(format!("{:x}", hasher.finalize())),
        );
    }
    let mut app = App {
        output: output.clone(),
        started: Instant::now(),
        window: None,
        renderer: None,
        scenes,
        scene_index: 0,
        modes: vec!["static", "pan", "update"],
        mode_index: 0,
        frame: 0,
        frames: Vec::new(),
        error: None,
        adapter: String::new(),
        backend: String::new(),
    };
    let events = EventLoop::new()?;
    events.set_control_flow(ControlFlow::Poll);
    events.run_app(&mut app)?;

    // Group by (scenario, mode) and aggregate.
    let mut cells = Vec::new();
    let mut keys: Vec<(&'static str, &'static str)> = Vec::new();
    for frame in &app.frames {
        let key = (frame.scenario, frame.mode);
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    for (scenario, mode) in keys {
        let selected: Vec<&Frame> = app
            .frames
            .iter()
            .filter(|f| f.scenario == scenario && f.mode == mode)
            .collect();
        let mut acquire: Vec<u128> = selected.iter().map(|f| f.acquire_ns).collect();
        let mut pack: Vec<u128> = selected.iter().map(|f| f.pack_ns).collect();
        let mut submit: Vec<u128> = selected.iter().map(|f| f.submit_ns).collect();
        let mut present: Vec<u128> = selected.iter().map(|f| f.present_ns).collect();
        let mut total: Vec<u128> = selected.iter().map(|f| f.total_ns).collect();
        cells.push(json!({
            "scenario": scenario,
            "mode": mode,
            "input_sha256": input_hashes.get(scenario),
            "width": WIDTH,
            "height": HEIGHT,
            "dpi": DPI,
            "acquire": percentiles(&mut acquire),
            "pack": percentiles(&mut pack),
            "submit": percentiles(&mut submit),
            "present": percentiles(&mut present),
            "total": percentiles(&mut total),
            "warmup_frames": WARMUP,
            "measured_frames": selected.len(),
            "pixel_readback_calls": 0,
        }));
    }
    let mut skipped_total = 0_usize;
    let _ = &mut skipped_total;
    let result = json!({
        "schema": "gx-pre-c05-c06-surface/1",
        "endpoint": "surface-present-no-readback",
        "present_mode": "Fifo",
        "pixel_readback_calls": 0,
        "width": WIDTH,
        "height": HEIGHT,
        "dpi": DPI,
        "warmup_frames": WARMUP,
        "measured_frames_per_cell": FRAMES,
        "input_sha256": input_hashes,
        "adapter_debug": app.adapter,
        "cells": cells,
        "error": app.error,
        "notes": [
            "This is the display submit endpoint: no pixel readback, no PNG, no file write inside a frame.",
            "PresentMode::Fifo bounds the submit rate at the display refresh; that bound is part of the number.",
            "The surface endpoint is separate from the offscreen readback endpoint and must not be merged with it.",
        ],
    });
    std::fs::write(&output, serde_json::to_vec_pretty(&result)?)?;
    println!("wrote {} cells to {}", cells.len(), output.display());
    if app.error.is_some() {
        return Err("surface endpoint did not complete; inspect JSON".into());
    }
    Ok(())
}
