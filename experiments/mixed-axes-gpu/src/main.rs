//! Native correctness-guarded Release performance experiment; no test harness.
mod pixels;
mod scene;

use matplotlib_gx_core::{
    model::{Line2D, LineData, LineId, LineStyle, LineUpdate},
    render::{
        Antialiasing, LineAppearance, LineRenderRequest, LineView, OffscreenRenderer,
        RendererConfig,
        backends::{
            composition::{CompositionResources, CompositionTiming},
            scene3d::{Scene3d, Scene3dChange, Scene3dFrame, Scene3dView},
        },
        chart::figure::{FigureFrame, FigureFrameReceipt, FigureItem, FigurePrimitive, FigureRect},
    },
    text::{TextLimits, TextService},
};
use std::time::{Duration, Instant};
#[allow(dead_code)]
#[path = "../../../tests/fixtures/gx-t1-text/manifest.rs"]
mod manifest;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

pub struct Workload {
    renderer: OffscreenRenderer,
    service: TextService,
    kinds: Vec<bool>,
    scenes: Vec<Scene3d>,
    lines: Vec<Line2D>,
    items: Vec<FigureItem>,
    scene_clips: Vec<[u32; 4]>,
    overlap: bool,
    labels: Vec<matplotlib_gx_core::render::primitives::text::resident::OverlayLabel>,
}

impl Workload {
    fn new(kinds: &[bool], samples: u32, overlap: bool) -> Result<Self> {
        let mut renderer = OffscreenRenderer::new(RendererConfig {
            width: scene::SIZE,
            height: scene::SIZE,
            background_srgb8: [255; 4],
            antialiasing: if samples == 1 {
                Antialiasing::None
            } else {
                Antialiasing::Msaa4
            },
            ..Default::default()
        })?;
        eprintln!("native composition adapter={:?}", renderer.info());
        renderer.init_resident_text(kinds.len() as u32 + 4, 512, 2048, 8)?;
        let mut service = TextService::new(&manifest::latin_only(), TextLimits::default())?;
        let mut scenes = Vec::new();
        let mut lines = Vec::new();
        let mut items = Vec::new();
        let mut scene_clips = Vec::new();
        let mut labels = Vec::new();
        for (i, &three) in kinds.iter().enumerate() {
            let clip = scene::clip(i, kinds.len(), overlap);
            if three {
                items.push(FigureItem {
                    primitive: FigurePrimitive::Scene3d(scenes.len() as u32),
                    clip: None,
                });
                scenes.push(Scene3d::new(&renderer)?);
                scene_clips.push(clip);
            } else {
                let [x, y, w, h] = clip.map(f64::from);
                let bottom = f64::from(scene::SIZE) - y - h;
                items.push(FigureItem {
                    primitive: FigurePrimitive::Rect(FigureRect {
                        bounds: [x, bottom, x + w, bottom + h],
                        color: [0.0, 1.0, 0.0, 1.0],
                    }),
                    clip: None,
                });
                let line = Line2D::new(
                    LineId::new(lines.len() as u64),
                    LineData::from_points(
                        (0..1024)
                            .map(|n| [x + w * n as f64 / 1023.0, bottom + h * 0.25])
                            .collect(),
                    ),
                    LineStyle {
                        color: [0.0, 0.0, 0.0, 0.5],
                        width_points: 3.0,
                        visible: true,
                    },
                )?;
                items.push(FigureItem {
                    primitive: FigurePrimitive::Stroke(lines.len() as u32),
                    clip: None,
                });
                lines.push(line);
            }
            let label = matplotlib_gx_core::render::primitives::text::resident::OverlayLabel {
                id: matplotlib_gx_core::render::primitives::text::TextLabelId::new(i as u32, 1),
                shaped: service
                    .measure(
                        "GX",
                        matplotlib_gx_core::text::TextStyle {
                            font_size_pt: 9.0,
                            dpi: 100.0,
                            weight: 400,
                            italic: false,
                            wrap: matplotlib_gx_core::text::TextWrap::None,
                        },
                    )?
                    .shaped,
                pen_x: f64::from(clip[0]) + 3.0,
                baseline_y: f64::from(clip[1]) + 14.0,
                color: [0, 0, 0, 255],
                clip: None,
                painter_rank: i as u32,
                turn: 0,
            };
            items.push(FigureItem {
                primitive: FigurePrimitive::Text(label.id),
                clip: None,
            });
            labels.push(label);
        }
        Ok(Self {
            renderer,
            service,
            kinds: kinds.to_vec(),
            scenes,
            lines,
            items,
            scene_clips,
            overlap,
            labels,
        })
    }

    fn draw(
        &mut self,
        cold: bool,
        angle: f64,
        stamped: bool,
        replacements: Vec<Vec<Scene3dChange>>,
    ) -> Result<(FigureFrameReceipt, Option<CompositionTiming>)> {
        let view = LineView::from_ranges(
            [0.0, f64::from(scene::SIZE)],
            [0.0, f64::from(scene::SIZE)],
            [f64::from(scene::SIZE); 2],
            100.0,
        )?;
        let requests: Vec<_> = self
            .lines
            .iter()
            .map(|line| LineRenderRequest {
                line,
                view,
                appearance: LineAppearance::default(),
                dash: None,
            })
            .collect();
        let mut replacements = replacements.into_iter();
        let scenes3d = self
            .scenes
            .iter_mut()
            .enumerate()
            .map(|(i, scene)| Scene3dView {
                scene,
                frame: Scene3dFrame {
                    camera: scene::camera(i, if i == 0 { angle } else { 0.0 }),
                    bounds: scene::bounds(self.scene_clips[i]),
                    clip: self.scene_clips[i],
                    changes: if cold {
                        scene::changes(i)
                    } else {
                        replacements.next().unwrap_or_default()
                    },
                    active: scene::ACTIVE,
                    labels: &[],
                },
            })
            .collect();
        let frame = FigureFrame {
            strokes: &requests,
            labels: &self.labels,
            items: &self.items,
        };
        let resources = CompositionResources {
            scenes3d,
            ..Default::default()
        };
        if stamped {
            let (receipt, timing) =
                self.renderer
                    .draw_composition_stamped(frame, &mut self.service, resources)?;
            Ok((receipt, Some(timing)))
        } else {
            Ok((
                self.renderer
                    .draw_composition_frame(frame, &mut self.service, resources)?,
                None,
            ))
        }
    }

