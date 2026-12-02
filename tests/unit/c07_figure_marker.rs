//! Mandatory hardware gate for resident markers inside an ordered Figure.
#![allow(clippy::expect_used, clippy::unwrap_used)]
use matplotlib_gx_core::draw::clip::ClipRect;
use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle};
use matplotlib_gx_core::render::chart::figure::{
    FigureFrame, FigureFrameReceipt, FigureItem, FigureMarker, FigureMarkers, FigurePrimitive,
    FigureRect,
};
use matplotlib_gx_core::render::primitives::marker::{
    MarkerColor, MarkerGeometry, MarkerHandle, MarkerScene, MarkerShape, MarkerStyle,
};
use matplotlib_gx_core::render::primitives::text::{TextLabelId, resident::OverlayLabel};
use matplotlib_gx_core::render::{
    Antialiasing, LineAppearance, LineRenderRequest, LineView, OffscreenRenderer, RendererConfig,
};
use matplotlib_gx_core::solve::LinearTransform;
use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};
#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;

fn setup(aa: Antialiasing) -> (OffscreenRenderer, TextService) {
    let mut gpu = OffscreenRenderer::new(RendererConfig {
        antialiasing: aa,
        ..RendererConfig::new(128, 64, [255; 4])
    })
    .expect("mandatory hardware");
    eprintln!("Figure marker hardware: {:?}", gpu.info());
    gpu.init_resident_text(8, 512, 2048, 8).expect("text");
    let service =
        TextService::new(&manifest::latin_and_han(), TextLimits::default()).expect("font");
    (gpu, service)
}
fn view(reverse: bool) -> LinearTransform {
    LinearTransform::new(
        if reverse { [2., 0.] } else { [0., 2.] },
        [0., 1.],
        [128., 64.],
    )
    .expect("view")
}
fn insert(scene: &mut MarkerScene, color: [u8; 3]) -> MarkerHandle {
    scene
        .insert(
            vec![[0.5, 0.5]],
            MarkerGeometry {
                shape: MarkerShape::Square,
                size: 576.,
                dpi: 72.,
            },
            MarkerStyle::filled(MarkerColor::new(color[0], color[1], color[2], 255)),
        )
        .expect("collection")
}
fn item(primitive: FigurePrimitive) -> FigureItem {
    FigureItem {
        primitive,
        clip: None,
    }
}
fn draw(
    gpu: &mut OffscreenRenderer,
    service: &mut TextService,
    scene: &MarkerScene,
    requests: &[FigureMarker],
    items: &[FigureItem],
) -> FigureFrameReceipt {
    gpu.draw_figure_with_markers(
        FigureFrame {
            strokes: &[],
            labels: &[],
            items,
        },
        service,
        FigureMarkers { scene, requests },
    )
    .expect("Figure markers")
}
fn pixel(gpu: &mut OffscreenRenderer, x: usize, y: usize) -> [u8; 4] {
    let rgba = gpu.readback().expect("pixels").rgba;
    rgba[((63 - y) * 128 + x) * 4..((63 - y) * 128 + x) * 4 + 4]
        .try_into()
        .expect("pixel")
}

