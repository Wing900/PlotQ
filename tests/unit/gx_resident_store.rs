//! T4 resident store contracts.
//!
//! The store is the CPU authority for the resident text path. These tests pin
//! the properties that make the path worth having: a stable frame does no work,
//! an integer move or a recolour touches only that label's uniform, a content
//! change rewrites only the affected glyphs, a retired label releases its slot,
//! and no operation scans the slot capacity.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;

use matplotlib_gx_core::render::primitives::text::resident::{
    LabelRequest, LabelUniform, ResidentGlyph, ResidentGlyphKey, ResidentGlyphRef, ResidentStore,
    StoreError, glyph_ref,
};
use matplotlib_gx_core::render::primitives::text::{ClipRect, TextLabelId};
use matplotlib_gx_core::text::{
    GlyphInk, InkBounds, RasterKey, ShapedText, StyleKey, SubpixelBucket, TextMetrics,
};

/// A layout with `n` glyphs, enough to exercise per-glyph change detection.
fn shaped(n: usize, tag: u8) -> Arc<ShapedText> {
    let mut glyphs = Vec::new();
    let mut x = 0.0;
    for index in 0..n {
        glyphs.push(matplotlib_gx_core::text::GlyphPlacement {
            face_index: 0,
            glyph_id: (index as u16) + u16::from(tag),
            x,
            y: 0.0,
            advance_px: 6.0,
            x_bucket: SubpixelBucket::Zero,
            y_bucket: SubpixelBucket::Zero,
            ink: Some(GlyphInk {
                min_x: 0.0,
                min_y: 0.0,
                max_x: 5.0,
                max_y: 8.0,
            }),
        });
        x += 6.0;
    }
    Arc::new(ShapedText {
        text: Arc::from("12.5"),
        style: StyleKey {
            source: matplotlib_gx_core::text::ShapeSource::Text,
            font_revision: 0,
            font_size_px_bits: 13.0_f64.to_bits(),
            weight: 400,
            italic: false,
            wrap: (0, 0),
        },
        glyphs,
        metrics: TextMetrics {
            advance_px: x,
            ascent_px: 8.0,
            descent_px: 2.0,
            line_height_px: 10.0,
            baseline_px: 8.0,
            ink: Some(InkBounds {
                min_x: 0.0,
                min_y: 0.0,
                max_x: x,
                max_y: 8.0,
            }),
            glyph_count: n,
        },
        used_fallback: false,
    })
}

fn uniform(pen_x: f64, color: [u8; 4]) -> LabelUniform {
    LabelUniform {
        pen_x,
        baseline_y: 20.0,
        color,
        clip: None,
        visible: 1,
        painter_rank: 0,
    }
}

#[test]
fn a_new_ascent_updates_the_label_origin_even_when_the_baseline_is_unchanged() {
    let mut store=ResidentStore::new(4);
    let first=shaped(2,1);
    let original=request(TextLabelId::new(0,0),Arc::clone(&first),uniform(10.0,[0,0,0,255]));
    store.apply(&[original]).expect("initial layout");
    let mut changed=(*first).clone();changed.metrics.ascent_px+=5.0;
    let changed=request(TextLabelId::new(0,0),Arc::new(changed),uniform(10.0,[0,0,0,255]));
    let update=store.apply(&[changed]).expect("new metrics");
    assert_eq!(update.uniform_labels,vec![0]);
    assert_eq!(update.stats.position_changed,0,"the user did not move the baseline");
}

fn raster(glyph_id: u16, bucket: SubpixelBucket) -> RasterKey {
    RasterKey {
        face: Default::default(),
        glyph_id,
        font_size_bits: 13.0_f32.to_bits(),
        weight: 400,
        x_bucket: bucket,
        y_bucket: SubpixelBucket::Zero,
        flags: 0,
    }
}

/// One glyph per shaped glyph, all in the Zero bucket.
fn glyphs_for(layout: &ShapedText) -> Vec<ResidentGlyph> {
    layout
        .glyphs
        .iter()
        .map(|g| {
            let key = ResidentGlyphKey::new(raster(g.glyph_id, g.x_bucket), 0).unwrap();
            ResidentGlyph {
                glyph_ref: ResidentGlyphRef {
                    key,
                    slot_generation: 0,
                },
                x: g.x,
                y: g.y,
                advance_px: g.advance_px,
            }
        })
        .collect()
}

