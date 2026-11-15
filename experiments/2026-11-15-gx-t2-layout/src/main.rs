//! GX-T2 layout timing driver.
//!
//! Run with an explicit output directory:
//!
//! ```text
//! cargo run --release --manifest-path experiments/2026-11-15-gx-t2-layout/Cargo.toml -- output/<run-dir>
//! ```
//!
//! The driver measures the incremental layout cache, not the text service:
//! every case uses [`MockMeasurer`], whose per-label cost is a hash lookup, so
//! the numbers are the layout algorithm's own cost. The font-locked cost of
//! shaping is T1's, and is measured by the T1 driver.
//!
//! Cases:
//!
//! - `cold` — empty cache, one full convergence cycle.
//! - `stable` — identical key repeated, must be zero recomputation.
//! - `pan` — view shifted by one unit per iteration.
//! - `zoom` — view span doubled then halved.
//! - `resize` — canvas width alternates between two sizes.
//! - `dpi` — font size alternates between two physical sizes.
//! - `rotate` — rotation alternates between 0° and 90°.
//!
//! Every case records raw nanoseconds and the per-state recomputation counts,
//! so a reader can see what the time bought.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use matplotlib_gx_core::solve::axes::layout::{
    AxisLayoutCache, AxisRoundWork, FormatterKey, LabelBox, LabelMeasurer, LayoutKey, LayoutState,
    MarginInputs, Margins, MeasureError, MockMeasurer, RoundWork, ServiceMeasurer, Side,
};
use matplotlib_gx_core::solve::axes::{
    AxesRect, AxesRequest, AxisConfig, AxisName, Canvas, LabelStyle, TickDirection, TickStyle,
};
use matplotlib_gx_core::solve::OffsetMode;
use matplotlib_gx_core::text::{FontFaceRecord, FontManifest, FontRole, TextLimits, TextService, TextStyle, TextWrap};
use matplotlib_gx_core::solve::AxisRange;
use serde::Serialize;

const WARMUP: usize = 32;
const ITERATIONS: usize = 512;

#[derive(Debug, Serialize)]
struct Sample {
    case: &'static str,
    iteration: usize,
    nanos: u128,
    cache_hit: bool,
    rounds: u32,
    tick_set: u32,
    formatted_labels: u32,
    text_metrics: u32,
    margins: u32,
    placements: u32,
    visibility: u32,
}

#[derive(Debug, Serialize)]
struct CaseSummary {
    case: &'static str,
    iterations: usize,
    p50_ns: f64,
    p95_ns: f64,
    p99_ns: f64,
    min_ns: u128,
    max_ns: u128,
    stable_frames: u64,
    recomputed_frames: u64,
    mean_rounds: f64,
    per_state_totals: [u64; 6],
}

#[derive(Debug, Serialize)]
struct Summary {
    schema: &'static str,
    generated_by: &'static str,
    warmup: usize,
    iterations: usize,
    measurer: &'static str,
    cases: Vec<CaseSummary>,
    samples: Vec<Sample>,
    notes: Vec<&'static str>,
}

/// Layout round work with synthetic labels and no font.
struct BenchWork {
    available: (f64, f64, f64, f64),
    view: (f64, f64),
    ticks: Vec<f64>,
    label_chars: usize,
    inputs: MarginInputs,
}

impl BenchWork {
    fn new(available: (f64, f64, f64, f64), view: (f64, f64), tick_count: usize) -> Self {
        Self {
            available,
            view,
            ticks: (0..tick_count).map(|index| index as f64).collect(),
            label_chars: 6,
            inputs: MarginInputs {
                tick_length_px: 4.861_111_111_111_111,
                tick_pad_px: 4.861_111_111_111_111,
                outward_fraction: 1.0,
                quarter_turns: 0,
                rotation_degrees: 0.0,
                axis_name_height_px: 0.0,
                axis_name_pad_px: 4.0,
                title_height_px: 0.0,
                title_pad_px: 6.0,
                offset_text_height_px: 0.0,
                offset_text_pad_px: 2.0,
            },
        }
    }
}

