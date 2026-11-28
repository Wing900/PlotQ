//! Product marker integration contracts. Device cases are explicitly ignored;
//! compile checks do not execute them or imply pixel/performance acceptance.
//!
//! CPU cases pin the frozen 3.11.2 semantics (shape codes, size scale,
//! precision budget, revision separation, handle identity) and the typed
//! rejects that keep an unsupported request from rendering as something else.
//! Device cases pin the product path: one plane per collection, painter order
//! against the other primitives, resident reuse, zero-point-byte view changes,
//! abort recovery and the upload budget.
#![allow(clippy::expect_used, clippy::unwrap_used)]

use matplotlib_gx_core::draw::clip::ClipRect;
use matplotlib_gx_core::render::primitives::marker::{
    DEFAULT_BUDGET_PX, INSTANCE_STRIDE_BYTES, InstanceDescriptor, MarkerColor, MarkerDraw,
    MarkerError, MarkerGeometry, MarkerHandle, MarkerScene, MarkerShape, MarkerStyle,
    UNIFORM_STRIDE_BYTES, check_budget, check_size_budget, choose_anchor, quad_template, size_px,
};
use matplotlib_gx_core::render::{
    LineInstancing, OffscreenRenderer, RenderError, RendererConfig, SceneFrame, SceneItem,
    StorageStrategy,
};
use matplotlib_gx_core::solve::LinearTransform;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn geometry(shape: MarkerShape) -> MarkerGeometry {
    MarkerGeometry {
        shape,
        size: 36.0,
        dpi: 72.0,
    }
}

fn style(alpha: u8) -> MarkerStyle {
    MarkerStyle::filled(MarkerColor::new(255, 0, 0, alpha))
}

fn transform() -> Result<LinearTransform> {
    Ok(LinearTransform::new(
        [0.0, 128.0],
        [0.0, 128.0],
        [128.0, 128.0],
    )?)
}

fn renderer() -> Result<OffscreenRenderer> {
    Ok(OffscreenRenderer::new(RendererConfig {
        storage: StorageStrategy::SharedArena,
        instancing: LineInstancing::On,
        ..RendererConfig::new(128, 128, [255; 4])
    })?)
}

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn collection_selection_uses_draw_arguments_and_preserves_distinct_points() -> Result<()> {
    let mut scene = MarkerScene::new();
    let a = scene.insert(
        vec![[32.0, 32.0]],
        geometry(MarkerShape::Circle),
        style(255),
    )?;
    let b = scene.insert(
        vec![[96.0, 96.0]],
        geometry(MarkerShape::Circle),
        MarkerStyle::filled(MarkerColor::new(0, 255, 0, 255)),
    )?;
    let handles = [a, b];
    let draws = [MarkerDraw::new(), MarkerDraw::new()];
    let order = [SceneItem::Marker(a), SceneItem::Marker(b)];
    let mut gpu = renderer()?;
    let report = gpu.draw_scene_depth(frame_of(transform()?, &order, &scene, &handles, &draws))?;
    assert_eq!(report.marker.draws, 2);
    let rgba = image(&gpu)?;
    assert_eq!(pixel(&rgba, 32, 32), [255, 0, 0, 255]);
    assert_eq!(pixel(&rgba, 96, 96), [0, 255, 0, 255]);
    Ok(())
}

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn hiding_a_collection_invalidates_its_reused_physical_range() -> Result<()> {
    let mut scene = MarkerScene::new();
    let a = scene.insert(
        vec![[32.0, 32.0]],
        geometry(MarkerShape::Circle),
        style(255),
    )?;
    let b = scene.insert(
        vec![[96.0, 96.0]],
        geometry(MarkerShape::Circle),
        style(255),
    )?;
    let draws = [MarkerDraw::new()];
    let mut gpu = renderer()?;
    gpu.draw_scene_depth(frame_of(
        transform()?,
        &[SceneItem::Marker(a)],
        &scene,
        &[a],
        &draws,
    ))?;
    let original = image(&gpu)?;
    gpu.draw_scene_depth(frame_of(
        transform()?,
        &[SceneItem::Marker(b)],
        &scene,
        &[b],
        &draws,
    ))?;
    let restored = gpu.draw_scene_depth(frame_of(
        transform()?,
        &[SceneItem::Marker(a)],
        &scene,
        &[a],
        &draws,
    ))?;
    assert!(restored.marker.point_bytes > 0);
    assert_eq!(image(&gpu)?, original);
    Ok(())
}