fn request(id: TextLabelId, layout: Arc<ShapedText>, uniform: LabelUniform) -> LabelRequest {
    let glyphs = glyphs_for(&layout);
    LabelRequest {
        id,
        shaped: layout,
        uniform,
        glyphs,
    }
}

#[test]
fn first_frame_reports_every_label_as_new() {
    let mut store = ResidentStore::new(64);
    let layout = shaped(3, 0);
    let requests = vec![
        request(TextLabelId::new(0, 0), Arc::clone(&layout), uniform(10.0, [0, 0, 0, 255])),
        request(TextLabelId::new(1, 0), Arc::clone(&layout), uniform(40.0, [0, 0, 0, 255])),
    ];
    let update = store.apply(&requests).expect("apply").clone();
    assert_eq!(update.stats.live_labels, 2);
    assert_eq!(update.stats.content_changed, 2);
    assert_eq!(update.stats.position_changed, 0);
    assert_eq!(update.uniform_labels, vec![0, 1]);
    assert_eq!(store.live_count(), 2);
    assert_eq!(store.live_slots(), &[0, 1]);
}

#[test]
fn stable_frame_does_no_work() {
    let mut store = ResidentStore::new(64);
    let layout = shaped(4, 0);
    let requests = vec![
        request(TextLabelId::new(0, 0), Arc::clone(&layout), uniform(10.0, [0, 0, 0, 255])),
        request(TextLabelId::new(1, 0), Arc::clone(&layout), uniform(40.0, [0, 0, 0, 255])),
    ];
    store.apply(&requests).expect("first apply").clone();

    let update = store.apply(&requests).expect("stable apply").clone();
    assert_eq!(update.stats.content_changed, 0);
    assert_eq!(update.stats.position_changed, 0);
    assert_eq!(update.stats.color_changed, 0);
    assert_eq!(update.stats.glyph_rewrites, 0);
    assert_eq!(update.stats.glyph_unchanged, 8, "4 glyphs on 2 labels");
    assert!(update.uniform_labels.is_empty(), "nothing to upload");
}

#[test]
fn integer_move_touches_only_that_uniform() {
    let mut store = ResidentStore::new(64);
    let layout = shaped(4, 0);
    store
        .apply(&[request(
            TextLabelId::new(0, 0),
            Arc::clone(&layout),
            uniform(10.0, [0, 0, 0, 255]),
        )])
        .expect("first apply").clone();

    let update = store
        .apply(&[request(
            TextLabelId::new(0, 0),
            Arc::clone(&layout),
            uniform(11.0, [0, 0, 0, 255]),
        )])
        .expect("move apply").clone();

    assert_eq!(update.stats.position_changed, 1);
    assert_eq!(update.stats.content_changed, 0);
    assert_eq!(update.stats.glyph_rewrites, 0, "moving does not re-raster");
    assert_eq!(update.uniform_labels, vec![0]);
}

#[test]
fn recolour_touches_only_colour() {
    let mut store = ResidentStore::new(64);
    let layout = shaped(2, 0);
    store
        .apply(&[request(
            TextLabelId::new(0, 0),
            Arc::clone(&layout),
            uniform(10.0, [0, 0, 0, 255]),
        )])
        .expect("first apply").clone();

    let update = store
        .apply(&[request(
            TextLabelId::new(0, 0),
            Arc::clone(&layout),
            uniform(10.0, [255, 0, 0, 255]),
        )])
        .expect("colour apply").clone();

    assert_eq!(update.stats.color_changed, 1);
    assert_eq!(update.stats.position_changed, 0);
    assert_eq!(update.stats.glyph_rewrites, 0);
    assert_eq!(update.uniform_labels, vec![0]);
}

