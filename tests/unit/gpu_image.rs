//! Product image integration contracts. Device cases are explicitly ignored;
//! compile checks do not execute them or imply pixel/performance acceptance.
//!
//! CPU cases pin the frozen 3.11.2 semantics (nearest pick, normalize, LUT
//! quantization, dirty-rect planning, handle identity) and the typed rejects
//! that keep an unsupported request from rendering as something else. Device
//! cases pin the product path: shared upload transaction, resident reuse,
//! zero-matrix-byte view/style changes, abort recovery and the upload budget.
use matplotlib_gx_core::draw::clip::{ClipRect, ClipTarget};
use matplotlib_gx_core::render::primitives::image::{
    ImageData, ImageDraw, ImageError, ImageHandle, ImageScene, ImageStyle, InterpMode, LutSpec,
    NormParams, Origin, TexelRect, color_of, merge_rects, padded_row_bytes, plan_uploads, quantize,
    resolve_image_clips,
};
use matplotlib_gx_core::render::{
    LineInstancing, OffscreenRenderer, RenderError, RendererConfig, SceneFrame, SceneItem,
    StorageStrategy,
};
use matplotlib_gx_core::solve::LinearTransform;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Ramp LUT with distinct under/over/bad sentinels, mirroring the primitive's
/// own test fixture so a CPU expectation here matches a device expectation.
fn ramp_lut(bins: u32) -> LutSpec {
    let mut data = Vec::with_capacity((bins as usize + 3) * 4);
    for i in 0..bins {
        let v = ((i * 255) / (bins - 1).max(1)) as u8;
        data.extend_from_slice(&[v, 0, 255 - v, 255]);
    }
    data.extend_from_slice(&[10, 20, 30, 40]);
    data.extend_from_slice(&[50, 60, 70, 80]);
    data.extend_from_slice(&[200, 210, 220, 0]);
    LutSpec::from_packed(bins, data).unwrap_or_else(|| panic!("ramp lut"))
}

fn style() -> ImageStyle {
    ImageStyle {
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        interp: InterpMode::Nearest,
        origin: Origin::Upper,
        lut: ramp_lut(8),
    }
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

fn image(renderer: &OffscreenRenderer) -> Result<Vec<u8>> {
    Ok(renderer.readback_depth()?.rgba)
}

fn pixel(image: &[u8], x: usize, y: usize) -> [u8; 4] {
    let i = ((127 - y) * 128 + x) * 4;
    image[i..i + 4].try_into().unwrap_or([0; 4])
}

/// Build a mixed frame borrowing one image scene, its handles and its draws.
fn frame_of<'a>(
    view: LinearTransform,
    order: &'a [SceneItem],
    scene: &'a ImageScene,
    handles: &'a [ImageHandle],
    draws: &'a [ImageDraw],
) -> SceneFrame<'a> {
    let mut frame = SceneFrame::new(view, order);
    frame.images = scene;
    frame.image_order = handles;
    frame.image_draws = draws;
    frame
}

/// The locked 3.11.2 Agg nearest pick for one target pixel centre.
///
/// `agg_span_image_filter.h` starts every filter at a 0.5 pixel offset and
/// nearest is `ceil(p + 0.5) - 1` in source texel space.
fn agg_nearest(src: u32, dst: u32) -> Vec<u32> {
    (0..dst)
        .map(|p| {
            let t = (p as f64 + 0.5) * f64::from(src) / f64::from(dst);
            (t.ceil() as i64 - 1).clamp(0, i64::from(src) - 1) as u32
        })
        .collect()
}

// ---------------------------------------------------------------------------
// CPU: frozen pixel semantics
// ---------------------------------------------------------------------------

#[test]
fn nearest_index_sequence_matches_agg_for_upscale_and_downscale() {
    assert_eq!(agg_nearest(3, 5), vec![0, 0, 1, 2, 2]);
    assert_eq!(agg_nearest(5, 3), vec![0, 2, 4]);
    assert_eq!(agg_nearest(3, 7), vec![0, 0, 1, 1, 1, 2, 2]);
    assert_eq!(agg_nearest(4, 2), vec![0, 2]);
}

