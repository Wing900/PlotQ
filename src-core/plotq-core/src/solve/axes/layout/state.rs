//! Six independent derived states of one axis layout and their revisions.
//!
//! The incremental layout never uses a single global dirty flag. Each of the
//! six states has its own revision, and a state is recomputed only when one of
//! the inputs it actually depends on changed. [`super::dependencies`] owns the
//! mapping from a changed input to the states that must be invalidated; this
//! module only stores the revisions and answers "is this state current for
//! this key".
//!
//! ```text
//! LayoutKey (every real layout input, no color, no curve data)
//!        ↓  compare per state
//! TickSet → FormattedLabels → TextMetrics → Margins → Placements → Visibility
//! ```
//!
//! Revisions are monotonic per state. A state's revision is bumped exactly
//! once per recomputation, so a caller can tell "recomputed once" from
//! "recomputed twice in one frame" and detect a non-converging loop.

use std::sync::Arc;

use crate::solve::AxisRange;

/// Identity of the six derived states.
///
/// The order is the dependency order used by the solve loop: a state may read
/// the output of any state listed before it and never after.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LayoutState {
    /// Located tick values before formatting.
    TickSet,
    /// Formatter output strings and the axis offset text.
    FormattedLabels,
    /// Shaped metrics of every label string.
    TextMetrics,
    /// Four-side margins and the shrunk plot rectangle.
    Margins,
    /// Label anchor positions and rotation transforms.
    Placements,
    /// Which labels survive the collision pass.
    Visibility,
}

impl LayoutState {
    /// All six states in dependency order.
    pub const ALL: [Self; 6] = [
        Self::TickSet,
        Self::FormattedLabels,
        Self::TextMetrics,
        Self::Margins,
        Self::Placements,
        Self::Visibility,
    ];

    /// Stable lowercase name used in counters and evidence.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TickSet => "tick_set",
            Self::FormattedLabels => "formatted_labels",
            Self::TextMetrics => "text_metrics",
            Self::Margins => "margins",
            Self::Placements => "placements",
            Self::Visibility => "visibility",
        }
    }

    /// Index into a `[u64; 6]` revision array.
    ///
    /// Public so a caller can index its own per-state arrays with the same
    /// order the cache uses.
    pub fn index(self) -> usize {
        match self {
            Self::TickSet => 0,
            Self::FormattedLabels => 1,
            Self::TextMetrics => 2,
            Self::Margins => 3,
            Self::Placements => 4,
            Self::Visibility => 5,
        }
    }
}

/// Per-state revisions of one axis layout.
///
/// A state is current when its stored revision equals the revision recorded
/// in the [`LayoutKey`] that produced it. Comparing revisions instead of
/// recomputing keeps a stable frame at one integer comparison per state.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StateRevisions {
    revisions: [u64; 6],
}

impl StateRevisions {
    /// All revisions at zero: nothing has been computed yet.
    pub fn new() -> Self {
        Self::default()
    }

    /// Revision of one state.
    pub fn get(self, state: LayoutState) -> u64 {
        self.revisions[state.index()]
    }

    /// Revision of one state, mutable for the owner of the recomputation.
    pub(crate) fn bump(&mut self, state: LayoutState) -> u64 {
        let slot = &mut self.revisions[state.index()];
        *slot = slot.wrapping_add(1);
        *slot
    }

    /// Whether every state matches `other`.
    pub fn matches(self, other: Self) -> bool {
        self.revisions == other.revisions
    }
}