    fn update_line(&mut self, iteration: usize) -> Result<()> {
        if let Some(line) = self.lines.first_mut() {
            let mut style = line.style();
            style.color[0] = if iteration.is_multiple_of(2) {
                0.25
            } else {
                0.0
            };
            line.commit(LineUpdate::new(line.revisions().commit).with_style(style))?;
        }
        Ok(())
    }
}

fn main() -> Result<()> {
    if cfg!(debug_assertions) {
        return Err("performance requires --release".into());
    }
    if std::env::args().any(|argument| argument == "--guards-only") {
        for samples in [1, 4] {
            pixels::failure_and_order(samples)?;
        }
        return Ok(());
    }
    let cases = [
        vec![false; 4],
        vec![true; 2],
        vec![false, true],
        vec![true, false, true],
        vec![true; 4],
    ];
    for samples in [1, 4] {
        for (case, kinds) in cases.iter().enumerate() {
            let mut work = Workload::new(kinds, samples, false)?;
            let (cold, _) = work.draw(true, 0.0, false, vec![])?;
            assert_eq!(cold.clear_count, 1);
            assert_eq!(cold.frame_submissions, 1);
            assert_eq!(cold.scenes3d.len(), work.scenes.len());
            pixels::validate(&mut work)?;
            for round in 0..3 {
                let modes = if round % 2 == 0 {
                    ["static", "camera", "line"]
                } else {
                    ["line", "camera", "static"]
                };
                for mode in modes {
                    measure(&mut work, samples, case, round, mode)?;
                }
            }
        }
        pixels::failure_and_order(samples)?;
    }
    Ok(())
}

fn measure(work: &mut Workload, samples: u32, case: usize, round: usize, mode: &str) -> Result<()> {
    // Settle back to the initial camera before each workload. The update begins
    // inside the measured draw call; official Artist mutation is excluded.
    work.draw(false, 0.0, false, vec![])?;
    work.renderer.wait_for_last_draw(Duration::from_secs(10))?;
    let mut cpu = Vec::new();
    let mut completion = Vec::new();
    let mut max_camera = 0;
    let mut max_index = 0;
    for iteration in 0..110 {
        if mode == "line" {
            work.update_line(iteration)?;
        }
        let angle = if mode == "camera" {
            (iteration % 60) as f64
        } else {
            0.0
        };
        let started = Instant::now();
        let (receipt, _) = work.draw(false, angle, false, vec![])?;
        let cpu_ns = started.elapsed().as_nanos();
        work.renderer.wait_for_last_draw(Duration::from_secs(10))?;
        let completion_ns = started.elapsed().as_nanos();
        assert_eq!(receipt.frame_submissions, 1);
        assert_eq!(receipt.clear_count, 1);
        for (index, scene) in receipt.scenes3d.iter().enumerate() {
            assert_eq!(
                scene.geometry_upload_bytes, 0,
                "source rebuild during {mode}"
            );
            if mode != "camera" || index > 0 {
                assert_eq!(scene.camera_upload_bytes, 0, "unrelated camera update");
                assert_eq!(scene.index_upload_bytes, 0, "unrelated sort update");
            }
            max_camera = max_camera.max(scene.camera_upload_bytes);
            max_index = max_index.max(scene.index_upload_bytes);
        }
        if iteration >= 10 {
            cpu.push(cpu_ns);
            completion.push(completion_ns);
        }
    }
    // Separate diagnostic samples include timestamp instrumentation and query
    // readback; they never contribute to the unprobed CPU/completion series.
    let mut gpu = Vec::new();
    for iteration in 0..20 {
        let angle = if mode == "camera" {
            iteration as f64
        } else {
            0.0
        };
        if mode == "line" {
            work.update_line(iteration)?;
        }
        let (_, timing) = work.draw(false, angle, true, vec![])?;
        gpu.push(timing.expect("stamped result").gpu_frame.as_nanos());
    }
    println!(
        "{{\"samples\":{samples},\"case\":{case},\"round\":{round},\"mode\":\"{mode}\",\"max_camera_bytes_per_view\":{max_camera},\"max_index_bytes_per_view\":{max_index},\"cpu_p50_ns\":{},\"cpu_p95_ns\":{},\"gpu_p50_ns\":{},\"gpu_p95_ns\":{},\"cpu_ns\":{cpu:?},\"completion_ns\":{completion:?},\"gpu_ns\":{gpu:?}}}",
        percentile(&cpu, 0.5),
        percentile(&cpu, 0.95),
        percentile(&gpu, 0.5),
        percentile(&gpu, 0.95)
    );
    Ok(())
}

fn percentile(samples: &[u128], fraction: f64) -> u128 {
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    sorted[((sorted.len() - 1) as f64 * fraction).round() as usize]
}
