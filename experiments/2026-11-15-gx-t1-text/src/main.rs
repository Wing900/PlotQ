//! GX-T1 measurement driver: cold and hot shape/metrics samples.
//!
//! Run with an explicit output directory:
//!
//! ```text
//! cargo run --release -p gx-t1-text -- output/<run-dir>
//! ```
//!
//! The driver loads the frozen fixture fonts, warms one process, then records
//! per-case cold shaping (cache cleared before the sample) and hot shaping
//! (cache warm, repeated). It writes `summary.json` with every raw sample,
//! the font manifest identity, the dependency identity and the process
//! identity. Nothing is averaged away: p50/p95/p99 are computed here and the
//! raw nanoseconds stay in the file.

use std::path::{Path, PathBuf};
use std::time::Instant;

use matplotlib_gx_core::text::{
    FontFaceRecord, FontManifest, FontRole, ShapeCacheStatus, TextLimits, TextService, TextStyle,
    TextWrap,
};
use serde::Serialize;

#[derive(Debug, Serialize)]
struct Sample {
    case: String,
    mode: &'static str,
    iteration: usize,
    nanos: u128,
    status: &'static str,
    glyphs: usize,
    advance_px: f64,
    ink_height_px: f64,
}

#[derive(Debug, Serialize)]
struct CaseSummary {
    case: String,
    text: String,
    font_size_pt: f64,
    dpi: f64,
    glyphs: usize,
    advance_px: f64,
    ink: Option<[f64; 4]>,
    ascent_px: f64,
    descent_px: f64,
    line_height_px: f64,
    baseline_px: f64,
    used_fallback: bool,
    cold_p50_ns: f64,
    cold_p95_ns: f64,
    hot_p50_ns: f64,
    hot_p95_ns: f64,
    hot_p99_ns: f64,
    raster_misses: u64,
    raster_hits: u64,
}

#[derive(Debug, Serialize)]
struct FontIdentity {
    role: &'static str,
    family: String,
    path: String,
    sha256: String,
    face_index: u32,
    weight: u16,
    license: String,
    covers_han: bool,
}

#[derive(Debug, Serialize)]
struct Summary {
    schema: &'static str,
    generated_by: &'static str,
    font_revision: u64,
    fonts: Vec<FontIdentity>,
    shape_capacity: usize,
    raster_bytes: u64,
    cold_iterations: usize,
    hot_iterations: usize,
    cases: Vec<CaseSummary>,
    samples: Vec<Sample>,
    shape_stats: ShapeStatsOut,
    raster_stats: RasterStatsOut,
    shaping_calls: u64,
    notes: Vec<&'static str>,
}

#[derive(Debug, Serialize)]
struct ShapeStatsOut {
    hits: u64,
    misses: u64,
    evictions: u64,
    resident: usize,
}

#[derive(Debug, Serialize)]
struct RasterStatsOut {
    hits: u64,
    misses: u64,
    evictions: u64,
    resident: usize,
    resident_bytes: u64,
}

