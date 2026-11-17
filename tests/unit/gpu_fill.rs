//! Product fill integration contracts. Device cases are explicitly ignored;
//! compile checks do not execute them or imply image/performance acceptance.
use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle};
use matplotlib_gx_core::render::primitives::fill::{FillError, FillMesh, FillScene, FillStyle};
#[cfg(feature = "gpu-image")]
use matplotlib_gx_core::render::primitives::image::{
    ImageData, ImageDraw, ImageScene, ImageStyle, InterpMode, LutSpec, Origin,
};
use matplotlib_gx_core::render::{LineAppearance, LineRenderRequest, LineView};
use matplotlib_gx_core::render::{
    LineInstancing, OffscreenRenderer, RendererConfig, SceneFrame, SceneItem, StorageStrategy,
};
use matplotlib_gx_core::solve::LinearTransform;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Frame borrowing one fill scene, built through the shared two-argument
/// constructor and then given its collection.
fn scene_frame<'a>(
    scene: &'a FillScene,
    view: LinearTransform,
    order: &'a [SceneItem],
) -> SceneFrame<'a> {
    let mut frame = SceneFrame::new(view, order);
    frame.fills = scene;
    frame
}
fn square(x: f64, y: f64, size: f64) -> Result<FillMesh> {
    Ok(FillMesh::polygon(&[
        [x, y],
        [x + size, y],
        [x + size, y + size],
        [x, y + size],
    ])?)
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

#[test]
fn polygon_validation_and_large_offset() -> Result<()> {
    assert_eq!(square(1e12, 1e12, 2.0)?.triangle_count(), 2);
    assert!(FillMesh::polygon(&[[0.0, 0.0], [2.0, 2.0], [0.0, 2.0], [2.0, 0.0]]).is_err());
    assert!(FillMesh::polygon(&[[0.0, 0.0], [1.0, f64::NAN], [2.0, 0.0]]).is_err());
    assert!(FillMesh::polygon(&[[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]]).is_err());
    Ok(())
}
#[test]
fn band_gaps_and_crossings_are_explicit() -> Result<()> {
    let band = FillMesh::band(
        &[0.0, 1.0, 2.0, 3.0, 4.0],
        &[0.0, 0.0, f64::NAN, 0.0, 0.0],
        &[1.0; 5],
    )?;
    assert_eq!(band.triangle_count(), 4);
    assert!(FillMesh::band(&[0.0, 1.0], &[0.0, 2.0], &[1.0, 1.0]).is_err());
    Ok(())
}
#[test]
fn handle_owner_and_generation_are_checked() -> Result<()> {
    let mut a = FillScene::new();
    let mut b = FillScene::new();
    let id = a.insert(square(0.0, 0.0, 1.0)?, FillStyle::default())?;
    assert_eq!(b.remove(id), Err(FillError::StaleHandle));
    a.remove(id)?;
    let new = a.insert(square(1.0, 1.0, 1.0)?, FillStyle::default())?;
    assert_ne!(id, new);
    assert_eq!(
        a.set_style(id, FillStyle::default()),
        Err(FillError::StaleHandle)
    );
    Ok(())
}
#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn shared_storage_static_pan_zoom_and_style() -> Result<()> {
    let mut scene = FillScene::new();
    let id = scene.insert(
        square(20.0, 20.0, 20.0)?,
        FillStyle {
            color: [255, 0, 0, 255],
            clip: None,
        },
    )?;
    let order = [SceneItem::Fill(id)];
    let view = transform()?;
    let mut gpu = renderer()?;
    let cold = gpu.draw_scene_depth(scene_frame(&scene, view, &order))?;
    assert_eq!(cold.fill.buffer_creations, 4);
    assert_eq!(cold.fill.bind_group_creations, 1);
    assert_eq!(cold.fill.draws, 1);
    let first = image(&gpu)?;
    assert_eq!(pixel(&first, 25, 25), [255, 0, 0, 255]);
    let hot = gpu.draw_scene_depth(scene_frame(&scene, view, &order))?;
    assert_eq!(hot.fill.geometry_bytes + hot.fill.parameter_bytes, 0);
    assert_eq!(hot.fill.buffer_creations, 0);
    let zoom = LinearTransform::new([0.0, 64.0], [0.0, 64.0], [128.0, 128.0])?;
    let moved = gpu.draw_scene_depth(scene_frame(&scene, zoom, &order))?;
    assert_eq!(moved.fill.geometry_bytes, 0);
    assert!(moved.fill.parameter_bytes > 0);
    let changed = image(&gpu)?;
    assert_eq!(pixel(&changed, 25, 25), [255; 4]);
    assert_eq!(pixel(&changed, 60, 60), [255, 0, 0, 255]);
    gpu.draw_scene_depth(scene_frame(&scene, view, &order))?;
    assert_eq!(image(&gpu)?, first);
    scene.set_style(
        id,
        FillStyle {
            color: [0, 0, 255, 255],
            clip: None,
        },
    )?;
    let restyled = gpu.draw_scene_depth(scene_frame(&scene, view, &order))?;
    assert_eq!(restyled.fill.geometry_bytes, 0);
    assert_eq!(pixel(&image(&gpu)?, 25, 25), [0, 0, 255, 255]);
    Ok(())
}
#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn thousand_fills_batch_and_order_is_observable() -> Result<()> {
    let mut scene = FillScene::new();
    let mut order = Vec::new();
    for i in 0..1000 {
        let id = scene.insert(
            square((i % 32) as f64 * 3.0, (i / 32) as f64 * 3.0, 2.0)?,
            FillStyle::default(),
        )?;
        order.push(SceneItem::Fill(id));
    }
    let mut gpu = renderer()?;
    let report = gpu.draw_scene_depth(scene_frame(&scene, transform()?, &order))?;
    assert_eq!(report.fill.draws, 1);
    assert_eq!(report.fill.bind_group_creations, 1);
    assert_eq!(report.fill.buffer_creations, 4);
    let hot = gpu.draw_scene_depth(scene_frame(&scene, transform()?, &order))?;
    assert_eq!(hot.fill.upload_spans, 0);
    let mut alpha = FillScene::new();
    let a = alpha.insert(
        square(20.0, 20.0, 50.0)?,
        FillStyle {
            color: [255, 0, 0, 128],
            clip: None,
        },
    )?;
    let b = alpha.insert(
        square(40.0, 40.0, 50.0)?,
        FillStyle {
            color: [0, 0, 255, 128],
            clip: None,
        },
    )?;
    gpu.draw_scene_depth(scene_frame(
        &alpha,
        transform()?,
        &[SceneItem::Fill(a), SceneItem::Fill(b)],
    ))?;
    let ab = image(&gpu)?;
    gpu.draw_scene_depth(scene_frame(
        &alpha,
        transform()?,
        &[SceneItem::Fill(b), SceneItem::Fill(a)],
    ))?;
    let ba = image(&gpu)?;
    assert_ne!(pixel(&ab, 50, 50), pixel(&ba, 50, 50));
    assert_eq!(pixel(&ab, 25, 25), pixel(&ba, 25, 25));
    Ok(())
}

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn fill_stroke_fill_preserves_instancing_and_painter_order() -> Result<()> {
    let mut scene = FillScene::new();
    let red = scene.insert(
        square(20.0, 20.0, 80.0)?,
        FillStyle {
            color: [255, 0, 0, 128],
            clip: None,
        },
    )?;
    let blue = scene.insert(
        square(20.0, 20.0, 80.0)?,
        FillStyle {
            color: [0, 0, 255, 128],
            clip: None,
        },
    )?;
    let line = Line2D::new(
        LineId::new(1),
        LineData::from_points(vec![[16.0, 60.0], [112.0, 60.0]]),
        LineStyle {
            color: [0.0, 1.0, 0.0, 1.0],
            width_points: 6.0,
            visible: true,
        },
    )?;
    let lines = [LineRenderRequest {
        line: &line,
        view: LineView::new(transform()?, 72.0)?,
        appearance: LineAppearance::default(),
        dash: None,
    }];
    let slots = [FrameSlot {
        slot: 0,
        target: FrameTarget::Line(0),
        zorder: 0.0,
        insertion_index: 0,
        clip: None,
    }];
    let order = [
        SceneItem::Fill(red),
        SceneItem::Stroke(0),
        SceneItem::Fill(blue),
    ];
    let mut frame = scene_frame(&scene, transform()?, &order);
    frame.lines = &lines;
    frame.stroke_slots = &slots;
    let mut gpu = renderer()?;
    let report = gpu.draw_scene_depth(frame)?;
    assert_eq!(report.fill.draws, 2);
    assert_eq!(report.depth.instanced_draws, 1);
    assert_eq!(report.depth.submits, 1);
    let p = pixel(&image(&gpu)?, 60, 60);
    assert!(p[0] <= 1 && (126..=128).contains(&p[1]) && (127..=129).contains(&p[2]));
    let order = [
        SceneItem::Fill(red),
        SceneItem::Fill(blue),
        SceneItem::Stroke(0),
    ];
    let mut frame = scene_frame(&scene, transform()?, &order);
    frame.lines = &lines;
    frame.stroke_slots = &slots;
    let report = gpu.draw_scene_depth(frame)?;
    assert_eq!(report.fill.draws, 1);
    assert_eq!(report.depth.instanced_draws, 1);
    assert_eq!(pixel(&image(&gpu)?, 60, 60), [0, 255, 0, 255]);
    Ok(())
}

