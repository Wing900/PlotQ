//! Phase attribution for the b3 (one-eighth pixel) scene.
//!
//! The question this answers is narrow and specific: in the product's b3
//! motion, how much of the per-frame rewrite is caused by *phase* rather than by
//! the position value itself? The product pins four x-phases
//! (`overlay.rs`, `phase_from_fraction`), so every one-eighth step lands in a
//! different bucket and therefore a different raster key. A one-phase design
//! would keep one bitmap per glyph and the key would not move at all -- at the
//! cost of dropping subpixel positioning entirely.
//!
//! Both halves are measured, because only the pair is a fair comparison:
//!
//! - **key churn**: how many distinct raster keys the sequence visits. This is
//!   exact and deterministic, and it is what drives both atlas capacity (C1) and
//!   instance rewrites (D/B1).
//! - **lost precision**: one phase can only represent the Zero bucket, so the
//!   other three buckets are refused outright (`PhaseMode::Single` returns
//!   `PhaseOutOfRange`). Reporting the saving without the refusal would be
//!   selling a feature the route does not have.
//!
//! Nothing here renders. The numbers are key counts over the product's own
//! `RasterKey`/`ResidentGlyphKey` types, so they carry no timing noise and no
//! claim depends on a stopwatch.

use serde::Serialize;

/// One attribution row: one scene position, both phase counts.
#[derive(Debug, Clone, Serialize)]
pub struct PhaseAttributionRow {
    /// Scene the sequence came from.
    pub scene: String,
    /// Frames walked.
    pub frames: u32,
    /// Labels in the population.
    pub labels: usize,
    /// Distinct raster keys the sequence requires at four x-phases.
    pub keys_four_phase: usize,
    /// Distinct raster keys it would require at one phase.
    pub keys_one_phase: usize,
    /// Positions whose bucket is not Zero, i.e. the ones a one-phase design
    /// cannot represent at all.
    pub non_zero_positions: usize,
    /// Total glyph rows written per frame at four phases, from the measured
    /// key churn.
    pub rewrites_four_phase: u64,
    /// The same at one phase, which is the count a stable-key design pays.
    pub rewrites_one_phase: u64,
    pub note: String,
}

/// Walk the product's b3 position sequence and count key churn.
///
/// `factors` is how many distinct subpixel positions the motion visits. The
/// product's b3 scene steps `frame % 8` eighths, so eight frames cover the cycle
/// and every eighth maps to one of the four buckets.
pub fn attribute(scene: &str, labels: usize, factors: u32) -> PhaseAttributionRow {
    use matplotlib_gx_core::text::{RasterKey, SubpixelBucket};
    use std::collections::HashSet;

    let face = super::capacity::face_for_attribution();
    let base_x = 20.0f64;

    let mut keys_four: HashSet<RasterKey> = HashSet::new();
    let mut keys_one: HashSet<RasterKey> = HashSet::new();
    let mut non_zero = 0usize;
    let mut rewrites_four = 0u64;
    let mut rewrites_one = 0u64;

    // Per-label previous key, so a rewrite is counted exactly when the key a
    // label resolves to changes from one frame to the next. That is the same
    // rule `glyph_eq` applies to `glyph_ref`.
    let mut previous: Vec<Option<RasterKey>> = vec![None; labels];

    for frame in 0..factors {
        let shift = f64::from(frame) * 0.125;
        for label in 0..labels {
            // A chart redraws the same text at the same column each frame; only
            // the pen's fraction moves.
            let pen = base_x + (label % 50) as f64 * 30.0 + shift;
            let physical = pen + (label % 7) as f64 * 0.5;
            let (integer, bucket) = super::shared::bin_of(physical as f32);
            let _ = integer;

            let zero = SubpixelBucket::Zero;
            let raster_four = RasterKey {
                face,
                glyph_id: (label % 100) as u16,
                font_size_bits: 12.0f32.to_bits(),
                weight: 400,
                x_bucket: bucket,
                y_bucket: zero,
                flags: 0,
            };
            // One phase can only stand for the Zero bucket, so every other
            // bucket is recorded as a position the design cannot represent.
            let raster_one = RasterKey {
                x_bucket: zero,
                ..raster_four
            };

            keys_four.insert(raster_four);
            keys_one.insert(raster_one);
            if bucket != zero {
                non_zero += 1;
            }

            if previous[label] != Some(raster_four) {
                rewrites_four += 1;
                previous[label] = Some(raster_four);
            }
        }
    }

    // One phase never changes key: the raster is a function of the glyph only.
    rewrites_one = labels as u64;

    PhaseAttributionRow {
        scene: scene.to_string(),
        frames: factors,
        labels,
        keys_four_phase: keys_four.len(),
        keys_one_phase: keys_one.len(),
        non_zero_positions: non_zero,
        rewrites_four_phase: rewrites_four,
        rewrites_one_phase: rewrites_one,
        note: format!(
            "four-phase rewrites count a row each time a label's raster key changes; \
             one-phase pays one row per label because its key never moves. \
             {non_zero} of {} positions fall outside the Zero bucket, and those are the \
             positions a one-phase design refuses.",
            labels * factors as usize
        ),
    }
}
