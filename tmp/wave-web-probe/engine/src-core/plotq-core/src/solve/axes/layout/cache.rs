//! The incremental layout cache: one owner of the six resident states.
//!
//! [`AxisLayoutCache`] holds the last stable layout of one axes plus the
//! [`LayoutKey`] that produced it. A new request compares keys and asks
//! [`super::dependencies::invalidate`] which states are stale:
//!
//! - **no state stale** → the cached solution is returned, zero work. This is
//!   the stable-frame path and the path a curve-data update with a fixed view
//!   takes.
//! - **any state stale** → one convergence cycle runs, starting from the
//!   cached plot rectangle as its initial value.
//!
//! The cache owns no font system and no device resource. It owns exactly one
//! thing: the mapping from a [`LayoutKey`] to a [`LayoutSolution`], plus the
//! counters that prove how much work each request cost.
//!
//! ```text
//! request → LayoutKey ──compare──► cached key
//!                                  │ equal      → return cached, 0 recompute
//!                                  │ different  → invalidate table → convergence
//!                                  ▼
//!                          new LayoutSolution + revisions
//! ```

use super::collision::VisibilityMask;
use super::convergence::{self, ConvergenceOutcome, Degradation, RoundWork};
use super::dependencies;
use super::margins::Margins;
use super::measure::{LabelMeasurer, MeasureError};
use super::state::{LayoutKey, LayoutState, RecomputeCounts, StateRevisions};

/// One stable axis layout.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutSolution {
    /// Shrunk plot rectangle as `(left, bottom, width, height)` in pixels.
    pub plot_rect: (f64, f64, f64, f64),
    /// Four-side margins in pixels.
    pub margins: Margins,
    /// Per-label visibility.
    pub visibility: VisibilityMask,
    /// Rounds the cycle that produced this solution executed.
    pub rounds: u32,
    /// Degradation applied, if any.
    pub degradation: Option<Degradation>,
    /// Density stride applied to the located ticks.
    pub density_stride: usize,
    /// The located tick sequence this solution ended with.
    pub ticks: Vec<f64>,
    /// Revisions of the six states that produced this solution.
    pub revisions: StateRevisions,
}

/// What one layout request cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LayoutCost {
    /// Recomputations per state for this request.
    pub counts: RecomputeCounts,
    /// Whether the request was answered entirely from the cache.
    pub cache_hit: bool,
}

impl LayoutCost {
    /// Whether the request did no work at all.
    pub fn is_stable(self) -> bool {
        self.cache_hit && self.counts.is_empty()
    }
}

/// Cumulative counters of one cache instance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LayoutCacheStats {
    /// Requests answered without recomputation.
    pub stable_frames: u64,
    /// Requests that ran at least one convergence cycle.
    pub recomputed_frames: u64,
    /// Total convergence rounds executed.
    pub rounds: u64,
    /// Total per-state recomputations.
    pub per_state: [u64; 6],
}

impl LayoutCacheStats {
    /// Recomputations of one state.
    pub fn get(&self, state: LayoutState) -> u64 {
        self.per_state[state.index()]
    }

    /// Fraction of requests answered from the cache, or `None` before any
    /// request.
    pub fn stable_rate(&self) -> Option<f64> {
        let total = self.stable_frames + self.recomputed_frames;
        (total > 0).then(|| self.stable_frames as f64 / total as f64)
    }
}

/// Incremental layout cache for one axes.
#[derive(Debug)]
pub struct AxisLayoutCache {
    key: Option<LayoutKey>,
    solution: Option<LayoutSolution>,
    revisions: StateRevisions,
    stats: LayoutCacheStats,
    last_cost: LayoutCost,
}

impl Default for AxisLayoutCache {
    fn default() -> Self {
        Self::new()
    }
}

impl AxisLayoutCache {
    /// Empty cache: the first request always recomputes every state.
    pub fn new() -> Self {
        Self {
            key: None,
            solution: None,
            revisions: StateRevisions::new(),
            stats: LayoutCacheStats::default(),
            last_cost: LayoutCost {
                counts: RecomputeCounts::default(),
                cache_hit: false,
            },
        }
    }

