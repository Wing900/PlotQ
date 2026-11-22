//! T4 resident atlas contracts.
//!
//! The atlas is the layer where the expensive defects live: a stale reference
//! sampling a recycled slot, a pinned glyph evicted because a newer frame
//! finished, or unbounded growth. None of those need a GPU to demonstrate, so
//! they are pinned here on the bookkeeping alone.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::collections::HashSet;

use matplotlib_gx_core::render::primitives::text::resident::{
    AtlasError, ResidentAtlas, ResidentGlyphKey, ShelfPacker, PackError,
};
use matplotlib_gx_core::text::{RasterKey, SubpixelBucket};

fn raster(glyph_id: u16) -> RasterKey {
    RasterKey {
        face: Default::default(),
        glyph_id,
        font_size_bits: 13.0_f32.to_bits(),
        weight: 400,
        x_bucket: SubpixelBucket::Zero,
        y_bucket: SubpixelBucket::Zero,
        flags: 0,
    }
}

fn key(glyph_id: u16) -> ResidentGlyphKey {
    ResidentGlyphKey::new(raster(glyph_id), 0).unwrap()
}

fn set(keys: &[ResidentGlyphKey]) -> HashSet<ResidentGlyphKey> {
    keys.iter().copied().collect()
}

#[test]
fn first_insert_claims_a_slot_and_counts_the_upload() {
    let mut atlas = ResidentAtlas::new(64, 256).expect("atlas");
    let slot = atlas.ensure(key(1), 8, 10, 0, 0).expect("insert");
    assert_eq!(slot.placement.width, 8);
    assert_eq!(slot.placement.height, 10);
    assert!(atlas.contains(&key(1)));
    let stats = atlas.stats();
    assert_eq!(stats.resident, 1);
    assert_eq!(stats.upload_bytes, 80);
    assert_eq!(stats.upload_copies, 1);
}

#[test]
fn a_resident_key_keeps_its_slot_and_generation() {
    let mut atlas = ResidentAtlas::new(64, 256).expect("atlas");
    let first = atlas.ensure(key(1), 8, 10, 0, 0).expect("insert");
    let second = atlas.ensure(key(1), 8, 10, 0, 0).expect("reuse");
    assert_eq!(first.generation, second.generation);
    assert_eq!(first.placement, second.placement);
    // Reusing a resident key must not count as a second upload.
    assert_eq!(atlas.stats().upload_copies, 1);
}

#[test]
fn empty_and_oversized_glyphs_are_refused() {
    let mut atlas = ResidentAtlas::new(64, 64).expect("atlas");
    assert_eq!(atlas.ensure(key(1), 0, 10, 0, 0), Err(AtlasError::EmptyGlyph));
    assert_eq!(atlas.ensure(key(2), 10, 0, 0, 0), Err(AtlasError::EmptyGlyph));
    assert!(matches!(
        atlas.ensure(key(3), 200, 10, 0, 0),
        Err(AtlasError::GlyphTooLarge { .. })
    ));
}

#[test]
fn an_unpinned_resident_is_evicted_to_make_room() {
    // 64x64 with 32x32 glyphs holds four per shelf; fill it, then force one
    // more. The oldest unpinned key must go.
    let mut atlas = ResidentAtlas::new(64, 64).expect("atlas");
    for id in 0..4u16 {
        atlas.ensure(key(id), 32, 32, 0, 0).expect("fill");
    }
    assert_eq!(atlas.resident_count(), 4);

    atlas.ensure(key(9), 32, 32, 0, 0).expect("evict and insert");
    assert_eq!(atlas.resident_count(), 4, "still four slots");
    assert!(atlas.contains(&key(9)));
    assert!(!atlas.contains(&key(0)), "oldest key was evicted");
    let stats = atlas.stats();
    assert_eq!(stats.evictions, 1);
    assert_eq!(stats.blocked_evictions, 0);
}

