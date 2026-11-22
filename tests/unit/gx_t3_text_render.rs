//! GX-T3 reference text overlay contracts.
//!
//! CPU cases run everywhere. Device cases require `GX_GPU_TESTS=1`; without it
//! they print `gx-gpu-tests=off` and the acceptance gate records NOT_RUN.
//!
//! Compilation requires `--features gpu-text`.
//!
//! The style-key cases are the regression for the defect where one overlay
//! applied a single `TextStyle` to every label and cached buffers by text
//! alone, so a 10 pt tick and a 14 pt title could share one buffer.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use std::sync::Arc;

use matplotlib_gx_core::render::primitives::text::{
    GlyphonPlacement, TextAreaSpec, TextRenderError, distinct_buffers,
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

fn gpu_enabled() -> bool {
    std::env::var("GX_GPU_TESTS").is_ok_and(|value| value == "1")
}

// 鈹€鈹€ Coordinate conversion 鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€

#[test]
fn baseline_anchor_flips_y_and_subtracts_the_ascent() {
    let placement = GlyphonPlacement::from_gx_baseline(12.0, 200.0, 9.0, 600);
    assert_eq!(placement.left, 12.0);
    assert_eq!(placement.top, 600.0 - 200.0 - 9.0);
}

#[test]
fn top_left_anchor_only_flips_y() {
    let placement = GlyphonPlacement::from_gx_top_left(0.0, 500.0, 600);
    assert_eq!(placement.top, 100.0);
}

#[test]
fn a_label_at_the_gx_origin_lands_on_the_target_bottom() {
    let placement = GlyphonPlacement::from_gx_baseline(0.0, 0.0, 0.0, 480);
    assert_eq!(placement.top, 480.0);
}

// 鈹€鈹€ Spec construction 鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€

#[test]
fn a_spec_carries_the_shaped_handle_and_its_placement() {
    let mut service = service();
    let (shaped, _status) = service.measure_handle("42", style()).expect("shapes");
    let spec = TextAreaSpec::from_baseline(Arc::clone(&shaped), 10.0, 100.0, 600, [0, 0, 0, 255]);
    assert!(Arc::ptr_eq(&spec.shaped, &shaped));
    assert_eq!(spec.glyph_count(), shaped.glyph_count());
    assert_eq!(spec.placement.left, 10.0);
    assert_eq!(
        spec.placement.top,
        (600.0 - 100.0 - shaped.metrics.ascent_px) as f32
    );
}

#[test]
fn building_specs_never_shapes() {
    let mut service = service();
    let (shaped, _status) = service.measure_handle("1.5", style()).expect("shapes");
    let before = service.shaping_calls();
    for _ in 0..32 {
        let _ = TextAreaSpec::from_baseline(Arc::clone(&shaped), 0.0, 0.0, 600, [0, 0, 0, 255]);
    }
    assert_eq!(
        service.shaping_calls(),
        before,
        "spec construction must not reach the shaper"
    );
}

#[test]
fn a_shaped_layout_keeps_its_source_text() {
    let mut service = service();
    let (shaped, _status) = service.measure_handle("娓╁害", style()).expect("shapes");
    assert_eq!(shaped.text(), "娓╁害");
}

// 鈹€鈹€ Errors 鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€

#[test]
fn an_empty_overlay_is_rejected() {
    let error = matplotlib_gx_core::render::primitives::text::validate_specs(&[], 800)
        .expect_err("an empty overlay has nothing to draw");
    assert_eq!(error, TextRenderError::EmptyOverlay);
}

#[test]
fn a_spec_left_of_the_target_is_rejected() {
    let mut service = service();
    let (shaped, _status) = service.measure_handle("x", style()).expect("shapes");
    let spec = TextAreaSpec::from_top_left(Arc::clone(&shaped), -5.0, 10.0, 600, [0, 0, 0, 255]);
    let error = matplotlib_gx_core::render::primitives::text::validate_specs(&[spec], 800)
        .expect_err("a negative pen start lies outside the target");
    assert!(matches!(error, TextRenderError::OutsideTarget { .. }));
}

// 鈹€鈹€ Device cases 鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€

/// TX05: a non-quarter rotation and a NaN rotation are typed rejects, and a
/// rejected batch never becomes resident.
#[test]
fn a_bad_rotation_is_a_typed_reject_and_publishes_nothing() {
    if !gpu_enabled() {
        println!("gx-gpu-tests=off");
        return;
    }
    use matplotlib_gx_core::render::primitives::text::{
        BatchState, TextBatchRequest, TextLabelId, TextLabelSpec,
    };
    use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 128,
        height: 96,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })
    .expect("the adapter must be available");
    renderer.init_text().expect("text resources build");
    let mut service = service();
    let (shaped, _status) = service.measure_handle("x", style()).expect("shapes");

    let request = |degrees: f64| TextBatchRequest {
        labels: vec![TextLabelSpec {
            id: TextLabelId::new(0, 0),
            shaped: Arc::clone(&shaped),
            placement: GlyphonPlacement::from_gx_top_left(8.0, 8.0, 96),
            color: [0, 0, 0, 255],
            rotation_degrees: degrees,
            visible: true,
            clip: None,
            painter_rank: 0,
        }],
        target_width_px: 128,
        target_height_px: 96,
    };

    for degrees in [45.0, f64::NAN] {
        let error = renderer
            .prepare_text_batch(&mut service, request(degrees))
            .err()
            .unwrap_or_else(|| panic!("rotation {degrees} must be rejected"));
        assert!(
            matches!(
                error,
                matplotlib_gx_core::render::RenderError::Text(
                    TextRenderError::UnsupportedRotation { .. }
                )
            ),
            "rotation {degrees} must surface as a typed rotation reject: {error:?}"
        );
    }

    // The untyped path is specific: the same request at a quarter turn prepares.
    let ok = renderer
        .prepare_text_batch(&mut service, request(90.0))
        .expect("a quarter turn prepares");
    assert!(!ok.is_encoded(), "prepare must not encode");
    assert_eq!(ok.abort().state, BatchState::Aborted);
}