/// Frozen 8-bin ramp with distinct under/over/bad sentinels, the same table
/// the image primitive's own fixtures use.
#[cfg(feature = "gpu-image")]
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

/// One flat-value image style: every texel normalizes to the same bin.
#[cfg(feature = "gpu-image")]
fn flat_style() -> ImageStyle {
    ImageStyle {
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        interp: InterpMode::Nearest,
        origin: Origin::Upper,
        lut: ramp_lut(8),
    }
}

/// The ramp LUT row a normalized value lands in, as straight (un-premultiplied)
/// `[r, g, b, a]` in `0..=1`.
///
/// The product stores premultiplied bytes, but `readback_depth` returns the
/// resolve already composited over the opaque clear colour, which is the
/// straight value over white. Modelling the expectation in straight alpha
/// keeps the arithmetic in one space instead of mixing the two.
#[cfg(feature = "gpu-image")]
fn ramp_row(bins: u32, index: u32) -> [f64; 4] {
    let lut = ramp_lut(bins);
    let row = lut.row(index);
    [
        f64::from(row[0]) / 255.0,
        f64::from(row[1]) / 255.0,
        f64::from(row[2]) / 255.0,
        f64::from(row[3]) / 255.0,
    ]
}

/// Straight-alpha source-over onto an opaque destination.
#[cfg_attr(not(feature = "gpu-image"), allow(dead_code))]
fn over(dst: [f64; 4], src: [f64; 4]) -> [f64; 4] {
    let keep = 1.0 - src[3];
    [
        src[0] * src[3] + dst[0] * keep,
        src[1] * src[3] + dst[1] * keep,
        src[2] * src[3] + dst[2] * keep,
        src[3] + dst[3] * keep,
    ]
}