#[test]
fn figure_markers_independent_views_order_and_residency() {
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        let mut scene = MarkerScene::new();
        let a = insert(&mut scene, [255, 0, 0]);
        let b = insert(&mut scene, [0, 0, 255]);
        let mut requests = [
            FigureMarker {
                handle: a,
                transform: view(false),
            },
            FigureMarker {
                handle: b,
                transform: view(true),
            },
        ];
        let items = [
            item(FigurePrimitive::Marker(0)),
            item(FigurePrimitive::Marker(1)),
        ];
        let first = draw(&mut gpu, &mut service, &scene, &requests, &items);
        assert_eq!(
            (
                first.clear_count,
                first.render_passes,
                first.frame_submissions
            ),
            (1, 1, 1)
        );
        assert_eq!(first.markers.expect("stats").draws, 2);
        assert_eq!(pixel(&mut gpu, 32, 32), [255, 0, 0, 255]);
        assert_eq!(pixel(&mut gpu, 96, 32), [0, 0, 255, 255]);
        let stable = draw(&mut gpu, &mut service, &scene, &requests, &items)
            .markers
            .expect("stats");
        assert_eq!(stable.upload_bytes(), 0);
        requests[0].transform = view(true);
        let moved = draw(&mut gpu, &mut service, &scene, &requests, &items)
            .markers
            .expect("stats");
        assert_eq!(moved.point_bytes, 0);
        assert_eq!(moved.points_scanned, 0);
        assert_eq!(moved.uniform_bytes, 64);
        assert_eq!(pixel(&mut gpu, 96, 32), [0, 0, 255, 255]);
        let reversed = [items[1], items[0]];
        draw(&mut gpu, &mut service, &scene, &requests, &reversed);
        assert_eq!(pixel(&mut gpu, 96, 32), [255, 0, 0, 255]);
        scene
            .set_style(a, MarkerStyle::filled(MarkerColor::new(128, 128, 128, 255)))
            .expect("restyle");
        let restyle = draw(&mut gpu, &mut service, &scene, &requests, &reversed)
            .markers
            .expect("stats");
        assert_eq!(restyle.point_bytes, 0);
        assert_eq!(pixel(&mut gpu, 96, 32), [128, 128, 128, 255]);
        let cover = item(FigurePrimitive::Rect(FigureRect {
            bounds: [80., 16., 112., 48.],
            color: [0., 1., 0., 1.],
        }));
        draw(
            &mut gpu,
            &mut service,
            &scene,
            &requests,
            &[reversed[0], reversed[1], cover],
        );
        assert_eq!(pixel(&mut gpu, 96, 32), [0, 255, 0, 255]);
        draw(
            &mut gpu,
            &mut service,
            &scene,
            &requests,
            &[cover, reversed[0], reversed[1]],
        );
        assert_eq!(pixel(&mut gpu, 96, 32), [128, 128, 128, 255]);
        scene
            .set_positions(a, vec![[0.75, 0.5]])
            .expect("point update");
        let updated = draw(&mut gpu, &mut service, &scene, &requests, &reversed)
            .markers
            .expect("stats");
        assert_eq!(updated.points_scanned, 1);
        assert_eq!(updated.point_bytes, 8);
        assert_eq!(pixel(&mut gpu, 80, 32), [128, 128, 128, 255]);
        scene.set_positions(a, vec![]).expect("empty points");
        draw(&mut gpu, &mut service, &scene, &requests[..1], &items[..1]);
        assert_eq!(pixel(&mut gpu, 80, 32), [255; 4]);
        scene
            .set_positions(a, vec![[0.5, 0.5]])
            .expect("restore points");
        draw(&mut gpu, &mut service, &scene, &requests[..1], &items[..1]);
        assert_eq!(pixel(&mut gpu, 96, 32), [128, 128, 128, 255]);
    }
}

#[test]
fn figure_markers_interleave_text_and_refuse_missing_source() {
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        let mut scene = MarkerScene::new();
        let a = insert(&mut scene, [255, 0, 0]);
        scene
            .set_geometry(
                a,
                MarkerGeometry {
                    shape: MarkerShape::Square,
                    size: 4096.,
                    dpi: 72.,
                },
            )
            .expect("large");
        let requests = [FigureMarker {
            handle: a,
            transform: view(false),
        }];
        let labels = [OverlayLabel {
            id: TextLabelId::new(0, 0),
            shaped: service
                .measure(
                    "MMMM",
                    TextStyle {
                        font_size_pt: 18.,
                        dpi: 100.,
                        weight: 400,
                        italic: false,
                        wrap: TextWrap::None,
                    },
                )
                .expect("shape")
                .shaped,
            pen_x: 12.,
            baseline_y: 25.,
            color: [0, 0, 255, 255],
            clip: None,
            painter_rank: 0,
            rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
        }];
        let items = [
            item(FigurePrimitive::Marker(0)),
            item(FigurePrimitive::Text(labels[0].id)),
        ];
        gpu.draw_figure_with_markers(
            FigureFrame {
                strokes: &[],
                labels: &labels,
                items: &items,
            },
            &mut service,
            FigureMarkers {
                scene: &scene,
                requests: &requests,
            },
        )
        .expect("text above");
        let above = gpu.readback().expect("above").rgba;
        let reversed = [items[1], items[0]];
        gpu.draw_figure_with_markers(
            FigureFrame {
                strokes: &[],
                labels: &labels,
                items: &reversed,
            },
            &mut service,
            FigureMarkers {
                scene: &scene,
                requests: &requests,
            },
        )
        .expect("marker above");
        let below = gpu.readback().expect("below").rgba;
        assert_ne!(above, below);
        assert!(
            gpu.draw_figure(
                FigureFrame {
                    strokes: &[],
                    labels: &labels,
                    items: &items
                },
                &mut service
            )
            .is_err()
        );
        assert_eq!(gpu.readback().expect("preserved").rgba, below);
    }
}