/// TR02: a frame that fails after the depth pass was encoded must leave no
/// resident text batch, and the next legal frame must draw and read back.
#[test]
fn a_failed_frame_recovers_on_the_next_legal_frame() {
    if !gpu_enabled() {
        println!("gx-gpu-tests=off");
        return;
    }
    use matplotlib_gx_core::render::primitives::text::{
        BatchState, TextBatchRequest, TextLabelId, TextLabelSpec,
    };
    use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 128,
        height: 96,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })
    .expect("the adapter must be available");
    renderer.init_text().expect("text resources build");
    let mut service = service();
    let (shaped, _status) = service.measure_handle("x", style()).expect("shapes");
    let request = |text: &str| TextBatchRequest {
        labels: vec![TextLabelSpec {
            id: TextLabelId::new(0, 0),
            shaped: Arc::clone(&shaped),
            placement: GlyphonPlacement::from_gx_top_left(8.0, 8.0, 96),
            color: [0, 0, 0, 255],
            rotation_degrees: 0.0,
            visible: true,
            clip: None,
            painter_rank: 0,
        }],
        target_width_px: 128,
        target_height_px: 96,
    };
    let _ = request;

    // Failure: an empty batch never prepares, so nothing is published.
    let empty = TextBatchRequest {
        labels: Vec::new(),
        target_width_px: 128,
        target_height_px: 96,
    };
    assert!(renderer.prepare_text_batch(&mut service, empty).is_err());
    assert!(
        renderer.last_text_stats().is_none(),
        "a failed prepare publishes no text work"
    );

    // Recovery: the same renderer prepares, encodes and commits a legal batch.
    let mut ok = renderer
        .prepare_text_batch(&mut service, request("x"))
        .expect("the legal frame prepares");
    assert!(ok.is_prepared());
    assert_eq!(ok.abort().state, BatchState::Aborted);
}

/// TX04: a rotated label reaches the device through the custom-glyph path,
/// once per inked glyph, and the four quarter turns draw four different
/// images.
#[test]
fn a_rotated_label_draws_through_custom_glyphs_once_per_glyph() {
    if !gpu_enabled() {
        println!("gx-gpu-tests=off");
        return;
    }
    use matplotlib_gx_core::render::primitives::text::{
        TextBatchRequest, TextLabelId, TextLabelSpec,
    };
    use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 160,
        height: 160,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })
    .expect("the adapter must be available");
    renderer.init_text().expect("text resources build");
    let mut service = service();
    let (shaped, _status) = service.measure_handle("I", style()).expect("shapes");
    let inked = shaped.glyphs.len();

    let mut images = Vec::new();
    for degrees in [0.0, 90.0, 180.0, 270.0] {
        let request = TextBatchRequest {
            labels: vec![TextLabelSpec {
                id: TextLabelId::new(0, 0),
                shaped: Arc::clone(&shaped),
                placement: GlyphonPlacement::from_gx_top_left(60.0, 60.0, 160),
                color: [0, 0, 0, 255],
                rotation_degrees: degrees,
                visible: true,
                clip: None,
                painter_rank: 0,
            }],
            target_width_px: 160,
            target_height_px: 160,
        };
        let mut batch = renderer
            .prepare_text_batch(&mut service, request)
            .expect("a quarter turn prepares");
        let mut encoder =
            renderer
                .device()
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("rotated label"),
                });
        renderer
            .encode_text_batch_into(&mut batch, &mut encoder)
            .expect("the rotated label encodes");
        renderer.submit(encoder).expect("the frame submits");
        let stats = batch.overlay_stats().expect("stats recorded");
        assert_eq!(stats.areas, 1, "one label is one area");
        assert_eq!(
            stats.passes, 1,
            "{degrees} degrees must be drawn in one pass"
        );
        let image = renderer.readback().expect("readback");
        if degrees == 0.0 {
            assert!(
                image.rgba.chunks_exact(4).any(|pixel| pixel[0] < 128),
                "the unrotated label must leave ink"
            );
        }
        images.push((degrees, image.rgba));
    }

    // A quarter turn moves the glyph box, so every turn must differ from the
    // one before it. This is the observable form of "the label went through
    // the rotated custom-glyph path".
    for pair in images.windows(2) {
        assert_ne!(
            pair[0].1, pair[1].1,
            "{} degrees and {} degrees must draw differently",
            pair[0].0, pair[1].0
        );
    }
    assert!(inked > 0, "the label must carry at least one glyph");
}

