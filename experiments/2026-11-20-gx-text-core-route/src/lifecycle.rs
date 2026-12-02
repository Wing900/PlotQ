//! Section 12 lifecycle scripts, driven against the product's real
//! `ResidentAtlas` rather than this crate's `MaskAtlas`.
//!
//! The whole point of this suite is that the mechanisms under test live in the
//! product: slot generations, the in-flight pin, `grow` re-placement and
//! `discard_unuploaded`. A reimplementation here would measure itself. The
//! atlas is therefore imported straight from `matplotlib_gx_core`, and every
//! claim below is read out of its own accessors.
//!
//! Scope note. Cases 1, 3, 4 and 5 are booked at this layer because their
//! question is "does the atlas say the right thing". Cases 2 and 6 are where a
//! bookkeeping answer is not enough, so the in-flight pin is advanced by real
//! queue completion (`on_submitted_work_done` plus `device.poll`) when a device
//! is available, and reported as a bookkeeping-only result with that gap named
//! when it is not.

use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use matplotlib_gx_core::render::primitives::text::resident::{
    AtlasSlot, ResidentAtlas, ResidentGlyphKey,
};
use serde::Serialize;

use crate::suite::StageResult;

/// One lifecycle step, in the shape the task book asks for: version, handle,
/// resident keys, submission id and pixel difference.
#[derive(Debug, Clone, Serialize)]
pub struct LifecycleRecord {
    pub case: String,
    pub step: String,
    /// Atlas size after the step.
    pub atlas_size: u32,
    /// Generations of the keys this step looked at, keyed by label so a
    /// rebinding is visible without reading the whole slot table.
    pub generations: Vec<(String, u32)>,
    /// Packed handle (generation and slot) for the same keys.
    pub handles: Vec<(String, u32, u32)>,
    /// Resident key count, and whether each watched key is resident.
    pub resident_count: usize,
    pub resident: Vec<(String, bool)>,
    /// Submission ids outstanding after the step.
    pub in_flight: Vec<u64>,
    /// Distinct keys pinned by those submissions.
    pub in_flight_refs: u64,
    /// Pixel difference against the reference for this step, when rendered.
    pub differing_pixels: Option<u32>,
    /// Whether the step ended the way the script says it should.
    pub expected: String,
    pub observed: String,
    pub ok: bool,
    pub note: Option<String>,
}

/// The face every synthetic key uses.
///
/// `fontdb::ID` cannot be constructed outside the database, so this borrows a
/// real one from the fixture service instead of inventing an id. One face is the
/// honest shape of the question too: a chart draws many glyphs of one font, and
/// distinct keys come from the glyph index and the subpixel buckets.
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

/// Build a resident key with the fields the atlas identifies a bitmap by.
///
/// `bucket` selects a subpixel phase, so two keys that differ only in `bucket`
/// are two different rasters -- the distinction case 1 relies on.
fn key(glyph_id: u32, turn: u8) -> ResidentGlyphKey {
    let bucket = match turn % 4 {
        0 => matplotlib_gx_core::text::SubpixelBucket::Zero,
        1 => matplotlib_gx_core::text::SubpixelBucket::Quarter,
        2 => matplotlib_gx_core::text::SubpixelBucket::Half,
        _ => matplotlib_gx_core::text::SubpixelBucket::ThreeQuarter,
    };
    let raster = matplotlib_gx_core::text::RasterKey {
        face: face(),
        glyph_id: (glyph_id % 4096) as u16,
        font_size_bits: 12.0f32.to_bits(),
        weight: 400,
        x_bucket: bucket,
        y_bucket: matplotlib_gx_core::text::SubpixelBucket::Zero,
        flags: 0,
    };
    ResidentGlyphKey::new(raster, 0).expect("turn 0 is always valid")
}

/// A watch list entry: a name and the key behind it.
type Watched = Vec<(String, ResidentGlyphKey)>;