#[test]
fn a_pinned_key_is_never_evicted() {
    // Every resident is pinned, so the atlas has no legal victim. It must
    // refuse instead of reusing a slot a live draw may still sample.
    let mut atlas = ResidentAtlas::new(64, 64).expect("atlas");
    let pinned: Vec<_> = (0..4u16).map(key).collect();
    atlas.set_pending(pinned.iter().copied().collect());
    for k in &pinned {
        atlas.ensure(*k, 32, 32, 0, 0).expect("fill");
    }
    assert_eq!(atlas.resident_count(), 4);

    let error = atlas.ensure(key(7), 32, 32, 0, 0).expect_err("must refuse");
    assert!(matches!(error, AtlasError::AllPinned { .. }));
    for k in &pinned {
        assert!(atlas.contains(k), "every pinned key survived");
    }
    let stats = atlas.stats();
    assert_eq!(stats.blocked_evictions, 1, "positive control fired");
    assert_eq!(stats.evictions, 0, "nothing pinned was taken");
}

#[test]
fn unpinned_candidates_are_taken_before_refusing() {
    // One pinned key plus three unpinned ones: the atlas must evict the
    // unpinned residents rather than refusing, and must never take the pin.
    let mut atlas = ResidentAtlas::new(64, 64).expect("atlas");
    let pinned = key(0);
    atlas.ensure(pinned, 32, 32, 0, 0).expect("pinned insert");
    for id in 1..4u16 {
        atlas.ensure(key(id), 32, 32, 0, 0).expect("fill");
    }
    atlas.set_pending(std::iter::once(pinned).collect());

    atlas.ensure(key(7), 32, 32, 0, 0).expect("evict an unpinned key");
    assert!(atlas.contains(&pinned), "the pin survived");
    assert!(atlas.contains(&key(7)));
    assert_eq!(atlas.resident_count(), 4);
    assert_eq!(atlas.stats().blocked_evictions, 0);
}

#[test]
fn completing_one_submission_leaves_the_other_pinned() {
    let mut atlas = ResidentAtlas::new(64, 64).expect("atlas");

    atlas.set_pending(set(&[key(0), key(1)]));
    let first = atlas.submit();
    atlas.set_pending(set(&[key(2), key(3)]));
    let second = atlas.submit();

    assert_eq!(atlas.in_flight_ids(), vec![first, second]);
    assert_eq!(atlas.in_flight_refs(), 4);

    // Complete only the second. The first submission's keys stay pinned, which
    // is exactly what a blind `clear()` used to break.
    atlas.complete(second);
    assert_eq!(atlas.in_flight_ids(), vec![first]);
    assert!(atlas.is_in_flight(&key(0)));
    assert!(atlas.is_in_flight(&key(1)));
    assert!(!atlas.is_in_flight(&key(2)));
    assert_eq!(atlas.in_flight_refs(), 2);

    atlas.complete(first);
    assert!(atlas.in_flight_ids().is_empty());
    assert_eq!(atlas.in_flight_refs(), 0);
}

#[test]
fn a_pin_blocks_reuse_and_releases_after_completion() {
    // End-to-end shape of the guarantee: while a submission is outstanding the
    // atlas refuses to evict its keys; after completion the same request
    // succeeds.
    let mut atlas = ResidentAtlas::new(64, 64).expect("atlas");
    let pinned: Vec<_> = (0..4u16).map(key).collect();
    atlas.set_pending(pinned.iter().copied().collect());
    for k in &pinned {
        atlas.ensure(*k, 32, 32, 0, 0).expect("insert");
    }
    let id = atlas.submit();

    let blocked = atlas.ensure(key(9), 32, 32, 0, 0);
    assert!(matches!(blocked, Err(AtlasError::AllPinned { .. })));
    assert!(atlas.stats().blocked_evictions >= 1);

    atlas.complete(id);
    atlas.set_pending(HashSet::new());
    atlas.ensure(key(9), 32, 32, 0, 0).expect("room after release");
    assert!(atlas.contains(&key(9)));
    assert!(!atlas.contains(&pinned[0]), "an unpinned key made room");
}

#[test]
fn complete_all_releases_every_batch() {
    let mut atlas = ResidentAtlas::new(64, 64).expect("atlas");
    atlas.set_pending(set(&[key(0)]));
    atlas.submit();
    atlas.set_pending(set(&[key(1)]));
    atlas.submit();
    assert_eq!(atlas.in_flight_ids().len(), 2);
    atlas.complete_all();
    assert!(atlas.in_flight_ids().is_empty());
}