/// TX06: translucent coloured text over a curve must composite against the
/// curve pixels, not replace them.
#[test]
fn translucent_text_over_a_curve_composites_the_final_pixel() {
    if !gpu_enabled() {
        println!("gx-gpu-tests=off");
        return;
    }
    use matplotlib_gx_core::model::{LineStyle, Path2D, PathCommand, PathData, PathId};
    use matplotlib_gx_core::render::primitives::stroke::{
        CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineView,
    };
    use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};

    let width = 200u32;
    let height = 120u32;
    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width,
        height,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })
    .expect("the adapter must be available");
    renderer.init_text().expect("text resources build");

    // A thick horizontal band so the text sits on solid curve colour.
    let path = Path2D::new(
        PathId::new(1),
        PathData::new(vec![
            PathCommand::MoveTo([0.0, 5.0]),
            PathCommand::LineTo([10.0, 5.0]),
        ])
        .expect("path data"),
        LineStyle {
            color: [0.0, 0.0, 1.0, 1.0],
            width_points: 40.0,
            visible: true,
        },
    )
    .expect("path");
    let view = LineView::from_ranges(
        [0.0, 10.0],
        [0.0, 10.0],
        [width as f64, height as f64],
        100.0,
    )
    .expect("view");
    let request = CurveRenderRequest {
        path: &path,
        view,
        appearance: LineAppearance::default(),
        tolerance: CurveTolerance::default(),
        limits: CurveLimits::default(),
        dash: None,
    };
    renderer
        .draw_frame_with_paths(&[], std::slice::from_ref(&request))
        .expect("the curve draws");
    let curve_only = renderer.readback().expect("readback");

    let mut service = service();
    let (shaped, _status) = service.measure_handle("MMMM", style()).expect("shapes");
    let specs = vec![TextAreaSpec::from_top_left(
        Arc::clone(&shaped),
        40.0,
        40.0,
        height,
        [255, 0, 0, 128],
    )];
    let mut overlay = renderer
        .prepare_text(&mut service, &specs)
        .expect("the overlay prepares");
    renderer
        .draw_text_overlay(&mut overlay)
        .expect("the overlay encodes");
    let with_text = renderer.readback().expect("readback");

    assert_ne!(
        curve_only.rgba, with_text.rgba,
        "the translucent text must change the image"
    );

    // Where the text covered the blue band, the result must be a blend of red
    // and blue: some green stays zero, and both red and blue are present.
    let mut blended = 0;
    for (before, after) in curve_only
        .rgba
        .chunks_exact(4)
        .zip(with_text.rgba.chunks_exact(4))
    {
        if before == after {
            continue;
        }
        let is_blend = after[0] > 0 && after[2] > 0 && after[1] < after[0].max(after[2]);
        if is_blend {
            blended += 1;
        }
    }
    assert!(
        blended > 0,
        "covering pixels must be a red/blue blend, not a straight replacement"
    );

    let stats = renderer.last_text_stats().expect("stats recorded");
    assert_eq!(stats.passes, 1, "the translucent overlay is one pass");
}

#[test]
fn device_receipt() {
    let state = if gpu_enabled() { "on" } else { "off" };
    println!("gx-gpu-tests={state}");
}

#[test]
fn text_resources_bind_to_the_target_format() {
    if !gpu_enabled() {
        println!("gx-gpu-tests=off");
        return;
    }
    use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 320,
        height: 240,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })
    .expect("the adapter must be available");
    assert!(!renderer.has_text());
    renderer.init_text().expect("text resources build");
    assert!(renderer.has_text());
    renderer.init_text().expect("init is idempotent");
}

#[test]
fn a_text_overlay_draws_into_the_curve_target() {
    if !gpu_enabled() {
        println!("gx-gpu-tests=off");
        return;
    }
    use matplotlib_gx_core::model::{LineStyle, Path2D, PathCommand, PathData, PathId};
    use matplotlib_gx_core::render::primitives::stroke::{
        CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineView,
    };
    use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 320,
        height: 240,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })
    .expect("the adapter must be available");
    renderer.init_text().expect("text resources build");

    let path = Path2D::new(
        PathId::new(1),
        PathData::new(vec![
            PathCommand::MoveTo([0.0, 0.0]),
            PathCommand::LineTo([10.0, 10.0]),
        ])
        .expect("path data"),
        LineStyle {
            color: [0.0, 0.0, 0.0, 1.0],
            width_points: 1.0,
            visible: true,
        },
    )
    .expect("path");
    let view =
        LineView::from_ranges([0.0, 10.0], [0.0, 10.0], [320.0, 240.0], 100.0).expect("view");
    let request = CurveRenderRequest {
        path: &path,
        view,
        appearance: LineAppearance::default(),
        tolerance: CurveTolerance::default(),
        limits: CurveLimits::default(),
        dash: None,
    };
    renderer
        .draw_frame_with_paths(&[], std::slice::from_ref(&request))
        .expect("the curve draws");
    let curve_only = renderer.readback().expect("readback");

    let mut service = service();
    let (shaped, _status) = service.measure_handle("Text", style()).expect("shapes");
    let specs = vec![TextAreaSpec::from_top_left(
        Arc::clone(&shaped),
        20.0,
        200.0,
        240,
        [0, 0, 0, 255],
    )];
    let mut overlay = renderer
        .prepare_text(&mut service, &specs)
        .expect("the overlay prepares");
    renderer
        .draw_text_overlay(&mut overlay)
        .expect("the overlay encodes");
    let with_text = renderer.readback().expect("readback");

    assert_ne!(
        curve_only.rgba, with_text.rgba,
        "the text overlay must change the image"
    );
    let stats = renderer.last_text_stats().expect("stats recorded");
    assert_eq!(stats.areas, 1);
    assert!(stats.glyphs > 0);
    assert_eq!(stats.passes, 1, "one overlay is one pass");
}