/// Every real input of one axis layout, in a comparable form.
///
/// The key deliberately holds no color and no curve data: neither can change
/// a layout, so neither may invalidate one. Floating-point inputs are stored
/// as raw bits so equal requests compare equal and a one-ulp change is a real
/// change rather than being rounded away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayoutKey {
    /// Axis identity, so an x key never matches a y key.
    pub axis: u8,
    /// View interval endpoints as raw bits, in caller order.
    pub limits: [u64; 2],
    /// Canvas width in physical pixels.
    pub canvas_width_px: u32,
    /// Canvas height in physical pixels.
    pub canvas_height_px: u32,
    /// Available rectangle left edge as raw bits.
    pub rect_left_bits: u64,
    /// Available rectangle bottom edge as raw bits.
    pub rect_bottom_bits: u64,
    /// Available rectangle width as raw bits.
    pub rect_width_bits: u64,
    /// Available rectangle height as raw bits.
    pub rect_height_bits: u64,
    /// Locator bin count.
    pub nbins: usize,
    /// Tick mark length in physical pixels as raw bits.
    pub tick_length_bits: u64,
    /// Tick mark width in physical pixels as raw bits.
    pub tick_width_bits: u64,
    /// Label pad in physical pixels as raw bits.
    pub tick_pad_bits: u64,
    /// Tick direction tag (`0` out, `1` in, `2` inout).
    pub tick_direction: u8,
    /// Label physical font size in pixels as raw bits.
    pub font_size_px_bits: u64,
    /// Font database revision.
    pub font_revision: u64,
    /// Font weight.
    pub font_weight: u16,
    /// Italic request.
    pub font_italic: bool,
    /// Formatter switches, packed by [`FormatterKey`].
    pub formatter: FormatterKey,
    /// Axis label (name) text, if any.
    pub axis_name: Arc<str>,
    /// Title text, if any.
    pub title: Arc<str>,
    /// Label rotation in quarter-turn units (`0..=3`) plus the exact angle
    /// bits, so 90° and 89.9° are different keys.
    pub rotation_quarter_turns: u8,
    /// Exact rotation angle in degrees as raw bits.
    pub rotation_degrees_bits: u64,
    /// Which vertical spine the y tick labels hang from (`0` left, `1` right).
    ///
    /// The side changes which margins grow and where the anchors land, so it
    /// belongs to the key; it changes no glyph metrics.
    pub y_label_side: u8,
}

/// Formatter configuration packed into the layout key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormatterKey {
    /// Unicode minus switch.
    pub unicode_minus: bool,
    /// Offset mode tag.
    pub offset_mode: u8,
    /// Scientific notation switch.
    pub scientific: bool,
    /// Inclusive lower power limit.
    pub power_lower: i32,
    /// Exclusive upper power limit.
    pub power_upper: i32,
    /// Offset threshold.
    pub offset_threshold: usize,
    /// Explicit fixed offset value as raw bits, or zero when the mode is not
    /// `Fixed`. Two different fixed offsets must not share a key.
    pub offset_value_bits: u64,
}

impl LayoutKey {
    /// Build a key from an axis view and the resolved layout inputs.
    pub fn new(axis: u8, limits: AxisRange) -> Self {
        Self {
            axis,
            limits: [limits.min().to_bits(), limits.max().to_bits()],
            canvas_width_px: 0,
            canvas_height_px: 0,
            rect_left_bits: 0.0_f64.to_bits(),
            rect_bottom_bits: 0.0_f64.to_bits(),
            rect_width_bits: 0.0_f64.to_bits(),
            rect_height_bits: 0.0_f64.to_bits(),
            nbins: 0,
            tick_length_bits: 0.0_f64.to_bits(),
            tick_width_bits: 0.0_f64.to_bits(),
            tick_pad_bits: 0.0_f64.to_bits(),
            tick_direction: 0,
            font_size_px_bits: 0.0_f64.to_bits(),
            font_revision: 0,
            font_weight: 0,
            font_italic: false,
            formatter: FormatterKey {
                unicode_minus: false,
                offset_mode: 0,
                scientific: false,
                power_lower: 0,
                power_upper: 0,
                offset_threshold: 0,
                offset_value_bits: 0,
            },
            axis_name: Arc::from(""),
            title: Arc::from(""),
            rotation_quarter_turns: 0,
            rotation_degrees_bits: 0.0_f64.to_bits(),
            y_label_side: 0,
        }
    }
}

/// Recomputations performed by one layout solve.
///
/// One entry per state, in [`LayoutState::ALL`] order. A stable frame leaves
/// every field at zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RecomputeCounts {
    /// How many times each state was recomputed.
    pub per_state: [u32; 6],
    /// Number of convergence rounds actually executed.
    pub rounds: u32,
}

impl RecomputeCounts {
    /// Recomputations of one state.
    pub fn get(self, state: LayoutState) -> u32 {
        self.per_state[state.index()]
    }

    /// Total recomputations across all states.
    pub fn total(self) -> u64 {
        self.per_state.iter().map(|count| u64::from(*count)).sum()
    }

    /// Whether nothing was recomputed.
    pub fn is_empty(self) -> bool {
        self.per_state.iter().all(|count| *count == 0)
    }

    /// Record one recomputation of `state`.
    ///
    /// Public because round work implementations report what they recomputed.
    pub fn record(&mut self, state: LayoutState) {
        self.per_state[state.index()] += 1;
    }
}