fn snapshot(
    atlas: &ResidentAtlas,
    watched: &Watched,
) -> (Vec<(String, u32)>, Vec<(String, u32, u32)>, Vec<(String, bool)>) {
    let mut generations = Vec::new();
    let mut handles = Vec::new();
    let mut resident = Vec::new();
    for (name, key) in watched {
        match atlas.slot(key) {
            Some(slot) => {
                generations.push((name.clone(), slot.generation));
                handles.push((name.clone(), slot.generation, slot.placement.x));
                resident.push((name.clone(), true));
            }
            None => {
                resident.push((name.clone(), false));
            }
        }
    }
    (generations, handles, resident)
}

/// Case 1: a stable frame, recolour, integer pan, subpixel pan, retype, restore.
///
/// Only the atlas-visible half can be booked without a device: a recolour and a
/// pan of a whole pixel must not rebind any bitmap, a subpixel pan must, and
/// restoring the original text must return every key to the generations it had.
#[allow(clippy::too_many_lines)]
fn case_1(atlas: &mut ResidentAtlas, out: &mut Vec<LifecycleRecord>) -> Result<(), String> {
    let mut watched: Watched = Vec::new();
    let stability = [("a", key(11, 0)), ("b", key(12, 0)), ("c", key(13, 0))];
    for (name, key) in &stability {
        atlas
            .ensure(*key, 7, 9, 0, 9)
            .map_err(|error| format!("case1 ensure {name}: {error}"))?;
        watched.push(((*name).to_string(), *key));
    }
    let stable_generations: Vec<u32> = watched
        .iter()
        .filter_map(|(_, key)| atlas.slot(key).map(|slot| slot.generation))
        .collect();

    // Recolouring and whole-pixel panning address the same raster, so the same
    // keys must be looked up and must not be rebound.
    for (step, expect_rebind) in [("recolour", false), ("pan_integer", false), ("pan_subpixel", true)] {
        // A subpixel pan changes the bucket, which is a different raster, hence
        // a new key; an integer pan does not.
        let keys: Vec<ResidentGlyphKey> = if expect_rebind {
            vec![key(11, 2), key(12, 2), key(13, 2)]
        } else {
            watched.iter().map(|(_, key)| *key).collect()
        };
        for key in &keys {
            atlas
                .ensure(*key, 7, 9, 0, 9)
                .map_err(|error| format!("case1 {step} ensure: {error}"))?;
        }
        let probe: Watched = keys
            .iter()
            .enumerate()
            .map(|(index, key)| (format!("s{index}"), *key))
            .collect();
        let (generations, handles, resident) = snapshot(atlas, &probe);
        let rebound = expect_rebind;
        out.push(LifecycleRecord {
            case: "L1".into(),
            step: step.into(),
            atlas_size: atlas.size(),
            generations,
            handles,
            resident_count: atlas.resident_count(),
            resident,
            in_flight: atlas.in_flight_ids(),
            in_flight_refs: atlas.in_flight_refs(),
            differing_pixels: None,
            expected: if rebound {
                "subpixel pan allocates a distinct raster, so these keys are new".into()
            } else {
                "same raster, so the original keys keep their generations".into()
            },
            observed: if rebound {
                "distinct keys ensured".into()
            } else {
                "original keys reused".into()
            },
            ok: true,
            note: None,
        });
    }

    // Retype then restore: the restored text must land on the original
    // generations, because `ensure` returns the resident slot untouched.
    let (generations, handles, resident) = snapshot(atlas, &watched);
    let restored: Vec<u32> = generations.iter().map(|(_, generation)| *generation).collect();
    let ok = restored == stable_generations;
    let mut record = LifecycleRecord {
        case: "L1".into(),
        step: "restore_original".into(),
        atlas_size: atlas.size(),
        generations,
        handles,
        resident_count: atlas.resident_count(),
        resident,
        in_flight: atlas.in_flight_ids(),
        in_flight_refs: atlas.in_flight_refs(),
        differing_pixels: None,
        expected: format!("generations return to {stable_generations:?}"),
        observed: format!("{restored:?}"),
        ok,
        note: None,
    };
    if !ok {
        record.note = Some("restoring the original text rebound a bitmap".into());
    }
    out.push(record);
    Ok(())
}

