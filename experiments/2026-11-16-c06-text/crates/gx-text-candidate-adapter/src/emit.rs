//! Candidate output assembly.
//!
//! Every value here comes from a product [`ShapedText`] or [`TextMetrics`].
//! The adapter adds no shaper, metric or placement math; it only reads the
//! product's normalized glyph list and metrics.

use matplotlib_gx_core::text::{
    InkBounds, LayoutOutput, ShapeCacheStatus, SubpixelBucket, TextMetrics,
};
use serde::Serialize;

use crate::input::{SceneInput, StyleInput, WrapInput};

/// One measured scene as the comparator schema expects it.
#[derive(Debug, Serialize)]
pub(crate) struct SceneOut {
    pub(crate) id: String,
    pub(crate) status: &'static str,
    pub(crate) role: String,
    pub(crate) text: String,
    pub(crate) style: StyleEcho,
    pub(crate) font_revision: u64,
    pub(crate) style_key: StyleKeyOut,
    pub(crate) shape_cache_status: &'static str,
    pub(crate) shaping_calls_before: u64,
    pub(crate) shaping_calls_after: u64,
    pub(crate) used_fallback: bool,
    pub(crate) faces: Vec<u8>,
    pub(crate) glyphs: Vec<GlyphOut>,
    pub(crate) metrics: MetricsOut,
    pub(crate) ink_bounds: Option<InkOut>,
}

/// Style fields echoed unchanged from the input.
#[derive(Debug, Serialize)]
pub(crate) struct StyleEcho {
    pub(crate) font_size_pt: f64,
    pub(crate) dpi: f64,
    pub(crate) weight: u16,
    pub(crate) italic: bool,
    pub(crate) wrap: WrapInput,
}

/// Style identity key from the product.
#[derive(Debug, Serialize)]
pub(crate) struct StyleKeyOut {
    pub(crate) font_revision: u64,
    pub(crate) font_size_px_bits: u64,
    pub(crate) weight: u16,
    pub(crate) italic: bool,
    pub(crate) wrap: (u8, u64),
}

/// One positioned glyph.
#[derive(Debug, Serialize)]
pub(crate) struct GlyphOut {
    pub(crate) face_index: u8,
    pub(crate) glyph_id: u16,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) advance_px: f64,
    pub(crate) x_bucket: &'static str,
    pub(crate) y_bucket: &'static str,
    pub(crate) ink: Option<InkOut>,
}

/// Ink rectangle.
#[derive(Debug, Serialize)]
pub(crate) struct InkOut {
    pub(crate) min_x: f64,
    pub(crate) min_y: f64,
    pub(crate) max_x: f64,
    pub(crate) max_y: f64,
}

/// Metrics of one shaped label.
#[derive(Debug, Serialize)]
pub(crate) struct MetricsOut {
    pub(crate) advance_px: f64,
    pub(crate) ascent_px: f64,
    pub(crate) descent_px: f64,
    pub(crate) line_height_px: f64,
    pub(crate) baseline_px: f64,
    pub(crate) glyph_count: usize,
}

/// Build the output for one measured scene.
pub(crate) fn scene_out(
    scene: &SceneInput,
    layout: &LayoutOutput,
    font_revision: u64,
    shaping_calls_before: u64,
    shaping_calls_after: u64,
) -> Result<SceneOut, String> {
    let shaped = &layout.shaped;
    let style_key = shaped.style();

    Ok(SceneOut {
        id: scene.id.clone(),
        status: "measured",
        role: scene.role.clone(),
        text: scene.text.clone(),
        style: style_echo(&scene.style)?,
        font_revision,
        style_key: StyleKeyOut {
            font_revision: style_key.font_revision,
            font_size_px_bits: style_key.font_size_px_bits,
            weight: style_key.weight,
            italic: style_key.italic,
            wrap: style_key.wrap,
        },
        shape_cache_status: cache_status_str(layout.status),
        shaping_calls_before,
        shaping_calls_after,
        used_fallback: shaped.used_fallback,
        faces: shaped.faces(),
        glyphs: shaped.glyphs.iter().map(glyph_out).collect(),
        metrics: metrics_out(&shaped.metrics),
        ink_bounds: shaped.metrics.ink.map(ink_out),
    })
}

fn style_echo(style: &StyleInput) -> Result<StyleEcho, String> {
    Ok(StyleEcho {
        font_size_pt: style
            .font_size_pt
            .as_f64("font_size_pt")
            .map_err(|e| e.message)?,
        dpi: style.dpi.as_f64("dpi").map_err(|e| e.message)?,
        weight: style.weight,
        italic: style.italic,
        wrap: style.wrap.clone(),
    })
}

fn glyph_out(glyph: &matplotlib_gx_core::text::GlyphPlacement) -> GlyphOut {
    GlyphOut {
        face_index: glyph.face_index,
        glyph_id: glyph.glyph_id,
        x: glyph.x,
        y: glyph.y,
        advance_px: glyph.advance_px,
        x_bucket: bucket_str(glyph.x_bucket),
        y_bucket: bucket_str(glyph.y_bucket),
        ink: glyph.ink.map(|ink| InkOut {
            min_x: ink.min_x,
            min_y: ink.min_y,
            max_x: ink.max_x,
            max_y: ink.max_y,
        }),
    }
}

fn metrics_out(metrics: &TextMetrics) -> MetricsOut {
    MetricsOut {
        advance_px: metrics.advance_px,
        ascent_px: metrics.ascent_px,
        descent_px: metrics.descent_px,
        line_height_px: metrics.line_height_px,
        baseline_px: metrics.baseline_px,
        glyph_count: metrics.glyph_count,
    }
}

fn ink_out(ink: InkBounds) -> InkOut {
    InkOut {
        min_x: ink.min_x,
        min_y: ink.min_y,
        max_x: ink.max_x,
        max_y: ink.max_y,
    }
}

fn cache_status_str(status: ShapeCacheStatus) -> &'static str {
    match status {
        ShapeCacheStatus::Hit => "hit",
        ShapeCacheStatus::Miss => "miss",
        ShapeCacheStatus::MissEvicted => "miss_evicted",
    }
}

fn bucket_str(bucket: SubpixelBucket) -> &'static str {
    match bucket {
        SubpixelBucket::Zero => "zero",
        SubpixelBucket::Quarter => "quarter",
        SubpixelBucket::Half => "half",
        SubpixelBucket::ThreeQuarter => "three_quarter",
    }
}
