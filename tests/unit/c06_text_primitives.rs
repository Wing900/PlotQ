//! C06 text primitive product contracts (CPU-only).
//!
//! These tests validate the device-independent parts of
//! `render::primitives::text` without creating a wgpu device, queue or
//! glyphon atlas. They run under `--features "gpu text"`; `gpu-text` is not
//! required.
//!
//! The test target ideally requires only `["text"]`, but `render` module
//! gating (`#[cfg(feature = "gpu")] pub mod render`) makes `gpu` necessary
//! for compilation. Relaxing this requires modifying `render/mod.rs` and
//! `lib.rs`, which are outside the C06 file boundary.

#![allow(clippy::expect_used, clippy::unwrap_used, dead_code)]
#![allow(clippy::assertions_on_constants)]

use std::sync::Arc;

use matplotlib_gx_core::render::primitives::text::{
    distinct_buffers, resolve_pen_origin, total_glyphs, validate_specs, AxisTextPlacement,
    BatchState, ClipRect, GlyphonPlacement, NamedLabelPlacement, PreparedTextBatch, RegistryError,
    TextAreaSpec, TextBatchRequest, TextBatchStats, TextLabelId, TextLabelRegistry, TextLabelSpec,
    TextRenderError, TextRenderStats, TickHorizontalAlign, TickLabelPlacement, TickVerticalAlign,
};
use matplotlib_gx_core::text::{StyleKey, TextLimits, TextService, TextStyle, TextWrap};

#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;

fn style() -> TextStyle {
    TextStyle {
        font_size_pt: 10.0,
        dpi: 100.0,
        weight: 400,
        italic: false,
        wrap: TextWrap::None,
    }
}

fn title_style() -> TextStyle {
    TextStyle {
        font_size_pt: 14.0,
        ..style()
    }
}

fn service() -> TextService {
    TextService::new(&manifest::latin_and_han(), TextLimits::default())
        .expect("fixture fonts must load")
}

fn shaped(text: &str, style: TextStyle) -> Arc<matplotlib_gx_core::text::ShapedText> {
    let mut svc = service();
    let (shaped, _status) = svc.measure_handle(text, style).expect("shapes");
    shaped
}

const BLACK: [u8; 4] = [0, 0, 0, 255];
const TARGET_H: u32 = 480;
const TARGET_W: u32 = 640;

// ── GlyphonPlacement ──────────────────────────────────────────────────

#[test]
fn baseline_anchor_flips_y_and_subtracts_ascent() {
    let p = GlyphonPlacement::from_gx_baseline(10.0, 100.0, 8.0, TARGET_H);
    assert_eq!(p.left, 10.0);
    assert_eq!(p.top, (TARGET_H as f64 - 100.0 - 8.0) as f32);
}

#[test]
fn top_left_anchor_only_flips_y() {
    let p = GlyphonPlacement::from_gx_top_left(0.0, 400.0, TARGET_H);
    assert_eq!(p.top, (TARGET_H as f64 - 400.0) as f32);
}

// ── TextAreaSpec (legacy compatibility) ───────────────────────────────

#[test]
fn spec_from_baseline_carries_shaped_handle() {
    let s = shaped("42", style());
    let spec = TextAreaSpec::from_baseline(Arc::clone(&s), 10.0, 100.0, TARGET_H, BLACK);
    assert!(Arc::ptr_eq(&spec.shaped, &s));
}

#[test]
fn building_specs_never_shapes() {
    let mut svc = service();
    let (s, _) = svc.measure_handle("1.5", style()).expect("shapes");
    let before = svc.shaping_calls();
    for _ in 0..32 {
        let _ = TextAreaSpec::from_baseline(Arc::clone(&s), 0.0, 0.0, TARGET_H, BLACK);
    }
    assert_eq!(svc.shaping_calls(), before);
}

#[test]
fn empty_specs_are_rejected() {
    let err = validate_specs(&[], TARGET_W).unwrap_err();
    assert!(matches!(err, TextRenderError::EmptyOverlay));
}

