//! Pure frame validation: ordered layers, alpha, clip and uniform slots.
//!
//! This module performs every decision that can fail before the executor
//! touches a GPU resource. The frame order produced by `draw::frame` and the
//! composite plan must agree entry by entry; a plan built for another order is
//! rejected instead of silently compositing the wrong artist. Each drawable
//! entry needs exactly one geometry source, and each skipped entry must supply
//! none, so a prepared resource cannot be dropped or encoded twice.
//!
//! The schedule also assigns one distinct uniform slot per drawn layer in
//! submission order. A ring is checked, never wrapped or clamped.

use crate::draw::clip::{ClipOutcome, ClipTarget, ScissorAction, ScissorRect};
use crate::render::coverage::{CoverageError, CoveragePipelines, CoverageTargetSpec};

use super::super::blend::Srgba8;
use super::super::layer::{CompositePlan, GeometryKind, SkipReason};
use super::super::stats::CompositeStats;
use super::FrameError;

/// Encode one artist's existing stroke geometry into a coverage pass.
///
/// The implementation is supplied by the integration owner and reuses the
/// resident line, dash or curve resources and bind groups. It must:
///
/// - select the matching pipeline from [`CoveragePipelines`] (segment, join,
///   disc cap, disc join or dash) and set the artist's bind group;
/// - encode the same draws, indirect draws and sub-ranges the opaque color pass
///   issues for this artist, in the same order;
/// - return the number of draw calls it actually encoded.
///
/// The executor has already begun the pass, cleared it to zero and set the
/// slot's resolved scissor. It never reissues the artist's geometry into the
/// scene target, and it never tessellates or reads points back.
pub trait CoverageGeometry {
    /// Whether this encoder translates viewport and scissor for Atlas tiles.
    ///
    /// Legacy implementations default to separate targets. Opt in only when
    /// [`Self::encode_coverage_at`] implements the complete tile mapping.
    fn supports_atlas(&self) -> bool {
        false
    }

    /// Encode this artist's prepared geometry with the coverage pipelines.
    ///
    /// # Errors
    ///
    /// A geometry or resource failure that must abort the frame.
    fn encode_coverage(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipelines: &CoveragePipelines,
    ) -> Result<u32, CoverageError>;

    /// Encode this artist's geometry at tile origin `tile_y` of a shared atlas
    /// pass.
    ///
    /// The executor has begun one pass for the whole frame. The encoder owns
    /// its per-artist viewport and scissor state: it must translate both by the
    /// same integer origin. The default ignores the origin and reproduces
    /// [`Self::encode_coverage`], which is correct only for geometry without a
    /// tile mapping.
    ///
    /// # Errors
    ///
    /// The same failures as [`Self::encode_coverage`].
    fn encode_coverage_at(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipelines: &CoveragePipelines,
        tile_y: u32,
    ) -> Result<u32, CoverageError> {
        let _ = tile_y;
        self.encode_coverage(pass, pipelines)
    }
}

/// One artist's geometry source, paired with its frame slot by the caller.
///
/// `planned_draws` is the draw count the prepared item reports before encoding;
/// it feeds the device-free schedule and the pre-flight report. The encoder's
/// return value is what the final report counts.
#[derive(Clone, Copy)]
pub struct SlotGeometry<'a> {
    /// Artist frame slot, identical to the composite plan entry's slot.
    pub slot: u32,
    /// Primitive kind, for pipeline checks and cost reporting.
    pub kind: GeometryKind,
    /// Draw calls the prepared item expects to issue.
    pub planned_draws: u32,
    /// Encoder for this artist's existing geometry.
    pub encoder: &'a dyn CoverageGeometry,
}

/// One drawable layer after validation.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScheduledLayer {
    /// Position in the frame order.
    pub order_index: u32,
    /// Artist frame slot.
    pub slot: u32,
    /// Primitive kind.
    pub geometry: GeometryKind,
    /// Painted colour, straight encoded bytes.
    pub color: Srgba8,
    /// Resolved source alpha: explicit artist alpha overrides the colour alpha,
    /// `None` inherits it, `Paint::None` is zero.
    pub source_alpha: f32,
    /// The slot's one resolved scissor, shared by coverage and composite.
    pub scissor: ScissorRect,
    /// Draws the prepared item expects.
    pub planned_draws: u32,
    /// Distinct dynamic uniform slot for this submit.
    pub uniform_slot: u32,
    /// Index into the caller's geometry source slice.
    pub source_index: usize,
}

/// Validated, ordered work for one transparent frame.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameSchedule {
    layers: Vec<ScheduledLayer>,
    total: u32,
    skipped_zero_alpha: u32,
    skipped_empty_clip: u32,
}