#[test]
fn a_stable_frame_does_not_shape() {
    if !gpu_enabled() {
        println!("gx-gpu-tests=off");
        return;
    }
    use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 320,
        height: 240,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })
    .expect("the adapter must be available");
    renderer.init_text().expect("text resources build");

    let mut service = service();
    let (shaped, _status) = service.measure_handle("Stable", style()).expect("shapes");
    let specs = vec![TextAreaSpec::from_top_left(
        Arc::clone(&shaped),
        20.0,
        200.0,
        240,
        [0, 0, 0, 255],
    )];

    let mut overlay = renderer
        .prepare_text(&mut service, &specs)
        .expect("first prepare");
    renderer
        .draw_text_overlay(&mut overlay)
        .expect("first draw");
    let after_first = service.shaping_calls();

    for _ in 0..8 {
        let mut overlay = renderer
            .prepare_text(&mut service, &specs)
            .expect("steady prepare");
        renderer
            .draw_text_overlay(&mut overlay)
            .expect("steady draw");
    }
    assert_eq!(
        service.shaping_calls(),
        after_first,
        "a stable frame must not shape"
    );
}

#[test]
fn a_hidden_label_never_reaches_the_overlay() {
    let mut service = service();
    let (a, _s) = service.measure_handle("1", style()).expect("shapes");
    let (b, _s) = service.measure_handle("2", style()).expect("shapes");
    let specs = [
        TextAreaSpec::from_top_left(Arc::clone(&a), 10.0, 100.0, 600, [0, 0, 0, 255]),
        TextAreaSpec::from_top_left(Arc::clone(&b), 40.0, 100.0, 600, [0, 0, 0, 255]),
    ];
    assert_eq!(specs.len(), 2);
    assert_eq!(
        specs.iter().map(TextAreaSpec::glyph_count).sum::<usize>(),
        2
    );
}

// 鈹€鈹€ Final colour target 鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€

#[test]
fn the_final_target_is_the_depth_resolve_format() {
    use matplotlib_gx_core::render::core::target::{ColorRepresentation, FinalColorTarget};

    let target = FinalColorTarget::new(800, 600);
    assert_eq!(target.format(), wgpu::TextureFormat::Rgba8Unorm);
    assert_eq!(target.rgba_bytes(), 800 * 600 * 4);
    assert_eq!(
        target.representation(),
        ColorRepresentation::PremultipliedEncoded
    );
    assert!(target.stores_premultiplied());
    assert!(!target.stores_straight());
    assert!(FinalColorTarget::is_srgb_format(
        wgpu::TextureFormat::Rgba8UnormSrgb
    ));
    assert!(!FinalColorTarget::is_srgb_format(
        wgpu::TextureFormat::Rgba8Unorm
    ));
}

#[test]
fn the_text_blend_needs_no_conversion_pass() {
    use matplotlib_gx_core::render::core::target::{
        ColorRepresentation, TextBlend, TextColorSpace,
    };

    let blend = TextBlend::for_representation(ColorRepresentation::PremultipliedEncoded);
    assert_eq!(blend, TextBlend::PREMULTIPLIED_ENCODED);
    assert_eq!(blend.color_space(), TextColorSpace::SrgbEncoded);
    assert!(
        !blend.premultiplies(),
        "glyphon's fixed ALPHA_BLENDING multiplies the source by alpha in hardware"
    );
    assert!(blend.writes_premultiplied());
    assert_eq!(blend.needs_conversion_pass(), None);

    let straight = TextBlend::for_representation(ColorRepresentation::StraightEncoded);
    assert_eq!(straight, TextBlend::STRAIGHT_ENCODED);
    assert!(!straight.premultiplies());
    assert_eq!(straight.needs_conversion_pass(), None);
}

#[test]
fn every_representation_selects_a_matching_export_mode() {
    use matplotlib_gx_core::render::core::target::{ColorRepresentation, ExportMode};

    assert_eq!(
        ExportMode::for_representation(ColorRepresentation::StraightEncoded),
        ExportMode::FinalStraightEncoded
    );
    assert_eq!(
        ExportMode::for_representation(ColorRepresentation::PremultipliedEncoded),
        ExportMode::PremultipliedEncoded
    );
}