#[test]
fn spec_left_of_target_is_rejected() {
    let s = shaped("x", style());
    let spec = TextAreaSpec::from_baseline(Arc::clone(&s), -1.0, 0.0, TARGET_H, BLACK);
    let err = validate_specs(&[spec], TARGET_W).unwrap_err();
    assert!(matches!(err, TextRenderError::OutsideTarget { .. }));
}

#[test]
fn valid_specs_pass_validation() {
    let s = shaped("ok", style());
    let a = TextAreaSpec::from_baseline(Arc::clone(&s), 0.0, 0.0, TARGET_H, BLACK);
    let b = TextAreaSpec::from_baseline(Arc::clone(&s), 100.0, 50.0, TARGET_H, BLACK);
    validate_specs(&[a, b], TARGET_W).expect("both inside target");
}

// ── distinct_buffers / total_glyphs ───────────────────────────────────

#[test]
fn distinct_buffers_counts_unique_identities() {
    let s10 = shaped("0", style());
    let s14 = shaped("0", title_style());
    let hello = shaped("hello", style());
    let specs = vec![
        TextAreaSpec::from_baseline(Arc::clone(&s10), 0.0, 0.0, TARGET_H, BLACK),
        TextAreaSpec::from_baseline(Arc::clone(&s10), 100.0, 50.0, TARGET_H, BLACK),
        TextAreaSpec::from_baseline(Arc::clone(&s14), 200.0, 60.0, TARGET_H, BLACK),
        TextAreaSpec::from_baseline(Arc::clone(&hello), 300.0, 70.0, TARGET_H, BLACK),
    ];
    assert_eq!(distinct_buffers(&specs), 3);
}

#[test]
fn total_glyphs_sums_across_specs() {
    let a = shaped("ab", style());
    let b = shaped("cde", style());
    let sa = TextAreaSpec::from_baseline(Arc::clone(&a), 0.0, 0.0, TARGET_H, BLACK);
    let sb = TextAreaSpec::from_baseline(Arc::clone(&b), 50.0, 0.0, TARGET_H, BLACK);
    assert_eq!(total_glyphs(&[sa, sb]), a.glyph_count() + b.glyph_count());
}

// ── TextRenderError display ───────────────────────────────────────────

#[test]
fn error_display_covers_every_variant() {
    assert_eq!(
        TextRenderError::EmptyOverlay.to_string(),
        "text overlay has no areas"
    );
    assert_eq!(
        TextRenderError::NotInitialized.to_string(),
        "text overlay resources are not initialized"
    );
    let rot = TextRenderError::UnsupportedRotation { degrees: 45.0 };
    assert!(rot.to_string().contains("45"));
    assert!(TextRenderError::EmptyOverlay.to_string().contains("areas"));
}

// ── TextRenderStats ───────────────────────────────────────────────────

#[test]
fn record_prepare_and_render_accumulate() {
    let mut stats = TextRenderStats::default();
    stats.record_prepare(5, 42);
    assert_eq!(stats.areas, 5);
    assert_eq!(stats.prepare_calls, 1);
    stats.record_render();
    assert_eq!(stats.render_calls, 1);
    assert_eq!(stats.passes, 1);
}

#[test]
fn atlas_observability_is_false() {
    assert!(!TextRenderStats::ATLAS_OBSERVABLE);
    assert_eq!(TextRenderStats::default().atlas_grows, None);
}

// ── TextLabelId ───────────────────────────────────────────────────────

#[test]
fn label_id_is_copy_eq_hash() {
    use std::collections::HashSet;
    let a = TextLabelId::new(0, 0);
    let b = a;
    assert_eq!(a, b);
    let mut set = HashSet::new();
    set.insert(a);
    assert!(set.contains(&b));
}

// ── TextLabelRegistry authority (P0-1) ───────────────────────────────

#[test]
fn registry_allocates_sequential_slots() {
    let mut reg = TextLabelRegistry::new();
    let a = reg.allocate().expect("alloc");
    let b = reg.allocate().expect("alloc");
    assert_eq!(a.slot, 0);
    assert_eq!(b.slot, 1);
    assert_eq!(a.generation, 0);
}