/// Compare one straight-alpha expectation against a stored byte pixel.
#[cfg_attr(not(feature = "gpu-image"), allow(dead_code))]
fn assert_over(expected: [f64; 4], actual: [u8; 4], label: &str) {
    for channel in 0..4 {
        let want = (expected[channel] * 255.0).round();
        let got = f64::from(actual[channel]);
        assert!(
            (want - got).abs() <= 1.0,
            "{label} channel {channel}: want {want:.1} got {got:.1} in {actual:?}"
        );
    }
}

/// A fill batch may merge only fills that are adjacent in the final global
/// order. An image between two fills must split the batch, so the second fill
/// blends on top of the image instead of blending with the first below it.
///
/// The control pair (two adjacent fills, no image) still merges into one draw,
/// which keeps the barrier from being satisfied by simply never batching.
#[test]
#[cfg(feature = "gpu-image")]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn fill_image_fill_splits_the_batch_and_keeps_painter_order() -> Result<()> {
    // Two partially overlapping squares. Red covers data x 20..100, blue covers
    // data x 40..120, both on y 20..100, so there is a red-only strip, an
    // overlap strip and a blue-only strip. `pixel(x, y)` indexes row `127 - y`,
    // so y = 25 reads data y = 25, inside both squares.
    let mut fills = FillScene::new();
    let red = fills.insert(
        square(20.0, 20.0, 80.0)?,
        FillStyle {
            color: [255, 0, 0, 128],
            clip: None,
        },
    )?;
    let blue = fills.insert(
        square(40.0, 20.0, 80.0)?,
        FillStyle {
            color: [0, 0, 255, 128],
            clip: None,
        },
    )?;
    // A flat opaque image over the whole frame: one LUT row, alpha 1.
    let mut images = ImageScene::new();
    let id = images.insert((2, 2), ImageData::Scalar(vec![0.0; 4]), flat_style())?;
    let handles = [id];
    let draws = [ImageDraw::new([0.0, 128.0, 0.0, 128.0])];
    let mut gpu = renderer()?;

    // The readback is the resolve composited over the opaque white clear, so
    // the expectation starts from white and stacks the draws in painter order.
    let white = [1.0, 1.0, 1.0, 1.0];
    let red_src = [1.0, 0.0, 0.0, 128.0 / 255.0];
    let blue_src = [0.0, 0.0, 1.0, 128.0 / 255.0];
    // Value 0.0 normalizes to bin 0 of the frozen ramp, which is opaque blue.
    let image_src = ramp_row(8, 0);
    assert_eq!(image_src[3], 1.0, "the flat image must be opaque");

    // Control: adjacent fills merge into one draw.
    let merged_order = [SceneItem::Fill(red), SceneItem::Fill(blue)];
    let merged = gpu.draw_scene_depth(scene_frame(&fills, transform()?, &merged_order))?;
    assert_eq!(merged.fill.draws, 1, "adjacent fills must merge");
    let merged_image = image(&gpu)?;
    assert_over(
        over(over(white, red_src), blue_src),
        pixel(&merged_image, 70, 25),
        "merged overlap",
    );
    assert_over(
        over(white, red_src),
        pixel(&merged_image, 30, 25),
        "merged red only",
    );
    assert_over(
        over(white, blue_src),
        pixel(&merged_image, 110, 25),
        "merged blue only",
    );

    // Split: the image sits between the fills in the global order.
    let split_order = [
        SceneItem::Fill(red),
        SceneItem::Image(0),
        SceneItem::Fill(blue),
    ];
    let mut frame = scene_frame(&fills, transform()?, &split_order);
    frame.images = &images;
    frame.image_order = &handles;
    frame.image_draws = &draws;
    let split = gpu.draw_scene_depth(frame)?;
    assert_eq!(split.fill.draws, 2, "an image must split the fill batch");
    assert_eq!(split.image.draws, 1);
    let split_image = image(&gpu)?;
    // Overlap: red, then the opaque image, then blue on top of the image.
    assert_over(
        over(over(over(white, red_src), image_src), blue_src),
        pixel(&split_image, 70, 25),
        "split overlap",
    );
    // Red-only strip: red, then the opaque image on top of it.
    assert_over(
        over(over(white, red_src), image_src),
        pixel(&split_image, 30, 25),
        "split red then image",
    );
    // Blue-only strip: the image, then blue on top of it.
    assert_over(
        over(over(white, image_src), blue_src),
        pixel(&split_image, 110, 25),
        "split image then blue",
    );
    // The split overlap must differ from the merged one: that difference is
    // the whole point of the barrier, and it is what a merged batch loses.
    assert_ne!(
        pixel(&split_image, 70, 25),
        pixel(&merged_image, 70, 25),
        "an image between two fills must change the overlap colour"
    );

    // The same split order rendered twice must not re-upload or re-batch.
    let mut frame = scene_frame(&fills, transform()?, &split_order);
    frame.images = &images;
    frame.image_order = &handles;
    frame.image_draws = &draws;
    let hot = gpu.draw_scene_depth(frame)?;
    assert_eq!(hot.fill.geometry_bytes + hot.fill.parameter_bytes, 0);
    assert_eq!(hot.image.upload_bytes(), 0);
    assert_eq!(image(&gpu)?, split_image);
    Ok(())
}