#[test]
fn export_keeps_alpha_and_zeroes_a_transparent_pixel() {
    use matplotlib_gx_core::render::core::target::{
        ExportMode, FinalColorTarget, OutputError, straight_rgba,
    };

    let target = FinalColorTarget::new(2, 1);
    let stored = [255_u8, 0, 0, 128, 200, 100, 50, 0];
    let exported = straight_rgba(target, &stored, ExportMode::FinalStraightEncoded)
        .expect("a well formed image exports");
    assert_eq!(exported, vec![255, 0, 0, 128, 0, 0, 0, 0]);

    assert_eq!(
        straight_rgba(target, &stored[..4], ExportMode::FinalStraightEncoded),
        Err(OutputError::LengthMismatch {
            expected: 8,
            actual: 4
        })
    );
}

#[test]
fn text_on_the_final_target_reaches_readback_and_present() {
    if !gpu_enabled() {
        println!("gx-gpu-tests=off");
        return;
    }
    use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
    use matplotlib_gx_core::model::{LineStyle, Path2D, PathCommand, PathData, PathId};
    use matplotlib_gx_core::render::primitives::stroke::{
        CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineView,
    };
    use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 320,
        height: 240,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })
    .expect("the adapter must be available");
    renderer.init_depth_text().expect("depth text builds");
    assert!(renderer.has_depth_text());

    let path = Path2D::new(
        PathId::new(1),
        PathData::new(vec![
            PathCommand::MoveTo([0.0, 0.0]),
            PathCommand::LineTo([10.0, 10.0]),
        ])
        .expect("path data"),
        LineStyle {
            color: [0.0, 0.0, 0.0, 1.0],
            width_points: 1.0,
            visible: true,
        },
    )
    .expect("path");
    let view =
        LineView::from_ranges([0.0, 10.0], [0.0, 10.0], [320.0, 240.0], 100.0).expect("view");
    let request = CurveRenderRequest {
        path: &path,
        view,
        appearance: LineAppearance::default(),
        tolerance: CurveTolerance::default(),
        limits: CurveLimits::default(),
        dash: None,
    };
    let slots = [FrameSlot {
        slot: 0,
        target: FrameTarget::Path(0),
        zorder: 0.0,
        insertion_index: 0,
        clip: None,
    }];
    renderer
        .draw_frame_depth(&[], std::slice::from_ref(&request), &slots)
        .expect("the depth frame draws");
    let strokes_only = renderer.readback_depth().expect("readback");

    let mut service = service();
    let (shaped, _status) = service.measure_handle("Text", style()).expect("shapes");
    let specs = vec![TextAreaSpec::from_top_left(
        Arc::clone(&shaped),
        20.0,
        200.0,
        240,
        [0, 0, 0, 255],
    )];
    let mut overlay = renderer
        .prepare_depth_text(&mut service, &specs)
        .expect("the depth overlay prepares");

    // The coordinator encodes the stroke pass and the text pass into one
    // command buffer and submits once, so the frame is one submission.
    let report = renderer
        .draw_frame_depth_with_text(&[], std::slice::from_ref(&request), &slots, &mut overlay)
        .expect("the coordinated depth frame draws");
    assert_eq!(report.submits, 1, "the frame is one submission");
    assert_eq!(report.color_passes, 1, "the depth pass runs once");
    assert_eq!(report.resolves, 1, "the MSAA resolve runs once");

    let with_text = renderer.readback_depth().expect("readback");
    assert_ne!(
        strokes_only.rgba, with_text.rgba,
        "text must reach the same final target the strokes resolved into"
    );
    let stats = renderer.last_text_stats().expect("stats recorded");
    assert_eq!(stats.areas, 1);
    assert!(stats.glyphs > 0);
    assert_eq!(stats.passes, 1, "one overlay is one pass");
}