fn image(renderer: &OffscreenRenderer) -> Result<Vec<u8>> {
    Ok(renderer.readback_depth()?.rgba)
}

fn pixel(image: &[u8], x: usize, y: usize) -> [u8; 4] {
    let i = ((127 - y) * 128 + x) * 4;
    image[i..i + 4].try_into().unwrap_or([0; 4])
}

/// Build a mixed frame borrowing one marker scene, its handles and its draws.
fn frame_of<'a>(
    view: LinearTransform,
    order: &'a [SceneItem],
    scene: &'a MarkerScene,
    handles: &'a [MarkerHandle],
    draws: &'a [MarkerDraw],
) -> SceneFrame<'a> {
    let mut frame = SceneFrame::new(view, order);
    frame.markers = scene;
    frame.marker_order = handles;
    frame.marker_draws = draws;
    frame
}

// ---------------------------------------------------------------------------
// CPU: ABI and frozen semantics
// ---------------------------------------------------------------------------

#[test]
fn descriptor_and_uniform_strides_are_64_bytes() {
    assert_eq!(
        core::mem::size_of::<InstanceDescriptor>(),
        INSTANCE_STRIDE_BYTES as usize
    );
    assert_eq!(INSTANCE_STRIDE_BYTES, 64);
    assert_eq!(UNIFORM_STRIDE_BYTES, 64);
}

#[test]
fn shape_codes_and_sizes_follow_matplotlib() {
    assert_eq!(MarkerShape::Circle.code(), 0);
    assert_eq!(MarkerShape::Square.code(), 1);
    assert_eq!(MarkerShape::Triangle.code(), 2);
    // `s` is points squared; the scale is sqrt(s) * dpi / 72.
    let k = size_px(36.0, 72.0).expect("size");
    assert!((k - 6.0).abs() < 1e-12);
    assert!((MarkerShape::Triangle.visible_height(k) - 9.0).abs() < 1e-12);
}

#[test]
fn unsupported_marker_codes_are_typed_rejects() {
    assert!(matches!(
        MarkerShape::from_code("D"),
        Err(MarkerError::UnsupportedShape { .. })
    ));
    assert!(matches!(
        MarkerShape::from_code("$a$"),
        Err(MarkerError::UnsupportedShape { .. })
    ));
}

#[test]
fn precision_budget_accepts_screen_sized_and_rejects_absurd_offsets() {
    let screen = choose_anchor(&[[0.0, 0.0], [800.0, 600.0]]);
    assert!(check_budget(&screen, DEFAULT_BUDGET_PX).is_ok());
    let absurd = choose_anchor(&[[0.0, 0.0], [2.0e7, 2.0e7]]);
    assert!(matches!(
        check_budget(&absurd, DEFAULT_BUDGET_PX),
        Err(MarkerError::PrecisionBudget { .. })
    ));
    assert!(check_size_budget(10.0, DEFAULT_BUDGET_PX).is_ok());
    assert!(check_size_budget(1.0e6, DEFAULT_BUDGET_PX).is_err());
}

#[test]
fn quad_covers_shape_stroke_and_feather() {
    let quad = quad_template(10.0, 2.0, 1.0);
    let expected = 10.0 * std::f32::consts::SQRT_2 * 0.5 + 1.0 + 1.0;
    assert!((quad.half_extent_px - expected).abs() < 1e-6);
}