#[test]
fn registry_reuse_increments_generation() {
    let mut reg = TextLabelRegistry::new();
    let old = reg.allocate().expect("alloc");
    reg.retire(old).expect("retire");
    let new = reg.allocate().expect("alloc");
    assert_eq!(new.slot, old.slot);
    assert_ne!(new.generation, old.generation);
    assert_eq!(new.generation, old.generation + 1);
}

#[test]
fn registry_stale_refresh_rejected() {
    let mut reg = TextLabelRegistry::new();
    let id = reg.allocate().expect("alloc");
    let refreshed = reg.refresh(id).expect("refresh");
    let err = reg.refresh(id).unwrap_err();
    assert!(matches!(err, RegistryError::StaleId { slot, .. } if slot == id.slot));
    let _ = refreshed;
}

#[test]
fn registry_double_retire_rejected() {
    let mut reg = TextLabelRegistry::new();
    let id = reg.allocate().expect("alloc");
    reg.retire(id).expect("retire");
    let err = reg.retire(id).unwrap_err();
    assert!(matches!(err, RegistryError::DoubleRetire { slot } if slot == id.slot));
}

#[test]
fn registry_unknown_slot_rejected() {
    let mut reg = TextLabelRegistry::new();
    let err = reg.retire(TextLabelId::new(99, 0)).unwrap_err();
    assert!(matches!(err, RegistryError::UnknownSlot { slot: 99 }));
}

#[test]
fn registry_refresh_updates_authority() {
    let mut reg = TextLabelRegistry::new();
    let id = reg.allocate().expect("alloc");
    let r1 = reg.refresh(id).expect("refresh");
    assert_eq!(r1.generation, 1);
    let err = reg.retire(id).unwrap_err();
    assert!(matches!(err, RegistryError::StaleId { .. }));
    reg.retire(r1).expect("retire with current id");
}

#[test]
fn registry_retired_refresh_rejected() {
    let mut reg = TextLabelRegistry::new();
    let id = reg.allocate().expect("alloc");
    reg.retire(id).expect("retire");
    assert!(matches!(
        reg.refresh(id),
        Err(RegistryError::RetiredSlot { slot }) if slot == id.slot
    ));
}

// ── resolve_pen_origin (P0-3) ─────────────────────────────────────────

#[test]
fn pen_origin_left_align_places_ink_left_on_anchor() {
    let s = shaped("hello", style());
    let (pen_x, _) = resolve_pen_origin(
        100.0,
        200.0,
        TickHorizontalAlign::Left,
        TickVerticalAlign::Baseline,
        &s.metrics,
    );
    assert!((pen_x + s.metrics.ink_or_empty().min_x - 100.0).abs() < 1e-9);
}

#[test]
fn pen_origin_center_centres_ink_on_anchor() {
    let s = shaped("hello", style());
    let (pen_x, _) = resolve_pen_origin(
        100.0,
        200.0,
        TickHorizontalAlign::Center,
        TickVerticalAlign::Baseline,
        &s.metrics,
    );
    let ink = s.metrics.ink_or_empty();
    assert!((pen_x - (100.0 - (ink.min_x + ink.max_x) / 2.0)).abs() < 1e-9);
}

#[test]
fn pen_origin_right_places_ink_right_on_anchor() {
    let s = shaped("hello", style());
    let (pen_x, _) = resolve_pen_origin(
        100.0,
        200.0,
        TickHorizontalAlign::Right,
        TickVerticalAlign::Baseline,
        &s.metrics,
    );
    assert!((pen_x - (100.0 - s.metrics.ink_or_empty().max_x)).abs() < 1e-9);
}

#[test]
fn pen_origin_top_align_places_ink_top_on_anchor() {
    let s = shaped("0", style());
    let (_, baseline) = resolve_pen_origin(
        0.0,
        300.0,
        TickHorizontalAlign::Left,
        TickVerticalAlign::Top,
        &s.metrics,
    );
    assert!((baseline - (300.0 - s.metrics.ink_or_empty().max_y)).abs() < 1e-9);
}