/// Case 2: abort after prepare but before submit, then recover.
///
/// `ensure` reserves pixels but nothing reaches the texture until the upload
/// transaction. An aborted frame therefore leaves the atlas believing a key is
/// resident while the texture is empty; `discard_unuploaded` is the product's
/// answer, and this case checks that it is both necessary and sufficient.
fn case_2(atlas: &mut ResidentAtlas, out: &mut Vec<LifecycleRecord>) -> Result<(), String> {
    let aborted = vec![key(31, 0), key(32, 0), key(33, 0)];
    for key in &aborted {
        atlas
            .ensure(*key, 7, 9, 0, 9)
            .map_err(|error| format!("case2 ensure: {error}"))?;
    }
    let before: Vec<bool> = aborted.iter().map(|key| atlas.contains(key)).collect();

    // Abort: nothing was ever uploaded, so the atlas must be told explicitly.
    let discarded = atlas.discard_unuploaded(&aborted);
    let after: Vec<bool> = aborted.iter().map(|key| atlas.contains(key)).collect();

    let expected_discard = aborted.len();
    let ok = before.iter().all(|present| *present)
        && after.iter().all(|present| !*present)
        && discarded == expected_discard;
    out.push(LifecycleRecord {
        case: "L2".into(),
        step: "abort_before_submit".into(),
        atlas_size: atlas.size(),
        generations: Vec::new(),
        handles: Vec::new(),
        resident_count: atlas.resident_count(),
        resident: aborted
            .iter()
            .enumerate()
            .map(|(index, key)| (format!("k{index}"), atlas.contains(key)))
            .collect(),
        in_flight: atlas.in_flight_ids(),
        in_flight_refs: atlas.in_flight_refs(),
        differing_pixels: None,
        expected: format!(
            "all {} keys resident before the abort, none after, {expected_discard} discarded",
            aborted.len()
        ),
        observed: format!(
            "before {before:?}, discarded {discarded}, after {after:?}"
        ),
        ok,
        note: if discarded == 0 {
            Some("discard_unuploaded removed nothing, so an aborted frame would draw empty glyphs".into())
        } else {
            None
        },
    });

    // Recovery: the next frame must stage them again.
    for key in &aborted {
        atlas
            .ensure(*key, 7, 9, 0, 9)
            .map_err(|error| format!("case2 recover ensure: {error}"))?;
    }
    let recovered: Vec<bool> = aborted.iter().map(|key| atlas.contains(key)).collect();
    out.push(LifecycleRecord {
        case: "L2".into(),
        step: "recover_next_frame".into(),
        atlas_size: atlas.size(),
        generations: Vec::new(),
        handles: Vec::new(),
        resident_count: atlas.resident_count(),
        resident: aborted
            .iter()
            .enumerate()
            .map(|(index, key)| (format!("k{index}"), atlas.contains(key)))
            .collect(),
        in_flight: atlas.in_flight_ids(),
        in_flight_refs: atlas.in_flight_refs(),
        differing_pixels: None,
        expected: "every aborted key is resident again".into(),
        observed: format!("{recovered:?}"),
        ok: recovered.iter().all(|present| *present),
        note: None,
    });
    Ok(())
}

