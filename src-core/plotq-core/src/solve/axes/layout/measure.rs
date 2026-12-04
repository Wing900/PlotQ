//! Layout-side measurement interface and a CPU mock.
//!
//! The layout never owns a font system. It asks a [`LabelMeasurer`] for the
//! metrics of one label string and receives plain numbers, so the incremental
//! invalidation and convergence logic can be exercised without any shaping at
//! all. The production adapter wraps the T1 [`crate::text::TextService`]; the
//! mock in this module is what the unit tests use when they only need the
//! layout algorithm.
//!
//! A measurer is responsible for its own caching. The layout calls it once per
//! distinct label string per recomputation and never assumes a hit.

use std::collections::HashMap;
use std::sync::Arc;

use super::error::LayoutError;
use crate::text::{InkBounds, ShapedText, TextMetrics};

/// Metrics the layout needs from one label.
///
/// This is a projection of [`TextMetrics`], not a copy of the text service's
/// type, so a mock and the real service are interchangeable here.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelMetrics {
    /// Pen advance in physical pixels. Defined for every string.
    pub advance_px: f64,
    /// Ink box in baseline-relative PlotQ pixels, or `None` for blank labels.
    pub ink: Option<InkBounds>,
    /// Font ascent above the baseline, positive.
    pub ascent_px: f64,
    /// Font descent below the baseline, positive.
    pub descent_px: f64,
    /// Line box height in physical pixels.
    pub line_height_px: f64,
}

impl LabelMetrics {
    /// Project T1 metrics into the layout's view.
    pub fn from_text_metrics(metrics: &TextMetrics) -> Self {
        Self {
            advance_px: metrics.advance_px,
            ink: metrics.ink,
            ascent_px: metrics.ascent_px,
            descent_px: metrics.descent_px,
            line_height_px: metrics.line_height_px,
        }
    }

    /// Ink box, or a zero-size box at the pen origin.
    pub fn ink_or_empty(self) -> InkBounds {
        self.ink.unwrap_or(InkBounds {
            min_x: 0.0,
            min_y: 0.0,
            max_x: 0.0,
            max_y: 0.0,
        })
    }

    /// Ink width in pixels, zero when the label has no ink.
    pub fn ink_width(self) -> f64 {
        self.ink.map_or(0.0, InkBounds::width)
    }

    /// Ink height in pixels, zero when the label has no ink.
    pub fn ink_height(self) -> f64 {
        self.ink.map_or(0.0, InkBounds::height)
    }
}

/// Alias of the layout error type every layout step reports.
///
/// The historical name of the failure is kept so the per-axis pipeline keeps
/// one error channel; the value itself is the typed [`LayoutError`] enum:
/// upstream measurement failures carry their reason, broken internal
/// invariants carry the two lengths that disagreed. Construct through
/// [`LayoutError::measure`] or [`LayoutError::internal_invariant`].
pub type MeasureError = LayoutError;

/// Source of label metrics for the layout.
///
/// Implementations must be deterministic: the same string measured twice
/// returns the same metrics, or the convergence loop cannot terminate.
pub trait LabelMeasurer {
    /// Metrics of one single-line label.
    ///
    /// # Errors
    ///
    /// Returns [`MeasureError`] when the label cannot be shaped, for example a
    /// missing glyph or an invalid font size.
    fn measure_label(&mut self, text: &str) -> Result<LabelMetrics, MeasureError>;
}

/// Deterministic synthetic measurer for layout-only tests.
///
/// Every character advances by `advance_per_char_px`; ink is the full advance
/// box from the baseline up to `ascent_px`. That is enough to exercise margins,
/// collisions and convergence without a font, and it is explicitly not
/// evidence about real glyph shapes.
#[derive(Debug, Clone)]
pub struct MockMeasurer {
    advance_per_char_px: f64,
    ascent_px: f64,
    descent_px: f64,
    calls: u64,
    cache: HashMap<String, LabelMetrics>,
}

impl MockMeasurer {
    /// Build a mock with a fixed per-character advance and line box.
    pub fn new(advance_per_char_px: f64, ascent_px: f64, descent_px: f64) -> Self {
        Self {
            advance_per_char_px,
            ascent_px,
            descent_px,
            calls: 0,
            cache: HashMap::new(),
        }
    }

    /// Number of measurement calls served, including cache hits.
    pub fn calls(&self) -> u64 {
        self.calls
    }

    /// Number of distinct strings measured.
    pub fn distinct(&self) -> usize {
        self.cache.len()
    }
}

impl LabelMeasurer for MockMeasurer {
    fn measure_label(&mut self, text: &str) -> Result<LabelMetrics, MeasureError> {
        self.calls += 1;
        if let Some(metrics) = self.cache.get(text) {
            return Ok(*metrics);
        }
        let advance = self.advance_per_char_px * text.chars().count() as f64;
        let ink = (advance > 0.0).then_some(InkBounds {
            min_x: 0.0,
            min_y: 0.0,
            max_x: advance,
            max_y: self.ascent_px,
        });
        let metrics = LabelMetrics {
            advance_px: advance,
            ink,
            ascent_px: self.ascent_px,
            descent_px: self.descent_px,
            line_height_px: self.ascent_px + self.descent_px,
        };
        self.cache.insert(text.to_string(), metrics);
        Ok(metrics)
    }
}

/// Adapter from the T1 text service to [`LabelMeasurer`].
///
/// Holds the shared layout handle so a caller that already has one does not
/// measure twice. The service is borrowed mutably because the shape cache is
/// owned by a single service instance.
pub struct ServiceMeasurer<'a> {
    service: &'a mut crate::text::TextService,
    style: crate::text::TextStyle,
    handles: HashMap<String, Arc<ShapedText>>,
    calls: u64,
}

impl<'a> ServiceMeasurer<'a> {
    /// Build an adapter for one fixed text style.
    pub fn new(service: &'a mut crate::text::TextService, style: crate::text::TextStyle) -> Self {
        Self {
            service,
            style,
            handles: HashMap::new(),
            calls: 0,
        }
    }

    /// Measurement calls served.
    pub fn calls(&self) -> u64 {
        self.calls
    }

    /// Shared layout of a label measured through this adapter.
    pub fn shaped(&self, text: &str) -> Option<&Arc<ShapedText>> {
        self.handles.get(text)
    }
}

impl LabelMeasurer for ServiceMeasurer<'_> {
    fn measure_label(&mut self, text: &str) -> Result<LabelMetrics, MeasureError> {
        self.calls += 1;
        let (shaped, _status) = self
            .service
            .measure_handle(text, self.style)
            .map_err(|error| MeasureError::measure(error.to_string()))?;
        let metrics = LabelMetrics::from_text_metrics(&shaped.metrics);
        self.handles.insert(text.to_string(), shaped);
        Ok(metrics)
    }
}