#[test]
fn figure_markers_preflight_and_partial_prepare_failure_recover() {
    let (mut gpu, mut service) = setup(Antialiasing::Msaa4);
    let mut scene = MarkerScene::new();
    let a = insert(&mut scene, [255, 0, 0]);
    let b = insert(&mut scene, [0, 0, 255]);
    let requests = [
        FigureMarker {
            handle: a,
            transform: view(false),
        },
        FigureMarker {
            handle: b,
            transform: view(true),
        },
    ];
    let items = [
        item(FigurePrimitive::Marker(0)),
        item(FigurePrimitive::Marker(1)),
    ];
    draw(&mut gpu, &mut service, &scene, &requests, &items);
    let original = gpu.readback().expect("original").rgba;
    for invalid in [
        vec![items[0]],
        vec![items[0], items[0]],
        vec![items[0], item(FigurePrimitive::Marker(8))],
    ] {
        assert!(
            gpu.draw_figure_with_markers(
                FigureFrame {
                    strokes: &[],
                    labels: &[],
                    items: &invalid
                },
                &mut service,
                FigureMarkers {
                    scene: &scene,
                    requests: &requests
                }
            )
            .is_err()
        );
        assert_eq!(gpu.readback().expect("preserved").rgba, original);
    }
    // First collection stages a style change; the second then fails its real
    // anchor precision budget, after shared uploads were acquired.
    scene
        .set_style(a, MarkerStyle::filled(MarkerColor::new(0, 255, 0, 255)))
        .expect("style");
    let bad = [
        requests[0],
        FigureMarker {
            handle: b,
            transform: LinearTransform::new([1.0e12, 1.0e12 + 1.], [0., 1.], [128., 64.])
                .expect("finite transform"),
        },
    ];
    assert!(
        gpu.draw_figure_with_markers(
            FigureFrame {
                strokes: &[],
                labels: &[],
                items: &items
            },
            &mut service,
            FigureMarkers {
                scene: &scene,
                requests: &bad
            }
        )
        .is_err()
    );
    assert_eq!(gpu.readback().expect("preserved").rgba, original);
    draw(&mut gpu, &mut service, &scene, &requests, &items);
    let recovered = gpu.readback().expect("recovered").rgba;
    let (mut cold, mut cold_service) = setup(Antialiasing::Msaa4);
    draw(&mut cold, &mut cold_service, &scene, &requests, &items);
    assert_eq!(recovered, cold.readback().expect("cold").rgba);
    scene.remove(b).expect("remove");
    assert!(
        gpu.draw_figure_with_markers(
            FigureFrame {
                strokes: &[],
                labels: &[],
                items: &items
            },
            &mut service,
            FigureMarkers {
                scene: &scene,
                requests: &requests
            }
        )
        .is_err()
    );
    draw(&mut gpu, &mut service, &scene, &requests[..1], &items[..1]);
    assert_eq!(pixel(&mut gpu, 96, 32), [255; 4]);
}