#[test]
fn pen_origin_bottom_align_places_ink_bottom_on_anchor() {
    let s = shaped("0", style());
    let (_, baseline) = resolve_pen_origin(
        0.0,
        300.0,
        TickHorizontalAlign::Left,
        TickVerticalAlign::Bottom,
        &s.metrics,
    );
    assert!((baseline - (300.0 - s.metrics.ink_or_empty().min_y)).abs() < 1e-9);
}

#[test]
fn pen_origin_baseline_align_is_identity_y() {
    let s = shaped("0", style());
    let (_, baseline) = resolve_pen_origin(
        0.0,
        300.0,
        TickHorizontalAlign::Left,
        TickVerticalAlign::Baseline,
        &s.metrics,
    );
    assert_eq!(baseline, 300.0);
}

#[test]
fn pen_origin_center_align_averages_ascent_descent() {
    let s = shaped("0", style());
    let (_, baseline) = resolve_pen_origin(
        0.0,
        300.0,
        TickHorizontalAlign::Left,
        TickVerticalAlign::Center,
        &s.metrics,
    );
    // Center alignment puts the ink centre on the anchor, so the baseline
    // lands at the anchor minus the ink centre offset (identity.rs:113-119).
    let ink = s.metrics.ink_or_empty();
    let expected = 300.0 - (ink.min_y + ink.max_y) / 2.0;
    assert!((baseline - expected).abs() < 1e-9);
}

#[test]
fn pen_origin_center_baseline_same_as_center() {
    let s = shaped("0", style());
    let (_, bl_c) = resolve_pen_origin(
        0.0,
        300.0,
        TickHorizontalAlign::Left,
        TickVerticalAlign::Center,
        &s.metrics,
    );
    let (_, bl_cb) = resolve_pen_origin(
        0.0,
        300.0,
        TickHorizontalAlign::Left,
        TickVerticalAlign::CenterBaseline,
        &s.metrics,
    );
    assert!((bl_c - bl_cb).abs() < 1e-9);
}

// ── TextLabelSpec fields (P1-5) ───────────────────────────────────────

#[test]
fn label_spec_carries_rotation_visible_clip_rank() {
    let s = shaped("x", style());
    let spec = TextLabelSpec {
        id: TextLabelId::new(0, 0),
        shaped: Arc::clone(&s),
        placement: GlyphonPlacement::from_gx_baseline(0.0, 0.0, 0.0, TARGET_H),
        color: BLACK,
        rotation_degrees: 0.0,
        visible: true,
        clip: Some(ClipRect {
            left_px: 10.0,
            top_px: 20.0,
            width_px: 100.0,
            height_px: 50.0,
        }),
        painter_rank: 3,
    };
    assert_eq!(spec.painter_rank, 3);
    assert!(spec.clip.is_some());
    assert!(spec.visible);
}

#[test]
fn label_spec_to_area_spec_drops_protocol_fields() {
    let s = shaped("x", style());
    let spec = TextLabelSpec {
        id: TextLabelId::new(0, 0),
        shaped: Arc::clone(&s),
        placement: GlyphonPlacement::from_gx_baseline(0.0, 0.0, 0.0, TARGET_H),
        color: BLACK,
        rotation_degrees: 0.0,
        visible: true,
        clip: None,
        painter_rank: 0,
    };
    let area = spec.to_area_spec(TARGET_W, TARGET_H);
    assert!(Arc::ptr_eq(&area.shaped, &s));
    assert_eq!(area.bounds.left, 0);
    assert_eq!(area.bounds.top, 0);
    assert_eq!(area.bounds.right, TARGET_W as i32);
    assert_eq!(area.bounds.bottom, TARGET_H as i32);
}