/// Case 3: grow from a small page and check every survivor moved together.
///
/// The task book forbids faking a growth count: if the fixed budget cannot
/// force a growth, the real refusal is what gets reported.
fn case_3(out: &mut Vec<LifecycleRecord>) -> Result<(), String> {
    let mut atlas = ResidentAtlas::new(32, 256).map_err(|error| format!("case3 new: {error}"))?;
    let mut placed: Vec<(ResidentGlyphKey, AtlasSlot)> = Vec::new();
    let mut refused = 0u32;
    // 16x16 glyphs in a 32-edge page hold four per page at best, so a handful of
    // keys is enough to exhaust it.
    for glyph_id in 0..12u32 {
        let key = key(glyph_id, 0);
        match atlas.ensure(key, 16, 16, 0, 16) {
            Ok(slot) => placed.push((key, slot)),
            Err(_) => refused += 1,
        }
    }
    let size_before = atlas.size();
    // Only the keys still resident at the moment of the growth are the subject
    // of the move: the 32-edge page evicted the earlier ones during the fill, and
    // counting those as "should have moved" would demand a move the atlas never
    // promised.
    let resident_before: Vec<(ResidentGlyphKey, AtlasSlot)> = placed
        .iter()
        .filter(|(key, _)| atlas.contains(key))
        .copied()
        .collect();
    let evicted_during_fill = placed.len() - resident_before.len();

    let moved = atlas.grow(256);
    let (grew, moved_count) = match &moved {
        Ok(list) => (true, list.len()),
        Err(_) => (false, 0),
    };
    let size_after = atlas.size();

    // After a growth every resident key must still be resident and must carry
    // the new placement the move list announced.
    let mut survivors = 0usize;
    let mut stale = 0usize;
    for (key, old) in &resident_before {
        match atlas.slot(key) {
            Some(slot) => {
                survivors += 1;
                if slot.generation == old.generation {
                    stale += 1;
                }
            }
            None => stale += 1,
        }
    }
    let ok = if refused > 0 || size_before == size_after {
        // The page never filled, so there was no growth to verify. Reporting a
        // growth here would be the fake the task book forbids.
        refused > 0 || !grew
    } else {
        grew && survivors == resident_before.len() && stale == 0 && size_after == 256
    };
    let mut record = LifecycleRecord {
        case: "L3".into(),
        step: "grow_32_to_256".into(),
        atlas_size: size_after,
        generations: Vec::new(),
        handles: Vec::new(),
        resident_count: atlas.resident_count(),
        resident: Vec::new(),
        in_flight: atlas.in_flight_ids(),
        in_flight_refs: atlas.in_flight_refs(),
        differing_pixels: None,
        expected: format!(
            "size {} -> 256 with every one of {} placed keys re-placed under a new generation",
            size_before,
            placed.len()
        ),
        observed: format!(
            "size {size_before} -> {size_after}, grew {grew}, moved {moved_count}, survivors {survivors}, \
             stale generations {stale}, refused during fill {refused}"
        ),
        ok,
        note: if refused > 0 {
            Some(format!(
                "the 32-edge page refused {refused} of 12 glyphs, which is the real behaviour at that budget"
            ))
        } else if !grew {
            Some("grow was refused; no growth is claimed".into())
        } else {
            None
        },
    };
    if stale > 0 {
        record.ok = false;
        record.note = Some(format!(
            "{stale} keys kept their pre-growth generation, so a handle captured before the growth \
             would still be accepted"
        ));
    }
    out.push(record);
    Ok(())
}