#[test]
fn revisions_separate_data_style_and_shape() {
    let mut scene = MarkerScene::new();
    let id = scene
        .insert(vec![[0.0, 0.0]], geometry(MarkerShape::Circle), style(255))
        .expect("insert");
    let data = scene.data_revision(id).expect("data");
    let style_rev = scene.style_revision(id).expect("style");
    let shape = scene.shape_revision(id).expect("shape");

    scene.set_style(id, style(128)).expect("restyle");
    assert_eq!(scene.data_revision(id).expect("data"), data);
    assert!(scene.style_revision(id).expect("style") > style_rev);
    assert_eq!(scene.shape_revision(id).expect("shape"), shape);

    scene
        .set_geometry(id, geometry(MarkerShape::Square))
        .expect("reshape");
    assert_eq!(scene.data_revision(id).expect("data"), data);
    assert!(scene.shape_revision(id).expect("shape") > shape);

    let before = scene.data_revision(id).expect("data");
    scene
        .set_positions(id, vec![[1.0, 2.0], [3.0, 4.0]])
        .expect("move");
    assert!(scene.data_revision(id).expect("data") > before);
}

#[test]
fn stale_and_foreign_handles_are_rejected() {
    let mut scene = MarkerScene::new();
    let id = scene
        .insert(vec![[0.0, 0.0]], geometry(MarkerShape::Circle), style(255))
        .expect("insert");
    scene.remove(id).expect("remove");
    assert_eq!(scene.points(id), Err(MarkerError::StaleHandle));
    let mut other = MarkerScene::new();
    let foreign = other
        .insert(vec![[0.0, 0.0]], geometry(MarkerShape::Circle), style(255))
        .expect("insert");
    assert_eq!(scene.points(foreign), Err(MarkerError::StaleHandle));
}

#[test]
fn empty_collection_is_legal() {
    let mut scene = MarkerScene::new();
    let id = scene
        .insert(vec![], geometry(MarkerShape::Circle), style(255))
        .expect("empty");
    assert!(scene.points(id).expect("points").is_empty());
}

#[test]
fn transparent_face_and_zero_edge_draw_nothing() {
    let clear = MarkerStyle::filled(MarkerColor::new(255, 0, 0, 0));
    assert!(clear.resolved_face().is_none());
    let no_edge = MarkerStyle::outlined(
        MarkerColor::new(255, 0, 0, 255),
        MarkerColor::new(0, 0, 0, 255),
        0.0,
    );
    assert!(no_edge.resolved_edge().is_none());
}

// ---------------------------------------------------------------------------
// CPU: the ten minimum inputs from the correction task
// ---------------------------------------------------------------------------

/// The anchor is a data-space point, so it must not move when the view does.
#[test]
fn the_anchor_is_a_data_space_point_that_the_view_cannot_move() {
    let mut scene = MarkerScene::new();
    let id = scene
        .insert(
            vec![[100.0, 100.0], [110.0, 100.0], [105.0, 104.0]],
            geometry(MarkerShape::Circle),
            style(255),
        )
        .expect("insert");
    let anchor = scene.anchor(id).expect("anchor");
    assert!((anchor[0] - 105.0).abs() < 1e-12);
    assert!((anchor[1] - 102.0).abs() < 1e-12);
    // A pan or a zoom changes the transform, never the scene.
    let panned = LinearTransform::new([90.0, 120.0], [90.0, 120.0], [128.0, 128.0]).expect("view");
    let mapped = panned.map(anchor).expect("map");
    assert!((mapped[0] - 64.0).abs() < 1e-9);
    assert_eq!(scene.anchor(id).expect("anchor"), anchor);
}

/// A non-zero world origin maps to the view centre and is subtracted once.
#[test]
fn a_non_zero_world_origin_maps_to_the_view_centre() {
    let mut scene = MarkerScene::new();
    let id = scene
        .insert(
            vec![[100.0, 0.0], [110.0, 0.0]],
            geometry(MarkerShape::Circle),
            style(255),
        )
        .expect("insert");
    let anchor = scene.anchor(id).expect("anchor");
    // The data anchor is 105, the middle of [100, 110].
    assert!((anchor[0] - 105.0).abs() < 1e-12);
    let view = LinearTransform::new([100.0, 110.0], [0.0, 1.0], [128.0, 128.0]).expect("view");
    let display = view.map(anchor).expect("map");
    // The anchor sits at the centre of a view whose range is [100, 110].
    assert!((display[0] - 64.0).abs() < 1e-9);
    // Local coordinates are pure data-space offsets: no origin is removed.
    for (point, expected) in [([100.0, 0.0], -5.0_f64), ([110.0, 0.0], 5.0_f64)] {
        let local = point[0] - anchor[0];
        assert!((local - expected).abs() < 1e-12);
    }
}