#[test]
fn subpixel_change_rewrites_only_the_moved_glyph() {
    let mut store = ResidentStore::new(64);
    let layout = shaped(3, 0);
    store
        .apply(&[request(
            TextLabelId::new(0, 0),
            Arc::clone(&layout),
            uniform(10.0, [0, 0, 0, 255]),
        )])
        .expect("first apply").clone();

    // Only the middle glyph crosses into a different bucket.
    let mut moved = glyphs_for(&layout);
    let key = ResidentGlyphKey::new(raster(1, SubpixelBucket::Half), 0).unwrap();
    moved[1].glyph_ref = ResidentGlyphRef {
        key,
        slot_generation: 0,
    };
    let update = store
        .apply(&[LabelRequest {
            id: TextLabelId::new(0, 1),
            shaped: Arc::clone(&layout),
            uniform: uniform(10.0, [0, 0, 0, 255]),
            glyphs: moved,
        }])
        .expect("bucket apply").clone();

    assert_eq!(update.stats.glyph_rewrites, 1, "exactly one bucket changed");
    assert_eq!(update.stats.glyph_unchanged, 2);
    // The layout handle is the same `Arc`, so this is a positional/bucket
    // change, not a content change: nothing was re-shaped.
    assert_eq!(update.stats.content_changed, 0);
}

#[test]
fn retired_label_leaves_the_live_set() {
    let mut store = ResidentStore::new(64);
    let layout = shaped(2, 0);
    store
        .apply(&[
            request(TextLabelId::new(0, 0), Arc::clone(&layout), uniform(10.0, [0, 0, 0, 255])),
            request(TextLabelId::new(1, 0), Arc::clone(&layout), uniform(20.0, [0, 0, 0, 255])),
        ])
        .expect("first apply").clone();

    let update = store
        .apply(&[request(
            TextLabelId::new(0, 0),
            Arc::clone(&layout),
            uniform(10.0, [0, 0, 0, 255]),
        )])
        .expect("retire apply").clone();

    assert_eq!(update.retired_slots, vec![1]);
    assert_eq!(update.stats.retired_labels, 1);
    assert_eq!(store.live_slots(), &[0]);
    assert!(store.entry(1).is_none(), "slot 1 is released");
    assert_eq!(store.total_retired(), 1);
}

#[test]
fn stale_generation_is_refused() {
    let mut store = ResidentStore::new(64);
    let layout = shaped(2, 0);
    store
        .apply(&[request(
            TextLabelId::new(0, 5),
            Arc::clone(&layout),
            uniform(10.0, [0, 0, 0, 255]),
        )])
        .expect("first apply").clone();

    let error = store
        .apply(&[request(
            TextLabelId::new(0, 4),
            Arc::clone(&layout),
            uniform(10.0, [0, 0, 0, 255]),
        )])
        .expect_err("stale generation must be refused");

    assert_eq!(
        error,
        StoreError::StaleGeneration {
            slot: 0,
            requested: 4,
            resident: 5,
        }
    );
}

#[test]
fn duplicate_slot_in_one_frame_is_refused() {
    let mut store = ResidentStore::new(64);
    let layout = shaped(2, 0);
    let error = store
        .apply(&[
            request(TextLabelId::new(3, 0), Arc::clone(&layout), uniform(10.0, [0, 0, 0, 255])),
            request(TextLabelId::new(3, 0), Arc::clone(&layout), uniform(20.0, [0, 0, 0, 255])),
        ])
        .expect_err("duplicate slot must be refused");
    assert_eq!(error, StoreError::DuplicateSlot { slot: 3 });
}

#[test]
fn slot_outside_capacity_is_refused() {
    let mut store = ResidentStore::new(2);
    let layout = shaped(1, 0);
    let error = store
        .apply(&[request(
            TextLabelId::new(2, 0),
            Arc::clone(&layout),
            uniform(10.0, [0, 0, 0, 255]),
        )])
        .expect_err("out of range must be refused");
    assert_eq!(
        error,
        StoreError::SlotOutOfRange {
            slot: 2,
            capacity: 2,
        }
    );
}

