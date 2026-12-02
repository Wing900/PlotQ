//! C: capacity, phase count, and the per-frame upload ceiling.
//!
//! Three questions, kept apart on purpose:
//!
//! 1. **Phase count.** A glyph described per subpixel phase needs one bitmap per
//!    phase. 1 / 4 / 16 phases multiply the atlas demand by the same factor,
//!    which is the whole cost argument for or against 16-phase descriptors.
//! 2. **Atlas budget.** With a fixed 16 MiB budget, how many distinct bitmaps
//!    fit, and what does the route do when they do not: grow, evict, or refuse?
//! 3. **Upload ceiling.** The product's upload collector rejects a frame above
//!    `MAX_TEXTURE_OPERATIONS` (64) texture operations. A capacity measurement
//!    that ignores this reads the ceiling as a capacity limit, so every data
//!    point here records the per-frame upload count next to the atlas state.
//!
//! This stage drives `ResidentAtlas` directly. No device, no font, no pixels:
//! the question is bookkeeping, and a GPU in the loop would only add ways for
//! the measurement to be wrong.

use std::path::Path;

use matplotlib_gx_core::render::primitives::text::resident::{
    ResidentAtlas, ResidentGlyphKey,
};
use matplotlib_gx_core::text::RasterKey;
use serde_json::json;

use crate::config;
use crate::suite::StageResult;

/// The product's per-frame texture operation ceiling.
///
/// Mirrors `MAX_TEXTURE_OPERATIONS` in
/// `render/core/memory/upload/mod.rs`. It is duplicated rather than imported
/// because it is `pub(crate)` there, and the experiments crate must not widen a
/// product visibility.
pub const MAX_TEXTURE_OPERATIONS: usize = 64;

/// How many subpixel phases a glyph is described at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhaseCount {
    /// One bitmap, positioned by whole pixels.
    Single,
    /// Four horizontal phases, the product's current rule.
    FourX,
    /// A 4x4 grid, both axes.
    SixteenXy,
}

impl PhaseCount {
    pub fn variants() -> [Self; 3] {
        [Self::Single, Self::FourX, Self::SixteenXy]
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Single => "1",
            Self::FourX => "4",
            Self::SixteenXy => "16",
        }
    }

    pub fn count(self) -> usize {
        match self {
            Self::Single => 1,
            Self::FourX => 4,
            Self::SixteenXy => 16,
        }
    }

    /// The phase index for one glyph instance.
    fn index(self, glyph: u32) -> u32 {
        match self {
            Self::Single => 0,
            Self::FourX => glyph % 4,
            Self::SixteenXy => glyph % 16,
        }
    }
}

/// One data point of the capacity curves.
#[derive(Debug, Clone)]
pub struct CapacityPoint {
    pub phases: PhaseCount,
    /// Distinct glyphs requested.
    pub glyphs: u32,
    /// Distinct bitmaps the phase mode needs for those glyphs.
    pub bitmaps: u32,
    /// Atlas edge length after the last `ensure`.
    pub atlas_edge: u32,
    /// Bytes the atlas is allowed to use.
    pub budget_bytes: u64,
    /// Bytes currently claimed.
    pub resident_bytes: u64,
    /// Cumulative evictions.
    pub evictions: u64,
    /// Cumulative growths.
    pub grows: u64,
    /// `ensure` calls that succeeded.
    pub placed: u32,
    /// `ensure` calls the atlas refused.
    pub refused: u32,
    /// First refusal message, when there was one.
    pub first_refusal: Option<String>,
    /// True when the bitmap count alone exceeds the per-frame upload ceiling,
    /// which means the frame would be rejected before capacity ever mattered.
    pub exceeds_upload_ceiling: bool,
}

/// Build a synthetic key. Every field is a distinct function of the glyph and
/// phase index, so two different (glyph, phase) pairs can never collide.
fn key_for(glyph: u32, phase: u32, size_px: f32) -> ResidentGlyphKey {
    let raster = RasterKey {
        face: face(),
        glyph_id: (glyph % 4096) as u16,
        font_size_bits: size_px.to_bits(),
        weight: 400,
        x_bucket: bucket_from(phase % 4),
        y_bucket: bucket_from(phase / 4),
        flags: 0,
    };
    ResidentGlyphKey::new(raster, 0).expect("turn 0 is valid")
}