    /// Cumulative counters.
    pub fn stats(&self) -> LayoutCacheStats {
        self.stats
    }

    /// Cost of the most recent request.
    pub fn last_cost(&self) -> LayoutCost {
        self.last_cost
    }

    /// The resident solution, if any.
    pub fn solution(&self) -> Option<&LayoutSolution> {
        self.solution.as_ref()
    }

    /// The key of the resident solution, if any.
    pub fn key(&self) -> Option<&LayoutKey> {
        self.key.as_ref()
    }

    /// Per-state revisions of the resident solution.
    ///
    /// Public for the chart assembly path, which advances the revisions of
    /// the states a joint convergence recomputed.
    pub fn revisions(&self) -> StateRevisions {
        self.revisions
    }

    /// Advance one state's revision, for the joint-solve publisher.
    pub fn bump(&mut self, state: LayoutState) {
        self.revisions.bump(state);
    }

    /// Record the key a joint convergence produced a solution under.
    ///
    /// The joint X/Y loop (not this cache's own `layout`) computes the axis's
    /// new stable layout; the chart assembly calls this so a later
    /// per-axis consumer still sees a consistent resident key.
    pub fn publish_key(&mut self, key: LayoutKey) {
        self.key = Some(key);
    }

    /// Drop the resident layout so the next request recomputes everything.
    pub fn clear(&mut self) {
        self.key = None;
        self.solution = None;
        self.revisions = StateRevisions::new();
    }

    /// Answer one layout request.
    ///
    /// Returns the resident solution when `key` matches, otherwise runs one
    /// convergence cycle through `work`.
    ///
    /// # Errors
    ///
    /// Propagates [`MeasureError`] from the round work.
    pub fn layout<W: RoundWork>(
        &mut self,
        key: LayoutKey,
        work: &mut W,
        measurer: &mut dyn LabelMeasurer,
    ) -> Result<(LayoutSolution, LayoutCost), MeasureError> {
        let dirty = dependencies::invalidate(self.key.as_ref(), &key);

        if !dirty.iter().any(|stale| *stale)
            && let Some(solution) = self.solution.as_ref()
        {
            self.stats.stable_frames += 1;
            self.last_cost = LayoutCost {
                counts: RecomputeCounts::default(),
                cache_hit: true,
            };
            return Ok((solution.clone(), self.last_cost));
        }

        let initial = self.solution.as_ref().map(|solution| solution.plot_rect);
        let previous_ticks = self
            .solution
            .as_ref()
            .map(|solution| solution.ticks.as_slice());
        let mut counts = RecomputeCounts::default();
        let outcome = convergence::run(work, measurer, initial, previous_ticks, &mut counts)?;

        for state in LayoutState::ALL {
            if dirty[state.index()] || counts.get(state) > 0 {
                self.revisions.bump(state);
            }
        }

        let solution = LayoutSolution {
            plot_rect: outcome.plot_rect,
            margins: outcome.margins,
            visibility: outcome.visibility,
            rounds: outcome.rounds,
            degradation: outcome.degradation,
            density_stride: outcome.density_stride,
            ticks: outcome.ticks,
            revisions: self.revisions,
        };

        self.stats.recomputed_frames += 1;
        self.stats.rounds += u64::from(counts.rounds);
        for state in LayoutState::ALL {
            self.stats.per_state[state.index()] += u64::from(counts.get(state));
        }

        self.last_cost = LayoutCost {
            counts,
            cache_hit: false,
        };
        let solution = solution.clone();
        self.key = Some(key);
        self.solution = Some(solution.clone());
        Ok((solution, self.last_cost))
    }
}

/// Convenience wrapper that keeps the convergence outcome and the solution in
/// one value for callers that do not need the cache.
pub fn layout_once<W: RoundWork>(
    work: &mut W,
    measurer: &mut dyn LabelMeasurer,
    initial: Option<(f64, f64, f64, f64)>,
) -> Result<ConvergenceOutcome, MeasureError> {
    let mut counts = RecomputeCounts::default();
    convergence::run(work, measurer, initial, None, &mut counts)
}