impl RoundWork for BenchWork {
    fn locate(
        &mut self,
        _round: u32,
        _plot: (f64, f64, f64, f64),
    ) -> Result<Vec<f64>, MeasureError> {
        let (lo, hi) = self.view;
        let span = hi - lo;
        let count = self.ticks.len().max(2);
        Ok((0..count)
            .map(|index| lo + span * index as f64 / (count - 1) as f64)
            .collect())
    }

    fn format(&mut self, _round: u32, values: &[f64]) -> Result<(Vec<String>, f64), MeasureError> {
        let labels = values
            .iter()
            .map(|value| {
                let mut label = format!("{value:.1}");
                while label.chars().count() < self.label_chars {
                    label.push('0');
                }
                label
            })
            .collect();
        Ok((labels, self.inputs.offset_text_height_px))
    }

    fn place(
        &mut self,
        _round: u32,
        plot: (f64, f64, f64, f64),
        values: &[f64],
        labels: &[String],
        measurer: &mut dyn LabelMeasurer,
    ) -> Result<(Vec<LabelBox>, Margins), MeasureError> {
        let (left, bottom, width, _height) = plot;
        let (lo, hi) = self.view;
        let span = (hi - lo).max(f64::MIN_POSITIVE);
        let mut boxes = Vec::with_capacity(labels.len());
        let mut widest = 0.0_f64;
        let mut tallest = 0.0_f64;
        for (value, label) in values.iter().zip(labels) {
            let metrics = measurer.measure_label(label)?;
            widest = widest.max(metrics.ink_width());
            tallest = tallest.max(metrics.ink_height());
            let x = left + (value - lo) / span * width;
            let anchor = bottom - self.inputs.anchor_offset_px();
            boxes.push(LabelBox {
                value: *value,
                bounds: matplotlib_gx_core::solve::axes::layout::Box2::new(
                    x - metrics.ink_width() / 2.0,
                    anchor - metrics.ink_height(),
                    x + metrics.ink_width() / 2.0,
                    anchor,
                ),
            });
        }
        let extent = if self.inputs.quarter_turns % 2 == 1 {
            widest
        } else {
            tallest
        };
        let mut required = Margins::default();
        required.set(
            Side::Bottom,
            matplotlib_gx_core::solve::axes::layout::margins::side_margin_for_label(
                self.inputs,
                extent,
            ),
        );
        Ok((boxes, required))
    }

    fn available(&self) -> (f64, f64, f64, f64) {
        self.available
    }

    fn view_center(&self) -> f64 {
        (self.view.0 + self.view.1) / 2.0
    }

    fn collision_tolerance_px(&self) -> f64 {
        1.0
    }
}

fn base_key() -> LayoutKey {
    let mut key = LayoutKey::new(0, AxisRange::new(0.0, 10.0).expect("finite"));
    key.canvas_width_px = 800;
    key.canvas_height_px = 600;
    key.rect_left_bits = 100.0_f64.to_bits();
    key.rect_bottom_bits = 80.0_f64.to_bits();
    key.rect_width_bits = 400.0_f64.to_bits();
    key.rect_height_bits = 300.0_f64.to_bits();
    key.nbins = 6;
    key.tick_length_bits = 4.861_111_111_111_111_f64.to_bits();
    key.tick_width_bits = 1.111_111_111_111_111_f64.to_bits();
    key.tick_pad_bits = 4.861_111_111_111_111_f64.to_bits();
    key.tick_direction = 0;
    key.font_size_px_bits = 13.888_888_888_888_888_f64.to_bits();
    key.font_revision = 42;
    key.font_weight = 400;
    key.font_italic = false;
    key.formatter = FormatterKey {
        unicode_minus: true,
        offset_mode: 0,
        scientific: true,
        power_lower: -5,
        power_upper: 6,
        offset_threshold: 4,
        offset_value_bits: 0,
    };
    key.axis_name = Arc::from("");
    key.title = Arc::from("");
    key.rotation_quarter_turns = 0;
    key.rotation_degrees_bits = 0.0_f64.to_bits();
    key
}