#[test]
fn figure_markers_interleave_strokes_and_reject_foreign_or_duplicate_handles() {
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        let mut scene = MarkerScene::new();
        let a = insert(&mut scene, [0, 0, 255]);
        let requests = [FigureMarker {
            handle: a,
            transform: view(false),
        }];
        let line = Line2D::new(
            LineId::new(720),
            LineData::from_points(vec![[0., 32.], [128., 32.]]),
            LineStyle {
                color: [1., 0., 0., 1.],
                width_points: 12.,
                visible: true,
            },
        )
        .expect("line");
        let strokes = [LineRenderRequest {
            line: &line,
            view: LineView::from_ranges([0., 128.], [0., 64.], [128., 64.], 72.)
                .expect("line view"),
            appearance: LineAppearance::default(),
            dash: None,
        }];
        for (items, expected) in [
            (
                [
                    item(FigurePrimitive::Stroke(0)),
                    item(FigurePrimitive::Marker(0)),
                ],
                [0, 0, 255, 255],
            ),
            (
                [
                    item(FigurePrimitive::Marker(0)),
                    item(FigurePrimitive::Stroke(0)),
                ],
                [255, 0, 0, 255],
            ),
        ] {
            let receipt = gpu
                .draw_figure_with_markers(
                    FigureFrame {
                        strokes: &strokes,
                        labels: &[],
                        items: &items,
                    },
                    &mut service,
                    FigureMarkers {
                        scene: &scene,
                        requests: &requests,
                    },
                )
                .expect("mixed stroke marker");
            assert_eq!(receipt.frame_submissions, 1);
            assert_eq!(pixel(&mut gpu, 32, 32), expected);
        }
        let old = gpu.readback().expect("old").rgba;
        let duplicate = [requests[0], requests[0]];
        let items = [
            item(FigurePrimitive::Marker(0)),
            item(FigurePrimitive::Marker(1)),
        ];
        assert!(
            gpu.draw_figure_with_markers(
                FigureFrame {
                    strokes: &[],
                    labels: &[],
                    items: &items
                },
                &mut service,
                FigureMarkers {
                    scene: &scene,
                    requests: &duplicate
                }
            )
            .is_err()
        );
        let foreign_scene = MarkerScene::new();
        assert!(
            gpu.draw_figure_with_markers(
                FigureFrame {
                    strokes: &[],
                    labels: &[],
                    items: &items[..1]
                },
                &mut service,
                FigureMarkers {
                    scene: &foreign_scene,
                    requests: &requests
                }
            )
            .is_err()
        );
        assert_eq!(gpu.readback().expect("preserved").rgba, old);
    }
}

#[test]
fn figure_markers_clip_resize_and_empty_selection() {
    let (mut gpu, mut service) = setup(Antialiasing::Msaa4);
    let mut scene = MarkerScene::new();
    let a = insert(&mut scene, [255, 0, 0]);
    let requests = [FigureMarker {
        handle: a,
        transform: view(false),
    }];
    let items = [FigureItem {
        primitive: FigurePrimitive::Marker(0),
        clip: Some(ClipRect::from_display_pixels(0., 0., 31., 64.).expect("clip")),
    }];
    draw(&mut gpu, &mut service, &scene, &requests, &items);
    assert_eq!(pixel(&mut gpu, 26, 32), [255, 0, 0, 255]);
    assert_eq!(pixel(&mut gpu, 36, 32), [255; 4]);
    gpu.resize_target(128, 96).expect("resize");
    assert!(gpu.readback().is_err());
    draw(
        &mut gpu,
        &mut service,
        &scene,
        &requests,
        &[item(FigurePrimitive::Marker(0))],
    );
    assert_eq!(gpu.readback().expect("resized").rgba.len(), 128 * 96 * 4);
    draw(&mut gpu, &mut service, &scene, &[], &[]);
    assert!(
        gpu.readback()
            .expect("empty")
            .rgba
            .iter()
            .all(|&b| b == 255)
    );
}