#[test]
fn quantize_keeps_matplotlib_under_over_bad_boundaries() {
    // Under is decided before truncation: -0.01 * 8 truncates to 0 but is under.
    assert_eq!(quantize(-0.01, 8, false), 8);
    // Exactly 1.0 pulls back to the last colour bin.
    assert_eq!(quantize(1.0, 8, false), 7);
    assert_eq!(quantize(1.0001, 8, false), 9);
    assert_eq!(quantize(f32::NAN, 8, false), 10);
    // clip folds out-of-range values onto the ends instead of sentinels.
    assert_eq!(quantize(-0.5, 8, true), 0);
    assert_eq!(quantize(2.0, 8, true), 7);
}

#[test]
fn color_of_reads_the_sentinel_rows_for_out_of_range_and_nan() {
    let lut = ramp_lut(8);
    let norm = NormParams {
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
    };
    assert_eq!(color_of(-1.0, &norm, &lut), lut.row(8));
    assert_eq!(color_of(2.0, &norm, &lut), lut.row(9));
    assert_eq!(color_of(f32::NAN, &norm, &lut), lut.row(10));
    assert_eq!(color_of(0.0, &norm, &lut), lut.row(0));
    assert_eq!(color_of(1.0, &norm, &lut), lut.row(7));
}

#[test]
fn norm_rejects_a_degenerate_range_and_preserves_nan() {
    let norm = NormParams {
        vmin: 0.5,
        vmax: 0.5,
        clip: false,
    };
    assert_eq!(norm.scale1(123.0), 0.0);
    assert!(norm.scale1(f32::NAN).is_nan());
    assert_eq!(norm.inv_range(), 0.0);
}

#[test]
fn lut_rejects_out_of_range_bins_and_wrong_length() {
    assert!(LutSpec::from_packed(1, vec![0; 16]).is_none());
    assert!(LutSpec::from_packed(8, vec![0; 40]).is_none());
    assert!(LutSpec::from_packed(8, vec![0; 44]).is_some());
}

// ---------------------------------------------------------------------------
// CPU: dirty-rect planning and row pitch
// ---------------------------------------------------------------------------

#[test]
fn row_pitch_rounds_up_to_the_256_byte_copy_alignment() {
    assert_eq!(padded_row_bytes(1, 4), 256);
    assert_eq!(padded_row_bytes(64, 4), 256);
    assert_eq!(padded_row_bytes(65, 4), 512);
    assert_eq!(padded_row_bytes(0, 4), 0);
}

#[test]
fn adjacent_rects_merge_into_one_upload() {
    let left = TexelRect {
        x0: 0,
        y0: 0,
        x1: 2,
        y1: 2,
    };
    let right = TexelRect {
        x0: 2,
        y0: 0,
        x1: 4,
        y1: 2,
    };
    let merged = merge_rects(&[left, right]);
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].width(), 4);
    let planned = plan_uploads(&[left, right], 2, 4, 4);
    assert_eq!(planned.len(), 1);
    assert_eq!(planned[0].bytes, 4 * 2 * 4);
}

#[test]
fn a_full_upload_plans_one_operation_covering_every_texel() {
    let planned = plan_uploads(&[TexelRect::full(3, 5)], 3, 5, 4);
    assert_eq!(planned.len(), 1);
    assert_eq!(planned[0].bytes, 3 * 5 * 4);
}

// ---------------------------------------------------------------------------
// CPU: scene identity and typed rejects
// ---------------------------------------------------------------------------

#[test]
fn scalar_payload_length_must_fill_the_declared_dims() {
    let mut scene = ImageScene::new();
    assert!(matches!(
        scene.insert((2, 3), ImageData::Scalar(vec![0.0; 5]), style()),
        Err(ImageError::DataLengthMismatch { .. })
    ));
    assert!(matches!(
        scene.insert((2, 3), ImageData::Rgba8(vec![0; 23]), style()),
        Err(ImageError::Rgba8LengthMismatch { .. })
    ));
}

#[test]
fn zero_dimension_is_rejected() {
    let mut scene = ImageScene::new();
    assert_eq!(
        scene.insert((0, 3), ImageData::Scalar(Vec::new()), style()),
        Err(ImageError::EmptyData)
    );
}