/// The face every synthetic key uses.
///
/// `fontdb::ID` cannot be constructed outside the database, so this takes a real
/// one from the fixture service rather than inventing an id. One face is also
/// the honest shape of the question: a chart draws many glyphs of one font, and
/// distinct keys come from the glyph index and the phase buckets, not from the
/// face.
fn face() -> matplotlib_gx_core::text::FaceId {
    use std::sync::OnceLock;
    static FACE: OnceLock<matplotlib_gx_core::text::FaceId> = OnceLock::new();
    *FACE.get_or_init(|| {
        let mut service = crate::fixtures::service();
        let measured = service
            .measure("A", crate::fixtures::scene_style())
            .expect("the fixture face shapes a Latin letter");
        let glyph = measured
            .shaped
            .glyphs
            .first()
            .expect("a shaped label has at least one glyph");
        service.face_id_of_glyph(glyph)
    })
}

/// The face the phase attribution uses.
///
/// Exposed rather than duplicated so both suites build keys from the same face;
/// two different faces would make their key counts incomparable.
pub fn face_for_attribution() -> matplotlib_gx_core::text::FaceId {
    face()
}

/// Map 0..4 onto the four subpixel buckets.
fn bucket_from(index: u32) -> matplotlib_gx_core::text::SubpixelBucket {
    use matplotlib_gx_core::text::SubpixelBucket;
    match index % 4 {
        0 => SubpixelBucket::Zero,
        1 => SubpixelBucket::Quarter,
        2 => SubpixelBucket::Half,
        _ => SubpixelBucket::ThreeQuarter,
    }
}

/// Distances around a glyph size, so bitmaps are realistic and slightly varied.
fn bitmap_size(glyph: u32) -> (u32, u32) {
    // 9 pt at 96 dpi is roughly 12 px; vary within a plausible range so the
    // shelf packer has to deal with ragged rows, as it would in a real frame.
    let width = 6 + (glyph % 7);
    let height = 9 + (glyph % 5);
    (width, height)
}

/// Run one capacity measurement.
fn measure(phases: PhaseCount, glyphs: u32, max_edge: u32) -> CapacityPoint {
    let mut atlas = ResidentAtlas::new(config::ATLAS_INITIAL_EDGE, max_edge)
        .expect("a non-zero initial edge is valid");
    let mut placed = 0u32;
    let mut refused = 0u32;
    let mut first_refusal = None;
    let mut seen = std::collections::HashSet::new();

    for glyph in 0..glyphs {
        for phase in 0..phases.count() as u32 {
            let key = key_for(glyph, phase, 12.0);
            if !seen.insert(key) {
                continue;
            }
            let (width, height) = bitmap_size(glyph + phase);
            match atlas.ensure(key, width, height, 0, height as i16) {
                Ok(_) => placed += 1,
                Err(error) => {
                    refused += 1;
                    if first_refusal.is_none() {
                        first_refusal = Some(format!("{error}"));
                    }
                }
            }
        }
    }

    let stats = atlas.stats();
    let bitmaps = placed + refused;
    CapacityPoint {
        phases,
        glyphs,
        bitmaps,
        atlas_edge: stats.size,
        budget_bytes: stats.budget_bytes,
        resident_bytes: stats.resident_bytes,
        evictions: stats.evictions,
        grows: stats.grows,
        placed,
        refused,
        first_refusal,
        exceeds_upload_ceiling: bitmaps as usize > MAX_TEXTURE_OPERATIONS,
    }
}