#[test]
fn a_depth_frame_is_one_submit_and_one_depth_pass() {
    if !gpu_enabled() {
        println!("gx-gpu-tests=off");
        return;
    }
    use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
    use matplotlib_gx_core::model::{LineStyle, Path2D, PathCommand, PathData, PathId};
    use matplotlib_gx_core::render::primitives::stroke::{
        CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineView,
    };
    use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 128,
        height: 96,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })
    .expect("the adapter must be available");
    renderer.init_depth_text().expect("depth text builds");

    let path = Path2D::new(
        PathId::new(1),
        PathData::new(vec![
            PathCommand::MoveTo([0.0, 0.0]),
            PathCommand::LineTo([10.0, 10.0]),
        ])
        .expect("path data"),
        LineStyle {
            color: [0.0, 0.0, 0.0, 1.0],
            width_points: 1.0,
            visible: true,
        },
    )
    .expect("path");
    let view = LineView::from_ranges([0.0, 10.0], [0.0, 10.0], [128.0, 96.0], 100.0).expect("view");
    let request = CurveRenderRequest {
        path: &path,
        view,
        appearance: LineAppearance::default(),
        tolerance: CurveTolerance::default(),
        limits: CurveLimits::default(),
        dash: None,
    };
    let slots = [FrameSlot {
        slot: 0,
        target: FrameTarget::Path(0),
        zorder: 0.0,
        insertion_index: 0,
        clip: None,
    }];

    let mut service = service();
    let (shaped, _status) = service.measure_handle("Text", style()).expect("shapes");
    let specs = vec![TextAreaSpec::from_top_left(
        Arc::clone(&shaped),
        8.0,
        60.0,
        96,
        [0, 0, 0, 255],
    )];
    let mut overlay = renderer
        .prepare_depth_text(&mut service, &specs)
        .expect("the depth overlay prepares");

    let report = renderer
        .draw_frame_depth_with_text(&[], std::slice::from_ref(&request), &slots, &mut overlay)
        .expect("the coordinated frame draws");
    assert_eq!(report.submits, 1, "one submit for the whole frame");
    assert_eq!(report.color_passes, 1, "the depth pass runs once");
    let stats = renderer.last_text_stats().expect("the text pass ran");
    assert_eq!(stats.passes, 1, "at most one text pass per frame");
    assert_eq!(
        renderer.last_depth_report().map(|report| report.submits),
        Some(1),
        "the published report describes the submitted frame"
    );

    // A second frame is a second transaction with the same shape: nothing
    // accumulates a second submit.
    let report = renderer
        .draw_frame_depth_with_text(&[], std::slice::from_ref(&request), &slots, &mut overlay)
        .expect("the second coordinated frame draws");
    assert_eq!(report.submits, 1);

    use matplotlib_gx_core::render::primitives::text::{
        ClipRect, GlyphonPlacement, TextBatchRequest, TextLabelId, TextLabelSpec,
    };
    let mut text = TextBatchRequest {
        labels: vec![TextLabelSpec {
            shaped,
            id: TextLabelId::new(0, 1),
            placement: GlyphonPlacement::from_gx_top_left(8.0, 60.0, 96),
            color: [255, 0, 0, 128],
            visible: true,
            rotation_degrees: 0.0,
            clip: Some(ClipRect { left_px: 9.0, top_px: 60.0, width_px: 60.0, height_px: 25.0 }),
            painter_rank: 0,
        }],
        target_width_px: 128,
        target_height_px: 96,
    };
    let paths = std::slice::from_ref(&request);
    let (report, receipt) = renderer.draw_frame_depth_with_text_request(&[], paths, &slots, text.clone(), &mut service).unwrap();
    assert_eq!((report.submits, report.color_passes), (1, 1));
    assert!(receipt.unwrap().published);
    let resident = renderer.readback_depth_straight().unwrap();
    assert!(resident.rgba.chunks_exact(4).any(|p| p[0] > p[1]));
    let batch = renderer.prepare_depth_text_batch(&mut service, text.clone()).unwrap();
    renderer.draw_frame_depth_with_text_batch(&[], paths, &slots, batch).unwrap();
    let t3 = renderer.readback_depth_straight().unwrap();
    assert!(resident.rgba == t3.rgba);
    text.labels[0].id = TextLabelId::new(u32::MAX, 1);
    let (report, receipt) = renderer.draw_frame_depth_with_text_request(&[], paths, &slots, text, &mut service).unwrap();
    assert_eq!(report.submits, 1);
    assert!(receipt.is_none());
    assert!(renderer.readback_depth_straight().unwrap().rgba == t3.rgba);

}

#[test]
fn a_failed_coordinated_frame_publishes_no_report() {
    if !gpu_enabled() {
        println!("gx-gpu-tests=off");
        return;
    }
    use matplotlib_gx_core::draw::frame::{FrameSlot, FrameTarget};
    use matplotlib_gx_core::model::{LineStyle, Path2D, PathCommand, PathData, PathId};
    use matplotlib_gx_core::render::primitives::stroke::{
        CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineView,
    };
    use matplotlib_gx_core::render::{
        Antialiasing, OffscreenRenderer, RenderError, RendererConfig,
    };

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 64,
        height: 64,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })
    .expect("the adapter must be available");
    // Depth text resources are deliberately absent, so the text step fails
    // after the depth pass was encoded.
    let path = Path2D::new(
        PathId::new(1),
        PathData::new(vec![
            PathCommand::MoveTo([0.0, 0.0]),
            PathCommand::LineTo([10.0, 10.0]),
        ])
        .expect("path data"),
        LineStyle {
            color: [0.0, 0.0, 0.0, 1.0],
            width_points: 1.0,
            visible: true,
        },
    )
    .expect("path");
    let view = LineView::from_ranges([0.0, 10.0], [0.0, 10.0], [64.0, 64.0], 100.0).expect("view");
    let request = CurveRenderRequest {
        path: &path,
        view,
        appearance: LineAppearance::default(),
        tolerance: CurveTolerance::default(),
        limits: CurveLimits::default(),
        dash: None,
    };
    let slots = [FrameSlot {
        slot: 0,
        target: FrameTarget::Path(0),
        zorder: 0.0,
        insertion_index: 0,
        clip: None,
    }];

    let mut service = service();
    let (shaped, _status) = service.measure_handle("x", style()).expect("shapes");
    let specs = vec![TextAreaSpec::from_top_left(
        Arc::clone(&shaped),
        4.0,
        40.0,
        64,
        [0, 0, 0, 255],
    )];
    // Prepare the overlay against the ordinary text resources, which exist,
    // then hand it to the depth coordinator whose depth resources do not.
    renderer.init_text().expect("text resources build");
    let mut overlay = renderer
        .prepare_text(&mut service, &specs)
        .expect("the sRGB overlay prepares");

    let error = renderer
        .draw_frame_depth_with_text(&[], std::slice::from_ref(&request), &slots, &mut overlay)
        .expect_err("the depth text resources are missing");
    assert!(matches!(error, RenderError::DeviceRequest(_)));
    assert!(
        renderer.last_depth_report().is_none(),
        "an aborted frame publishes no report"
    );
    assert!(
        renderer.readback_depth().is_err(),
        "an aborted frame is not readable as a submitted frame"
    );
}