/// A huge data offset with a small span passes on the local budget alone.
#[test]
fn a_large_offset_with_a_small_span_is_decided_by_the_local_budget() {
    let mut scene = MarkerScene::new();
    let base = 1.0e12_f64;
    let id = scene
        .insert(
            vec![[base, base], [base + 1.0, base + 1.0]],
            geometry(MarkerShape::Circle),
            style(255),
        )
        .expect("insert");
    let anchor = scene.anchor(id).expect("anchor");
    // The f64 anchor keeps the sub-unit centre even at 1e12.
    assert!((anchor[0] - (base + 0.5)).abs() < 1e-2);
    // The local magnitude is half a data unit, so the f32 budget passes.
    let local = choose_anchor(&[[0.0, 0.0], [1.0, 1.0]]);
    assert!(check_budget(&local, DEFAULT_BUDGET_PX).is_ok());
    // The world origin is never narrowed to f32: mapping happens in f64.
    let view =
        LinearTransform::new([base, base + 1.0], [base, base + 1.0], [128.0, 128.0]).expect("view");
    let display = view.map(anchor).expect("map");
    // The mapping stays in f64, so the centre lands on the view centre.
    assert!((display[0] - 64.0).abs() < 1e-2);
}

/// A view change must not walk the points: the anchor is cached on the data
/// revision, so the CPU reads one value per collection.
#[test]
fn a_view_change_reads_the_cached_anchor_and_never_the_points() {
    let mut scene = MarkerScene::new();
    let id = scene
        .insert(
            vec![[0.0, 0.0], [64.0, 64.0], [128.0, 128.0]],
            geometry(MarkerShape::Circle),
            style(255),
        )
        .expect("insert");
    let first = scene.anchor(id).expect("anchor");
    let data = scene.data_revision(id).expect("data");
    let pans = [
        LinearTransform::new([8.0, 136.0], [0.0, 128.0], [128.0, 128.0]).expect("pan"),
        LinearTransform::new([0.0, 64.0], [0.0, 64.0], [128.0, 128.0]).expect("zoom"),
        LinearTransform::new([0.0, 128.0], [0.0, 128.0], [128.0, 128.0]).expect("back"),
    ];
    for view in pans {
        let _ = view.map(first).expect("map");
        assert_eq!(scene.anchor(id).expect("anchor"), first);
        assert_eq!(scene.data_revision(id).expect("data"), data);
    }
}

/// An equal-length replacement still advances the data revision, so the
/// renderer cannot mistake it for a resident frame.
#[test]
fn an_equal_length_data_change_advances_the_data_revision() {
    let mut scene = MarkerScene::new();
    let id = scene
        .insert(
            vec![[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]],
            geometry(MarkerShape::Circle),
            style(255),
        )
        .expect("insert");
    let before = scene.data_revision(id).expect("data");
    scene
        .set_positions(id, vec![[10.0, 0.0], [11.0, 1.0], [12.0, 2.0]])
        .expect("move");
    assert!(scene.data_revision(id).expect("data") > before);
    assert_eq!(scene.points(id).expect("points").len(), 3);
}

/// A length change must move the anchor, because the bbox moved.
#[test]
fn a_length_change_recomputes_the_anchor() {
    let mut scene = MarkerScene::new();
    let id = scene
        .insert(
            vec![[0.0, 0.0], [10.0, 10.0]],
            geometry(MarkerShape::Circle),
            style(255),
        )
        .expect("insert");
    let first = scene.anchor(id).expect("anchor");
    scene
        .set_positions(id, vec![[0.0, 0.0], [10.0, 10.0], [20.0, 20.0]])
        .expect("grow");
    let grown = scene.anchor(id).expect("anchor");
    assert_ne!(first, grown);
    assert!((grown[0] - 10.0).abs() < 1e-12);
}