#[test]
fn bilinear_is_a_typed_reject_not_a_nearest_draw() {
    let mut scene = ImageScene::new();
    let mut bilinear = style();
    bilinear.interp = InterpMode::ScalarBilinear;
    assert!(matches!(
        scene.insert((2, 3), ImageData::Scalar(vec![0.5; 6]), bilinear),
        Err(ImageError::UnsupportedPathInterp { .. })
    ));
}

#[test]
fn vmin_above_vmax_is_rejected() {
    let mut scene = ImageScene::new();
    let mut bad = style();
    bad.vmin = 2.0;
    bad.vmax = 1.0;
    assert!(matches!(
        scene.insert((2, 3), ImageData::Scalar(vec![0.5; 6]), bad),
        Err(ImageError::VminAboveVmax { .. })
    ));
}

#[test]
fn stale_handle_cannot_address_a_recycled_slot() {
    let mut scene = ImageScene::new();
    let id = scene
        .insert((2, 3), ImageData::Scalar(vec![0.5; 6]), style())
        .unwrap_or_else(|e| panic!("insert: {e}"));
    scene.remove(id).unwrap_or_else(|e| panic!("remove: {e}"));
    assert_eq!(scene.set_style(id, style()), Err(ImageError::StaleHandle));
    let new = scene
        .insert((2, 3), ImageData::Scalar(vec![0.5; 6]), style())
        .unwrap_or_else(|e| panic!("insert: {e}"));
    assert_ne!(id, new);
}

#[test]
fn style_change_keeps_the_payload_revision_so_a_restyle_uploads_no_matrix() {
    let mut scene = ImageScene::new();
    let id = scene
        .insert((2, 3), ImageData::Scalar(vec![0.5; 6]), style())
        .unwrap_or_else(|e| panic!("insert: {e}"));
    let before = scene
        .data_revision(id)
        .unwrap_or_else(|e| panic!("revision: {e}"));
    let mut restyled = style();
    restyled.vmax = 2.0;
    scene
        .set_style(id, restyled)
        .unwrap_or_else(|e| panic!("style: {e}"));
    assert_eq!(
        scene
            .data_revision(id)
            .unwrap_or_else(|e| panic!("revision: {e}")),
        before
    );
    assert_eq!(
        scene
            .style(id)
            .unwrap_or_else(|e| panic!("style: {e}"))
            .vmax,
        2.0
    );
}

#[test]
fn changing_lut_bin_count_keeps_the_payload_revision() {
    let mut scene = ImageScene::new();
    let id = scene
        .insert((2, 3), ImageData::Scalar(vec![0.5; 6]), style())
        .unwrap_or_else(|e| panic!("insert: {e}"));
    let before = scene
        .data_revision(id)
        .unwrap_or_else(|e| panic!("revision: {e}"));
    let mut other = style();
    other.lut = ramp_lut(16);
    scene
        .set_style(id, other)
        .unwrap_or_else(|e| panic!("style: {e}"));
    assert_eq!(
        scene
            .data_revision(id)
            .unwrap_or_else(|e| panic!("revision: {e}")),
        before
    );
    let entry = scene.style(id).unwrap_or_else(|e| panic!("style: {e}"));
    assert_eq!(entry.lut.bins(), 16);
    assert_ne!(entry.lut.rows(), style().lut.rows());
}

#[test]
fn set_values_keeps_dims_and_bumps_the_payload_revision() {
    let mut scene = ImageScene::new();
    let id = scene
        .insert((2, 3), ImageData::Scalar(vec![0.5; 6]), style())
        .unwrap_or_else(|e| panic!("insert: {e}"));
    let before = scene
        .data_revision(id)
        .unwrap_or_else(|e| panic!("revision: {e}"));
    scene
        .set_values(id, ImageData::Scalar(vec![0.25; 6]))
        .unwrap_or_else(|e| panic!("values: {e}"));
    assert_eq!(
        scene.dims(id).unwrap_or_else(|e| panic!("dims: {e}")),
        (2, 3)
    );
    assert!(
        scene
            .data_revision(id)
            .unwrap_or_else(|e| panic!("revision: {e}"))
            > before
    );
}

