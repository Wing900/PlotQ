//! Resident final-product cache: the stable-frame zero-work owner.
//!
//! The per-axis [`super::cache::AxisLayoutCache`] answers "did this axis's
//! inputs change". A chart product needs a stronger question: "did anything
//! that shapes the final [`crate::solve::axes::ChartLayout`] change". When
//! the answer is no, a stable frame must not even construct round work or
//! replay placements; it must return the resident product. This module owns
//! exactly that mapping:
//!
//! ```text
//! ChartProductKey (all chart-level inputs)
//!     == resident_key   -> Arc<ChartLayout> clone, measurer untouched
//!     != resident_key   -> joint convergence re-solves, product stored
//! ```
//!
//! # Key shape
//!
//! [`LayoutKey`] is intentionally un-hashed (it holds `Arc<str>` text); the
//! product key therefore hashes the same content by hand: per-axis layout-key
//! fields, the canonical tick-step hint, the y label side and both label
//! rotations. Two keys are equal exactly when every field the joint solve
//! reads is equal, which is the definition of a stable frame.
//!
//! # What can never invalidate
//!
//! Curve data and color are structurally absent from the key (they are absent
//! from [`LayoutKey`] too), so a curve update or a color change under a fixed
//! view is a hit by construction, per the invalidation contract of the
//! per-axis keys this builds on.
//!
//! # Partial invalidation
//!
//! A miss with only one axis's inputs changed still reuses the other axis's
//! resident *artifacts* (located ticks, labels, placements) as the joint
//! loop's warm start: `prev_x_ticks` / `prev_y_ticks` and the initial
//! rectangle come from the resident outcome. A changed x margin can move the
//! shared rectangle, so the joint loop always re-confirms the unaffected
//! axis's placement and visibility against the new candidate — the loop's
//! stability conditions enforce that before a product is accepted.

use std::sync::Arc;

use super::state::LayoutKey;
use crate::solve::axes::ChartLayout;
use crate::solve::axes::YLabelSide;

/// Every input that shapes the final chart product.
///
/// Built from the two per-axis [`LayoutKey`]s plus the chart-level glue the
/// joint solve reads: the canonical tick-step hint and the y label side (the
/// per-axis keys already carry each axis's rotation, canvas, dpi, axes rect,
/// limits, tick styles, formatter settings and furniture text). Two keys are
/// equal exactly when every field the joint solve reads is equal, which is
/// the definition of a stable frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChartProductKey {
    /// X-axis layout key (view, canvas, rect, styles, formatter, text).
    pub x: LayoutKey,
    /// Y-axis layout key.
    pub y: LayoutKey,
    /// Canonical raw bits of the x tick-step hint (`-0.0` normalized).
    pub step_hint_x_bits: u64,
    /// Canonical raw bits of the y tick-step hint.
    pub step_hint_y_bits: u64,
    /// Which vertical spine the y labels hang from.
    pub y_label_side: u8,
}

/// Canonical `f64` bits for key equality: `-0.0` folds into `0.0`.
fn canonical_bits(value: f64) -> u64 {
    if value == 0.0 {
        0.0f64.to_bits()
    } else {
        value.to_bits()
    }
}

impl ChartProductKey {
    /// Build the key of one chart request.
    pub fn new(
        x: LayoutKey,
        y: LayoutKey,
        step_hint_x: f64,
        step_hint_y: f64,
        y_label_side: YLabelSide,
    ) -> Self {
        Self {
            x,
            y,
            step_hint_x_bits: canonical_bits(step_hint_x),
            step_hint_y_bits: canonical_bits(step_hint_y),
            y_label_side: y_label_side.as_tag(),
        }
    }

    /// Whether only the x-side inputs differ from `previous`.
    ///
    /// Evidence for partial invalidation: the joint loop still runs, but the
    /// y axis starts from its resident ticks as a warm start, and the y
    /// margins could still move the shared rectangle, which the loop's
    /// stability conditions re-confirm before any product is accepted.
    pub fn x_changed_only(&self, previous: &Self) -> bool {
        self != previous
            && self.y == previous.y
            && self.step_hint_y_bits == previous.step_hint_y_bits
            && self.y_label_side == previous.y_label_side
    }
}