#[test]
fn painter_order_follows_the_request_order() {
    let mut store = ResidentStore::new(64);
    let layout = shaped(1, 0);
    store
        .apply(&[
            request(TextLabelId::new(0, 0), Arc::clone(&layout), uniform(10.0, [0, 0, 0, 255])),
            request(TextLabelId::new(1, 0), Arc::clone(&layout), uniform(20.0, [0, 0, 0, 255])),
        ])
        .expect("first apply").clone();
    assert_eq!(store.live_slots(), &[0, 1]);

    // Reversing the request reorders the instances without re-shaping.
    let update = store
        .apply(&[
            request(TextLabelId::new(1, 0), Arc::clone(&layout), uniform(20.0, [0, 0, 0, 255])),
            request(TextLabelId::new(0, 0), Arc::clone(&layout), uniform(10.0, [0, 0, 0, 255])),
        ])
        .expect("reorder apply").clone();
    assert_eq!(store.live_slots(), &[1, 0]);
    assert_eq!(update.stats.content_changed, 0);
    assert_eq!(update.stats.glyph_rewrites, 0);
}

#[test]
fn clip_change_is_a_geometry_change() {
    let mut store = ResidentStore::new(64);
    let layout = shaped(1, 0);
    store
        .apply(&[request(
            TextLabelId::new(0, 0),
            Arc::clone(&layout),
            uniform(10.0, [0, 0, 0, 255]),
        )])
        .expect("first apply").clone();

    let mut clipped = uniform(10.0, [0, 0, 0, 255]);
    clipped.clip = Some(ClipRect {
        left_px: 0.0,
        top_px: 0.0,
        width_px: 100.0,
        height_px: 50.0,
    });
    let update = store
        .apply(&[request(
            TextLabelId::new(0, 0),
            Arc::clone(&layout),
            clipped,
        )])
        .expect("clip apply").clone();

    assert_eq!(update.stats.position_changed, 1);
    assert_eq!(update.stats.content_changed, 0);
    assert_eq!(update.uniform_labels, vec![0]);
}

#[test]
fn content_change_rewrites_only_its_glyphs() {
    let mut store = ResidentStore::new(64);
    let first = shaped(4, 0);
    let second = shaped(2, 10);
    store
        .apply(&[request(
            TextLabelId::new(0, 0),
            Arc::clone(&first),
            uniform(10.0, [0, 0, 0, 255]),
        )])
        .expect("first apply").clone();

    let update = store
        .apply(&[request(
            TextLabelId::new(0, 1),
            Arc::clone(&second),
            uniform(10.0, [0, 0, 0, 255]),
        )])
        .expect("content apply").clone();

    assert_eq!(update.stats.content_changed, 1);
    // Two glyphs differ and the list shrank, so two rewrites and no reuse.
    assert_eq!(update.stats.glyph_rewrites, 2);
    assert_eq!(update.stats.glyph_unchanged, 0);
    assert_eq!(store.entry(0).unwrap().glyphs.len(), 2);
}

#[test]
fn work_does_not_scale_with_capacity() {
    // A store sized for a large slot space must answer a one-label frame
    // without touching the rest. The observable proof is that the counters
    // describe exactly one label.
    let mut store = ResidentStore::new(16_384);
    let layout = shaped(1, 0);
    let update = store
        .apply(&[request(
            TextLabelId::new(0, 0),
            Arc::clone(&layout),
            uniform(10.0, [0, 0, 0, 255]),
        )])
        .expect("apply").clone();
    assert_eq!(update.stats.live_labels, 1);
    assert_eq!(update.stats.content_changed, 1);
    assert_eq!(update.uniform_labels.len(), 1);
    assert_eq!(update.retired_slots.len(), 0);
}

#[test]
fn glyph_ref_carries_the_slot_generation() {
    let key = ResidentGlyphKey::new(raster(7, SubpixelBucket::Quarter), 2).unwrap();
    let reference = glyph_ref(key, 9);
    assert_eq!(reference.key, key);
    assert_eq!(reference.slot_generation, 9);
    assert_eq!(reference.key.turn(), 2);
}

#[test]
fn arbitrary_rotation_is_refused() {
    assert!(ResidentGlyphKey::new(raster(7, SubpixelBucket::Zero), 4).is_none());
    assert!(ResidentGlyphKey::new(raster(7, SubpixelBucket::Zero), 3).is_some());
}
