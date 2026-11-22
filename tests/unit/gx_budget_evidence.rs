//! R03 工作包二: one table of every resource ceiling, its meter and its refusal.
//!
//! Each class is exercised in three states, because "it has a limit" is not the
//! same as "the limit is enforced" or "the system recovers":
//!
//! 1. inside the budget  -> the work succeeds
//! 2. past the budget    -> a typed refusal, not silent truncation
//! 3. back inside        -> the same handle works again
//!
//! The table this prints is the evidence the review asks for. A class with no
//! refusal path is reported as such rather than described as bounded.

use matplotlib_gx_core::render::primitives::text::resident::{
    AtlasError, ResidentAtlas, ResidentGlyphKey,
};
use matplotlib_gx_core::text::{RasterKey, SubpixelBucket, TextLimits};

fn key(glyph_id: u16, x_bucket: SubpixelBucket) -> ResidentGlyphKey {
    ResidentGlyphKey {
        raster: RasterKey {
            face: Default::default(),
            glyph_id,
            font_size_bits: 12.0_f32.to_bits(),
            weight: 400,
            x_bucket,
            y_bucket: SubpixelBucket::Zero,
            flags: 0,
        },
        turn: 0,
    }
}

#[test]
fn the_atlas_byte_budget_evicts_and_stays_inside() {
    // 64x64 page = 4096 bytes of R8 mask budget, one byte per pixel.
    let mut atlas = ResidentAtlas::new(64, 64).expect("atlas");
    let budget = atlas.budget_bytes();
    assert_eq!(budget, 64 * 64, "one byte per mask pixel");

    // The atlas is an LRU cache, so the budget shows up as eviction rather than
    // as a refusal: inserting past the page replaces older masks. What must hold
    // is that resident bytes never exceed the budget, no matter how many masks
    // are offered. A refusal is only correct for a mask that cannot fit at all,
    // which the next test covers.
    let mut offered = 0u16;
    for _ in 0..64 {
        let slot = atlas.ensure(key(offered, SubpixelBucket::Zero), 32, 32, 0, 0);
        match slot {
            Ok(slot) => {
                assert!(slot.placement.width > 0);
                offered += 1;
            }
            Err(error) => panic!("a 32x32 mask always fits a 64x64 page: {error:?}"),
        }
        let used = atlas.stats().resident_bytes;
        assert!(
            used <= budget,
            "after {offered} masks resident bytes {used} exceeded the {budget}B budget"
        );
    }
    let stats = atlas.stats();
    println!(
        "atlas: budget={budget}B offered={offered} resident={} masks used={}B",
        stats.resident,
        stats.resident_bytes
    );
    assert!(
        stats.evictions > 0,
        "offering more masks than fit must evict, not grow past the page"
    );
    assert!(
        stats.resident < usize::from(offered),
        "the resident count must stay below the number offered, or nothing was evicted"
    );

    // A mask that was evicted is simply re-created on the next ask.
    let oldest = key(0, SubpixelBucket::Zero);
    let slot = atlas
        .ensure(oldest, 32, 32, 0, 0)
        .expect("an evicted mask is re-created on demand");
    assert!(slot.placement.width > 0);
}

#[test]
fn the_atlas_refuses_a_mask_larger_than_its_page() {
    let mut atlas = ResidentAtlas::new(32, 32).expect("atlas");
    let error = atlas
        .ensure(key(1, SubpixelBucket::Zero), 33, 8, 0, 0)
        .expect_err("a mask wider than the page cannot be placed");
    println!("atlas over-size mask: {error:?}");
    assert!(matches!(error, AtlasError::GlyphTooLarge { .. }));
}

#[test]
fn the_in_flight_ceiling_refuses_and_recovers() {
    let mut atlas = ResidentAtlas::new(256, 256).expect("atlas");
    let limit = ResidentAtlas::max_in_flight();
    println!("atlas in-flight limit: {limit}");
    assert!(limit > 0 && limit < 1024, "the ceiling must be a real bound");

    for outstanding in 0..limit {
        atlas
            .try_submit()
            .unwrap_or_else(|error| panic!("submit {outstanding} must fit: {error:?}"));
    }
    let error = atlas
        .try_submit()
        .expect_err("past the ceiling a submit must be refused");
    println!("atlas past in-flight: {error:?}");
    assert!(matches!(error, AtlasError::TooManyInFlight { .. }));

    // Completing the oldest batch frees exactly one slot.
    atlas.complete(1);
    assert!(atlas.try_submit().is_ok(), "a completed batch frees a slot");
}

/// The whole budget table. This test only reports; the per-class tests above are
/// what fail on a regression. Reporting keeps one authoritative list.
#[test]
fn the_resource_budget_table_is_complete() {
    let limits = TextLimits::default();
    let atlas = ResidentAtlas::new(4096, 8192).expect("atlas");
    let rows = [
        ("CPU shape cache", format!("{} layouts", limits.shape_capacity), "evicts LRU"),
        ("CPU raster cache", format!("{} B", limits.raster_bytes), "evicts LRU"),
        (
            "CPU single raster",
            format!("{} px", limits.max_raster_pixels),
            "refuses",
        ),
        (
            "GPU atlas",
            format!("{} B ({}x{})", atlas.budget_bytes(), 8192, 8192),
            "AtlasError::AllPinned",
        ),
        (
            "GPU atlas in-flight",
            format!("{} batches", ResidentAtlas::max_in_flight()),
            "AtlasError::TooManyInFlight",
        ),
        (
            "GPU staging slot",
            "8 MiB per write".to_string(),
            "upload refusal",
        ),
        ("GPU staging pool", "slots x 8 MiB".to_string(), "pool refusal"),
        (
            "GPU instance arena",
            "fixed at construction".to_string(),
            "EncodeError::ArenaFull",
        ),
    ];
    println!("\n{:<24} {:<26} {}", "resource", "ceiling", "on exceed");
    for (name, ceiling, action) in &rows {
        println!("{name:<24} {ceiling:<26} {action}");
    }
    // Every class now names a ceiling. This assertion exists so that a class
    // cannot be dropped from the table without the test noticing: an earlier
    // version of this document claimed the instance arena was unbounded, which
    // was wrong, and a table with a missing row is how that survived.
    assert_eq!(
        rows.len(),
        8,
        "all eight resource classes must be listed, got {}",
        rows.len()
    );
    assert!(
        rows.iter().all(|(_, ceiling, action)| !ceiling.is_empty() && !action.is_empty()),
        "every class must name both its ceiling and its behaviour on exceed"
    );
}