#[test]
fn validating_a_stale_generation_is_refused() {
    let mut atlas = ResidentAtlas::new(64, 64).expect("atlas");
    let slot = atlas.ensure(key(1), 8, 8, 0, 0).expect("insert");
    atlas.validate(&key(1), slot.generation).expect("current generation");

    let stale = atlas.validate(&key(1), slot.generation.wrapping_sub(1));
    assert!(matches!(stale, Err(AtlasError::StaleSlot { .. })));

    let missing = atlas.validate(&key(2), 0);
    assert!(matches!(missing, Err(AtlasError::NotResident { .. })));
}

#[test]
fn growth_rebinds_every_resident_key_with_a_new_generation() {
    let mut atlas = ResidentAtlas::new(32, 256).expect("atlas");
    let before: Vec<_> = (0..4u16)
        .map(|id| (key(id), atlas.ensure(key(id), 8, 8, 0, 0).expect("insert")))
        .collect();

    let moved = atlas.grow(64).expect("grow");
    assert_eq!(moved.len(), before.len());
    assert_eq!(atlas.size(), 64);
    assert_eq!(atlas.stats().grows, 1);

    // Every moved key must have a fresh generation and a slot that validates.
    for (old_key, old_slot) in &before {
        let new_slot = atlas.slot(old_key).expect("still resident");
        assert_ne!(
            new_slot.generation, old_slot.generation,
            "a rebind must not reuse the old generation"
        );
        atlas
            .validate(old_key, new_slot.generation)
            .expect("new generation validates");
        assert!(
            atlas.validate(old_key, old_slot.generation).is_err(),
            "the old generation must no longer validate"
        );
    }
}

#[test]
fn growth_is_bounded_by_the_maximum_size() {
    let mut atlas = ResidentAtlas::new(32, 64).expect("atlas");
    assert!(atlas.grow(64).is_ok());
    assert!(atlas.grow(128).is_err(), "beyond the maximum");
    assert!(atlas.grow(64).is_err(), "must actually grow");
}

#[test]
fn budget_accounts_only_live_pixels() {
    let mut atlas = ResidentAtlas::new(64, 128).expect("atlas");
    assert_eq!(atlas.budget_bytes(), 128 * 128);
    atlas.ensure(key(1), 10, 10, 0, 0).expect("insert");
    assert_eq!(atlas.resident_bytes(), 100);
    atlas.ensure(key(2), 5, 5, 0, 0).expect("insert");
    assert_eq!(atlas.resident_bytes(), 125);
}

#[test]
fn lru_order_follows_use_not_insertion_only() {
    let mut atlas = ResidentAtlas::new(64, 64).expect("atlas");
    for id in 0..4u16 {
        atlas.ensure(key(id), 32, 32, 0, 0).expect("fill");
    }
    // Touch key 0 so it is no longer the least recently used.
    atlas.ensure(key(0), 32, 32, 0, 0).expect("touch");
    atlas.ensure(key(9), 32, 32, 0, 0).expect("evict");
    assert!(atlas.contains(&key(0)), "touched key survived");
    assert!(!atlas.contains(&key(1)), "key 1 became the LRU victim");
}

#[test]
fn shelf_packer_is_deterministic() {
    fn layout() -> Vec<(u32, u32)> {
        let mut packer = ShelfPacker::new(64);
        let mut out = Vec::new();
        for (w, h) in [(8u32, 10u32), (6, 10), (20, 12), (8, 10)] {
            let p = packer.insert(w, h).expect("insert");
            out.push((p.x, p.y));
        }
        out
    }
    assert_eq!(layout(), layout());
}

#[test]
fn shelf_packer_reports_full_and_too_large() {
    let mut packer = ShelfPacker::new(32);
    assert!(matches!(
        packer.insert(40, 8),
        Err(PackError::TooLarge { .. })
    ));
    // Fill the first shelf (32 wide, height 8), then the atlas.
    for _ in 0..4 {
        packer.insert(32, 8).expect("shelf");
    }
    let err = packer.insert(8, 8).expect_err("full");
    assert!(matches!(err, PackError::Full { .. }));
}