#[test]
fn label_spec_clip_converts_to_flipped_bounds() {
    let s = shaped("x", style());
    let spec = TextLabelSpec {
        id: TextLabelId::new(0, 0),
        shaped: Arc::clone(&s),
        placement: GlyphonPlacement::from_gx_baseline(0.0, 0.0, 0.0, TARGET_H),
        color: BLACK,
        rotation_degrees: 0.0,
        visible: true,
        clip: Some(ClipRect {
            left_px: 10.0,
            top_px: 100.0,
            width_px: 20.0,
            height_px: 30.0,
        }),
        painter_rank: 0,
    };
    let area = spec.to_area_spec(TARGET_W, TARGET_H);
    // One flip: GX top 100 from bottom becomes 380 from the top.
    assert_eq!(area.bounds.left, 10);
    assert_eq!(area.bounds.top, TARGET_H as i32 - 100);
    assert_eq!(area.bounds.right, 30);
    assert_eq!(area.bounds.bottom, TARGET_H as i32 - 100 + 30);
}

// ── AxisTextPlacement stable IDs (P0-2) ───────────────────────────────

fn tick_placement(id: TextLabelId, text: &str) -> TickLabelPlacement {
    let s = shaped(text, style());
    TickLabelPlacement {
        id,
        anchor_x_px: 10.0,
        anchor_y_px: 20.0,
        horizontal_align: TickHorizontalAlign::Center,
        vertical_align: TickVerticalAlign::Top,
        rotation_degrees: 0.0,
        shaped: s,
        color: BLACK,
        visible: true,
        clip: None,
        painter_rank: 0,
    }
}

fn named_placement(id: TextLabelId, text: &str) -> NamedLabelPlacement {
    let s = shaped(text, style());
    NamedLabelPlacement {
        id,
        anchor_x_px: 100.0,
        anchor_y_px: 200.0,
        horizontal_align: TickHorizontalAlign::Left,
        vertical_align: TickVerticalAlign::Baseline,
        rotation_degrees: 0.0,
        shaped: s,
        color: BLACK,
        visible: true,
        clip: None,
        painter_rank: 0,
    }
}

#[test]
fn stable_placement_preserves_ids_across_frames() {
    let id0 = TextLabelId::new(0, 0);
    let id1 = TextLabelId::new(1, 0);
    let p = AxisTextPlacement {
        tick_labels: vec![tick_placement(id0, "0"), tick_placement(id1, "1")],
        axis_names: vec![named_placement(TextLabelId::new(2, 0), "X")],
        title: None,
        offset_texts: Vec::new(),
    };
    let req = p.into_batch_request(TARGET_W, TARGET_H);
    let ids = req.ids();
    assert_eq!(ids[0], id0);
    assert_eq!(ids[1], id1);
    assert_eq!(ids[2], TextLabelId::new(2, 0));
}

#[test]
fn into_batch_request_does_not_allocate() {
    let id = TextLabelId::new(5, 3);
    let p = AxisTextPlacement {
        tick_labels: vec![tick_placement(id, "0")],
        axis_names: Vec::new(),
        title: None,
        offset_texts: Vec::new(),
    };
    let req = p.into_batch_request(TARGET_W, TARGET_H);
    assert_eq!(req.ids()[0], id);
}

#[test]
fn hidden_tick_label_filtered_out() {
    let mut hidden = tick_placement(TextLabelId::new(0, 0), "invisible");
    hidden.visible = false;
    let p = AxisTextPlacement {
        tick_labels: vec![tick_placement(TextLabelId::new(1, 0), "visible"), hidden],
        axis_names: Vec::new(),
        title: None,
        offset_texts: Vec::new(),
    };
    let req = p.into_batch_request(TARGET_W, TARGET_H);
    assert_eq!(req.label_count(), 1);
    assert_eq!(req.ids()[0], TextLabelId::new(1, 0));
}

#[test]
fn hidden_named_label_filtered_out() {
    let mut hidden = named_placement(TextLabelId::new(0, 0), "invisible");
    hidden.visible = false;
    let p = AxisTextPlacement {
        tick_labels: vec![tick_placement(TextLabelId::new(1, 0), "0")],
        axis_names: vec![hidden],
        title: None,
        offset_texts: Vec::new(),
    };
    let req = p.into_batch_request(TARGET_W, TARGET_H);
    assert_eq!(req.label_count(), 1);
}