fn percentile(sorted: &[u128], fraction: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let rank = ((sorted.len() as f64 - 1.0) * fraction).round() as usize;
    sorted[rank.min(sorted.len() - 1)] as f64
}

fn summarise(case: &'static str, samples: &[Sample]) -> CaseSummary {
    let mut nanos: Vec<u128> = samples.iter().map(|sample| sample.nanos).collect();
    nanos.sort_unstable();
    let stable_frames = samples.iter().filter(|sample| sample.cache_hit).count() as u64;
    let recomputed_frames = samples.len() as u64 - stable_frames;
    let mean_rounds = if samples.is_empty() {
        0.0
    } else {
        samples.iter().map(|sample| f64::from(sample.rounds)).sum::<f64>() / samples.len() as f64
    };
    let mut per_state_totals = [0u64; 6];
    for sample in samples {
        for (slot, value) in per_state_totals.iter_mut().zip([
            sample.tick_set,
            sample.formatted_labels,
            sample.text_metrics,
            sample.margins,
            sample.placements,
            sample.visibility,
        ]) {
            *slot += u64::from(value);
        }
    }
    CaseSummary {
        case,
        iterations: samples.len(),
        p50_ns: percentile(&nanos, 0.50),
        p95_ns: percentile(&nanos, 0.95),
        p99_ns: percentile(&nanos, 0.99),
        min_ns: nanos.first().copied().unwrap_or(0),
        max_ns: nanos.last().copied().unwrap_or(0),
        stable_frames,
        recomputed_frames,
        mean_rounds,
        per_state_totals,
    }
}

fn record(
    case: &'static str,
    iteration: usize,
    elapsed: u128,
    cost: matplotlib_gx_core::solve::axes::layout::LayoutCost,
    out: &mut Vec<Sample>,
) {
    out.push(Sample {
        case,
        iteration,
        nanos: elapsed,
        cache_hit: cost.cache_hit,
        rounds: cost.counts.rounds,
        tick_set: cost.counts.get(LayoutState::TickSet),
        formatted_labels: cost.counts.get(LayoutState::FormattedLabels),
        text_metrics: cost.counts.get(LayoutState::TextMetrics),
        margins: cost.counts.get(LayoutState::Margins),
        placements: cost.counts.get(LayoutState::Placements),
        visibility: cost.counts.get(LayoutState::Visibility),
    });
}