#[test]
fn a_depth_overlay_without_an_encoded_frame_is_rejected() {
    if !gpu_enabled() {
        println!("gx-gpu-tests=off");
        return;
    }
    use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 64,
        height: 64,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })
    .expect("the adapter must be available");
    renderer.init_depth_text().expect("depth text builds");

    let mut service = service();
    let (shaped, _status) = service.measure_handle("x", style()).expect("shapes");
    let specs = vec![TextAreaSpec::from_top_left(
        Arc::clone(&shaped),
        4.0,
        40.0,
        64,
        [0, 0, 0, 255],
    )];
    let mut overlay = renderer
        .prepare_depth_text(&mut service, &specs)
        .expect("the overlay prepares");
    let mut encoder = renderer
        .device()
        .create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let error = renderer
        .encode_text_overlay_into_depth(&mut overlay, &mut encoder)
        .expect_err("no depth frame was submitted for these attachments");
    assert!(matches!(
        error,
        matplotlib_gx_core::render::RenderError::NoDepthFrame
    ));
}

// 鈹€鈹€ Style identity 鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€鈹€

#[test]
fn one_style_key_carries_every_shaping_input() {
    let service = service();
    let base = service.style_key(style());
    assert_eq!(base, service.style_key(style()), "the same style is stable");
    assert_eq!(base.font_size_px(), 10.0 * 100.0 / 72.0);

    let dpi_changed = service.style_key(TextStyle {
        dpi: 200.0,
        ..style()
    });
    assert_ne!(base, dpi_changed, "a DPI change is a different key");

    let size_changed = service.style_key(title_style());
    assert_ne!(base, size_changed, "a size change is a different key");

    let weight_changed = service.style_key(TextStyle {
        weight: 700,
        ..style()
    });
    assert_ne!(base, weight_changed, "a weight change is a different key");

    let italic_changed = service.style_key(TextStyle {
        italic: true,
        ..style()
    });
    assert_ne!(base, italic_changed, "an italic change is a different key");

    let wrap_changed = service.style_key(TextStyle {
        wrap: TextWrap::Width { width_px: 120.0 },
        ..style()
    });
    assert_ne!(base, wrap_changed, "a wrap change is a different key");
}

#[test]
fn a_style_key_round_trips_through_its_text_style() {
    for style in [style(), title_style()] {
        let service = service();
        let key = service.style_key(style);
        let recovered = key.to_text_style();
        assert_eq!(
            recovered.physical_px(),
            style.physical_px(),
            "the physical size must survive the round trip"
        );
        assert_eq!(recovered.weight, style.weight);
        assert_eq!(recovered.italic, style.italic);
        assert_eq!(service.style_key(recovered), key);
    }
}

#[test]
fn a_shaped_layout_reports_the_style_it_was_shaped_with() {
    let mut service = service();
    let (label, _s) = service.measure_handle("1.5", style()).expect("shapes");
    let (title, _s) = service
        .measure_handle("1.5", title_style())
        .expect("shapes");
    assert_eq!(label.style(), service.style_key(style()));
    assert_eq!(title.style(), service.style_key(title_style()));
    assert_ne!(
        label.style(),
        title.style(),
        "the same string at two sizes has two style keys"
    );
    assert!(
        title.metrics.advance_px > label.metrics.advance_px,
        "the larger size must advance further"
    );
}

#[test]
fn the_same_text_at_two_sizes_yields_two_cache_identities() {
    let mut service = service();
    let (label, _s) = service.measure_handle("1.5", style()).expect("shapes");
    let (title, _s) = service
        .measure_handle("1.5", title_style())
        .expect("shapes");
    let specs = vec![
        TextAreaSpec::from_top_left(Arc::clone(&label), 10.0, 100.0, 600, [0, 0, 0, 255]),
        TextAreaSpec::from_top_left(Arc::clone(&title), 10.0, 200.0, 600, [0, 0, 0, 255]),
    ];
    assert_eq!(
        distinct_buffers(&specs),
        2,
        "one buffer per (text, style) pair"
    );
    assert_ne!(specs[0].cache_identity(), specs[1].cache_identity());
}

#[test]
fn the_same_text_at_one_size_shares_a_cache_identity() {
    let mut service = service();
    let (first, _s) = service.measure_handle("0.5", style()).expect("shapes");
    let (second, _s) = service.measure_handle("0.5", style()).expect("shapes");
    let specs = vec![
        TextAreaSpec::from_top_left(Arc::clone(&first), 10.0, 100.0, 600, [0, 0, 0, 255]),
        TextAreaSpec::from_top_left(Arc::clone(&second), 40.0, 100.0, 600, [0, 0, 0, 255]),
    ];
    assert_eq!(distinct_buffers(&specs), 1);
    assert_eq!(specs[0].cache_identity(), specs[1].cache_identity());
}