#[test]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn failed_prepare_then_return_to_a_matches_cold_rebuild() -> Result<()> {
    let mut a = FillScene::new();
    let id = a.insert(square(20.0, 20.0, 30.0)?, FillStyle::default())?;
    let order = [SceneItem::Fill(id)];
    let mut gpu = renderer()?;
    gpu.draw_scene_depth(scene_frame(&a, transform()?, &order))?;
    let expected = image(&gpu)?;
    let mut b = FillScene::new();
    let foreign = b.insert(square(40.0, 40.0, 30.0)?, FillStyle::default())?;
    let invalid = [SceneItem::Fill(id), SceneItem::Fill(foreign)];
    assert!(gpu
        .draw_scene_depth(scene_frame(&a, transform()?, &invalid))
        .is_err());
    gpu.draw_scene_depth(scene_frame(&a, transform()?, &order))?;
    assert_eq!(image(&gpu)?, expected);
    let mut cold = renderer()?;
    cold.draw_scene_depth(scene_frame(&a, transform()?, &order))?;
    assert_eq!(image(&cold)?, expected);
    Ok(())
}

/// SC01: text, fill and image in one frame.
///
/// The three primitives share one command buffer and one submit. The text
/// overlay is encoded into the depth route's resolved view, so it lands on top
/// of both the fill and the image. A failed frame must leave no resident batch,
/// and the next legal frame must still draw all three.
#[test]
#[cfg(all(feature = "gpu-text", feature = "gpu-image"))]
#[ignore = "requires explicitly authorized DX12 image validation"]
fn text_fill_and_image_share_one_submit_and_recover() -> Result<()> {
    use matplotlib_gx_core::render::primitives::text::GlyphonPlacement;
    use matplotlib_gx_core::render::primitives::text::{
        TextBatchRequest, TextLabelId, TextLabelSpec,
    };
    use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};

    #[path = "../fixtures/gx-t1-text/manifest.rs"]
    mod manifest;

    let mut gpu = renderer()?;
    gpu.init_depth_text()?;
    let mut service =
        TextService::new(&manifest::latin_and_han(), TextLimits::default()).expect("fonts load");
    let (shaped, _) = service
        .measure_handle(
            "SC01",
            TextStyle {
                font_size_pt: 12.0,
                dpi: 100.0,
                weight: 400,
                italic: false,
                wrap: TextWrap::None,
            },
        )
        .expect("shapes");

    let mut fills = FillScene::new();
    let red = fills.insert(
        square(20.0, 20.0, 80.0)?,
        FillStyle {
            color: [255, 0, 0, 255],
            clip: None,
        },
    )?;
    let mut images = ImageScene::new();
    let id = images.insert((2, 2), ImageData::Scalar(vec![0.0; 4]), flat_style())?;
    let handles = [id];
    let draws = [ImageDraw::new([0.0, 128.0, 0.0, 128.0])];
    let order = [SceneItem::Fill(red), SceneItem::Image(0)];

    let request = TextBatchRequest {
        labels: vec![TextLabelSpec {
            id: TextLabelId::new(0, 0),
            shaped: std::sync::Arc::clone(&shaped),
            placement: GlyphonPlacement::from_gx_top_left(8.0, 8.0, 128),
            color: [0, 0, 0, 255],
            rotation_degrees: 0.0,
            visible: true,
            clip: None,
            painter_rank: 0,
        }],
        target_width_px: 128,
        target_height_px: 128,
    };

    let mut frame = scene_frame(&fills, transform()?, &order);
    frame.images = &images;
    frame.image_order = &handles;
    frame.image_draws = &draws;
    let text = gpu.prepare_depth_text_batch(&mut service, request.clone())?;
    let report = gpu.draw_scene_depth_with_text_batch(frame, text)?;
    assert_eq!(report.depth.submits, 1, "one frame is one submission");
    assert_eq!(report.fill.draws, 1);
    assert_eq!(report.image.draws, 1);
    let stats = gpu.last_text_stats().expect("stats recorded");
    assert_eq!(stats.areas, 1);
    assert_eq!(stats.passes, 1, "one overlay is one pass");
    let with_text = image(&gpu)?;

    // The same scene without text must differ: the overlay reached the frame.
    let mut bare_frame = scene_frame(&fills, transform()?, &order);
    bare_frame.images = &images;
    bare_frame.image_order = &handles;
    bare_frame.image_draws = &draws;
    let bare = gpu.draw_scene_depth(bare_frame)?;
    assert_eq!(bare.fill.draws, 1);
    let without_text = image(&gpu)?;
    assert_ne!(
        without_text, with_text,
        "text must reach the same target the fill and image resolved into"
    );

    // A rejected frame leaves no resident batch; the next legal frame draws.
    let mut empty = request.clone();
    empty.labels.clear();
    assert!(gpu.prepare_depth_text_batch(&mut service, empty).is_err());
    let mut frame = scene_frame(&fills, transform()?, &order);
    frame.images = &images;
    frame.image_order = &handles;
    frame.image_draws = &draws;
    let text = gpu.prepare_depth_text_batch(&mut service, request)?;
    let recovered = gpu.draw_scene_depth_with_text_batch(frame, text)?;
    assert_eq!(recovered.depth.submits, 1);
    assert_eq!(image(&gpu)?, with_text, "recovery redraws the same frame");
    Ok(())
}