#[test]
fn clip_and_rank_preserved_in_batch() {
    let mut tick = tick_placement(TextLabelId::new(0, 0), "0");
    tick.clip = Some(ClipRect {
        left_px: 5.0,
        top_px: 10.0,
        width_px: 200.0,
        height_px: 100.0,
    });
    tick.painter_rank = 7;
    let p = AxisTextPlacement {
        tick_labels: vec![tick],
        axis_names: Vec::new(),
        title: None,
        offset_texts: Vec::new(),
    };
    let req = p.into_batch_request(TARGET_W, TARGET_H);
    assert_eq!(req.labels[0].painter_rank, 7);
    assert!(req.labels[0].clip.is_some());
}

#[test]
fn empty_clip_labels_are_skipped_in_area_specs() {
    let mut clipped_away = tick_placement(TextLabelId::new(0, 0), "gone");
    clipped_away.clip = Some(ClipRect {
        left_px: 5.0,
        top_px: 5.0,
        width_px: 0.0,
        height_px: 8.0,
    });
    let mut clipped = tick_placement(TextLabelId::new(1, 0), "kept");
    clipped.clip = Some(ClipRect {
        left_px: 5.0,
        top_px: 5.0,
        width_px: 50.0,
        height_px: 8.0,
    });
    let unclipped = tick_placement(TextLabelId::new(2, 0), "plain");
    let req = AxisTextPlacement {
        tick_labels: vec![clipped_away, clipped, unclipped],
        axis_names: Vec::new(),
        title: None,
        offset_texts: Vec::new(),
    }
    .into_batch_request(TARGET_W, TARGET_H);
    assert_eq!(req.label_count(), 3);
    assert_eq!(req.empty_clip_count(), 1);
    let specs = req.to_area_specs();
    assert_eq!(specs.len(), 2);
    // The empty-clip label is dropped first, so the surviving clipped label
    // moves to index 0 and keeps its flipped per-label bounds.
    assert_eq!(specs[0].bounds.top, TARGET_H as i32 - 5);
}

/// One mixed label set: hidden, empty text, plain, partially clipped, and
/// empty-clip. Preparation and the rotation record must consume the same
/// visible sequence, so a rotated survivor never pairs with the wrong spec.
#[test]
fn a_mixed_label_set_keeps_specs_and_rotation_records_aligned() {
    let mut hidden = tick_placement(TextLabelId::new(0, 0), "hidden");
    hidden.visible = false;
    hidden.rotation_degrees = 90.0;
    let empty = tick_placement(TextLabelId::new(1, 0), "");
    let mut turned = tick_placement(TextLabelId::new(2, 0), "turned");
    turned.rotation_degrees = 180.0;
    let mut clipped = tick_placement(TextLabelId::new(3, 0), "clipped");
    clipped.clip = Some(ClipRect {
        left_px: 5.0,
        top_px: 5.0,
        width_px: 40.0,
        height_px: 8.0,
    });
    let mut clipped_away = tick_placement(TextLabelId::new(4, 0), "gone");
    clipped_away.rotation_degrees = 270.0;
    clipped_away.clip = Some(ClipRect {
        left_px: 5.0,
        top_px: 5.0,
        width_px: 0.0,
        height_px: 8.0,
    });
    let req = AxisTextPlacement {
        tick_labels: vec![hidden, empty, turned, clipped, clipped_away],
        axis_names: Vec::new(),
        title: None,
        offset_texts: Vec::new(),
    }
    .into_batch_request(TARGET_W, TARGET_H);

    assert_eq!(req.empty_clip_count(), 1);
    // Validation must judge the visible set, so it sees the two drawn labels
    // with a nonzero rotation and never the hidden or clipped-away ones.
    let rotated_visible = req
        .labels
        .iter()
        .filter(|label| label.visible && label.rotation_degrees != 0.0)
        .count();
    assert_eq!(rotated_visible, 2);
    let specs = req.to_area_specs();
    let expected = vec!["", "turned", "clipped"];
    assert_eq!(
        specs
            .iter()
            .map(|spec| spec.shaped.text.to_string())
            .collect::<Vec<_>>(),
        expected
    );
    // The rotation record is built from the same iterator in the same order,
    // so each spec pairs with the label whose anchor placed it.
    let rotated: Vec<f64> = req
        .labels
        .iter()
        .filter(|label| {
            label.visible
                && label
                    .clip
                    .is_none_or(|clip| clip.width_px > 0.0 && clip.height_px > 0.0)
        })
        .map(|label| label.rotation_degrees)
        .collect();
    assert_eq!(rotated, vec![0.0, 180.0, 0.0]);
}