#[test]
fn figure_vector_marker_attributes_residency_order_and_abort() {
    use matplotlib_gx_core::render::primitives::marker::MarkerPointStyle;
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        let mut scene = MarkerScene::new();
        let a = scene
            .insert(
                vec![[0.5, 0.5], [0.5, 0.5], [1.5, 0.5]],
                MarkerGeometry {
                    shape: MarkerShape::Square,
                    size: 400.,
                    dpi: 72.,
                },
                MarkerStyle::filled(MarkerColor::new(0, 0, 0, 255)),
            )
            .expect("scene");
        let style = |size, r, g, b, alpha| MarkerPointStyle {
            size,
            style: MarkerStyle::filled(MarkerColor::new(r, g, b, alpha)),
        };
        let attributes = vec![
            style(900., 255, 0, 0, 255),
            style(100., 0, 0, 255, 128),
            style(400., 0, 255, 0, 255),
        ];
        scene
            .set_point_styles(a, None, attributes.clone())
            .expect("attributes");
        let b = insert(&mut scene, [0, 0, 255]);
        let requests = [
            FigureMarker {
                handle: a,
                transform: view(false),
            },
            FigureMarker {
                handle: b,
                transform: view(true),
            },
        ];
        let items = [
            item(FigurePrimitive::Marker(0)),
            item(FigurePrimitive::Marker(1)),
        ];
        draw(&mut gpu, &mut service, &scene, &requests, &items);
        let center = pixel(&mut gpu, 32, 32);
        assert!(
            center[0].abs_diff(187) <= 2 && center[2].abs_diff(188) <= 2,
            "{center:?}"
        );
        assert_eq!(pixel(&mut gpu, 43, 32), [255, 0, 0, 255]);
        let stable = draw(&mut gpu, &mut service, &scene, &requests, &items)
            .markers
            .expect("stats");
        assert_eq!(stable.upload_bytes(), 0);
        let revision = scene.data_revision(a).expect("revision");
        assert!(
            scene
                .set_point_styles(a, None, vec![style(10., 0, 0, 0, 255)])
                .is_err()
        );
        assert_eq!(scene.data_revision(a).expect("revision"), revision);
        scene
            .set_point_styles(
                a,
                None,
                vec![
                    style(900., 0, 255, 0, 255),
                    style(100., 0, 0, 255, 128),
                    style(400., 0, 255, 0, 255),
                ],
            )
            .expect("restyle");
        let old = gpu.readback().expect("old").rgba;
        let bad = [
            requests[0],
            FigureMarker {
                handle: b,
                transform: LinearTransform::new([1e12, 1e12 + 1.], [0., 1.], [128., 64.])
                    .expect("bad view"),
            },
        ];
        assert!(
            gpu.draw_figure_with_markers(
                FigureFrame {
                    strokes: &[],
                    labels: &[],
                    items: &items
                },
                &mut service,
                FigureMarkers {
                    scene: &scene,
                    requests: &bad
                }
            )
            .is_err()
        );
        assert_eq!(gpu.readback().expect("after abort").rgba, old);
        draw(&mut gpu, &mut service, &scene, &requests, &items);
        let result = gpu.readback().expect("retry").rgba;
        let (mut cold, mut cold_service) = setup(aa);
        draw(&mut cold, &mut cold_service, &scene, &requests, &items);
        assert_eq!(result, cold.readback().expect("cold").rgba);
        scene.set_point_styles(a, None, attributes).expect("style");
        let stats = draw(&mut gpu, &mut service, &scene, &requests, &items)
            .markers
            .expect("stats");
        assert_eq!(stats.point_bytes, 0);
        assert!(stats.descriptor_bytes >= 3 * 64);
    }
}

#[test]
fn native_glyph_shared_offsets_hole_and_residency() {
    use matplotlib_gx_core::render::primitives::marker::GlyphPath;
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        let mut scene = MarkerScene::new();
        let h = insert(&mut scene, [255, 0, 0]);
        scene
            .set_positions(h, vec![[0.5, 0.5], [1.5, 0.5]])
            .unwrap();
        let path = GlyphPath::new(
            &[
                [-0.5, -0.5],
                [0.5, -0.5],
                [0.5, 0.5],
                [-0.5, 0.5],
                [0.; 2],
                [-0.2, -0.2],
                [-0.2, 0.2],
                [0.2, 0.2],
                [0.2, -0.2],
                [0.; 2],
            ],
            Some(&[1, 2, 2, 2, 79, 1, 2, 2, 2, 79]),
            [[-1., 0., 0.5], [0., 1., 0.], [0., 0., 1.]],
        )
        .unwrap();
        scene.set_glyph(h, path).unwrap();
        let requests = [FigureMarker {
            handle: h,
            transform: view(false),
        }];
        let items = [item(FigurePrimitive::Marker(0))];
        let stats = draw(&mut gpu, &mut service, &scene, &requests, &items)
            .markers
            .unwrap();
        assert_eq!((stats.draws, stats.point_bytes), (1, 16));
        for x in [32, 96] {
            assert_eq!(pixel(&mut gpu, x + 12, 32), [255; 4]);
            assert_eq!(pixel(&mut gpu, x + 20, 32), [255, 0, 0, 255]);
        }
        assert_eq!(
            draw(&mut gpu, &mut service, &scene, &requests, &items)
                .markers
                .unwrap()
                .upload_bytes(),
            0
        );
    }
}