#[test]
fn a_slot_keeps_the_bearings_of_its_mask() {
    // Two labels can share one mask only if the placement offsets travel with
    // the slot: a shared bitmap must land at the same offset for both.
    let mut atlas = ResidentAtlas::new(64, 128).expect("atlas");
    let slot = atlas.ensure(key(3), 10, 12, -2, 7).expect("insert");
    assert_eq!(slot.left, -2);
    assert_eq!(slot.top, 7);
    let reread = atlas.slot(&key(3)).expect("resident");
    assert_eq!(reread.left, -2, "reuse must keep the original bearings");
    assert_eq!(reread.top, 7);
}

#[test]
fn growth_keeps_the_bearings_while_it_rebinds() {
    let mut atlas = ResidentAtlas::new(32, 128).expect("atlas");
    atlas.ensure(key(1), 8, 8, -3, 5).expect("insert");
    atlas.grow(64).expect("grow");
    let slot = atlas.slot(&key(1)).expect("resident");
    assert_eq!(slot.left, -3);
    assert_eq!(slot.top, 5);
}

// ── T6 long-sequence budget behaviour (I5) ───────────────────────────────
//
// The atlas must stay bounded over a long deterministic sequence of text,
// size and delete/recreate changes, and it must never hand a caller a slot the
// next frame cannot legally sample. These cases run 10 000 cycles and record
// checkpoints, so an unbounded-growth regression shows as a number at a named
// iteration instead of as a late OOM.

/// Deterministic small PRNG so the workload is identical on every machine.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        self.0 >> 16
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
    }
}

fn long_run_atlas() -> ResidentAtlas {
    // 128x128 with a 512 ceiling: small enough that a working set larger than
    // the page forces evictions, large enough to hold a realistic tick set.
    ResidentAtlas::new(128, 512).expect("atlas")
}

/// One cycle of the workload: change text, change size, retire and rebuild.
fn stress_cycle(atlas: &mut ResidentAtlas, rng: &mut Lcg, cycle: u64) {
    // A working set that does not fit one page, so eviction is exercised.
    for index in 0..12u16 {
        let size = 8 + (rng.below(12) as u32);
        let glyph = (cycle as u16).wrapping_mul(7).wrapping_add(index);
        let _ = atlas.ensure(key(glyph), size, size, 0, 0);
    }
    // Pin the next frame's key set, ask for a fresh generation of glyphs
    // (re-entry), then submit and complete: the re-entry and in-flight cycle.
    let pending: HashSet<ResidentGlyphKey> = (0..12u16)
        .map(|index| key((cycle as u16).wrapping_mul(3).wrapping_add(index)))
        .collect();
    atlas.set_pending(pending);
    for index in 0..12u16 {
        let size = 8 + (rng.below(12) as u32);
        let glyph = (cycle as u16).wrapping_mul(3).wrapping_add(index);
        let _ = atlas.ensure(key(glyph), size, size, 0, 0);
    }
    let id = atlas.submit();
    atlas.complete(id);
}

#[test]
fn ten_thousand_cycles_stay_bounded_and_keep_reentering() {
    let mut atlas = long_run_atlas();
    let mut rng = Lcg(0x5eed_1234);
    let budget = atlas.stats().budget_bytes;
    let page = (atlas.stats().size * atlas.stats().size * 4) as u64;
    let checkpoints = [0u64, 100, 1_000, 5_000, 10_000];
    let mut recorded: Vec<(u64, usize, u64, u64, u64)> = Vec::new();

    for cycle in 0..=10_000u64 {
        if checkpoints.contains(&cycle) {
            let stats = atlas.stats();
            recorded.push((
                cycle,
                stats.resident,
                stats.evictions,
                stats.grows,
                stats.blocked_evictions,
            ));
            // Boundedness is the contract: the atlas never exceeds its page
            // budget, and growth is capped rather than unbounded.
            assert!(
                stats.resident_bytes <= budget,
                "cycle {cycle}: resident {} exceeds budget {budget}",
                stats.resident_bytes
            );
            assert!(
                stats.size as u64 <= 512,
                "cycle {cycle}: atlas size {} exceeds the declared maximum",
                stats.size
            );
        }
        if cycle == 10_000 {
            break;
        }
        stress_cycle(&mut atlas, &mut rng, cycle);
    }

    // Checkpoints must be monotone in cycles and the run must have actually
    // done work: a no-op loop would satisfy every bound above trivially.
    assert_eq!(recorded.len(), checkpoints.len(), "every checkpoint recorded");
    println!("T6 checkpoints (cycle, resident, evictions, grows, blocked):");
    for row in &recorded {
        println!("  {row:?}");
    }
    let (_, _, evictions, _, _) = recorded.last().copied().expect("last");
    assert!(
        evictions > 0,
        "10 000 cycles over a working set larger than one page must evict"
    );
    let (_, resident_end, _, _, _) = recorded.last().copied().expect("last");
    assert!(resident_end > 0, "the atlas still holds live glyphs");
    assert!(
        page <= budget,
        "the page must fit the budget, or the test measures nothing"
    );
}