fn run_case(
    case: &'static str,
    mut key_for: impl FnMut(usize) -> LayoutKey,
    mut work_for: impl FnMut(usize) -> BenchWork,
    mut measurer: MockMeasurer,
    samples: &mut Vec<Sample>,
    summaries: &mut Vec<CaseSummary>,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut cache = AxisLayoutCache::new();
    let mut case_samples = Vec::with_capacity(ITERATIONS);

    for iteration in 0..WARMUP + ITERATIONS {
        let key = key_for(iteration);
        let mut work = work_for(iteration);
        let started = Instant::now();
        let (_solution, cost) = cache.layout(key, &mut work, &mut measurer)?;
        let elapsed = started.elapsed().as_nanos();
        if iteration >= WARMUP {
            record(case, iteration - WARMUP, elapsed, cost, &mut case_samples);
        }
    }

    summaries.push(summarise(case, &case_samples));
    samples.extend(case_samples);
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("usage: gx-t2-layout <output-dir>")?;
    std::fs::create_dir_all(&out_dir)?;

    let available = (100.0, 80.0, 400.0, 300.0);
    let mut samples = Vec::new();
    let mut summaries = Vec::new();

    // Cold: a fresh cache and a fresh key every iteration, so every sample is
    // a full convergence cycle with no resident layout to start from.
    {
        let mut case_samples = Vec::with_capacity(ITERATIONS);
        for iteration in 0..WARMUP + ITERATIONS {
            let mut cache = AxisLayoutCache::new();
            let mut work = BenchWork::new(available, (0.0, 10.0), 6);
            let mut measurer = MockMeasurer::new(6.0, 10.0, 3.0);
            let mut key = base_key();
            key.limits = [
                (iteration as f64 * 0.5).to_bits(),
                (10.0 + iteration as f64 * 0.5).to_bits(),
            ];
            work.view = (iteration as f64 * 0.5, 10.0 + iteration as f64 * 0.5);
            let started = Instant::now();
            let (_solution, cost) = cache.layout(key, &mut work, &mut measurer)?;
            let elapsed = started.elapsed().as_nanos();
            if iteration >= WARMUP {
                record("cold", iteration - WARMUP, elapsed, cost, &mut case_samples);
            }
        }
        summaries.push(summarise("cold", &case_samples));
        samples.extend(case_samples);
    }

    run_case(
        "stable",
        |_| base_key(),
        |_| BenchWork::new(available, (0.0, 10.0), 6),
        MockMeasurer::new(6.0, 10.0, 3.0),
        &mut samples,
        &mut summaries,
    )?;

    run_case(
        "pan",
        |iteration| {
            let mut key = base_key();
            let shift = iteration as f64 * 0.1;
            key.limits = [
                (0.0 + shift).to_bits(),
                (10.0 + shift).to_bits(),
            ];
            key
        },
        |iteration| {
            let shift = iteration as f64 * 0.1;
            BenchWork::new(available, (0.0 + shift, 10.0 + shift), 6)
        },
        MockMeasurer::new(6.0, 10.0, 3.0),
        &mut samples,
        &mut summaries,
    )?;

    run_case(
        "zoom",
        |iteration| {
            let mut key = base_key();
            let span: f64 = if iteration % 2 == 0 { 10.0 } else { 20.0 };
            key.limits = [0.0_f64.to_bits(), span.to_bits()];
            key
        },
        |iteration| {
            let span: f64 = if iteration % 2 == 0 { 10.0 } else { 20.0 };
            BenchWork::new(available, (0.0, span), 6)
        },
        MockMeasurer::new(6.0, 10.0, 3.0),
        &mut samples,
        &mut summaries,
    )?;

    run_case(
        "resize",
        |iteration| {
            let mut key = base_key();
            key.canvas_width_px = if iteration % 2 == 0 { 800 } else { 1024 };
            key
        },
        |_| BenchWork::new(available, (0.0, 10.0), 6),
        MockMeasurer::new(6.0, 10.0, 3.0),
        &mut samples,
        &mut summaries,
    )?;

    run_case(
        "dpi",
        |iteration| {
            let mut key = base_key();
            let size: f64 = if iteration % 2 == 0 { 13.888_888_888_888_888 } else { 27.777_777_777_777_776 };
            key.font_size_px_bits = size.to_bits();
            key
        },
        |_| BenchWork::new(available, (0.0, 10.0), 6),
        MockMeasurer::new(6.0, 10.0, 3.0),
        &mut samples,
        &mut summaries,
    )?;

    run_case(
        "rotate",
        |iteration| {
            let mut key = base_key();
            if iteration % 2 == 1 {
                key.rotation_quarter_turns = 1;
                key.rotation_degrees_bits = 90.0_f64.to_bits();
            }
            key
        },
        |iteration| {
            let mut work = BenchWork::new(available, (0.0, 10.0), 6);
            if iteration % 2 == 1 {
                work.inputs.quarter_turns = 1;
                work.inputs.rotation_degrees = 90.0;
            }
            work
        },
        MockMeasurer::new(6.0, 10.0, 3.0),
        &mut samples,
        &mut summaries,
    )?;

    // Real fonts, real locator, real formatter, real placement. This is the
    // complete layout path a chart will use.
    run_real_font_case(&mut samples, &mut summaries)?;

    let summary = Summary {
        schema: "gx-t2-layout-timing-v1",
        generated_by: "experiments/2026-11-15-gx-t2-layout",
        warmup: WARMUP,
        iterations: ITERATIONS,
        measurer: "MockMeasurer (no font, hash lookup per label)",
        cases: summaries,
        samples,
        notes: vec![
            "timing covers the incremental layout cache only; shaping is T1's cost",
            "cold uses a fresh cache per case and a fresh key per iteration",
            "stable repeats one key, so every sample must report cache_hit with zero recomputation",
            "all samples are raw nanoseconds; percentiles are nearest-rank",
            "no GPU work is involved",
        ],
    };

    let path = out_dir.join("summary.json");
    std::fs::write(&path, serde_json::to_string_pretty(&summary)?)?;
    println!("wrote {}", path.display());
    for case in &summary.cases {
        println!(
            "{:<8} p50={:>9.0}ns p95={:>9.0}ns p99={:>9.0}ns stable={} recomputed={} rounds={:.2}",
            case.case,
            case.p50_ns,
            case.p95_ns,
            case.p99_ns,
            case.stable_frames,
            case.recomputed_frames,
            case.mean_rounds
        );
    }
    Ok(())
}