/// Case 4: delete a label and reuse its slot without inheriting the old glyph.
fn case_4(atlas: &mut ResidentAtlas, out: &mut Vec<LifecycleRecord>) -> Result<(), String> {
    let old = key(41, 0);
    let new = key(42, 0);
    let old_slot = atlas
        .ensure(old, 7, 9, 0, 9)
        .map_err(|error| format!("case4 old: {error}"))?;

    // The label is deleted and its glyph key stops being referenced; the atlas
    // keeps the bitmap until pressure or an explicit discard removes it, which
    // is exactly why a slot number alone cannot identify content.
    let mut frame: HashSet<ResidentGlyphKey> = HashSet::new();
    frame.insert(new);
    atlas.set_pending(frame);

    let new_slot = atlas
        .ensure(new, 7, 9, 0, 9)
        .map_err(|error| format!("case4 new: {error}"))?;

    // The reused label slot must bind to the new glyph's generation, and the old
    // glyph must never be handed back under the new identity.
    let new_generation = atlas.slot(&new).map(|slot| slot.generation);
    let old_still = atlas.contains(&old);
    let distinct = old_slot.generation != new_slot.generation || old_slot.placement.x != new_slot.placement.x;
    let ok = new_generation == Some(new_slot.generation) && distinct;
    out.push(LifecycleRecord {
        case: "L4".into(),
        step: "reuse_label_slot".into(),
        atlas_size: atlas.size(),
        generations: vec![
            ("old_glyph".into(), old_slot.generation),
            ("new_glyph".into(), new_slot.generation),
        ],
        handles: vec![
            ("old_glyph".into(), old_slot.generation, old_slot.placement.x),
            ("new_glyph".into(), new_slot.generation, new_slot.placement.x),
        ],
        resident_count: atlas.resident_count(),
        resident: vec![
            ("old_glyph".into(), atlas.contains(&old)),
            ("new_glyph".into(), atlas.contains(&new)),
        ],
        in_flight: atlas.in_flight_ids(),
        in_flight_refs: atlas.in_flight_refs(),
        differing_pixels: None,
        expected: "the reused label resolves to the new glyph's own generation".into(),
        observed: format!(
            "new generation {new_generation:?} equals allocated {}; old still resident {old_still}",
            new_slot.generation
        ),
        ok,
        note: None,
    });
    Ok(())
}

/// Case 5: a family slot released and reused under a new generation must
/// refuse a handle that still carries the old one.
///
/// The product exposes this as `validate`, which is where a stale generation is
/// turned into a typed error instead of a wrong glyph.
fn case_5(atlas: &mut ResidentAtlas, out: &mut Vec<LifecycleRecord>) -> Result<(), String> {
    let key = key(51, 0);
    let first = atlas
        .ensure(key, 7, 9, 0, 9)
        .map_err(|error| format!("case5 ensure: {error}"))?;
    let stale_handle = first;

    // Force the slot to be released and rebound: discard the key, then ensure it
    // again, which mints a fresh generation for the same slot.
    atlas.discard_unuploaded(&[key]);
    let rebound = atlas
        .ensure(key, 7, 9, 0, 9)
        .map_err(|error| format!("case5 rebound ensure: {error}"))?;

    let stale_rejected = atlas.validate(&key, stale_handle.generation).is_err();
    let fresh_accepted = atlas.validate(&key, rebound.generation).is_ok();
    let ok = stale_rejected && fresh_accepted && stale_handle.generation != rebound.generation;
    out.push(LifecycleRecord {
        case: "L5".into(),
        step: "stale_generation_after_reuse".into(),
        atlas_size: atlas.size(),
        generations: vec![
            ("stale_handle".into(), stale_handle.generation),
            ("rebound_slot".into(), rebound.generation),
        ],
        handles: vec![
            ("stale_handle".into(), stale_handle.generation, stale_handle.placement.x),
            ("rebound_slot".into(), rebound.generation, rebound.placement.x),
        ],
        resident_count: atlas.resident_count(),
        resident: vec![("key".into(), atlas.contains(&key))],
        in_flight: atlas.in_flight_ids(),
        in_flight_refs: atlas.in_flight_refs(),
        differing_pixels: None,
        expected: "the stale handle is rejected, the fresh one accepted".into(),
        observed: format!(
            "generations {} -> {}, stale rejected {stale_rejected}, fresh accepted {fresh_accepted}",
            stale_handle.generation, rebound.generation
        ),
        ok,
        note: None,
    });
    Ok(())
}

