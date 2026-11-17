//! T3 supplementary performance gate.
//!
//! Compares the same endpoint with and without the text overlay, at three
//! label scales, cold and hot. The endpoint is CPU encode plus submission;
//! completion is reported separately so a reader can see the GPU time the
//! gate does not claim.
//!
//! This is a measurement entry, not an acceptance verdict: it writes numbers
//! and the deltas between matching runs, and leaves the threshold decision to
//! the reader.
use matplotlib_gx_core::{
    draw::frame::{FrameSlot, FrameTarget},
    model::{Line2D, LineData, LineId, LineStyle},
    render::primitives::stroke::{LineAppearance, LineRenderRequest, LineView},
    render::primitives::text::TextLabelSpec,
    render::{OffscreenRenderer, RendererConfig},
    text::*,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

type Fallible<T> = Result<T, Box<dyn std::error::Error>>;

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;
const DPI: f64 = 100.0;
const WARMUP: usize = 20;
const SAMPLES: usize = 100;

/// Label scales the gate measures. `10` is the chart's own furniture count,
/// `100` and `1000` are stress sizes a dense chart would produce.
const SCALES: [usize; 3] = [10, 100, 1000];

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn manifest() -> Fallible<FontManifest> {
    Ok(FontManifest::new().with_face(FontFaceRecord {
        role: FontRole::Primary,
        family: "DejaVu Sans".into(),
        path: root().join("tests/fixtures/gx-t1-text/DejaVuSans.ttf"),
        sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22".into(),
        face_index: 0,
        weight: 400,
        license: "DejaVu Fonts License".into(),
        covers_han: false,
    })?)
}

fn style() -> TextStyle {
    TextStyle {
        font_size_pt: 10.0,
        dpi: DPI,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}

/// `count` labels spread over the canvas in a grid, so a 1000-label batch is
/// still a plausible chart rather than one point.
fn labels(service: &mut TextService, count: usize) -> Fallible<Vec<TextLabelSpec>> {
    // Keep every label inside the target: a 1000-label batch needs a dense
    // grid, so the cell shrinks with the count instead of overflowing.
    let columns = (count as f64).sqrt().ceil() as u32;
    let cell_x = f64::from(WIDTH) / f64::from(columns);
    let cell_y = f64::from(HEIGHT) / f64::from(columns);
    let mut specs = Vec::with_capacity(count);
    for index in 0..count {
        let row = index as u32 / columns;
        let column = index as u32 % columns;
        let text = format!("{index}");
        let shaped = service.measure(&text, style())?.shaped;
        specs.push(TextLabelSpec {
            id: matplotlib_gx_core::render::primitives::text::TextLabelId::new(index as u32, 0),
            shaped,
            placement:
                matplotlib_gx_core::render::primitives::text::GlyphonPlacement::from_gx_top_left(
                    f64::from(column) * cell_x + 2.0,
                    f64::from(row) * cell_y + 2.0,
                    HEIGHT,
                ),
            color: [0, 0, 0, 255],
            rotation_degrees: 0.0,
            visible: true,
            clip: None,
            painter_rank: index as u32,
        });
    }
    Ok(specs)
}

fn lines() -> Fallible<Vec<Line2D>> {
    let mut lines = Vec::new();
    for index in 0..12_u64 {
        let points = (0..1024)
            .map(|i| {
                let t = i as f64 / 1023.0;
                [
                    100.0 + t * 600.0,
                    300.0 + (t * 10.0 + index as f64).sin() * 120.0,
                ]
            })
            .collect::<Vec<_>>();
        lines.push(Line2D::new(
            LineId::new(index + 1),
            LineData::from_points(points),
            LineStyle {
                color: [0.1, 0.3, 0.8, 1.0],
                width_points: 1.0,
                visible: true,
            },
        )?);
    }
    Ok(lines)
}

struct Sample {
    cpu_ns: u64,
    completion_ns: u64,
}

fn measure(
    renderer: &mut OffscreenRenderer,
    service: &mut TextService,
    requests: &[LineRenderRequest<'_>],
    slots: &[FrameSlot],
    specs: Option<&[TextLabelSpec]>,
) -> Fallible<Vec<Sample>> {
    let mut samples = Vec::with_capacity(SAMPLES);
    for index in 0..WARMUP + SAMPLES {
        let started = Instant::now();
        let cpu_ns = match specs {
            Some(specs) => {
                let request = matplotlib_gx_core::render::primitives::text::TextBatchRequest {
                    labels: specs.to_vec(),
                    target_width_px: WIDTH,
                    target_height_px: HEIGHT,
                };
                let transaction = renderer.prepare_depth_text_batch(service, request)?;
                renderer.draw_frame_depth_with_text_batch(requests, &[], slots, transaction)?;
                started.elapsed().as_nanos() as u64
            }
            None => {
                renderer.draw_frame_depth(requests, &[], slots)?;
                started.elapsed().as_nanos() as u64
            }
        };
        renderer.wait_for_last_draw(Duration::from_secs(10))?;
        if index >= WARMUP {
            samples.push(Sample {
                cpu_ns,
                completion_ns: started.elapsed().as_nanos() as u64,
            });
        }
    }
    Ok(samples)
}

fn percentile(sorted: &[u64], fraction: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let index = ((sorted.len() as f64 - 1.0) * fraction).round() as usize;
    sorted[index.min(sorted.len() - 1)]
}

fn summarize(label: &str, samples: &[Sample]) -> serde_json::Value {
    let mut cpu = samples.iter().map(|s| s.cpu_ns).collect::<Vec<_>>();
    let mut completion = samples.iter().map(|s| s.completion_ns).collect::<Vec<_>>();
    cpu.sort_unstable();
    completion.sort_unstable();
    serde_json::json!({
        "label": label,
        "samples": samples.len(),
        "cpu_p50_ns": percentile(&cpu, 0.50),
        "cpu_p95_ns": percentile(&cpu, 0.95),
        "completion_p50_ns": percentile(&completion, 0.50),
        "completion_p95_ns": percentile(&completion, 0.95),
    })
}

fn main() -> Fallible<()> {
    let output = std::env::args()
        .nth(1)
        .ok_or("supply an output JSON path")?;
    let output = PathBuf::from(output);
    if !std::env::var("GX_GPU_TESTS").is_ok_and(|value| value == "1") {
        eprintln!("gx-gpu-tests=off: the performance gate needs a device");
        for scale in SCALES {
            println!("scale={scale}\tcurve-only\tcurve+text");
        }
        return Ok(());
    }

    let mut service = TextService::new(&manifest()?, TextLimits::default())?;
    let lines = lines()?;
    let view = LineView::from_ranges(
        [0.0, f64::from(WIDTH)],
        [0.0, f64::from(HEIGHT)],
        [f64::from(WIDTH), f64::from(HEIGHT)],
        DPI,
    )?;
    let requests = lines
        .iter()
        .map(|line| LineRenderRequest {
            line,
            view,
            appearance: LineAppearance::default(),
            dash: None,
        })
        .collect::<Vec<_>>();
    let slots = (0..requests.len())
        .map(|index| FrameSlot {
            slot: index as u32,
            target: FrameTarget::Line(index as u32),
            zorder: index as f64,
            insertion_index: index as u64,
            clip: None,
        })
        .collect::<Vec<_>>();

    let mut renderer = OffscreenRenderer::new(RendererConfig::new(WIDTH, HEIGHT, [255; 4]))?;
    renderer.init_depth_text()?;

    let mut results = Vec::new();
    let mut previous: Option<(u64, u64)> = None;
    for scale in SCALES {
        let specs = labels(&mut service, scale)?;
        let curve_only = measure(&mut renderer, &mut service, &requests, &slots, None)?;
        let curve_text = measure(&mut renderer, &mut service, &requests, &slots, Some(&specs))?;
        let only = summarize(&format!("scale={scale} curve-only"), &curve_only);
        let both = summarize(&format!("scale={scale} curve+text"), &curve_text);
        let cpu_p50_only = only["cpu_p50_ns"].as_u64().unwrap_or(0);
        let cpu_p50_both = both["cpu_p50_ns"].as_u64().unwrap_or(0);
        results.push(serde_json::json!({
            "scale": scale,
            "curve_only": only,
            "curve_plus_text": both,
            "cpu_p50_delta_ns": cpu_p50_both as i64 - cpu_p50_only as i64,
            "cpu_p50_ratio": if cpu_p50_only == 0 { 0.0 } else { cpu_p50_both as f64 / cpu_p50_only as f64 },
            "cold": previous.is_none(),
        }));
        previous = Some((cpu_p50_only, cpu_p50_both));
        println!(
            "scale={scale}\tcurve-only p50 {} ns\tcurve+text p50 {} ns",
            cpu_p50_only, cpu_p50_both
        );
    }

    serde_json::to_writer_pretty(
        std::fs::File::create(&output)?,
        &serde_json::json!({
            "endpoint": "prepare_depth_text_batch + draw_frame_depth_with_text_batch, CPU encode and submit only; completion reported separately",
            "warmup": WARMUP,
            "samples": SAMPLES,
            "canvas": [WIDTH, HEIGHT, DPI],
            "lines": requests.len(),
            "scales": SCALES,
            "results": results,
        }),
    )?;
    println!("wrote {}", output.display());
    Ok(())
}