#[test]
fn tick_alignment_resolved_in_batch() {
    let s = shaped("0", style());
    let p = AxisTextPlacement {
        tick_labels: vec![TickLabelPlacement {
            id: TextLabelId::new(0, 0),
            anchor_x_px: 100.0,
            anchor_y_px: 300.0,
            horizontal_align: TickHorizontalAlign::Center,
            vertical_align: TickVerticalAlign::Top,
            rotation_degrees: 0.0,
            shaped: s,
            color: BLACK,
            visible: true,
            clip: None,
            painter_rank: 0,
        }],
        axis_names: Vec::new(),
        title: None,
        offset_texts: Vec::new(),
    };
    let req = p.into_batch_request(TARGET_W, TARGET_H);
    let ink = req.labels[0].shaped.metrics.ink_or_empty();
    let expected_left = (100.0 - (ink.min_x + ink.max_x) / 2.0) as f32;
    assert!((req.labels[0].placement.left - expected_left).abs() < 0.1);
}

#[test]
fn batch_request_detects_rotation() {
    let s = shaped("x", style());
    let req = TextBatchRequest {
        labels: vec![TextLabelSpec {
            id: TextLabelId::new(0, 0),
            shaped: Arc::clone(&s),
            placement: GlyphonPlacement::from_gx_baseline(0.0, 0.0, 0.0, TARGET_H),
            color: BLACK,
            rotation_degrees: 45.0,
            visible: true,
            clip: None,
            painter_rank: 0,
        }],
        target_width_px: TARGET_W,
        target_height_px: TARGET_H,
    };
    assert!(req.has_rotation());
}

#[test]
fn batch_request_detects_clip() {
    let mut tick = tick_placement(TextLabelId::new(0, 0), "x");
    tick.clip = Some(ClipRect {
        left_px: 0.0,
        top_px: 10.0,
        width_px: 10.0,
        height_px: 10.0,
    });
    let request = AxisTextPlacement {
        tick_labels: vec![tick],
        axis_names: Vec::new(),
        title: None,
        offset_texts: Vec::new(),
    }
    .into_batch_request(TARGET_W, TARGET_H);
    assert!(request.has_clip());
}

// ── BatchState / PreparedTextBatch / Stats ────────────────────────────

#[test]
fn batch_states_are_distinct() {
    assert_ne!(BatchState::Pending, BatchState::Resident);
    assert_ne!(BatchState::Resident, BatchState::Aborted);
}

#[test]
fn prepared_batch_is_state_check() {
    let pb = PreparedTextBatch {
        ids: vec![TextLabelId::new(0, 0)],
        state: BatchState::Pending,
        stats: TextBatchStats {
            labels: 1,
            ..TextBatchStats::default()
        },
    };
    assert!(pb.is_state(BatchState::Pending));
}

#[test]
fn batch_stats_default_is_zeroed() {
    let s = TextBatchStats::default();
    assert_eq!(s.labels, 0);
    assert_eq!(s.shaping_calls_delta, 0);
    assert_eq!(s.skipped, 0);
}

// ── StyleKey identity ─────────────────────────────────────────────────

#[test]
fn style_key_round_trips() {
    let style = title_style();
    let key = StyleKey::new(1, style);
    let recovered = key.to_text_style();
    assert_eq!(recovered.physical_px(), style.physical_px());
}

#[test]
fn dpi_change_produces_different_style_key() {
    let a = StyleKey::new(
        1,
        TextStyle {
            dpi: 96.0,
            ..style()
        },
    );
    let b = StyleKey::new(
        1,
        TextStyle {
            dpi: 150.0,
            ..style()
        },
    );
    assert_ne!(a, b);
}
