//! Invalidation table: which derived states a changed input must invalidate.
//!
//! This module is the single authority for the dependency edges of the layout
//! pipeline. [`super::cache`] never decides on its own that a state is stale:
//! it asks [`invalidate`] for the set of states implied by the inputs that
//! actually differ between two [`LayoutKey`]s.
//!
//! The table is a function of the two keys, so a state can never be
//! invalidated by an input it does not read. In particular color and curve
//! data are absent from [`LayoutKey`] and therefore cannot appear here.
//!
//! | changed input | invalidates |
//! |---|---|
//! | limits, nbins | all six |
//! | canvas size, axes rect | margins, placements, visibility |
//! | formatter switches | formatted labels, metrics, margins, placements, visibility |
//! | font size, weight, italic, font revision | metrics, margins, placements, visibility |
//! | rotation | margins, placements, visibility |
//! | axis name, title | metrics, margins, placements, visibility |
//! | tick length, width, pad, direction | margins, placements, visibility |

use super::state::{LayoutKey, LayoutState};

/// States that must be recomputed when `previous` is replaced by `next`.
///
/// Returns an array indexed by [`LayoutState::ALL`] order; `true` means the
/// state is stale. `previous == None` marks every state stale, which is the
/// first solve of a cache.
pub fn invalidate(previous: Option<&LayoutKey>, next: &LayoutKey) -> [bool; 6] {
    let Some(previous) = previous else {
        return [true; 6];
    };
    if previous == next {
        return [false; 6];
    }

    let mut dirty = [false; 6];
    let mut mark = |states: &[LayoutState]| {
        for state in states {
            dirty[state.index()] = true;
        }
    };

    if previous.axis != next.axis || previous.limits != next.limits || previous.nbins != next.nbins
    {
        mark(&LayoutState::ALL);
        return dirty;
    }

    if previous.canvas_width_px != next.canvas_width_px
        || previous.canvas_height_px != next.canvas_height_px
        || previous.rect_left_bits != next.rect_left_bits
        || previous.rect_bottom_bits != next.rect_bottom_bits
        || previous.rect_width_bits != next.rect_width_bits
        || previous.rect_height_bits != next.rect_height_bits
    {
        mark(&[
            LayoutState::Margins,
            LayoutState::Placements,
            LayoutState::Visibility,
        ]);
    }

    if previous.formatter != next.formatter {
        mark(&[
            LayoutState::FormattedLabels,
            LayoutState::TextMetrics,
            LayoutState::Margins,
            LayoutState::Placements,
            LayoutState::Visibility,
        ]);
    }

    if previous.font_size_px_bits != next.font_size_px_bits
        || previous.font_revision != next.font_revision
        || previous.font_weight != next.font_weight
        || previous.font_italic != next.font_italic
        || previous.axis_name != next.axis_name
        || previous.title != next.title
    {
        mark(&[
            LayoutState::TextMetrics,
            LayoutState::Margins,
            LayoutState::Placements,
            LayoutState::Visibility,
        ]);
    }

    if previous.rotation_quarter_turns != next.rotation_quarter_turns
        || previous.rotation_degrees_bits != next.rotation_degrees_bits
        || previous.y_label_side != next.y_label_side
    {
        mark(&[
            LayoutState::Margins,
            LayoutState::Placements,
            LayoutState::Visibility,
        ]);
    }

    if previous.tick_length_bits != next.tick_length_bits
        || previous.tick_width_bits != next.tick_width_bits
        || previous.tick_pad_bits != next.tick_pad_bits
        || previous.tick_direction != next.tick_direction
    {
        mark(&[
            LayoutState::Margins,
            LayoutState::Placements,
            LayoutState::Visibility,
        ]);
    }

    dirty
}

/// States that a change of `state` forces downstream.
///
/// Used by the convergence loop when a round discovers that an earlier state
/// has to be redone: everything that reads it becomes stale in the same round.
pub fn downstream(state: LayoutState) -> &'static [LayoutState] {
    match state {
        LayoutState::TickSet => &[
            LayoutState::FormattedLabels,
            LayoutState::TextMetrics,
            LayoutState::Margins,
            LayoutState::Placements,
            LayoutState::Visibility,
        ],
        LayoutState::FormattedLabels => &[
            LayoutState::TextMetrics,
            LayoutState::Margins,
            LayoutState::Placements,
            LayoutState::Visibility,
        ],
        LayoutState::TextMetrics => &[
            LayoutState::Margins,
            LayoutState::Placements,
            LayoutState::Visibility,
        ],
        LayoutState::Margins => &[LayoutState::Placements, LayoutState::Visibility],
        LayoutState::Placements => &[LayoutState::Visibility],
        LayoutState::Visibility => &[],
    }
}