/// Run C.
pub fn run_suite(out: &Path) -> StageResult {
    let mut points = Vec::new();
    let mut notes = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    // C1: phase cost at a fixed glyph count. This is the pure multiplier.
    for phases in PhaseCount::variants() {
        points.push(measure(phases, 256, config::ATLAS_MAX_EDGE));
    }

    // C2: capacity curve under the 16 MiB budget, one curve per phase mode.
    for phases in PhaseCount::variants() {
        for glyphs in config::CAPACITY_GLYPH_STEPS {
            points.push(measure(phases, *glyphs, config::ATLAS_MAX_EDGE));
        }
    }

    // C3: the same curve with a small budget, to see eviction rather than
    // growth. A budget that never binds would make the eviction counters
    // meaningless.
    let small_edge = 128u32;
    for phases in PhaseCount::variants() {
        let mut point = measure(phases, 4096, small_edge);
        // Pin nothing: every slot is unpinned here, so an eviction the atlas
        // refused would be a bookkeeping bug, not a policy choice.
        if point.refused > 0 && point.evictions == 0 {
            notes.push(format!(
                "phases {} small budget: {} refusals with zero evictions; \
                 a full page should evict before refusing an unpinned glyph",
                phases.name(),
                point.refused
            ));
        }
        point.glyphs = 4096;
        points.push(point);
    }

    // C4: the same small budget across all three phase modes, so "16 phases cost
    // more capacity" becomes a comparison rather than an impression. All three
    // points use the same glyph count and the same budget; only the phase mode
    // differs.
    let mut phase_contrast = Vec::new();
    for phases in PhaseCount::variants() {
        let point = measure(phases, 4096, small_edge);
        phase_contrast.push((
            phases,
            point.bitmaps,
            point.evictions,
            point.refused,
            point.resident_bytes,
        ));
    }
    let single_refused = phase_contrast
        .iter()
        .find(|(phases, ..)| *phases == PhaseCount::Single)
        .map(|(_, _, _, refused, _)| *refused)
        .unwrap_or(0);
    let sixteen_refused = phase_contrast
        .iter()
        .find(|(phases, ..)| *phases == PhaseCount::SixteenXy)
        .map(|(_, _, _, refused, _)| *refused)
        .unwrap_or(0);
    if single_refused == 0 && sixteen_refused == 0 {
        notes.push(format!(
            "C4 contrast is uninformative: neither 1 nor 16 phases exhausted the              {small_edge}^2 budget, so the phase modes were not told apart"
        ));
    }

    // Every data point above the upload ceiling is flagged, not dropped: the
    // ceiling is exactly the effect that used to be mistaken for a capacity
    // limit.
    let over_ceiling = points
        .iter()
        .filter(|point| point.exceeds_upload_ceiling)
        .count();
    if over_ceiling > 0 {
        notes.push(format!(
            "{over_ceiling} of {} data points need more than {MAX_TEXTURE_OPERATIONS} \
             bitmaps in one frame; those frames would be refused by the upload collector \
             before atlas capacity is reached",
            points.len()
        ));
    }

    let report_path = out.join("runs").join("c1-c3-capacity.json");
    let payload = json!({
        "max_texture_operations": MAX_TEXTURE_OPERATIONS,
        "atlas_budget_bytes": config::ATLAS_BUDGET_BYTES,
        "atlas_max_edge": config::ATLAS_MAX_EDGE,
        "points": points.iter().map(|point| json!({
            "phases": point.phases.name(),
            "glyphs": point.glyphs,
            "bitmaps": point.bitmaps,
            "atlas_edge": point.atlas_edge,
            "budget_bytes": point.budget_bytes,
            "resident_bytes": point.resident_bytes,
            "evictions": point.evictions,
            "grows": point.grows,
            "placed": point.placed,
            "refused": point.refused,
            "first_refusal": point.first_refusal,
            "exceeds_upload_ceiling": point.exceeds_upload_ceiling,
        })).collect::<Vec<_>>(),
        "phase_contrast": phase_contrast.iter().map(|(phases, bitmaps, evictions, refused, resident)| json!({
            "phases": phases.name(),
            "glyphs": 4096,
            "atlas_edge": small_edge,
            "bitmaps": bitmaps,
            "evictions": evictions,
            "refused": refused,
            "resident_bytes": resident,
        })).collect::<Vec<_>>(),
        "notes": notes,
        "errors": errors,
    });
    if let Err(error) = crate::suite::write_json(&report_path, &payload) {
        return StageResult::fail("C1-C3", "cannot write the capacity report", error.to_string());
    }

    // Headline numbers for the stage line.
    let phase_cost = PhaseCount::variants()
        .iter()
        .map(|phases| {
            let point = points
                .iter()
                .find(|point| point.phases == *phases && point.glyphs == 256)
                .expect("C1 measured every phase mode");
            format!(
                "{} phase(s): {} bitmaps, edge {}, {} B resident",
                phases.name(),
                point.bitmaps,
                point.atlas_edge,
                point.resident_bytes
            )
        })
        .collect::<Vec<_>>()
        .join("; ");

    let summary = format!(
        "{} data points; {phase_cost}; {over_ceiling} point(s) above the {MAX_TEXTURE_OPERATIONS}-\
         operation upload ceiling",
        points.len()
    );

    if !errors.is_empty() {
        let mut stage = StageResult::fail("C1-C3", summary, errors.join("; "));
        stage.evidence.push(report_path.display().to_string());
        return stage;
    }

    // A capacity stage is only meaningful if the budget actually bound
    // somewhere: otherwise the curve says nothing about eviction or growth.
    let budget_bound = points
        .iter()
        .any(|point| point.refused > 0 || point.evictions > 0 || point.grows > 0);
    if !budget_bound {
        let mut stage = StageResult::blocked(
            "C1-C3",
            summary,
            "no data point reached the budget: the curve does not exercise capacity",
        );
        stage.evidence.push(report_path.display().to_string());
        return stage;
    }

    let mut stage = StageResult::pass("C1-C3", summary, vec![
        report_path.display().to_string(),
    ]);
    stage.evidence.extend(
        notes
            .iter()
            .map(|note| format!("note: {note}"))
            .collect::<Vec<_>>(),
    );
    stage
}