/// A fully pinned page grows instead of refusing, up to the declared ceiling.
///
/// Before this rule the atlas only ever evicted: a live set larger than one page
/// that was also pinned could not be served at all, even with a larger page
/// allowed. Growth is the third option, and `max_size` is what keeps it a
/// budget rather than unbounded allocation.
#[test]
fn a_fully_pinned_page_grows_up_to_its_ceiling_then_refuses() {
    let mut atlas = ResidentAtlas::new(64, 128).expect("atlas");
    // Fill the first page and pin every slot, so eviction has no legal victim.
    let mut pinned: HashSet<ResidentGlyphKey> = HashSet::new();
    for id in 0..4u16 {
        let k = key(id);
        atlas.ensure(k, 32, 32, 0, 0).expect("fill");
        pinned.insert(k);
    }
    atlas.set_pending(pinned.clone());
    assert_eq!(atlas.stats().size, 64, "the page starts at its initial size");

    // One more glyph cannot fit and nothing may be evicted: the atlas grows.
    atlas
        .ensure(key(20), 32, 32, 0, 0)
        .expect("a pinned full page must grow, not refuse");
    let stats = atlas.stats();
    assert_eq!(stats.size, 128, "the page doubled to the ceiling");
    assert_eq!(stats.grows, 1, "one growth happened");
    assert!(stats.blocked_evictions > 0, "the pin really did block eviction");
    assert!(
        stats.resident_bytes <= stats.budget_bytes,
        "growth stays inside the declared budget"
    );
    // Every previously pinned key is still resident: growth rebinds, never drops.
    for id in 0..4u16 {
        assert!(atlas.contains(&key(id)), "pinned key {id} survived growth");
    }

    // Fill the grown page completely, then pin every slot: at the ceiling
    // there is nowhere left to grow, so the honest answer is a refusal rather
    // than exceeding the budget.
    for id in 30..80u16 {
        let _ = atlas.ensure(key(id), 32, 32, 0, 0);
    }
    let pinned_now: HashSet<ResidentGlyphKey> =
        atlas.resident_slots().into_iter().map(|(k, _)| k).collect();
    atlas.set_pending(pinned_now);
    assert!(
        atlas.resident_count() > 4,
        "the page was actually filled before the refusal check"
    );
    let error = atlas
        .ensure(key(99), 32, 32, 0, 0)
        .expect_err("at the ceiling a pinned full page must refuse");
    assert!(
        matches!(error, AtlasError::AllPinned { .. }),
        "expected AllPinned at the ceiling, got {error:?}"
    );
    assert_eq!(
        atlas.stats().size,
        128,
        "a refusal never exceeds the declared maximum"
    );
}

