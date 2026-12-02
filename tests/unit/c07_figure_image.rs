//! Mandatory real GPU tests: resident images in the ordered Figure transaction.
#![allow(clippy::expect_used, clippy::unwrap_used)]
use matplotlib_gx_core::draw::clip::ClipRect;
use matplotlib_gx_core::render::chart::figure::{
    FigureFrame, FigureFrameReceipt, FigureImage, FigureImages, FigureItem, FigurePrimitive,
    FigureRect, FigureResources,
};
use matplotlib_gx_core::render::primitives::image::{
    ImageData, ImageDraw, ImageHandle, ImageScene, ImageStyle, InterpMode, LutSpec, Origin,
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};
use matplotlib_gx_core::solve::LinearTransform;
use matplotlib_gx_core::text::{TextLimits, TextService};
#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;
fn setup(aa: Antialiasing) -> (OffscreenRenderer, TextService) {
    let gpu = OffscreenRenderer::new(RendererConfig {
        antialiasing: aa,
        ..RendererConfig::new(128, 64, [255; 4])
    })
    .expect("hardware required");
    eprintln!("Figure image hardware: {:?}", gpu.info());
    (
        gpu,
        TextService::new(&manifest::latin_and_han(), TextLimits::default()).expect("font"),
    )
}
fn view(reverse: bool) -> LinearTransform {
    LinearTransform::new(
        if reverse { [2., 0.] } else { [0., 2.] },
        [0., 1.],
        [128., 64.],
    )
    .unwrap()
}
fn style() -> ImageStyle {
    ImageStyle {
        vmin: 0.,
        vmax: 1.,
        clip: false,
        interp: InterpMode::Nearest,
        origin: Origin::Lower,
        lut: LutSpec::from_packed(2, vec![255; 20]).unwrap(),
    }
}
fn insert(scene: &mut ImageScene, rgba: [u8; 4]) -> ImageHandle {
    scene
        .insert((1, 1), ImageData::Rgba8(rgba.to_vec()), style())
        .unwrap()
}
fn request(handle: ImageHandle, reverse: bool) -> FigureImage {
    FigureImage {
        handle,
        draw: ImageDraw::new([0.25, 0.75, 0.25, 0.75]),
        transform: view(reverse),
    }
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
    scene: &ImageScene,
    requests: &[FigureImage],
    items: &[FigureItem],
) -> FigureFrameReceipt {
    gpu.draw_figure_with_resources(
        FigureFrame {
            strokes: &[],
            labels: &[],
            items,
        },
        service,
        FigureResources {
            images: Some(FigureImages { scene, requests }),
            ..Default::default()
        },
    )
    .expect("Figure images")
}
fn pixel(gpu: &mut OffscreenRenderer, x: usize, y: usize) -> [u8; 4] {
    let rgba = gpu.readback().unwrap().rgba;
    rgba[((63 - y) * 128 + x) * 4..((63 - y) * 128 + x) * 4 + 4]
        .try_into()
        .unwrap()
}
#[test]
fn figure_images_order_views_and_resident_updates() {
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        let mut scene = ImageScene::new();
        let a = insert(&mut scene, [128, 128, 128, 255]);
        let b = insert(&mut scene, [0, 0, 255, 255]);
        let mut requests = [request(a, false), request(b, true)];
        let items = [
            item(FigurePrimitive::Image(0)),
            item(FigurePrimitive::Rect(FigureRect {
                bounds: [24., 20., 40., 44.],
                color: [1., 0., 0., 1.],
            })),
            item(FigurePrimitive::Image(1)),
        ];
        let first = draw(&mut gpu, &mut service, &scene, &requests, &items);
        assert_eq!(
            (
                first.clear_count,
                first.render_passes,
                first.frame_submissions,
                first.command_buffers
            ),
            (1, 1, 1, 1)
        );
        assert_eq!(first.images.unwrap().matrix_bytes, 8);
        assert_eq!(pixel(&mut gpu, 32, 32), [255, 0, 0, 255]);
        assert_eq!(pixel(&mut gpu, 88, 32), [0, 0, 255, 255]);
        assert_eq!(pixel(&mut gpu, 20, 32), [128, 128, 128, 255]);
        let stable = draw(&mut gpu, &mut service, &scene, &requests, &items)
            .images
            .unwrap();
        assert_eq!(stable.upload_bytes(), 0);
        assert_eq!(stable.draws, 2);
        requests[0].transform = view(true);
        let changed = draw(&mut gpu, &mut service, &scene, &requests, &items)
            .images
            .unwrap();
        assert_eq!(changed.matrix_bytes, 0);
        assert_eq!(changed.params_bytes, 80);
        scene
            .set_values(a, ImageData::Rgba8(vec![0, 255, 0, 255]))
            .unwrap();
        let changed = draw(&mut gpu, &mut service, &scene, &requests, &items)
            .images
            .unwrap();
        assert_eq!(changed.matrix_bytes, 4);
        let mut changed_style = style();
        changed_style.vmax = 2.;
        scene.set_style(a, changed_style).unwrap();
        let changed = draw(&mut gpu, &mut service, &scene, &requests, &items)
            .images
            .unwrap();
        assert_eq!(changed.matrix_bytes, 0);
        assert_eq!(changed.lut_bytes, 0);
    }
}
#[test]
fn figure_images_authority_rejects_without_changing_pixels() {
    let (mut gpu, mut service) = setup(Antialiasing::Msaa4);
    let mut scene = ImageScene::new();
    let a = insert(&mut scene, [0, 255, 0, 255]);
    let mut foreign = ImageScene::new();
    let f = insert(&mut foreign, [255, 0, 0, 255]);
    let valid = [request(a, false)];
    let items = [item(FigurePrimitive::Image(0))];
    draw(&mut gpu, &mut service, &scene, &valid, &items);
    let previous = gpu.readback().unwrap().rgba;
    assert!(
        gpu.draw_figure(
            FigureFrame {
                strokes: &[],
                labels: &[],
                items: &items
            },
            &mut service
        )
        .is_err()
    );
    for (requests, items) in [
        (
            vec![request(f, false)],
            vec![item(FigurePrimitive::Image(0))],
        ),
        (valid.to_vec(), vec![item(FigurePrimitive::Image(9))]),
        (valid.to_vec(), vec![]),
        (
            valid.to_vec(),
            vec![
                item(FigurePrimitive::Image(0)),
                item(FigurePrimitive::Image(0)),
            ],
        ),
        (
            vec![request(a, false), request(a, true)],
            vec![
                item(FigurePrimitive::Image(0)),
                item(FigurePrimitive::Image(1)),
            ],
        ),
    ] {
        assert!(
            gpu.draw_figure_with_resources(
                FigureFrame {
                    strokes: &[],
                    labels: &[],
                    items: &items
                },
                &mut service,
                FigureResources {
                    images: Some(FigureImages {
                        scene: &scene,
                        requests: &requests
                    }),
                    ..Default::default()
                }
            )
            .is_err()
        );
        assert_eq!(previous, gpu.readback().unwrap().rgba);
    }
    scene.remove(a).unwrap();
    let _new = insert(&mut scene, [255, 0, 0, 255]);
    assert!(
        gpu.draw_figure_with_resources(
            FigureFrame {
                strokes: &[],
                labels: &[],
                items: &items
            },
            &mut service,
            FigureResources {
                images: Some(FigureImages {
                    scene: &scene,
                    requests: &valid
                }),
                ..Default::default()
            }
        )
        .is_err()
    );
    assert_eq!(previous, gpu.readback().unwrap().rgba);
}
#[test]
fn figure_images_partial_prepare_abort_retry_matches_cold() {
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        let mut scene = ImageScene::new();
        let a = insert(&mut scene, [255, 0, 0, 255]);
        let b = insert(&mut scene, [0, 0, 255, 255]);
        let mut requests = [request(a, false), request(b, true)];
        let items = [
            item(FigurePrimitive::Image(0)),
            item(FigurePrimitive::Image(1)),
        ];
        draw(&mut gpu, &mut service, &scene, &requests, &items);
        let old = gpu.readback().unwrap().rgba;
        scene
            .set_values(a, ImageData::Rgba8(vec![0, 255, 0, 255]))
            .unwrap();
        requests[0].draw.alpha = 0.5;
        requests[1].draw.alpha = f32::NAN;
        assert!(
            gpu.draw_figure_with_resources(
                FigureFrame {
                    strokes: &[],
                    labels: &[],
                    items: &items
                },
                &mut service,
                FigureResources {
                    images: Some(FigureImages {
                        scene: &scene,
                        requests: &requests
                    }),
                    ..Default::default()
                }
            )
            .is_err()
        );
        assert_eq!(old, gpu.readback().unwrap().rgba);
        requests[1].draw.alpha = 1.;
        let retry = draw(&mut gpu, &mut service, &scene, &requests, &items);
        assert!(retry.images.unwrap().matrix_bytes >= 4);
        let retried = gpu.readback().unwrap().rgba;
        let (mut cold, mut cold_service) = setup(aa);
        draw(&mut cold, &mut cold_service, &scene, &requests, &items);
        assert_eq!(retried, cold.readback().unwrap().rgba);
    }
}
#[test]
fn figure_images_clip_resize_empty_and_scene_swap() {
    let (mut gpu, mut service) = setup(Antialiasing::Msaa4);
    let mut scene = ImageScene::new();
    let a = insert(&mut scene, [255, 0, 0, 255]);
    let mut requests = [request(a, false)];
    requests[0].draw.clip = Some(ClipRect::from_display_pixels(16., 20., 40., 40.).unwrap());
    let items = [FigureItem {
        primitive: FigurePrimitive::Image(0),
        clip: Some(ClipRect::from_display_pixels(24., 10., 48., 36.).unwrap()),
    }];
    draw(&mut gpu, &mut service, &scene, &requests, &items);
    assert_eq!(pixel(&mut gpu, 28, 28), [255, 0, 0, 255]);
    for (x, y) in [(20, 28), (28, 18), (28, 38)] {
        assert_eq!(pixel(&mut gpu, x, y), [255; 4]);
    }
    draw(&mut gpu, &mut service, &scene, &[], &[]);
    assert_eq!(pixel(&mut gpu, 28, 28), [255; 4]);
    let mut other = ImageScene::new();
    let b = insert(&mut other, [0, 0, 255, 255]);
    draw(
        &mut gpu,
        &mut service,
        &other,
        &[request(b, false)],
        &[item(FigurePrimitive::Image(0))],
    );
    assert_eq!(pixel(&mut gpu, 28, 28), [0, 0, 255, 255]);
    gpu.resize_target(256, 128).unwrap();
    assert!(gpu.readback().is_err());
    let receipt = draw(&mut gpu, &mut service, &scene, &requests, &items);
    assert_eq!(receipt.images.unwrap().matrix_bytes, 0);
    assert_eq!(gpu.readback().unwrap().rgba.len(), 256 * 128 * 4);
}