#[test]
fn native_glyph_half_global_order_and_shared_points() {
    use matplotlib_gx_core::render::primitives::marker::GlyphPath;
    let half = |x: f64| {
        GlyphPath::new(
            &[[0., -0.5], [x, -0.5], [x, 0.5], [0., 0.5]],
            None,
            [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
        )
        .unwrap()
    };
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        let mut scene = MarkerScene::new();
        let h = insert(&mut scene, [255, 0, 0]);
        scene
            .set_positions(h, vec![[0.5, 0.5], [0.625, 0.5]])
            .unwrap();
        scene
            .set_glyph_halves(h, half(-0.5), half(0.5), MarkerColor::new(0, 0, 255, 255))
            .unwrap();
        let req = [FigureMarker {
            handle: h,
            transform: view(false),
        }];
        let items = [item(FigurePrimitive::Marker(0))];
        let stats = draw(&mut gpu, &mut service, &scene, &req, &items)
            .markers
            .unwrap();
        assert_eq!((stats.draws, stats.markers, stats.point_bytes), (2, 2, 16));
        assert_eq!(pixel(&mut gpu, 24, 32), [255, 0, 0, 255]);
        assert_eq!(pixel(&mut gpu, 36, 32), [0, 0, 255, 255]);
        assert_eq!(
            draw(&mut gpu, &mut service, &scene, &req, &items)
                .markers
                .unwrap()
                .upload_bytes(),
            0
        );
        let mut translucent = scene.style(h).unwrap();
        translucent.alpha = 0.5;
        scene.set_style(h, translucent).unwrap();
        let restyled = draw(&mut gpu, &mut service, &scene, &req, &items)
            .markers
            .unwrap();
        assert_eq!(restyled.point_bytes, 0);
        let overlap = pixel(&mut gpu, 36, 32);
        for (a, b) in overlap.into_iter().zip([188, 137, 225, 255]) {
            assert!(a.abs_diff(b) <= 2, "overlap={overlap:?}");
        }
        let polygon: Vec<_> = (0..128)
            .map(|i| {
                let t = f64::from(i) * std::f64::consts::TAU / 128.;
                [0.5 * t.cos(), 0.5 * t.sin()]
            })
            .collect();
        scene
            .set_glyph(
                h,
                GlyphPath::new(&polygon, None, [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]).unwrap(),
            )
            .unwrap();
        let grown = draw(&mut gpu, &mut service, &scene, &req, &items)
            .markers
            .unwrap();
        assert!(grown.buffer_creations > 0);
        assert_eq!(
            (grown.draws, grown.point_bytes, grown.points_scanned),
            (1, 0, 0)
        );
    }
}

#[test]
fn native_glyph_open_stroke_does_not_paint_implicit_closing_edge() {
    use matplotlib_gx_core::render::primitives::marker::GlyphPath;
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        let mut scene = MarkerScene::new();
        let h = insert(&mut scene, [255, 0, 0]);
        scene
            .set_style(
                h,
                MarkerStyle::outlined(
                    MarkerColor::new(255, 0, 0, 255),
                    MarkerColor::new(0, 0, 255, 255),
                    4.,
                ),
            )
            .unwrap();
        scene
            .set_glyph(
                h,
                GlyphPath::new(
                    &[[-0.5, -0.5], [0.5, -0.5], [0.5, 0.5]],
                    None,
                    [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]],
                )
                .unwrap(),
            )
            .unwrap();
        draw(
            &mut gpu,
            &mut service,
            &scene,
            &[FigureMarker {
                handle: h,
                transform: view(false),
            }],
            &[item(FigurePrimitive::Marker(0))],
        );
        assert_eq!(pixel(&mut gpu, 32, 20), [0, 0, 255, 255]);
        assert_eq!(pixel(&mut gpu, 36, 27), [255, 0, 0, 255]);
        let diagonal = pixel(&mut gpu, 32, 32);
        assert_eq!(
            diagonal[0], 255,
            "implicit closure must have no blue stroke: {diagonal:?}"
        );
    }
}