const COLD_ITERATIONS: usize = 64;
const HOT_ITERATIONS: usize = 512;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let out_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .ok_or("usage: gx-t1-text <output-dir>")?;
    std::fs::create_dir_all(&out_dir)?;

    let manifest = fixture_manifest()?;
    let limits = TextLimits::default();
    let mut service = TextService::new(&manifest, limits)?;
    let font_revision = service.font_revision();
    let font_identity: Vec<FontIdentity> = service.fonts().iter().map(font_identity).collect();

    let cases = cases();
    let style = TextStyle {
        font_size_pt: 10.0,
        dpi: 100.0,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    };

    // Warm the font system and the raster path once so the first cold sample
    // measures shaping, not first-touch page faults on the font file.
    for case in &cases {
        let _ = service.measure(case.text, style)?;
    }
    service.clear_caches();

    let mut samples = Vec::new();
    let mut summaries = Vec::new();

    for case in &cases {
        let mut cold = Vec::with_capacity(COLD_ITERATIONS);
        let raster_misses_before = service.raster_stats().misses;
        let raster_hits_before = service.raster_stats().hits;
        for iteration in 0..COLD_ITERATIONS {
            service.clear_caches();
            let start = Instant::now();
            let output = service.measure(case.text, style)?;
            let nanos = start.elapsed().as_nanos();
            cold.push(nanos);
            samples.push(Sample {
                case: case.name.to_string(),
                mode: "cold",
                iteration,
                nanos,
                status: status_name(output.status),
                glyphs: output.shaped.metrics.glyph_count,
                advance_px: output.shaped.metrics.advance_px,
                ink_height_px: output
                    .shaped
                    .metrics
                    .ink
                    .map(|ink| ink.height())
                    .unwrap_or(0.0),
            });
        }

        // Leave one layout resident, then measure hits.
        let measured = service.measure(case.text, style)?;
        let mut hot = Vec::with_capacity(HOT_ITERATIONS);
        for iteration in 0..HOT_ITERATIONS {
            let start = Instant::now();
            let output = service.measure(case.text, style)?;
            let nanos = start.elapsed().as_nanos();
            hot.push(nanos);
            debug_assert_eq!(output.status, ShapeCacheStatus::Hit);
            samples.push(Sample {
                case: case.name.to_string(),
                mode: "hot",
                iteration,
                nanos,
                status: status_name(output.status),
                glyphs: output.shaped.metrics.glyph_count,
                advance_px: output.shaped.metrics.advance_px,
                ink_height_px: output
                    .shaped
                    .metrics
                    .ink
                    .map(|ink| ink.height())
                    .unwrap_or(0.0),
            });
        }

        let metrics = &measured.shaped.metrics;
        let raster_after = service.raster_stats();
        summaries.push(CaseSummary {
            case: case.name.to_string(),
            text: case.text.to_string(),
            font_size_pt: style.font_size_pt,
            dpi: style.dpi,
            glyphs: metrics.glyph_count,
            advance_px: metrics.advance_px,
            ink: metrics
                .ink
                .map(|ink| [ink.min_x, ink.min_y, ink.max_x, ink.max_y]),
            ascent_px: metrics.ascent_px,
            descent_px: metrics.descent_px,
            line_height_px: metrics.line_height_px,
            baseline_px: metrics.baseline_px,
            used_fallback: measured.shaped.used_fallback,
            cold_p50_ns: percentile(&cold, 50.0),
            cold_p95_ns: percentile(&cold, 95.0),
            hot_p50_ns: percentile(&hot, 50.0),
            hot_p95_ns: percentile(&hot, 95.0),
            hot_p99_ns: percentile(&hot, 99.0),
            raster_misses: raster_after.misses - raster_misses_before,
            raster_hits: raster_after.hits - raster_hits_before,
        });
    }

    let shape_stats = service.shape_stats();
    let raster_stats = service.raster_stats();
    let shaping_calls = service.shaping_calls();
    let summary = Summary {
        schema: "gx-t1-text-measurement-v1",
        generated_by: "experiments/2026-11-15-gx-t1-text",
        font_revision,
        fonts: font_identity,
        shape_capacity: limits.shape_capacity,
        raster_bytes: limits.raster_bytes,
        cold_iterations: COLD_ITERATIONS,
        hot_iterations: HOT_ITERATIONS,
        cases: summaries,
        samples,
        shape_stats: ShapeStatsOut {
            hits: shape_stats.hits,
            misses: shape_stats.misses,
            evictions: shape_stats.evictions,
            resident: shape_stats.resident,
        },
        raster_stats: RasterStatsOut {
            hits: raster_stats.hits,
            misses: raster_stats.misses,
            evictions: raster_stats.evictions,
            resident: raster_stats.resident,
            resident_bytes: raster_stats.resident_bytes,
        },
        shaping_calls,
        notes: vec![
            "cold clears both caches before each sample, so it includes shaping and glyph rasterization",
            "hot measures a resident layout: one hash lookup plus an Arc clone, no shaping",
            "shaping_calls counts every run of the shaping engine; it must equal the number of cold samples plus one warm-up per case",
            "all samples are raw nanoseconds; percentiles are nearest-rank over the recorded vector",
            "no GPU work is involved; this is the CPU text stage only",
        ],
    };

    let json = serde_json::to_string_pretty(&summary)?;
    std::fs::write(out_dir.join("summary.json"), json)?;
    println!(
        "wrote {} cases, {} samples to {}",
        summary.cases.len(),
        summary.samples.len(),
        out_dir.display()
    );
    Ok(())
}