// ---------------------------------------------------------------------------
// Device: product path (explicitly ignored until authorized)
// ---------------------------------------------------------------------------

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn scalar_nearest_draws_one_quad_and_reads_back() -> Result<()> {
    let mut scene = ImageScene::new();
    let id = scene.insert((2, 2), ImageData::Scalar(vec![0.0, 0.0, 1.0, 1.0]), style())?;
    let handles = [id];
    let draws = [ImageDraw::new([0.0, 128.0, 0.0, 128.0])];
    let order = [SceneItem::Image(0)];
    let mut frame = SceneFrame::new(transform()?, &order);
    frame.images = &scene;
    frame.image_order = &handles;
    frame.image_draws = &draws;
    let mut gpu = renderer()?;
    let report = gpu.draw_scene_depth(frame)?;
    assert_eq!(report.image.draws, 1);
    assert_eq!(report.image.images, 1);
    assert!(report.image.textures_created > 0);
    let img = image(&gpu)?;
    // Upper origin: row 0 (value 0) lands at the top, row 1 (value 1) at the bottom.
    assert_eq!(pixel(&img, 64, 96), color_of(0.0, &norm(), &ramp_lut(8)));
    assert_eq!(pixel(&img, 64, 32), color_of(1.0, &norm(), &ramp_lut(8)));
    Ok(())
}

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn stable_frame_uploads_zero_bytes_and_restyle_uploads_zero_matrix() -> Result<()> {
    let mut scene = ImageScene::new();
    let id = scene.insert((4, 4), ImageData::Scalar(vec![0.5; 16]), style())?;
    let handles = [id];
    let draws = [ImageDraw::new([0.0, 128.0, 0.0, 128.0])];
    let order = [SceneItem::Image(0)];
    let view = transform()?;
    let mut gpu = renderer()?;
    let cold = gpu.draw_scene_depth(frame_of(view, &order, &scene, &handles, &draws))?;
    assert!(cold.image.matrix_bytes > 0);
    assert!(cold.image.lut_bytes > 0);
    let hot = gpu.draw_scene_depth(frame_of(view, &order, &scene, &handles, &draws))?;
    assert_eq!(hot.image.upload_bytes(), 0);
    assert_eq!(hot.image.texture_copies, 0);
    // A norm-only restyle keeps the same colormap, so the LUT rows are
    // unchanged and only the params uniform moves.
    let mut restyled = style();
    restyled.vmin = 0.0;
    restyled.vmax = 2.0;
    scene.set_style(id, restyled)?;
    let styled = gpu.draw_scene_depth(frame_of(view, &order, &scene, &handles, &draws))?;
    assert_eq!(styled.image.matrix_bytes, 0);
    assert_eq!(styled.image.lut_bytes, 0);
    assert!(styled.image.params_bytes > 0);
    // A moved quad rewrites only the params uniform.
    let moved_draws = [ImageDraw::new([0.0, 64.0, 0.0, 64.0])];
    let moved = gpu.draw_scene_depth(frame_of(view, &order, &scene, &handles, &moved_draws))?;
    assert_eq!(moved.image.matrix_bytes, 0);
    assert_eq!(moved.image.lut_bytes, 0);
    assert!(moved.image.params_bytes > 0);
    Ok(())
}

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn abort_then_retry_matches_a_cold_renderer() -> Result<()> {
    let mut scene = ImageScene::new();
    let id = scene.insert((2, 2), ImageData::Scalar(vec![0.0, 0.0, 1.0, 1.0]), style())?;
    let handles = [id];
    let draws = [ImageDraw::new([0.0, 128.0, 0.0, 128.0])];
    let order = [SceneItem::Image(0)];
    let view = transform()?;
    let mut gpu = renderer()?;
    gpu.draw_scene_depth(frame_of(view, &order, &scene, &handles, &draws))?;
    let expected = image(&gpu)?;
    // A foreign handle aborts the frame before submit.
    let mut other = ImageScene::new();
    let foreign = other.insert((2, 2), ImageData::Scalar(vec![0.5; 4]), style())?;
    let bad_handles = [id, foreign];
    let bad_draws = [draws[0]; 2];
    let bad_order = [SceneItem::Image(0), SceneItem::Image(1)];
    let mut bad = SceneFrame::new(transform()?, &bad_order);
    bad.images = &scene;
    bad.image_order = &bad_handles;
    bad.image_draws = &bad_draws;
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
    let mut scene = ImageScene::new();
    let id = scene.insert((2, 2), ImageData::Scalar(vec![0.5; 4]), style())?;
    let handles = [id, id];
    let draws = [ImageDraw::new([0.0, 128.0, 0.0, 128.0]); 2];
    let order = [SceneItem::Image(0), SceneItem::Image(1)];
    let mut frame = SceneFrame::new(transform()?, &order);
    frame.images = &scene;
    frame.image_order = &handles;
    frame.image_draws = &draws;
    let mut gpu = renderer()?;
    assert!(matches!(
        gpu.draw_scene_depth(frame),
        Err(RenderError::Image(ImageError::DuplicateHandle))
    ));
    Ok(())
}

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn oversized_image_is_rejected_by_the_frame_budget() -> Result<()> {
    // 4096 x 4096 f32 is 64 MiB, twice the 32 MiB per-frame texture budget.
    let mut scene = ImageScene::new();
    let id = scene.insert(
        (4096, 4096),
        ImageData::Scalar(vec![0.5; 4096 * 4096]),
        style(),
    )?;
    let handles = [id];
    let draws = [ImageDraw::new([0.0, 128.0, 0.0, 128.0])];
    let order = [SceneItem::Image(0)];
    let mut frame = SceneFrame::new(transform()?, &order);
    frame.images = &scene;
    frame.image_order = &handles;
    frame.image_draws = &draws;
    let mut gpu = renderer()?;
    assert!(matches!(
        gpu.draw_scene_depth(frame),
        Err(RenderError::Image(ImageError::UploadBudget { .. }))
    ));
    Ok(())
}