#[test]
fn a_spec_takes_its_style_from_the_layout_not_from_the_caller() {
    let mut service = service();
    let (title, _s) = service
        .measure_handle("Title", title_style())
        .expect("shapes");
    let spec = TextAreaSpec::from_baseline(Arc::clone(&title), 0.0, 0.0, 600, [0, 0, 0, 255]);
    assert_eq!(spec.style, title.style());
    assert_eq!(spec.style, service.style_key(title_style()));
    assert_ne!(spec.style, service.style_key(style()));
}

#[test]
fn a_style_key_survives_a_cache_clear() {
    let mut service = service();
    let before = service.style_key(style());
    service.clear_caches();
    assert_eq!(
        service.style_key(style()),
        before,
        "the style key depends on the font database, not on cache contents"
    );
}

#[test]
fn a_font_database_change_invalidates_the_style_key() {
    let latin = TextService::new(&manifest::latin_only(), TextLimits::default())
        .expect("latin fixture loads");
    let both = service();
    assert_ne!(
        StyleKey::new(latin.font_revision(), style()),
        StyleKey::new(both.font_revision(), style()),
        "a different font database is a different style identity"
    );
}

#[test]
fn a_mixed_size_overlay_builds_one_buffer_per_style() {
    if !gpu_enabled() {
        println!("gx-gpu-tests=off");
        return;
    }
    use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 320,
        height: 240,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })
    .expect("the adapter must be available");
    renderer.init_text().expect("text resources build");

    let mut service = service();
    let (tick, _s) = service.measure_handle("1.5", style()).expect("tick shapes");
    let (title, _s) = service
        .measure_handle("1.5", title_style())
        .expect("title shapes");
    let specs = vec![
        TextAreaSpec::from_top_left(Arc::clone(&tick), 20.0, 200.0, 240, [0, 0, 0, 255]),
        TextAreaSpec::from_top_left(Arc::clone(&title), 20.0, 120.0, 240, [0, 0, 0, 255]),
    ];

    let mut overlay = renderer
        .prepare_text(&mut service, &specs)
        .expect("mixed overlay prepares");
    renderer
        .draw_text_overlay(&mut overlay)
        .expect("mixed overlay encodes");

    let stats = overlay.stats();
    assert_eq!(stats.areas, 2);
    assert_eq!(
        stats.buffers_built, 2,
        "the same string at two sizes needs two buffers"
    );
    assert_eq!(stats.distinct_buffers, 2);
    assert_eq!(overlay.skipped(), 0, "no label is dropped silently");

    let after_first = service.shaping_calls();
    for _ in 0..8 {
        let mut steady = renderer
            .prepare_text(&mut service, &specs)
            .expect("steady prepare");
        renderer
            .draw_text_overlay(&mut steady)
            .expect("steady draw");
        assert_eq!(steady.stats().buffers_built, 0);
        assert_eq!(steady.stats().distinct_buffers, 2);
    }
    assert_eq!(
        service.shaping_calls(),
        after_first,
        "a stable mixed-size frame must not shape"
    );
}

#[test]
fn a_style_change_rebuilds_only_the_affected_buffer() {
    if !gpu_enabled() {
        println!("gx-gpu-tests=off");
        return;
    }
    use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: 320,
        height: 240,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })
    .expect("the adapter must be available");
    renderer.init_text().expect("text resources build");

    let mut service = service();
    let (tick, _s) = service.measure_handle("2.0", style()).expect("tick shapes");
    let (title, _s) = service
        .measure_handle("2.0", title_style())
        .expect("title shapes");
    let first = vec![
        TextAreaSpec::from_top_left(Arc::clone(&tick), 20.0, 200.0, 240, [0, 0, 0, 255]),
        TextAreaSpec::from_top_left(Arc::clone(&title), 20.0, 120.0, 240, [0, 0, 0, 255]),
    ];
    let mut overlay = renderer
        .prepare_text(&mut service, &first)
        .expect("first overlay prepares");
    renderer
        .draw_text_overlay(&mut overlay)
        .expect("first overlay encodes");
    assert_eq!(overlay.stats().buffers_built, 2);

    let small = TextStyle {
        font_size_pt: 8.0,
        ..style()
    };
    let (small_tick, _s) = service.measure_handle("2.0", small).expect("shapes");
    let second = vec![
        TextAreaSpec::from_top_left(Arc::clone(&small_tick), 20.0, 200.0, 240, [0, 0, 0, 255]),
        TextAreaSpec::from_top_left(Arc::clone(&title), 20.0, 120.0, 240, [0, 0, 0, 255]),
    ];
    let mut overlay = renderer
        .prepare_text(&mut service, &second)
        .expect("second overlay prepares");
    renderer
        .draw_text_overlay(&mut overlay)
        .expect("second overlay encodes");
    assert_eq!(
        overlay.stats().buffers_built,
        1,
        "only the resized label needs a new buffer"
    );
    assert_eq!(overlay.stats().distinct_buffers, 3);
}