struct Case {
    name: &'static str,
    text: &'static str,
}

fn cases() -> Vec<Case> {
    vec![
        Case {
            name: "digit",
            text: "8",
        },
        Case {
            name: "tick",
            text: "-0.75",
        },
        Case {
            name: "unicode-minus",
            text: "\u{2212}0.75",
        },
        Case {
            name: "latin-word",
            text: "Hello",
        },
        Case {
            name: "kerning-av",
            text: "AV",
        },
        Case {
            name: "scientific",
            text: "1.5e-7",
        },
        Case {
            name: "han",
            text: "中文标签",
        },
        Case {
            name: "mixed",
            text: "温度 25°C",
        },
        Case {
            name: "empty",
            text: "",
        },
        Case {
            name: "spaces",
            text: "   ",
        },
    ]
}

fn status_name(status: ShapeCacheStatus) -> &'static str {
    match status {
        ShapeCacheStatus::Hit => "hit",
        ShapeCacheStatus::Miss => "miss",
        ShapeCacheStatus::MissEvicted => "miss-evicted",
    }
}

fn percentile(samples: &[u128], percentile: f64) -> f64 {
    if samples.is_empty() {
        return 0.0;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_unstable();
    let rank = ((percentile / 100.0) * sorted.len() as f64).ceil() as usize;
    let index = rank.saturating_sub(1).min(sorted.len() - 1);
    sorted[index] as f64
}

fn font_identity(face: &FontFaceRecord) -> FontIdentity {
    FontIdentity {
        role: match face.role {
            FontRole::Primary => "primary",
            FontRole::Fallback => "fallback",
            FontRole::Forbidden => "forbidden",
        },
        family: face.family.clone(),
        path: face.path.display().to_string(),
        sha256: face.sha256.clone(),
        face_index: face.face_index,
        weight: face.weight,
        license: face.license.clone(),
        covers_han: face.covers_han,
    }
}

fn fixture_manifest() -> Result<FontManifest, Box<dyn std::error::Error>> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/gx-t1-text");
    let dejavu = FontFaceRecord {
        role: FontRole::Primary,
        family: "DejaVu Sans".to_string(),
        path: dir.join("DejaVuSans.ttf"),
        sha256: "3fdf69cabf06049ea70a00b5919340e2ce1e6d02b0cc3c4b44fb6801bd1e0d22".to_string(),
        face_index: 0,
        weight: 400,
        license: "Bitstream Vera / DejaVu (see LICENSE_DEJAVU.txt)".to_string(),
        covers_han: false,
    };
    let simhei = FontFaceRecord {
        role: FontRole::Fallback,
        family: "SimHei".to_string(),
        path: dir.join("SimHei.ttf"),
        sha256: "aa4560dd8fe5645745fed3ffa301c3ca4d6c03cbd738145b613303961ba733b8".to_string(),
        face_index: 0,
        weight: 400,
        license: "Proprietary Microsoft Windows system font; test fixture only".to_string(),
        covers_han: true,
    };
    Ok(FontManifest::new().with_face(dejavu)?.with_face(simhei)?)
}