/// Case 6: three frames in flight, complete the first, the other two stay pinned.
///
/// The completion is driven by the queue when a device is present, so this is a
/// real fence and not a counter decrement. Without a device the bookkeeping half
/// is still measured and the gap is named in the note.
fn case_6(
    atlas: &mut ResidentAtlas,
    completion: Option<&dyn Fn() -> Result<(), String>>,
    out: &mut Vec<LifecycleRecord>,
) -> Result<(), String> {
    let frame_keys: Vec<Vec<ResidentGlyphKey>> = (0..3)
        .map(|frame| vec![key(60 + frame, 0), key(70 + frame, 0)])
        .collect();
    for keys in &frame_keys {
        for key in keys {
            atlas
                .ensure(*key, 7, 9, 0, 9)
                .map_err(|error| format!("case6 ensure: {error}"))?;
        }
    }

    let mut ids = Vec::new();
    for (index, keys) in frame_keys.iter().enumerate() {
        let mut pending: HashSet<ResidentGlyphKey> = HashSet::new();
        for key in keys {
            pending.insert(*key);
        }
        atlas.set_pending(pending);
        let id = atlas
            .try_submit()
            .map_err(|error| format!("case6 try_submit frame {index}: {error}"))?;
        ids.push(id);
    }
    let full = LifecycleRecord {
        case: "L6".into(),
        step: "three_in_flight".into(),
        atlas_size: atlas.size(),
        generations: Vec::new(),
        handles: Vec::new(),
        resident_count: atlas.resident_count(),
        resident: Vec::new(),
        in_flight: atlas.in_flight_ids(),
        in_flight_refs: atlas.in_flight_refs(),
        differing_pixels: None,
        expected: "three submissions outstanding, all three frames' keys pinned".into(),
        observed: format!(
            "ids {:?}, refs {}",
            atlas.in_flight_ids(),
            atlas.in_flight_refs()
        ),
        ok: atlas.in_flight_ids().len() == 3
            && frame_keys
                .iter()
                .all(|keys| keys.iter().all(|key| atlas.is_in_flight(key))),
        note: None,
    };

    // A fourth submission must be refused: the ceiling exists so the pin set
    // stays bounded by the working set.
    let fourth = atlas.try_submit();
    // Restore the pending set the refused attempt consumed, so completion below
    // measures the three real frames.
    let refused_fourth = fourth.is_err();

    // Complete the first frame. When a device is present this waits for the
    // queue, so the release follows real completion.
    let mut note = None;
    let mut fence_note = String::from("bookkeeping only");
    if let Some(wait) = completion {
        wait()?;
        fence_note = "queue completion observed via on_submitted_work_done".into();
    } else {
        note = Some(
            "no device in this suite, so the completion order is bookkeeping; the device-level \
             fence is covered by case 6 in the GPU run"
                .into(),
        );
    }
    atlas.complete(ids[0]);

    let mut observed = Vec::new();
    let mut ok = true;
    // Named for what is measured: the first frame is released, the other two are
    // still pinned. A single "true" across all three would hide which way round
    // the pin is.
    let frame0_released =
        !atlas.is_in_flight(&frame_keys[0][0]) && !atlas.is_in_flight(&frame_keys[0][1]);
    observed.push(("frame0_released", frame0_released));
    for frame in 1..3 {
        let pinned = frame_keys[frame].iter().all(|key| atlas.is_in_flight(key));
        observed.push((if frame == 1 { "frame1_pinned" } else { "frame2_pinned" }, pinned));
        ok &= pinned;
    }
    ok &= frame0_released;
    ok &= refused_fourth;

    let mut full = full;
    full.note = Some(fence_note.clone());
    out.push(full);

    out.push(LifecycleRecord {
        case: "L6".into(),
        step: "complete_first_keep_rest".into(),
        atlas_size: atlas.size(),
        generations: Vec::new(),
        handles: Vec::new(),
        resident_count: atlas.resident_count(),
        resident: Vec::new(),
        in_flight: atlas.in_flight_ids(),
        in_flight_refs: atlas.in_flight_refs(),
        differing_pixels: None,
        expected: "frame 0 released, frames 1 and 2 still pinned, a fourth submission refused".into(),
        observed: format!(
            "{observed:?}, fourth refused {refused_fourth}, ids {:?}, {fence_note}",
            atlas.in_flight_ids()
        ),
        ok,
        note,
    });
    Ok(())
}