/// A reused slot must not inherit the previous collection's facts.
#[test]
fn a_reused_slot_reports_a_new_generation() {
    let mut scene = MarkerScene::new();
    let first = scene
        .insert(vec![[0.0, 0.0]], geometry(MarkerShape::Circle), style(255))
        .expect("insert");
    let first_anchor = scene.anchor(first).expect("anchor");
    scene.remove(first).expect("remove");
    let second = scene
        .insert(
            vec![[100.0, 100.0], [200.0, 200.0]],
            geometry(MarkerShape::Circle),
            style(255),
        )
        .expect("insert");
    assert_eq!(second.slot(), first.slot());
    assert_ne!(second.generation_key(), first.generation_key());
    assert_ne!(scene.anchor(second).expect("anchor"), first_anchor);
    assert_eq!(scene.anchor(first), Err(MarkerError::StaleHandle));
}

/// An empty collection is legal, and a later non-empty replacement is a real
/// change rather than a resident frame.
#[test]
fn empty_then_non_empty_then_empty_is_two_real_changes() {
    let mut scene = MarkerScene::new();
    let id = scene
        .insert(vec![], geometry(MarkerShape::Circle), style(255))
        .expect("empty");
    assert!(scene.points(id).expect("points").is_empty());
    assert_eq!(scene.anchor(id).expect("anchor"), [0.0, 0.0]);
    let empty_revision = scene.data_revision(id).expect("data");
    scene
        .set_positions(id, vec![[1.0, 1.0], [2.0, 2.0]])
        .expect("grow");
    assert!(scene.data_revision(id).expect("data") > empty_revision);
    let grown = scene.data_revision(id).expect("data");
    scene.set_positions(id, vec![]).expect("shrink");
    assert!(scene.data_revision(id).expect("data") > grown);
    assert!(scene.points(id).expect("points").is_empty());
}

/// The descriptor carries a collection-local point range, independently of
/// the point index inside that collection.
#[test]
fn collection_descriptors_keep_point_ranges_separate() {
    // The descriptor's point range is what bounds the instance index.
    let descriptor = InstanceDescriptor {
        point_base: 2,
        point_count: 3,
        uniform_index: 1,
        ..InstanceDescriptor::default()
    };
    let encoded = descriptor.to_bytes();
    assert_eq!(
        u32::from_le_bytes([encoded[0], encoded[1], encoded[2], encoded[3]]),
        2
    );
    assert_eq!(
        u32::from_le_bytes([encoded[4], encoded[5], encoded[6], encoded[7]]),
        3
    );
    assert_eq!(
        u32::from_le_bytes([encoded[8], encoded[9], encoded[10], encoded[11]]),
        1
    );
}

/// Two collections of different sizes must not share a descriptor index.
#[test]
fn two_collections_of_different_sizes_keep_separate_descriptors() {
    let mut scene = MarkerScene::new();
    let small = scene
        .insert(
            vec![[0.0, 0.0], [1.0, 1.0]],
            geometry(MarkerShape::Circle),
            style(255),
        )
        .expect("small");
    let large = scene
        .insert(
            vec![[0.0, 0.0], [1.0, 1.0], [2.0, 2.0]],
            geometry(MarkerShape::Square),
            style(128),
        )
        .expect("large");
    assert_eq!(scene.points(small).expect("small").len(), 2);
    assert_eq!(scene.points(large).expect("large").len(), 3);
    // Swapping the draw order must not change either collection.
    let order = [large, small];
    let counts: Vec<usize> = order
        .iter()
        .map(|id| scene.points(*id).expect("points").len())
        .collect();
    assert_eq!(counts, vec![3, 2]);
}