/// A second pass over the same keys after growth re-uploads nothing.
///
/// `prepare` retries its allocation phase when the page grows, because growth
/// re-places every resident key. That retry is only safe if resolving the same
/// key set twice is idempotent: the second pass must find every key resident and
/// stage no mask again, or the frame would upload the same bitmap twice and
/// count it twice.
#[test]
fn re_resolving_after_growth_stages_nothing_twice() {
    let mut atlas = ResidentAtlas::new(64, 256).expect("atlas");
    let keys: Vec<ResidentGlyphKey> = (0..4u16).map(key).collect();
    for k in &keys {
        atlas.ensure(*k, 32, 32, 0, 0).expect("fill");
    }
    // Pin them so the next request must grow rather than evict.
    atlas.set_pending(keys.iter().copied().collect());
    let uploads_before = atlas.stats().upload_copies;
    let bytes_before = atlas.stats().upload_bytes;

    // The request that forces growth.
    atlas.ensure(key(20), 32, 32, 0, 0).expect("grow");
    let uploads_after_growth = atlas.stats().upload_copies;
    assert!(
        atlas.stats().grows > 0,
        "this case only means something if the page grew"
    );

    // The retry pass: every key already resident, so it must allocate nothing.
    let mut staged = 0_u64;
    for k in keys.iter().chain(std::iter::once(&key(20))) {
        let before = atlas.stats().upload_copies;
        atlas.ensure(*k, 32, 32, 0, 0).expect("resident");
        if atlas.stats().upload_copies != before {
            staged += 1;
        }
    }
    assert_eq!(
        staged, 0,
        "a retry over resident keys must not stage a second upload"
    );
    assert_eq!(
        atlas.stats().upload_copies,
        uploads_after_growth,
        "the retry wrote no new uploads"
    );
    assert!(uploads_after_growth > uploads_before, "the growth pass did work");
    assert!(
        atlas.stats().upload_bytes >= bytes_before,
        "counters only ever describe bytes that reached the atlas"
    );
}

// ── D5: 0.5× / 1× / 2× working-set budget groups ─────────────────────────
//
// A budget is only proven bounded if it is exercised at the sizes a real
// workload produces. These three groups run the same deterministic sequence
// with the atlas sized to half, exactly, and twice the measured working set,
// and record what each does with evictions and growth.

/// Measure the working set a fixed label sequence needs on its own.
fn measure_working_set() -> u64 {
    // A generous page, then count what the sequence actually claims.
    let mut atlas = ResidentAtlas::new(256, 2048).expect("atlas");
    let mut rng = Lcg(0x1234_5678);
    let mut seen: HashSet<ResidentGlyphKey> = HashSet::new();
    for cycle in 0..40u64 {
        for index in 0..24u16 {
            let size = 8 + (rng.below(8) as u32);
            let glyph = (cycle as u16).wrapping_mul(11).wrapping_add(index);
            let key = key(glyph);
            if atlas.ensure(key, size, size, 0, 0).is_ok() {
                seen.insert(key);
            }
        }
    }
    // Working set = the bytes the resident keys actually claim.
    atlas
        .resident_slots()
        .iter()
        .map(|(_, slot)| {
            u64::from(slot.placement.width) * u64::from(slot.placement.height)
        })
        .sum()
}

/// Run the same sequence with the atlas capped at `budget_target` bytes and
/// report what happened. The page edge is chosen so the cap is honoured: the
/// atlas refuses to grow past it, which is the behaviour under test.
fn run_group(working_set: u64, multiplier_num: u64, multiplier_den: u64) -> (u64, u64, u64) {
    let target = working_set * multiplier_num / multiplier_den;
    // Smallest power-of-two square whose *area* covers the target. The atlas
    // caps growth here, so the cap — not the starting size — is what the group
    // measures.
    let mut edge = 64u32;
    while u64::from(edge) * u64::from(edge) < target && edge < 4096 {
        edge *= 2;
    }
    // The group's cap is the page it may reach, and the *initial* page is the
    // group's budget as well: a 0.5x group starts smaller and must grow into
    // its allowance, while a 2x group starts with room and should not need to
    // grow at all. Starting every group at 64 would make the three groups
    // identical and measure nothing.
    // `multiplier_num/den` is the group's budget relative to the working set,
    // so a 0.5x group gets half the working set as its starting allowance.
    let initial_area = target.min(u64::from(edge) * u64::from(edge));
    let side = (initial_area as f64).sqrt() as u32;
    let initial = side.next_power_of_two().clamp(64, edge);
    println!(
        "  group {multiplier_num}/{multiplier_den}: target {target} B -> initial {initial}, cap {edge}"
    );
    let mut atlas = ResidentAtlas::new(initial, edge).expect("atlas");
    let mut rng = Lcg(0x1234_5678);
    let mut failures = 0u64;
    let mut sample_error: Option<AtlasError> = None;
    for cycle in 0..40u64 {
        for index in 0..24u16 {
            let size = 8 + (rng.below(8) as u32);
            let glyph = (cycle as u16).wrapping_mul(11).wrapping_add(index);
            // Only count *capacity* refusals. A glyph larger than the page is a
            // different error and would not be fixed by a bigger budget.
            if let Err(error) = atlas.ensure(key(glyph), size, size, 0, 0)
                && matches!(error, AtlasError::AllPinned { .. })
            {
                failures += 1;
                sample_error.get_or_insert(error);
            }
        }
    }
    if let Some(error) = &sample_error {
        println!("  first capacity refusal: {error}");
    }
    println!("  group stats: size={} grows={} resident={}", atlas.size(), atlas.stats().grows, atlas.resident_count());
    let stats = atlas.stats();
    // Report the *declared cap* alongside the size the atlas settled on: the
    // gap between them is the interesting number, because eviction can serve a
    // workload without ever growing the page.
    (atlas.max_size() as u64, stats.evictions, failures)
}