#[test]
fn figure_images_omitted_style_is_not_published() {
    let (mut gpu, mut service) = setup(Antialiasing::Msaa4);
    let mut scene = ImageScene::new();
    let mut first = style();
    first.lut = LutSpec::from_packed(2, vec![255, 0, 0, 255].repeat(5)).unwrap();
    let a = scene
        .insert((1, 1), ImageData::Scalar(vec![0.5]), first.clone())
        .unwrap();
    let requests = [request(a, false)];
    let items = [item(FigurePrimitive::Image(0))];
    draw(&mut gpu, &mut service, &scene, &requests, &items);
    assert_eq!(pixel(&mut gpu, 32, 32), [255, 0, 0, 255]);
    first.lut = LutSpec::from_packed(2, vec![0, 255, 0, 255].repeat(5)).unwrap();
    scene.set_style(a, first).unwrap();
    draw(&mut gpu, &mut service, &scene, &[], &[]);
    let stats = draw(&mut gpu, &mut service, &scene, &requests, &items)
        .images
        .unwrap();
    assert_eq!(stats.matrix_bytes, 0);
    assert_eq!(stats.lut_bytes, 20);
    assert_eq!(pixel(&mut gpu, 32, 32), [0, 255, 0, 255]);
}

#[test]
fn figure_images_signed_view_spatial_orientation() {
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        let colors = [
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [128, 128, 128, 255],
        ];
        for scalar in [false, true] {
            for upper in [false, true] {
                let mut scene = ImageScene::new();
                let mut image_style = style();
                image_style.origin = if upper { Origin::Upper } else { Origin::Lower };
                image_style.lut = LutSpec::from_packed(
                    4,
                    colors.into_iter().chain([[0; 4]; 3]).flatten().collect(),
                )
                .unwrap();
                let data = if scalar {
                    ImageData::Scalar(vec![0., 0.25, 0.5, 0.75])
                } else {
                    ImageData::Rgba8(colors.into_iter().flatten().collect())
                };
                let a = scene.insert((2, 2), data, image_style).unwrap();
                for reverse_x in [false, true] {
                    for reverse_y in [false, true] {
                        for extent_x in [false, true] {
                            for extent_y in [false, true] {
                                let transform = LinearTransform::new(
                                    if reverse_x { [1., 0.] } else { [0., 1.] },
                                    if reverse_y { [1., 0.] } else { [0., 1.] },
                                    [128., 64.],
                                )
                                .unwrap();
                                let request = FigureImage {
                                    handle: a,
                                    draw: ImageDraw::new([
                                        if extent_x { 0.875 } else { 0.125 },
                                        if extent_x { 0.125 } else { 0.875 },
                                        if extent_y { 0.875 } else { 0.125 },
                                        if extent_y { 0.125 } else { 0.875 },
                                    ]),
                                    transform,
                                };
                                draw(
                                    &mut gpu,
                                    &mut service,
                                    &scene,
                                    &[request],
                                    &[item(FigurePrimitive::Image(0))],
                                );
                                for row in 0..2 {
                                    for col in 0..2 {
                                        let source_row = if upper ^ reverse_y ^ extent_y {
                                            1 - row
                                        } else {
                                            row
                                        };
                                        let source_col =
                                            if reverse_x ^ extent_x { 1 - col } else { col };
                                        assert_eq!(
                                            pixel(&mut gpu, 40 + col * 48, 20 + row * 24),
                                            colors[source_row * 2 + source_col],
                                            "scalar={scalar},upper={upper},view={reverse_x}/{reverse_y},extent={extent_x}/{extent_y}"
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

#[cfg(feature = "gpu-marker")]
#[test]
fn figure_images_interleave_all_primitives_and_abort_shared_uploads() {
    use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle};
    use matplotlib_gx_core::render::chart::figure::{FigureMarker, FigureMarkers};
    use matplotlib_gx_core::render::primitives::marker::{
        MarkerColor, MarkerGeometry, MarkerScene, MarkerShape, MarkerStyle,
    };
    use matplotlib_gx_core::render::primitives::text::{TextLabelId, resident::OverlayLabel};
    use matplotlib_gx_core::render::{LineAppearance, LineRenderRequest, LineView};
    use matplotlib_gx_core::text::{TextStyle, TextWrap};
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        gpu.init_resident_text(8, 512, 2048, 8).unwrap();
        let mut images = ImageScene::new();
        let a = insert(&mut images, [128, 128, 128, 255]);
        let mut image_requests = [request(a, false)];
        image_requests[0].draw.extent = [0., 2., 0., 1.];
        let mut markers = MarkerScene::new();
        let m = markers
            .insert(
                vec![[0.5, 0.5]],
                MarkerGeometry {
                    shape: MarkerShape::Square,
                    size: 576.,
                    dpi: 72.,
                },
                MarkerStyle::filled(MarkerColor::new(0, 255, 0, 255)),
            )
            .unwrap();
        let marker_requests = [FigureMarker {
            handle: m,
            transform: view(false),
        }];
        let line = Line2D::new(
            LineId::new(830),
            LineData::from_points(vec![[0., 32.], [128., 32.]]),
            LineStyle {
                color: [1., 0., 0., 1.],
                width_points: 6.,
                visible: true,
            },
        )
        .unwrap();
        let strokes = [LineRenderRequest {
            line: &line,
            view: LineView::from_ranges([0., 128.], [0., 64.], [128., 64.], 72.).unwrap(),
            appearance: LineAppearance::default(),
            dash: None,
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
                .unwrap()
                .shaped,
            pen_x: 12.,
            baseline_y: 40.,
            color: [0, 0, 255, 255],
            clip: None,
            painter_rank: 0,
            rotation: matplotlib_gx_core::text::TextRotation::Quarter(0),
        }];
        let decoration = [
            item(FigurePrimitive::Stroke(0)),
            item(FigurePrimitive::Marker(0)),
            item(FigurePrimitive::Rect(FigureRect {
                bounds: [80., 16., 112., 48.],
                color: [1., 1., 0., 1.],
            })),
            item(FigurePrimitive::Text(labels[0].id)),
        ];
        let image_last = [
            decoration[0],
            decoration[1],
            decoration[2],
            decoration[3],
            item(FigurePrimitive::Image(0)),
        ];
        let image_first = [
            item(FigurePrimitive::Image(0)),
            decoration[0],
            decoration[1],
            decoration[2],
            decoration[3],
        ];
        for (items, last) in [(&image_last, true), (&image_first, false)] {
            let receipt = gpu
                .draw_figure_with_resources(
                    FigureFrame {
                        strokes: &strokes,
                        labels: &labels,
                        items,
                    },
                    &mut service,
                    FigureResources {
                        images: Some(FigureImages {
                            scene: &images,
                            requests: &image_requests,
                        }),
                        markers: Some(FigureMarkers {
                            scene: &markers,
                            requests: &marker_requests,
                        }),
                        ..Default::default()
                    },
                )
                .unwrap();
            assert_eq!(
                (
                    receipt.clear_count,
                    receipt.render_passes,
                    receipt.frame_submissions,
                    receipt.command_buffers
                ),
                (1, 1, 1, 1)
            );
            assert_eq!(receipt.images.unwrap().draws, 1);
            assert_eq!(receipt.markers.unwrap().draws, 1);
            assert_eq!(
                pixel(&mut gpu, 32, 28),
                if last {
                    [128, 128, 128, 255]
                } else {
                    [0, 255, 0, 255]
                }
            );
            assert_eq!(
                pixel(&mut gpu, 100, 28),
                if last {
                    [128, 128, 128, 255]
                } else {
                    [255, 255, 0, 255]
                }
            );
            assert_eq!(
                pixel(&mut gpu, 64, 32),
                if last {
                    [128, 128, 128, 255]
                } else {
                    [255, 0, 0, 255]
                }
            );
            let rgba = gpu.readback().unwrap().rgba;
            let blue = rgba
                .chunks_exact(4)
                .filter(|p| p[2] > 200 && p[0] < 40 && p[1] < 40)
                .count();
            if last {
                assert_eq!(blue, 0);
            } else {
                assert!(blue > 20);
            }
        }
        let previous = gpu.readback().unwrap().rgba;
        markers
            .set_style(m, MarkerStyle::filled(MarkerColor::new(255, 0, 255, 255)))
            .unwrap();
        image_requests[0].draw.alpha = f32::NAN;
        assert!(
            gpu.draw_figure_with_resources(
                FigureFrame {
                    strokes: &strokes,
                    labels: &labels,
                    items: &image_first
                },
                &mut service,
                FigureResources {
                    images: Some(FigureImages {
                        scene: &images,
                        requests: &image_requests
                    }),
                    markers: Some(FigureMarkers {
                        scene: &markers,
                        requests: &marker_requests
                    }),
                    ..Default::default()
                }
            )
            .is_err()
        );
        assert_eq!(previous, gpu.readback().unwrap().rgba);
        image_requests[0].draw.alpha = 1.;
        gpu.draw_figure_with_resources(
            FigureFrame {
                strokes: &strokes,
                labels: &labels,
                items: &image_first,
            },
            &mut service,
            FigureResources {
                images: Some(FigureImages {
                    scene: &images,
                    requests: &image_requests,
                }),
                markers: Some(FigureMarkers {
                    scene: &markers,
                    requests: &marker_requests,
                }),
                ..Default::default()
            },
        )
        .unwrap();
        let retry = gpu.readback().unwrap().rgba;
        let (mut cold, mut cold_service) = setup(aa);
        cold.init_resident_text(8, 512, 2048, 8).unwrap();
        cold.draw_figure_with_resources(
            FigureFrame {
                strokes: &strokes,
                labels: &labels,
                items: &image_first,
            },
            &mut cold_service,
            FigureResources {
                images: Some(FigureImages {
                    scene: &images,
                    requests: &image_requests,
                }),
                markers: Some(FigureMarkers {
                    scene: &markers,
                    requests: &marker_requests,
                }),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(retry, cold.readback().unwrap().rgba);
    }
}