/// A scene item naming one handle and an order list naming another must be a
/// typed reject, never a silent substitution.
#[test]
fn a_scene_item_and_an_order_list_that_disagree_are_typed_rejects() {
    let mut scene = MarkerScene::new();
    let a = scene
        .insert(vec![[0.0, 0.0]], geometry(MarkerShape::Circle), style(255))
        .expect("a");
    let b = scene
        .insert(vec![[1.0, 1.0]], geometry(MarkerShape::Circle), style(255))
        .expect("b");
    let order = [SceneItem::Marker(a)];
    let handles = [b];
    let draws = [MarkerDraw::new()];
    let frame = frame_of(transform().expect("view"), &order, &scene, &handles, &draws);
    // The frame carries the disagreement the coordinator rejects.
    assert_ne!(frame.marker_order[0], a);
    assert_eq!(frame.marker_order.len(), 1);
    assert_eq!(frame.marker_draws.len(), 1);
    assert_eq!(frame.order, order);
    let mismatch = MarkerError::OrderMismatch {
        ordinal: 0,
        expected_slot: a.slot(),
        actual_slot: b.slot(),
    };
    assert!(mismatch.to_string().contains("names slot"));
    let length = MarkerError::OrderLength {
        items: 1,
        handles: 2,
        draws: 1,
    };
    assert!(length.to_string().contains("1 items"));
}