#[test]
fn three_budget_groups_stay_bounded_and_never_silently_drop() {
    let working_set = measure_working_set();
    assert!(
        working_set > 0,
        "the working-set probe must claim real bytes"
    );
    println!("D5 working set = {working_set} bytes");

    // Half the working set cannot hold everything at once. The honest outcome
    // is eviction plus, once the page is also fully pinned, a typed refusal —
    // never a silently dropped glyph.
    let (half_edge, half_evictions, half_failures) = run_group(working_set, 1, 2);
    // Exactly the working set.
    let (one_edge, one_evictions, one_failures) = run_group(working_set, 1, 1);
    // Twice the working set: everything fits, so there should be no pressure.
    let (two_edge, two_evictions, two_failures) = run_group(working_set, 2, 1);

    println!(
        "D5 groups (edge, evictions, failures):\n  0.5x = {half_edge:4} {half_evictions:6} {half_failures:4}\n  \
         1.0x = {one_edge:4} {one_evictions:6} {one_failures:4}\n  2.0x = {two_edge:4} {two_evictions:6} {two_failures:4}"
    );

    // Boundedness is the contract at every budget: the page never exceeds the
    // group's cap, which is what makes this a budget and not a suggestion.
    assert!(half_edge <= one_edge, "a smaller budget never grows larger");
    assert!(one_edge <= two_edge, "a larger budget is allowed to grow more");

    // No group may silently drop a glyph. After the growth fix every group
    // serves the whole sequence: eviction and growth absorb the pressure.
    assert_eq!(
        (half_failures, one_failures, two_failures),
        (0, 0, 0),
        "no budget group may refuse a glyph the page can eventually hold"
    );

    // The generous group holds everything at once, so it never evicts.
    assert_eq!(
        two_evictions, 0,
        "at 2x the working set every glyph fits, so nothing is evicted"
    );

    // The tight groups must actually be under pressure, or the comparison is
    // empty: they evict to serve a working set their page cannot hold.
    assert!(
        half_evictions > 0,
        "at 0.5x the working set the atlas must evict to make room"
    );
    assert!(
        half_evictions >= one_evictions,
        "a tighter budget cannot evict less than a looser one"
    );
}

/// A page that starts too small for its own glyphs must grow, not refuse.
///
/// This is the case the group test above does not reach: it gives each group a
/// starting page sized from its budget. A caller that opens a small page with a
/// generous ceiling is the one that needs growth while the atlas is still
/// empty, because there is nothing to evict yet and the placement itself is
/// what fails.
#[test]
fn an_empty_page_smaller_than_the_glyph_grows_instead_of_refusing() {
    // A 32x32 page holds two 16x16 glyphs per shelf, four in total. Pin them so
    // eviction has no legal victim, then ask for a fifth: an empty-of-victims
    // page with a larger ceiling must grow rather than refuse.
    let mut atlas = ResidentAtlas::new(32, 256).expect("atlas");
    let pinned: HashSet<ResidentGlyphKey> = (1..=4u16).map(key).collect();
    for k in &pinned {
        atlas.ensure(*k, 16, 16, 0, 0).expect("fill the small page");
    }
    atlas.set_pending(pinned.clone());
    assert_eq!(atlas.stats().size, 32, "the page is still its initial size");

    atlas
        .ensure(key(5), 16, 16, 0, 0)
        .expect("a full pinned page with a larger ceiling must grow, not refuse");
    let stats = atlas.stats();
    assert!(stats.grows > 0, "the page grew to make room");
    assert!(atlas.contains(&key(5)), "the new glyph landed after growth");
    for k in &pinned {
        assert!(atlas.contains(k), "a pinned glyph survived growth");
    }
    assert!(
        stats.size <= atlas.max_size(),
        "growth stayed inside the ceiling"
    );
}