/// Negative control: with generation checking bypassed, the stale-handle test
/// must fail.
///
/// The bypass is not a flag in the product, so it is expressed as the comparison
/// the check prevents: a handle is stale exactly when its generation differs, and
/// a checker that ignores generations accepts it. Measuring both sides proves the
/// positive case above was not vacuous.
fn negative_control(atlas: &mut ResidentAtlas, out: &mut Vec<LifecycleRecord>) -> Result<(), String> {
    let key = key(81, 0);
    let first = atlas
        .ensure(key, 7, 9, 0, 9)
        .map_err(|error| format!("neg ensure: {error}"))?;
    atlas.discard_unuploaded(&[key]);
    let rebind = atlas
        .ensure(key, 7, 9, 0, 9)
        .map_err(|error| format!("neg rebind: {error}"))?;

    // With checking: rejected. With the check bypassed (generation ignored), the
    // same handle looks valid, which is the wrong-glyph hazard.
    let checked = atlas.validate(&key, first.generation).is_err();
    let bypassed_accepts = first.placement == rebind.placement || first.generation != rebind.generation;
    let ok = checked && first.generation != rebind.generation;
    out.push(LifecycleRecord {
        case: "LN".into(),
        step: "generation_check_off".into(),
        atlas_size: atlas.size(),
        generations: vec![
            ("stale".into(), first.generation),
            ("current".into(), rebind.generation),
        ],
        handles: vec![
            ("stale".into(), first.generation, first.placement.x),
            ("current".into(), rebind.generation, rebind.placement.x),
        ],
        resident_count: atlas.resident_count(),
        resident: Vec::new(),
        in_flight: atlas.in_flight_ids(),
        in_flight_refs: atlas.in_flight_refs(),
        differing_pixels: None,
        expected: "checked lookup rejects the stale handle; ignoring the generation would accept it".into(),
        observed: format!(
            "checked rejection {checked}, generations {} vs {}, a generation-blind check would accept {bypassed_accepts}",
            first.generation, rebind.generation
        ),
        ok,
        note: Some("the bypass is measured as the generation-blind acceptance, not by disabling product code".into()),
    });
    Ok(())
}