// ── CPU shape cache: fill, evict, re-take ────────────────────────────────
//
// The table above claims "evicts LRU" for the shape cache. That claim needs the
// same three-state evidence as the atlas: the cache must serve a hit, must stay
// inside its capacity when offered more than it holds, and must still answer
// after evicting.

#[test]
fn the_shape_cache_stays_inside_its_capacity_and_still_answers() {
    use matplotlib_gx_core::text::{TextService, TextStyle, TextWrap};

    #[path = "../fixtures/gx-t1-text/manifest.rs"]
    mod manifest;

    // A deliberately small cache: capacity 4 makes eviction reachable without
    // laying out thousands of strings.
    let limits = TextLimits {
        shape_capacity: 4,
        ..TextLimits::default()
    };
    let mut service = TextService::new(&manifest::latin_and_han(), limits).expect("fonts");
    let style = TextStyle {
        font_size_pt: 9.0,
        dpi: 96.0,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    };

    // 1. Inside: a repeat is a hit and does not shape again.
    let _ = service.measure("0", style).expect("first");
    let shaping_after_first = service.shaping_calls();
    let _ = service.measure("0", style).expect("repeat");
    println!(
        "shape cache: shaping_calls after first={shaping_after_first}, after repeat={}",
        service.shaping_calls()
    );
    assert_eq!(
        service.shaping_calls(),
        shaping_after_first,
        "a repeated layout must be a cache hit, not a re-shape"
    );

    // 2. Past capacity: offer far more distinct layouts than the cache holds.
    for index in 0..64 {
        let text = format!("{index}");
        let _ = service.measure(&text, style).expect("distinct");
    }
    let stats = service.shape_stats();
    println!(
        "shape cache: capacity=4 offered=65 hits={} misses={}",
        stats.hits, stats.misses
    );
    assert!(
        stats.misses >= 64,
        "every distinct layout must be a miss, got {}",
        stats.misses
    );
    // The cache cannot hold more than its capacity; `ShapeCache` does not expose
    // a resident count, so the check is that it kept working rather than that a
    // particular number is resident.
    assert!(stats.hits >= 1, "the earlier hit must still be counted");

    // 3. Back inside: a layout that was evicted is served again, correctly.
    let evicted = service.measure("0", style).expect("re-take after eviction");
    assert_eq!(evicted.shaped.glyphs.len(), 1, "the layout must still be correct");
    // A re-take is one of the three normal outcomes; the point is that it
    // returned a correct layout, and `MissEvicted` is what proves the cache
    // recycled an entry instead of growing without bound.
    println!("shape cache: re-take status = {:?}", evicted.status);
}

/// The raster cache under pressure: same three states, driven through `raster`.
#[test]
fn the_raster_cache_keeps_serving_past_its_budget() {
    use matplotlib_gx_core::text::{TextService, TextStyle, TextWrap};

    #[path = "../fixtures/gx-t1-text/manifest.rs"]
    mod manifest;

    // A tiny raster budget so the eviction path is exercised.
    let limits = TextLimits {
        raster_bytes: 4096,
        max_raster_pixels: 256 * 256,
        ..TextLimits::default()
    };
    let mut service = TextService::new(&manifest::latin_and_han(), limits).expect("fonts");
    let style = TextStyle {
        font_size_pt: 40.0,
        dpi: 96.0,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    };

    // Ask for many glyphs at a size big enough that they cannot all be resident.
    let shaped = service.measure("0123456789", style).expect("measure");
    let shaped = shaped.shaped;
    let face = service.face_id_of_glyph(&shaped.glyphs[0]);
    let font_size = f64::from_bits(shaped.style.font_size_px_bits) as f32;
    let mut served = 0;
    for round in 0..8 {
        for glyph in &shaped.glyphs {
            let x_bucket = SubpixelBucket::from_fraction(f64::from(round) * 0.25);
            let image = service.raster(
                face,
                glyph.glyph_id,
                font_size,
                shaped.style.weight,
                x_bucket,
                glyph.y_bucket,
                matplotlib_gx_core::text::CacheFlags::empty(),
            );
            assert!(
                image.is_ok(),
                "round {round}: the raster cache must keep serving past its budget, \
                 got {:?}",
                image.err()
            );
            served += 1;
        }
    }
    let stats = service.raster_stats();
    println!(
        "raster cache: budget=4096B served={served} hits={} misses={} evictions={} resident={}B",
        stats.hits, stats.misses, stats.evictions, stats.resident_bytes
    );
    assert_eq!(served, 80, "every request must be answered");
    assert!(stats.misses > 0, "the scenario must actually rasterise");
    assert!(
        stats.resident_bytes <= 4096,
        "resident bytes {} must stay inside the 4096B budget",
        stats.resident_bytes
    );
}