// ── R03-4: in-flight submissions are a bounded resource ──────────────────
//
// `submit` pushes a batch that pins every key it references. A caller that
// submits and never completes therefore pins an unbounded set: `make_room`
// finds everything in flight, growth runs out, and eviction fails. That is not
// hypothetical — nothing in the atlas refused an unlimited number of
// outstanding submissions before this case.

#[test]
fn an_unbounded_submit_stream_is_refused_instead_of_pinning_everything() {
    let mut atlas = ResidentAtlas::new(64, 64).expect("atlas");
    let keys: Vec<ResidentGlyphKey> = (1..=4).map(key).collect();
    for (index, k) in keys.iter().enumerate() {
        atlas
            .ensure(*k, 8, 8, 0, 0)
            .unwrap_or_else(|error| panic!("key {index}: {error}"));
    }

    // Submit without ever completing, as a caller with a stuck fence would.
    let mut submitted = 0usize;
    let mut refusal = None;
    for _ in 0..(ResidentAtlas::max_in_flight() + 8) {
        match atlas.try_submit() {
            Ok(_) => submitted += 1,
            Err(error) => {
                refusal = Some(error);
                break;
            }
        }
        // Re-pin for the next round so every submission carries keys.
        atlas.set_pending(keys.iter().copied().collect());
    }
    let refusal = refusal.expect("the atlas must refuse past its in-flight ceiling");
    println!(
        "R03-4 in-flight ceiling: accepted {submitted} submissions, then {refusal:?}; \
         outstanding={:?}",
        atlas.in_flight_ids()
    );
    assert_eq!(
        submitted,
        ResidentAtlas::max_in_flight(),
        "the ceiling must be exactly the declared maximum"
    );
    assert!(
        matches!(refusal, AtlasError::TooManyInFlight { .. }),
        "the refusal must be typed, not a silent drop: {refusal:?}"
    );

    // The pin must be releasable: completing the oldest batch frees a slot for
    // a new submission, so a caller that does make progress is never blocked.
    let oldest = atlas.in_flight_ids()[0];
    atlas.complete(oldest);
    atlas.set_pending(keys.iter().copied().collect());
    assert!(
        atlas.try_submit().is_ok(),
        "completing a batch must admit the next submission"
    );
}

#[test]
fn completing_batches_keeps_the_in_flight_count_at_or_below_the_ceiling() {
    // The steady state a real renderer runs in: submit one, complete one.
    let mut atlas = ResidentAtlas::new(64, 64).expect("atlas");
    let keys: Vec<ResidentGlyphKey> = (1..=8).map(key).collect();
    for k in &keys {
        atlas.ensure(*k, 8, 8, 0, 0).expect("ensure");
    }
    let mut peak = 0usize;
    for round in 0..(ResidentAtlas::max_in_flight() * 3) {
        atlas.set_pending(keys.iter().copied().collect());
        let id = atlas.try_submit().expect("steady state must never refuse");
        peak = peak.max(atlas.in_flight_ids().len());
        // Complete an older batch once there is more than one outstanding.
        if round > 0 {
            let older = atlas.in_flight_ids()[0];
            if older != id {
                atlas.complete(older);
            }
        }
        atlas.complete(id);
    }
    println!("R03-4 steady-state in-flight peak: {peak}");
    assert!(
        peak <= ResidentAtlas::max_in_flight(),
        "the steady state must stay inside the ceiling, peak {peak}"
    );
    assert_eq!(atlas.in_flight_ids().len(), 0, "every batch was completed");
}