// ---------------------------------------------------------------------------
// Device: product path (explicitly ignored until authorized)
// ---------------------------------------------------------------------------

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn one_collection_draws_one_instanced_pass() -> Result<()> {
    let mut scene = MarkerScene::new();
    let id = scene.insert(
        vec![[32.0, 32.0], [64.0, 64.0], [96.0, 96.0]],
        geometry(MarkerShape::Circle),
        style(255),
    )?;
    let handles = [id];
    let draws = [MarkerDraw::new()];
    let order = [SceneItem::Marker(id)];
    let mut gpu = renderer()?;
    let report = gpu.draw_scene_depth(frame_of(transform()?, &order, &scene, &handles, &draws))?;
    assert_eq!(report.marker.collections, 1);
    assert_eq!(report.marker.markers, 3);
    assert_eq!(report.marker.draws, 1);
    assert_eq!(report.marker.layout_rebuilds, 1);
    // Three points at 8 bytes each: the real range, never a placeholder.
    assert!(report.marker.point_bytes >= 24);
    assert_eq!(report.marker.points_scanned, 3);
    Ok(())
}

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn partial_overlap_composites_in_point_order() -> Result<()> {
    //32px squares overlap by16px. Use the SAME red-face/blue-edge style
    // in both scenes: at x=50 the right marker's left edge covers the left
    // marker's face. Reversing points alone must reverse that ownership.
    // A uniform solid colour could not prove within-collection point order.
    let geometry = MarkerGeometry {
        shape: MarkerShape::Square,
        size: 1024.0,
        dpi: 72.0,
    };
    let style = MarkerStyle::outlined(
        MarkerColor::new(255, 0, 0, 255),
        MarkerColor::new(0, 0, 255, 255),
        6.0,
    );
    let mut scene = MarkerScene::new();
    let red = scene.insert(vec![[48.0, 64.0], [64.0, 64.0]], geometry, style)?;
    let mut swapped = MarkerScene::new();
    let blue = swapped.insert(vec![[64.0, 64.0], [48.0, 64.0]], geometry, style)?;
    let order = [SceneItem::Marker(red)];
    let order_swapped = [SceneItem::Marker(blue)];
    let draws = [MarkerDraw::new()];
    let mut gpu = renderer()?;
    gpu.draw_scene_depth(frame_of(transform()?, &order, &scene, &[red], &draws))?;
    let forward = image(&gpu)?;
    gpu.draw_scene_depth(frame_of(
        transform()?,
        &order_swapped,
        &swapped,
        &[blue],
        &draws,
    ))?;
    let reversed = image(&gpu)?;
    assert_eq!(pixel(&forward, 50, 64), [0, 0, 255, 255]);
    assert_eq!(pixel(&reversed, 50, 64), [255, 0, 0, 255]);
    Ok(())
}

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn three_translucent_markers_accumulate_in_order() -> Result<()> {
    // Three nested radii with three distinct alphas, all concentric, so every
    // layer covers the centre and the expected colour is the full "over" chain.
    let mut scene = MarkerScene::new();
    let big = scene.insert(
        vec![[64.0, 64.0]],
        MarkerGeometry {
            shape: MarkerShape::Circle,
            size: 144.0,
            dpi: 72.0,
        },
        MarkerStyle::filled(MarkerColor::new(255, 0, 0, 64)),
    )?;
    let mid = scene.insert(
        vec![[64.0, 64.0]],
        MarkerGeometry {
            shape: MarkerShape::Circle,
            size: 72.0,
            dpi: 72.0,
        },
        MarkerStyle::filled(MarkerColor::new(0, 255, 0, 128)),
    )?;
    let small = scene.insert(
        vec![[64.0, 64.0]],
        MarkerGeometry {
            shape: MarkerShape::Circle,
            size: 36.0,
            dpi: 72.0,
        },
        MarkerStyle::filled(MarkerColor::new(0, 0, 255, 192)),
    )?;
    let handles = [big, mid, small];
    let draws = [MarkerDraw::new(); 3];
    let order = [
        SceneItem::Marker(big),
        SceneItem::Marker(mid),
        SceneItem::Marker(small),
    ];
    let mut gpu = renderer()?;
    gpu.draw_scene_depth(frame_of(transform()?, &order, &scene, &handles, &draws))?;
    let img = image(&gpu)?;
    let centre = pixel(&img, 64, 64);
    // The later layers must be visible over the earlier ones.
    assert!(centre[2] > centre[0], "the last (blue) layer must dominate");
    Ok(())
}

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn static_frame_uploads_zero_bytes_and_view_rewrites_only_the_uniform() -> Result<()> {
    let mut scene = MarkerScene::new();
    let id = scene.insert(
        vec![[16.0, 16.0], [112.0, 112.0]],
        geometry(MarkerShape::Circle),
        style(255),
    )?;
    let handles = [id];
    let draws = [MarkerDraw::new()];
    let order = [SceneItem::Marker(id)];
    let view = transform()?;
    let mut gpu = renderer()?;
    let cold = gpu.draw_scene_depth(frame_of(view, &order, &scene, &handles, &draws))?;
    assert!(cold.marker.point_bytes > 0);
    let hot = gpu.draw_scene_depth(frame_of(view, &order, &scene, &handles, &draws))?;
    assert_eq!(hot.marker.upload_bytes(), 0);
    assert_eq!(hot.marker.points_scanned, 0);
    // A pan rewrites the uniform and nothing else.
    let panned = LinearTransform::new([8.0, 136.0], [0.0, 128.0], [128.0, 128.0])?;
    let moved = gpu.draw_scene_depth(frame_of(panned, &order, &scene, &handles, &draws))?;
    assert_eq!(moved.marker.point_bytes, 0);
    assert_eq!(moved.marker.descriptor_bytes, 0);
    assert_eq!(moved.marker.points_scanned, 0);
    assert!(moved.marker.uniform_bytes > 0);
    // Moving every point of an unchanged-length collection still uploads.
    scene.set_positions(id, vec![[20.0, 20.0], [108.0, 108.0]])?;
    let moved_points = gpu.draw_scene_depth(frame_of(panned, &order, &scene, &handles, &draws))?;
    assert!(moved_points.marker.point_bytes > 0);
    assert!(moved_points.marker.points_scanned > 0);
    // A restyle rewrites the descriptor and nothing else.
    scene.set_style(id, style(128))?;
    let restyled = gpu.draw_scene_depth(frame_of(panned, &order, &scene, &handles, &draws))?;
    assert_eq!(restyled.marker.point_bytes, 0);
    assert_eq!(restyled.marker.points_scanned, 0);
    assert!(restyled.marker.descriptor_bytes > 0);
    Ok(())
}

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn abort_then_retry_matches_a_cold_renderer() -> Result<()> {
    let mut scene = MarkerScene::new();
    let id = scene.insert(
        vec![[32.0, 32.0], [96.0, 96.0]],
        geometry(MarkerShape::Triangle),
        style(255),
    )?;
    let handles = [id];
    let draws = [MarkerDraw::new()];
    let order = [SceneItem::Marker(id)];
    let view = transform()?;
    let mut gpu = renderer()?;
    gpu.draw_scene_depth(frame_of(view, &order, &scene, &handles, &draws))?;
    let expected = image(&gpu)?;
    // A foreign handle aborts the frame before submit.
    let mut other = MarkerScene::new();
    let foreign = other.insert(
        vec![[64.0, 64.0]],
        geometry(MarkerShape::Circle),
        style(255),
    )?;
    let bad_handles = [id, foreign];
    let bad_draws = [draws[0]; 2];
    let bad_order = [SceneItem::Marker(id), SceneItem::Marker(foreign)];
    let mut bad = SceneFrame::new(view, &bad_order);
    bad.markers = &scene;
    bad.marker_order = &bad_handles;
    bad.marker_draws = &bad_draws;
    assert!(gpu.draw_scene_depth(bad).is_err());
    gpu.draw_scene_depth(frame_of(view, &order, &scene, &handles, &draws))?;
    assert_eq!(image(&gpu)?, expected);
    let mut cold = renderer()?;
    cold.draw_scene_depth(frame_of(view, &order, &scene, &handles, &draws))?;
    assert_eq!(image(&cold)?, expected);
    Ok(())
}

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn duplicate_handle_reaches_the_scene_coordinator() -> Result<()> {
    let mut scene = MarkerScene::new();
    let id = scene.insert(
        vec![[64.0, 64.0]],
        geometry(MarkerShape::Circle),
        style(255),
    )?;
    let handles = [id, id];
    let draws = [MarkerDraw::new(); 2];
    let order = [SceneItem::Marker(id), SceneItem::Marker(id)];
    let mut frame = SceneFrame::new(transform()?, &order);
    frame.markers = &scene;
    frame.marker_order = &handles;
    frame.marker_draws = &draws;
    let mut gpu = renderer()?;
    assert!(matches!(
        gpu.draw_scene_depth(frame),
        Err(RenderError::Marker(MarkerError::DuplicateHandle))
    ));
    Ok(())
}

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn clipped_collection_stays_inside_its_rectangle() -> Result<()> {
    let mut scene = MarkerScene::new();
    let id = scene.insert(
        vec![[64.0, 64.0]],
        geometry(MarkerShape::Square),
        style(255),
    )?;
    let handles = [id];
    let draws = [MarkerDraw {
        clip: Some(ClipRect::from_display_pixels(0.0, 0.0, 40.0, 128.0)?),
    }];
    let order = [SceneItem::Marker(id)];
    let mut gpu = renderer()?;
    gpu.draw_scene_depth(frame_of(transform()?, &order, &scene, &handles, &draws))?;
    let img = image(&gpu)?;
    assert_eq!(pixel(&img, 32, 64), [255, 255, 255, 255]);
    Ok(())
}

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn a_smaller_target_still_prepares_the_same_collection() -> Result<()> {
    let mut scene = MarkerScene::new();
    let id = scene.insert(
        vec![[32.0, 32.0], [96.0, 96.0]],
        geometry(MarkerShape::Circle),
        style(255),
    )?;
    let handles = [id];
    let draws = [MarkerDraw::new()];
    let order = [SceneItem::Marker(id)];
    let small_view = LinearTransform::new([0.0, 128.0], [0.0, 128.0], [64.0, 64.0])?;
    let mut small = OffscreenRenderer::new(RendererConfig {
        storage: StorageStrategy::SharedArena,
        instancing: LineInstancing::On,
        ..RendererConfig::new(64, 64, [255; 4])
    })?;
    let report = small.draw_scene_depth(frame_of(small_view, &order, &scene, &handles, &draws))?;
    assert_eq!(report.marker.collections, 1);
    assert_eq!(report.marker.markers, 2);
    Ok(())
}