impl std::hash::Hash for ChartProductKey {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        // Hash the same fields PartialEq compares: the two per-axis keys'
        // full content (including the pointed-at furniture text), then the
        // chart-level glue.
        super::product_cache::layout_key_hash::hash_one(&self.x, state);
        super::product_cache::layout_key_hash::hash_one(&self.y, state);
        state.write_u64(self.step_hint_x_bits);
        state.write_u64(self.step_hint_y_bits);
        state.write_u8(self.y_label_side);
    }
}

/// Hash of the raw content of one per-axis layout key, by hand.
///
/// [`LayoutKey`] has no `Hash` derive because it holds `Arc<str>` furniture
/// text; hashing the pointed-at content here keeps equal requests equal.
mod layout_key_hash {
    use super::LayoutKey;
    use std::hash::{Hash, Hasher};

    pub(super) fn hash_one(key: &LayoutKey, state: &mut impl Hasher) {
        key.axis.hash(state);
        key.limits.hash(state);
        key.canvas_width_px.hash(state);
        key.canvas_height_px.hash(state);
        key.rect_left_bits.hash(state);
        key.rect_bottom_bits.hash(state);
        key.rect_width_bits.hash(state);
        key.rect_height_bits.hash(state);
        key.nbins.hash(state);
        key.tick_length_bits.hash(state);
        key.tick_width_bits.hash(state);
        key.tick_pad_bits.hash(state);
        key.tick_direction.hash(state);
        key.font_size_px_bits.hash(state);
        key.font_revision.hash(state);
        key.font_weight.hash(state);
        key.font_italic.hash(state);
        key.formatter.unicode_minus.hash(state);
        key.formatter.offset_mode.hash(state);
        key.formatter.scientific.hash(state);
        key.formatter.power_lower.hash(state);
        key.formatter.power_upper.hash(state);
        key.formatter.offset_threshold.hash(state);
        key.formatter.offset_value_bits.hash(state);
        key.axis_name.hash(state);
        key.title.hash(state);
        key.rotation_quarter_turns.hash(state);
        key.rotation_degrees_bits.hash(state);
        key.y_label_side.hash(state);
    }
}

/// Counters of one product-cache instance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ChartProductStats {
    /// Requests answered from the resident product: zero measurer calls,
    /// zero placement calls, one `Arc` clone.
    pub hits: u64,
    /// Requests that ran a joint convergence cycle.
    pub misses: u64,
}

/// Resident chart product cache.
///
/// One instance serves one chart across frames. It stores the last product
/// and its key; a hit returns the [`Arc`] clone without constructing round
/// work, without calling the measurer, and without re-assembling.
#[derive(Debug)]
pub struct ChartProductCache<K = ChartProductKey, P = ChartLayout> {
    key: Option<K>,
    product: Option<Arc<P>>,
    stats: ChartProductStats,
}

impl<K, P> Default for ChartProductCache<K, P> {
    fn default() -> Self {
        Self {
            key: None,
            product: None,
            stats: ChartProductStats::default(),
        }
    }
}

impl<K: PartialEq, P> ChartProductCache<K, P> {
    /// Empty cache: the first request always misses.
    pub fn new() -> Self {
        Self::default()
    }

    /// Cumulative hit/miss counters.
    pub fn stats(&self) -> ChartProductStats {
        self.stats
    }

    /// The resident key, if a product has been solved.
    pub fn key(&self) -> Option<&K> {
        self.key.as_ref()
    }

    /// Resolve a request key against the resident product.
    ///
    /// A hit returns the resident [`Arc`] and counts `hits`; the caller must
    /// not touch the measurer or any round work afterwards.
    pub fn resolve(&mut self, key: &K) -> Option<Arc<P>> {
        if self.key.as_ref() == Some(key)
            && let Some(product) = self.product.clone()
        {
            self.stats.hits += 1;
            return Some(product);
        }
        self.stats.misses += 1;
        None
    }

    /// Store a freshly solved product under its key.
    pub fn store(&mut self, key: K, product: Arc<P>) {
        self.key = Some(key);
        self.product = Some(product);
    }
}