impl FrameSchedule {
    /// Validate the frame order, plan entries and geometry sources.
    ///
    /// `frame_order` is the ordered slot list resolved by `draw::frame` (for
    /// example [`crate::draw::frame::FramePlan::ordered_slots`]). The composite
    /// plan must list the same slots at the same positions. `geometry` must
    /// have one element per plan entry: `Some` for a drawable entry, `None` for
    /// a skipped one.
    ///
    /// # Errors
    ///
    /// Typed [`FrameError`] variants for length, order, slot, kind, skipped
    /// source and missing encoder mismatches. No GPU state is touched.
    pub fn plan(
        frame_order: &[u32],
        plan: &CompositePlan,
        geometry: &[Option<SlotGeometry<'_>>],
        target: ClipTarget,
    ) -> Result<Self, FrameError> {
        let entries = plan.entries();
        if frame_order.len() != entries.len() {
            return Err(FrameError::OrderLengthMismatch {
                order: frame_order.len(),
                plan: entries.len(),
            });
        }
        if geometry.len() != entries.len() {
            return Err(FrameError::GeometryLengthMismatch {
                geometry: geometry.len(),
                plan: entries.len(),
            });
        }

        let mut layers = Vec::with_capacity(entries.len());
        let mut skipped_zero_alpha = 0_u32;
        let mut skipped_empty_clip = 0_u32;
        for (index, entry) in entries.iter().enumerate() {
            let slot = entry.layer.slot;
            if frame_order[index] != slot {
                return Err(FrameError::OrderMismatch {
                    index,
                    order_slot: frame_order[index],
                    plan_slot: slot,
                });
            }
            match CompositePlan::drawable(entry, target) {
                Ok(()) => {
                    let source = geometry[index].ok_or(FrameError::MissingGeometry { slot })?;
                    if source.slot != slot {
                        return Err(FrameError::GeometrySlotMismatch {
                            index,
                            expected: slot,
                            actual: source.slot,
                        });
                    }
                    if source.kind != entry.layer.geometry {
                        return Err(FrameError::GeometryKindMismatch {
                            slot,
                            expected: entry.layer.geometry,
                            actual: source.kind,
                        });
                    }
                    let color = entry
                        .layer
                        .source_color()
                        .ok_or(FrameError::MissingColor { slot })?;
                    let scissor = match entry.clip.action(target) {
                        ScissorAction::Set(scissor) => scissor,
                        // `drawable` already rejected `Empty`; this branch keeps
                        // the two rules from drifting apart silently.
                        ScissorAction::SkipDraw => {
                            return Err(FrameError::CoveragePassSkipped { slot });
                        }
                    };
                    layers.push(ScheduledLayer {
                        order_index: index as u32,
                        slot,
                        geometry: entry.layer.geometry,
                        color,
                        source_alpha: entry.layer.resolved_source_alpha(),
                        scissor,
                        planned_draws: source.planned_draws,
                        uniform_slot: layers.len() as u32,
                        source_index: index,
                    });
                }
                Err(reason) => {
                    if geometry[index].is_some() {
                        return Err(FrameError::UnexpectedGeometry { slot, reason });
                    }
                    match reason {
                        SkipReason::ZeroAlpha => skipped_zero_alpha += 1,
                        SkipReason::EmptyClip => skipped_empty_clip += 1,
                    }
                }
            }
        }

        Ok(Self {
            layers,
            total: entries.len() as u32,
            skipped_zero_alpha,
            skipped_empty_clip,
        })
    }

    /// Drawable layers in submission order.
    pub fn layers(&self) -> &[ScheduledLayer] {
        &self.layers
    }

    /// Plan entries, including skipped ones.
    pub const fn total(&self) -> u32 {
        self.total
    }

    /// Entries skipped for zero resolved alpha.
    pub const fn skipped_zero_alpha(&self) -> u32 {
        self.skipped_zero_alpha
    }

    /// Entries skipped for an empty resolved clip.
    pub const fn skipped_empty_clip(&self) -> u32 {
        self.skipped_empty_clip
    }

    /// Distinct uniform slots this frame needs.
    pub fn uniform_slots_used(&self) -> u32 {
        self.layers.len() as u32
    }

    /// Draws the prepared geometry expects across all drawable layers.
    pub fn planned_coverage_draws(&self) -> u64 {
        self.layers
            .iter()
            .map(|layer| u64::from(layer.planned_draws))
            .sum()
    }

    /// Sum of scissor areas; the colour read-modify-write upper bound.
    pub fn covered_pixels(&self) -> u64 {
        self.layers
            .iter()
            .map(|layer| {
                u64::from(layer.scissor.width()).saturating_mul(u64::from(layer.scissor.height()))
            })
            .sum()
    }

    /// Scene clears encoded for this frame. Always one, including empty frames.
    pub const fn scene_clears(&self) -> u32 {
        1
    }

    /// Bytes written by the scene clear.
    pub fn scene_clear_bytes(&self, target: ClipTarget) -> u64 {
        u64::from(target.width())
            .saturating_mul(u64::from(target.height()))
            .saturating_mul(4)
    }

    /// Check that a uniform ring can describe every drawn layer.
    ///
    /// # Errors
    ///
    /// [`FrameError::UniformCapacityExceeded`] when the ring is too small. The
    /// slot is never wrapped.
    pub fn check_ring_capacity(&self, capacity: u32) -> Result<(), FrameError> {
        let required = self.uniform_slots_used();
        if required > capacity {
            return Err(FrameError::UniformCapacityExceeded { required, capacity });
        }
        Ok(())
    }

    /// Device-free cost model for this schedule.
    ///
    /// Uses planned draw counts and scissor areas. The executor replaces the
    /// draw count with the encoder's actual return value in its frame report.
    pub fn stats(&self, spec: CoverageTargetSpec) -> CompositeStats {
        let mut stats = CompositeStats {
            layers_total: self.total,
            ..CompositeStats::default()
        };
        for layer in &self.layers {
            let pixels =
                u64::from(layer.scissor.width()).saturating_mul(u64::from(layer.scissor.height()));
            stats.record_drawn(spec, layer.geometry, layer.planned_draws, pixels);
        }
        for _ in 0..(self.skipped_zero_alpha + self.skipped_empty_clip) {
            stats.record_skipped();
        }
        stats
    }

    /// Clip outcome of one scheduled layer, for diagnostics.
    pub fn clip_outcome(&self, layer: &ScheduledLayer) -> ClipOutcome {
        ClipOutcome::Scissor(layer.scissor)
    }
}