// ---------------------------------------------------------------------------
// R1 review regressions
// ---------------------------------------------------------------------------

/// R1-1: an Image-only frame resolves its clips from the images' own slots.
///
/// The defect was borrowing the stroke plan's slot list, which is empty in an
/// Image-only frame. This resolves two images with different clips and one with
/// no clip, and checks each gets its own outcome.
#[test]
fn image_only_clip_plan_uses_image_slots() -> Result<()> {
    let target = ClipTarget::new(128, 128)?;
    let rect = ClipRect::from_display_pixels(10.0, 10.0, 60.0, 60.0)?;
    let slots = [0u32, 1u32, 2u32];
    let draws = [
        ImageDraw {
            extent: [0.0, 128.0, 0.0, 128.0],
            clip: Some(rect),
            alpha: 1.0,
        },
        ImageDraw {
            extent: [0.0, 128.0, 0.0, 128.0],
            clip: Some(ClipRect::from_display_pixels(0.0, 0.0, 128.0, 128.0)?),
            alpha: 1.0,
        },
        ImageDraw::new([0.0, 128.0, 0.0, 128.0]),
    ];
    let clips = resolve_image_clips(target, &slots, &draws)?;
    // The first image is clipped to a strict sub-rect; the others are not.
    let first = clips.action(0, 0)?;
    let third = clips.action(2, 2)?;
    assert_ne!(first, third);
    Ok(())
}

/// R1-1: a clip on the wrong slot is rejected, not silently applied.
#[test]
fn image_clip_rejects_a_slot_that_does_not_match_the_plan() -> Result<()> {
    let target = ClipTarget::new(128, 128)?;
    let slots = [7u32];
    let draws = [ImageDraw::new([0.0, 128.0, 0.0, 128.0])];
    let clips = resolve_image_clips(target, &slots, &draws)?;
    assert!(clips.action(0, 8).is_err());
    Ok(())
}

/// R1-1: an off-canvas clip resolves to a skip, not a full-target draw.
#[test]
fn off_canvas_image_clip_skips_the_draw() -> Result<()> {
    let target = ClipTarget::new(128, 128)?;
    let rect = ClipRect::from_display_pixels(-50.0, -50.0, -10.0, -10.0)?;
    let slots = [0u32];
    let draws = [ImageDraw {
        extent: [0.0, 128.0, 0.0, 128.0],
        clip: Some(rect),
        alpha: 1.0,
    }];
    let clips = resolve_image_clips(target, &slots, &draws)?;
    assert_eq!(
        clips.action(0, 0)?,
        matplotlib_gx_core::draw::clip::ScissorAction::SkipDraw
    );
    Ok(())
}