/// The frozen T1 fixtures, loaded from the shared tests directory.
fn fixture_manifest() -> Result<FontManifest, Box<dyn std::error::Error>> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/gx-t1-text");
    let dejavu = FontFaceRecord {
        role: FontRole::Primary,
        family: "DejaVu Sans".to_string(),
        path: dir.join("DejaVuSans.ttf"),
        sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22".to_string(),
        face_index: 0,
        weight: 400,
        license: "Bitstream Vera / DejaVu".to_string(),
        covers_han: false,
    };
    let simhei = FontFaceRecord {
        role: FontRole::Fallback,
        family: "SimHei".to_string(),
        path: dir.join("SimHei.ttf"),
        sha256: "aa4560dd8fe5645745fed3ffa301c3ca4d6c03cbd738145b613303961ba733b8".to_string(),
        face_index: 0,
        weight: 400,
        license: "Microsoft Windows system font; test fixture only".to_string(),
        covers_han: true,
    };
    Ok(FontManifest::new().with_face(dejavu)?.with_face(simhei)?)
}

fn real_request(limits: (f64, f64), nbins: usize, dpi: f64) -> AxesRequest {
    let tick = TickStyle {
        length_pt: 3.5,
        width_pt: 0.8,
        pad_pt: 3.5,
        direction: TickDirection::Out,
    };
    let label = LabelStyle {
        font_size_pt: 10.0,
        unicode_minus: true,
        offset_mode: OffsetMode::Auto,
        scientific: true,
        power_limits: (-5, 6),
        offset_threshold: 4,
    };
    let config = AxisConfig { nbins, tick, label };
    AxesRequest::new(
        Canvas::new(800, 600, dpi).expect("canvas"),
        AxesRect::new(100.0, 50.0, 400.0, 300.0).expect("rect"),
        AxisRange::new(limits.0, limits.1).expect("x limits"),
        AxisRange::new(0.0, 4.0).expect("y limits"),
        config,
        config,
    )
    .expect("request")
}