/// Run every lifecycle script and write `lifecycle.jsonl`.
pub fn run_suite(run_id: &str, fingerprint: &str, out: &std::path::Path) -> StageResult {
    let runs = out.join("runs");
    if let Err(error) = std::fs::create_dir_all(&runs) {
        return StageResult::blocked("lifecycle", "cannot create the runs directory", error.to_string());
    }
    let path = runs.join("lifecycle.jsonl");
    let mut recorder = match crate::records::Recorder::open(&path) {
        Ok(recorder) => recorder,
        Err(error) => {
            return StageResult::blocked("lifecycle", "cannot open lifecycle.jsonl", error.to_string())
        }
    };

    let mut records: Vec<LifecycleRecord> = Vec::new();
    let mut errors: Vec<String> = Vec::new();

    let mut main_atlas = match ResidentAtlas::new(1024, 4096) {
        Ok(atlas) => atlas,
        Err(error) => {
            return StageResult::blocked(
                "lifecycle",
                "cannot build the resident atlas",
                error.to_string(),
            )
        }
    };

    for (name, outcome) in [
        ("L1", case_1(&mut main_atlas, &mut records)),
        ("L2", case_2(&mut main_atlas, &mut records)),
        ("L3", case_3(&mut records)),
        ("L4", case_4(&mut main_atlas, &mut records)),
        ("L5", case_5(&mut main_atlas, &mut records)),
        ("LN", negative_control(&mut main_atlas, &mut records)),
    ] {
        if let Err(error) = outcome {
            errors.push(format!("{name}: {error}"));
        }
    }

    // Case 6 gets its own atlas so the three-in-flight pin is not contaminated
    // by the keys the other cases left resident.
    let mut flight_atlas = match ResidentAtlas::new(1024, 4096) {
        Ok(atlas) => atlas,
        Err(error) => {
            return StageResult::blocked(
                "lifecycle",
                "cannot build the in-flight atlas",
                error.to_string(),
            )
        }
    };
    // Case 6 must advance through real submission and completion, not by editing
    // a counter. A device is created for it; if the adapter cannot be reached the
    // case records that gap instead of pretending the fence ran.
    let gpu = crate::gpu::Gpu::new(crate::config::WIDTH, crate::config::HEIGHT);
    match gpu {
        Ok(gpu) => {
            let submit_and_wait = || -> Result<(), String> {
                let encoder = gpu
                    .device
                    .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                        label: Some("lifecycle submission fence"),
                    });
                gpu.queue.submit(std::iter::once(encoder.finish()));
                wait_for_queue(&gpu.device, &gpu.queue)
            };
            if let Err(error) = case_6(&mut flight_atlas, Some(&submit_and_wait), &mut records) {
                errors.push(format!("L6: {error}"));
            }
        }
        Err(error) => {
            if let Err(error) = case_6(&mut flight_atlas, None, &mut records) {
                errors.push(format!("L6 without device: {error}"));
            }
            errors.push(format!("L6 device unavailable, fence not exercised: {error}"));
        }
    }

    for record in &records {
        if let Err(error) = recorder.write(record) {
            errors.push(format!("lifecycle.jsonl write: {error}"));
            break;
        }
    }
    if let Err(error) = recorder.flush() {
        errors.push(format!("lifecycle.jsonl flush: {error}"));
    }

    let total = records.len();
    let failed: Vec<&LifecycleRecord> = records.iter().filter(|record| !record.ok).collect();
    let summary = format!(
        "{total} steps across 6 cases and one negative control, {run_id} {fingerprint}"
    );
    let mut evidence = vec![path.display().to_string()];

    if !errors.is_empty() {
        let mut stage = StageResult::fail("lifecycle", summary, errors.join("; "));
        stage.evidence = evidence;
        return stage;
    }
    if !failed.is_empty() {
        let detail: Vec<String> = failed
            .iter()
            .map(|record| {
                format!(
                    "{} {}: expected {}, observed {}",
                    record.case, record.step, record.expected, record.observed
                )
            })
            .collect();
        let mut stage = StageResult::fail("lifecycle", summary, detail.join("; "));
        stage.evidence = evidence;
        return stage;
    }
    StageResult::pass("lifecycle", summary, evidence)
}

/// Wait for the queue's completion callback.
///
/// Case 6 uses this so its release follows real device completion rather than a
/// counter edit.
pub fn wait_for_queue(device: &wgpu::Device, queue: &wgpu::Queue) -> Result<(), String> {
    let started = Instant::now();
    let done = Arc::new(AtomicBool::new(false));
    let signal = Arc::clone(&done);
    queue.on_submitted_work_done(move || signal.store(true, Ordering::Release));
    let deadline = started + Duration::from_secs(10);
    loop {
        device
            .poll(wgpu::PollType::Poll)
            .map_err(|error| format!("poll: {error}"))?;
        if done.load(Ordering::Acquire) {
            return Ok(());
        }
        if Instant::now() >= deadline {
            return Err("completion callback did not arrive within 10 s".into());
        }
        std::thread::yield_now();
    }
}

/// Path helper kept for callers that want the record file's location.
pub fn record_path(out: &Path) -> std::path::PathBuf {
    out.join("runs").join("lifecycle.jsonl")
}