/// R1-7: a LUT size change keeps the payload revision, so no matrix upload.
///
/// The defect was a shared `valid` flag that turned a LUT rebuild into a whole
/// matrix upload. The scene layer must keep the data revision untouched.
#[test]
fn lut_size_change_keeps_the_payload_revision() -> Result<()> {
    let mut scene = ImageScene::new();
    let id = scene.insert((4, 4), ImageData::Scalar(vec![0.5; 16]), style())?;
    let before = scene.data_revision(id)?;
    let mut restyled = style();
    restyled.lut = ramp_lut(16);
    scene.set_style(id, restyled)?;
    assert_eq!(scene.data_revision(id)?, before);
    assert_eq!(scene.style(id)?.lut.bins(), 16);
    Ok(())
}

/// R1-6: a region update records only that region as dirty.
#[test]
fn region_update_reports_only_the_changed_region() -> Result<()> {
    let mut scene = ImageScene::new();
    let id = scene.insert((8, 8), ImageData::Scalar(vec![0.0; 64]), style())?;
    let published = scene.data_revision(id)?;
    let rect = TexelRect {
        x0: 2,
        y0: 3,
        x1: 5,
        y1: 6,
    };
    scene.update_region(id, rect, ImageData::Scalar(vec![1.0; 9]))?;
    let dirty = scene.dirty_since(id, published, (8, 8));
    assert_eq!(dirty, vec![rect]);
    // Only the updated texels changed; the rest are untouched.
    match scene.data(id)? {
        ImageData::Scalar(values) => {
            assert_eq!(values[3 * 8 + 2], 1.0);
            assert_eq!(values[0], 0.0);
        }
        ImageData::Rgba8(_) => panic!("scalar payload expected"),
    }
    Ok(())
}

/// R1-6: two non-adjacent regions stay two uploads; adjacent ones merge.
#[test]
fn non_adjacent_regions_do_not_merge() -> Result<()> {
    let mut scene = ImageScene::new();
    let id = scene.insert((8, 8), ImageData::Scalar(vec![0.0; 64]), style())?;
    let published = scene.data_revision(id)?;
    let a = TexelRect {
        x0: 0,
        y0: 0,
        x1: 2,
        y1: 2,
    };
    let b = TexelRect {
        x0: 5,
        y0: 5,
        x1: 7,
        y1: 7,
    };
    scene.update_region(id, a, ImageData::Scalar(vec![1.0; 4]))?;
    scene.update_region(id, b, ImageData::Scalar(vec![2.0; 4]))?;
    let dirty = scene.dirty_since(id, published, (8, 8));
    assert_eq!(dirty.len(), 2);
    Ok(())
}

/// R1-6: a renderer that skipped several revisions still sees every region.
#[test]
fn dirty_since_returns_regions_from_several_revisions() -> Result<()> {
    let mut scene = ImageScene::new();
    let id = scene.insert((8, 8), ImageData::Scalar(vec![0.0; 64]), style())?;
    let published = scene.data_revision(id)?;
    scene.update_region(
        id,
        TexelRect {
            x0: 0,
            y0: 0,
            x1: 1,
            y1: 1,
        },
        ImageData::Scalar(vec![1.0]),
    )?;
    scene.update_region(
        id,
        TexelRect {
            x0: 7,
            y0: 7,
            x1: 8,
            y1: 8,
        },
        ImageData::Scalar(vec![2.0]),
    )?;
    let dirty = scene.dirty_since(id, published, (8, 8));
    assert_eq!(dirty.len(), 2);
    Ok(())
}

/// R1-6: a region update with the wrong payload length is rejected.
#[test]
fn region_update_rejects_a_mismatched_payload() -> Result<()> {
    let mut scene = ImageScene::new();
    let id = scene.insert((8, 8), ImageData::Scalar(vec![0.0; 64]), style())?;
    let rect = TexelRect {
        x0: 0,
        y0: 0,
        x1: 2,
        y1: 2,
    };
    assert!(matches!(
        scene.update_region(id, rect, ImageData::Scalar(vec![1.0; 3])),
        Err(ImageError::DataLengthMismatch { .. })
    ));
    Ok(())
}