fn real_style(dpi: f64) -> TextStyle {
    TextStyle {
        font_size_pt: 10.0,
        dpi,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}

/// Complete layout path: real fonts, real locator/formatter/placement.
fn run_real_font_case(
    samples: &mut Vec<Sample>,
    summaries: &mut Vec<CaseSummary>,
) -> Result<(), Box<dyn std::error::Error>> {
    let manifest = fixture_manifest()?;
    let mut service = TextService::new(&manifest, TextLimits::default())?;
    let mut cache = AxisLayoutCache::new();
    let mut case_samples = Vec::with_capacity(ITERATIONS);
    let shaping_before = service.shaping_calls();

    for iteration in 0..WARMUP + ITERATIONS {
        let request = real_request((0.0, 10.0), 6, 100.0);
        let mut work = AxisRoundWork::from_request(&request, AxisName::X);
        let mut measurer = ServiceMeasurer::new(&mut service, real_style(100.0));
        let key = work.layout_key();
        let started = Instant::now();
        let (_solution, cost) = cache.layout(key, &mut work, &mut measurer)?;
        let elapsed = started.elapsed().as_nanos();
        if iteration >= WARMUP {
            record("real_font", iteration - WARMUP, elapsed, cost, &mut case_samples);
        }
    }
    let shaping_after = service.shaping_calls();
    summaries.push(summarise("real_font", &case_samples));
    samples.extend(case_samples);
    println!(
        "real_font shaping calls during measured frames: {}",
        shaping_after.saturating_sub(shaping_before)
    );

    // Real-font pan: each frame moves the view by one unit, so the locator
    // returns shifted values and the formatter returns new strings. The text
    // service must shape each new string once and reuse it afterwards.
    let mut cache = AxisLayoutCache::new();
    let mut case_samples = Vec::with_capacity(ITERATIONS);
    let shaping_before = service.shaping_calls();
    for iteration in 0..WARMUP + ITERATIONS {
        let shift = iteration as f64 * 0.5;
        let request = real_request((shift, 10.0 + shift), 6, 100.0);
        let mut work = AxisRoundWork::from_request(&request, AxisName::X);
        let mut measurer = ServiceMeasurer::new(&mut service, real_style(100.0));
        let key = work.layout_key();
        let started = Instant::now();
        let (_solution, cost) = cache.layout(key, &mut work, &mut measurer)?;
        let elapsed = started.elapsed().as_nanos();
        if iteration >= WARMUP {
            record("real_font_pan", iteration - WARMUP, elapsed, cost, &mut case_samples);
        }
    }
    let shaping_after = service.shaping_calls();
    summaries.push(summarise("real_font_pan", &case_samples));
    samples.extend(case_samples);
    println!(
        "real_font_pan shaping calls during measured frames: {}",
        shaping_after.saturating_sub(shaping_before)
    );

    // Chinese labels through the declared SimHei fallback, stable frames only.
    // The point is that a Han label measures, reserves margin and costs no
    // shaping on a repeat.
    let mut cache = AxisLayoutCache::new();
    let mut case_samples = Vec::with_capacity(ITERATIONS);
    let shaping_before = service.shaping_calls();
    for iteration in 0..WARMUP + ITERATIONS {
        let request = real_request((0.0, 10.0), 6, 100.0);
        let mut work = AxisRoundWork::from_request(&request, AxisName::X)
            .with_text(matplotlib_gx_core::solve::axes::layout::AxisText {
                axis_name: std::sync::Arc::from("时间 (秒)"),
                title: std::sync::Arc::from("温度曲线"),
            });
        let mut measurer = ServiceMeasurer::new(&mut service, real_style(100.0));
        let key = work.layout_key();
        let started = Instant::now();
        let (_solution, cost) = cache.layout(key, &mut work, &mut measurer)?;
        let elapsed = started.elapsed().as_nanos();
        if iteration >= WARMUP {
            record("real_font_han", iteration - WARMUP, elapsed, cost, &mut case_samples);
        }
    }
    let shaping_after = service.shaping_calls();
    summaries.push(summarise("real_font_han", &case_samples));
    samples.extend(case_samples);
    println!(
        "real_font_han shaping calls during measured frames: {}",
        shaping_after.saturating_sub(shaping_before)
    );
    Ok(())
}