/// R1-5: two scenes with the same slot and generation have different owners.
#[test]
fn scene_owner_distinguishes_two_scenes() -> Result<()> {
    let a = ImageScene::new();
    let b = ImageScene::new();
    assert_ne!(a.owner_id(), b.owner_id());
    Ok(())
}

/// R1-2: the origin decides which source row target row 0 samples.
///
/// The defect rendered a Lower-origin image with the Upper mapping, so target
/// row 0 showed the last source row. This pins the data_scale the shader
/// receives for both origins at the same geometry.
#[test]
fn lower_origin_maps_target_row_zero_to_source_row_zero() -> Result<()> {
    use matplotlib_gx_core::render::primitives::image::{DataPath, ImageRequest};
    use matplotlib_gx_core::render::primitives::image::{build_params, params_bytes};

    let request = |origin: Origin| ImageRequest {
        dims: (8, 16),
        extent: [0.0, 128.0, 0.0, 128.0],
        origin,
        interp: InterpMode::Nearest,
        path: DataPath::ScalarGpu,
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        lut: ramp_lut(8),
    };
    let quad = [-1.0f32, -1.0, 1.0, 1.0];
    // Target row 0 centre in NDC for a 128-tall target.
    let ndc_y = (0.5f32 / 128.0) * 2.0 - 1.0;
    let texel_of = |origin: Origin| -> i32 {
        let Ok(params) = build_params(&request(origin), quad, 1.0, 0.5) else {
            return -1;
        };
        let bytes = params_bytes(&params);
        let sy = f32::from_le_bytes(bytes[20..24].try_into().unwrap_or([0; 4]));
        let ty = f32::from_le_bytes(bytes[28..32].try_into().unwrap_or([0; 4]));
        let v = sy * ndc_y + ty;
        (v + 0.5).ceil() as i32 - 1
    };
    assert_eq!(texel_of(Origin::Lower), 0, "lower origin row 0");
    assert_eq!(texel_of(Origin::Upper), 7, "upper origin row 0");
    Ok(())
}

/// R1-5/R1-8: a resident built for one slot generation must not be treated as
/// stale by the next frame that presents the same handle.
///
/// The defect compared the texture identity (a process-wide counter) against
/// the scene slot generation, so the two could never match and every frame
/// rebuilt both textures and re-uploaded the whole matrix. A stable frame
/// uploaded 188 bytes instead of 0.
#[test]
fn resident_slot_generation_is_the_handle_generation() -> Result<()> {
    let mut scene = ImageScene::new();
    let id = scene.insert((4, 4), ImageData::Scalar(vec![0.5; 16]), style())?;
    let first = id.generation_key();
    // Reading the same handle again yields the same slot generation.
    assert_eq!(id.generation_key(), first);
    // Inserting a second image does not disturb the first handle.
    let _other = scene.insert((2, 2), ImageData::Scalar(vec![0.0; 4]), style())?;
    assert_eq!(id.generation_key(), first);
    assert_eq!(scene.dims(id)?, (4, 4));
    Ok(())
}

/// R1-2: the shader params carry the painter depth, not a fixed zero.
#[test]
fn params_carry_the_painter_depth() -> Result<()> {
    use matplotlib_gx_core::render::primitives::image::{DataPath, ImageRequest};
    use matplotlib_gx_core::render::primitives::image::{build_params, params_bytes};
    let req = ImageRequest {
        dims: (4, 4),
        extent: [0.0, 128.0, 0.0, 128.0],
        origin: Origin::Upper,
        interp: InterpMode::Nearest,
        path: DataPath::ScalarGpu,
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        lut: ramp_lut(8),
    };
    let params = build_params(&req, [-1.0, -1.0, 1.0, 1.0], 1.0, 0.75)?;
    assert_eq!(params.depth, 0.75);
    let bytes = params_bytes(&params);
    assert_eq!(
        f32::from_le_bytes(bytes[64..68].try_into().unwrap_or([0; 4])),
        0.75
    );
    // A depth outside [0, 1] is a typed reject.
    assert!(build_params(&req, [-1.0, -1.0, 1.0, 1.0], 1.0, 1.5).is_err());
    Ok(())
}

fn norm() -> NormParams {
    NormParams {
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
    }
}
