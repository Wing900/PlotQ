//! Mandatory resident Fill Figure hardware contracts.
#![allow(clippy::expect_used, clippy::unwrap_used)]
use matplotlib_gx_core::render::chart::figure::{
    FigureFill, FigureFills, FigureFrame, FigureItem, FigurePrimitive, FigureRect, FigureResources,
};
use matplotlib_gx_core::render::primitives::fill::{FillHandle, FillMesh, FillScene, FillStyle};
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
    .unwrap();
    eprintln!("Fill Figure hardware: {:?}", gpu.info());
    (
        gpu,
        TextService::new(&manifest::latin_and_han(), TextLimits::default()).unwrap(),
    )
}
fn mesh() -> FillMesh {
    FillMesh::polygon(&[[0.25, 0.25], [0.75, 0.25], [0.75, 0.75], [0.25, 0.75]]).unwrap()
}
fn view(reverse: bool) -> LinearTransform {
    LinearTransform::new(
        if reverse { [2., 0.] } else { [0., 2.] },
        [0., 1.],
        [128., 64.],
    )
    .unwrap()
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
    scene: &FillScene,
    requests: &[FigureFill],
    items: &[FigureItem],
) -> matplotlib_gx_core::render::chart::figure::FigureFrameReceipt {
    gpu.draw_figure_with_resources(
        FigureFrame {
            strokes: &[],
            labels: &[],
            items,
        },
        service,
        FigureResources {
            fills: Some(FigureFills { scene, requests }),
            ..Default::default()
        },
    )
    .unwrap()
}
fn pixel(gpu: &mut OffscreenRenderer, x: usize, y: usize) -> [u8; 4] {
    let p = gpu.readback().unwrap().rgba;
    p[((63 - y) * 128 + x) * 4..((63 - y) * 128 + x) * 4 + 4]
        .try_into()
        .unwrap()
}
fn insert(scene: &mut FillScene, color: [u8; 4]) -> FillHandle {
    scene
        .insert(mesh(), FillStyle { color, clip: None })
        .unwrap()
}
#[test]
fn figure_fills_views_order_residency_and_updates() {
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        let mut scene = FillScene::new();
        let a = insert(&mut scene, [128, 128, 128, 255]);
        let b = insert(&mut scene, [0, 0, 255, 255]);
        let mut requests = [
            FigureFill {
                handle: a,
                transform: view(false),
            },
            FigureFill {
                handle: b,
                transform: view(true),
            },
        ];
        let items = [
            item(FigurePrimitive::Fill(0)),
            item(FigurePrimitive::Rect(FigureRect {
                bounds: [24., 20., 40., 44.],
                color: [1., 0., 0., 1.],
            })),
            item(FigurePrimitive::Fill(1)),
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
        assert_eq!(first.fills.unwrap().draws, 2);
        assert_eq!(pixel(&mut gpu, 20, 32), [128, 128, 128, 255]);
        assert_eq!(pixel(&mut gpu, 32, 32), [255, 0, 0, 255]);
        assert_eq!(pixel(&mut gpu, 96, 32), [0, 0, 255, 255]);
        let stable = draw(&mut gpu, &mut service, &scene, &requests, &items)
            .fills
            .unwrap();
        assert_eq!(stable.geometry_bytes + stable.parameter_bytes, 0);
        requests[0].transform = view(true);
        let moved = draw(&mut gpu, &mut service, &scene, &requests, &items)
            .fills
            .unwrap();
        assert_eq!(moved.geometry_bytes, 0);
        assert!(moved.parameter_bytes > 0);
        scene
            .set_style(
                b,
                FillStyle {
                    color: [128, 128, 128, 128],
                    clip: None,
                },
            )
            .unwrap();
        draw(&mut gpu, &mut service, &scene, &requests, &items);
        let p = pixel(&mut gpu, 96, 32);
        for c in &p[..3] {
            assert!(c.abs_diff(128) <= 2);
        }
        scene
            .set_mesh(
                a,
                FillMesh::polygon(&[[0., 0.], [0.1, 0.], [0., 0.1]]).unwrap(),
            )
            .unwrap();
        assert!(
            draw(&mut gpu, &mut service, &scene, &requests, &items)
                .fills
                .unwrap()
                .geometry_bytes
                > 0
        );
    }
}
#[test]
fn figure_fills_authority_empty_and_resize() {
    let (mut gpu, mut service) = setup(Antialiasing::Msaa4);
    let mut scene = FillScene::new();
    let a = insert(&mut scene, [255, 0, 0, 255]);
    let requests = [FigureFill {
        handle: a,
        transform: view(false),
    }];
    let items = [item(FigurePrimitive::Fill(0))];
    draw(&mut gpu, &mut service, &scene, &requests, &items);
    let old = gpu.readback().unwrap().rgba;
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
    for invalid in [
        vec![],
        vec![items[0], items[0]],
        vec![item(FigurePrimitive::Fill(9))],
    ] {
        assert!(
            gpu.draw_figure_with_resources(
                FigureFrame {
                    strokes: &[],
                    labels: &[],
                    items: &invalid
                },
                &mut service,
                FigureResources {
                    fills: Some(FigureFills {
                        scene: &scene,
                        requests: &requests
                    }),
                    ..Default::default()
                }
            )
            .is_err()
        );
        assert_eq!(old, gpu.readback().unwrap().rgba);
    }
    let mut foreign = FillScene::new();
    let f = insert(&mut foreign, [0, 255, 0, 255]);
    assert!(
        gpu.draw_figure_with_resources(
            FigureFrame {
                strokes: &[],
                labels: &[],
                items: &items
            },
            &mut service,
            FigureResources {
                fills: Some(FigureFills {
                    scene: &scene,
                    requests: &[FigureFill {
                        handle: f,
                        transform: view(false)
                    }]
                }),
                ..Default::default()
            }
        )
        .is_err()
    );
    scene.remove(a).unwrap();
    let b = insert(&mut scene, [0, 0, 255, 255]);
    assert!(
        gpu.draw_figure_with_resources(
            FigureFrame {
                strokes: &[],
                labels: &[],
                items: &items
            },
            &mut service,
            FigureResources {
                fills: Some(FigureFills {
                    scene: &scene,
                    requests: &requests
                }),
                ..Default::default()
            }
        )
        .is_err()
    );
    let fresh = [FigureFill {
        handle: b,
        transform: view(false),
    }];
    draw(&mut gpu, &mut service, &scene, &fresh, &items);
    assert_eq!(pixel(&mut gpu, 32, 32), [0, 0, 255, 255]);
    draw(&mut gpu, &mut service, &scene, &[], &[]);
    assert_eq!(pixel(&mut gpu, 32, 32), [255; 4]);
    gpu.resize_target(256, 128).unwrap();
    assert!(gpu.readback().is_err());
    draw(&mut gpu, &mut service, &scene, &fresh, &items);
    assert_eq!(gpu.readback().unwrap().rgba.len(), 256 * 128 * 4);
}

#[test]
fn adjacent_fill_batch_matches_separate_draws_at_sample1_and_sample4() {
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        let mut scene = FillScene::new();
        let a = insert(&mut scene, [255, 0, 0, 128]);
        let b = insert(&mut scene, [0, 0, 255, 128]);
        let requests = [
            FigureFill {
                handle: a,
                transform: view(false),
            },
            FigureFill {
                handle: b,
                transform: view(false),
            },
        ];
        let batched = [
            item(FigurePrimitive::Fill(0)),
            item(FigurePrimitive::Fill(1)),
        ];
        let receipt = draw(&mut gpu, &mut service, &scene, &requests, &batched);
        assert_eq!(receipt.fills.unwrap().draws, 1);
        let expected = gpu.readback().unwrap().rgba;
        // A transparent rectangle is a real painter-order barrier without
        // changing the image. It forces two independent fill draws.
        let separated = [
            batched[0],
            item(FigurePrimitive::Rect(FigureRect {
                bounds: [0., 0., 128., 64.],
                color: [0.; 4],
            })),
            batched[1],
        ];
        let receipt = draw(&mut gpu, &mut service, &scene, &requests, &separated);
        assert_eq!(receipt.fills.unwrap().draws, 2);
        assert_eq!(gpu.readback().unwrap().rgba, expected);
    }
}
#[test]
fn figure_fills_prepare_failure_retry_matches_cold() {
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        let mut scene = FillScene::new();
        let a = insert(&mut scene, [255, 0, 0, 255]);
        let b = insert(&mut scene, [0, 0, 255, 255]);
        let mut requests = [
            FigureFill {
                handle: a,
                transform: view(false),
            },
            FigureFill {
                handle: b,
                transform: view(true),
            },
        ];
        let items = [
            item(FigurePrimitive::Fill(0)),
            item(FigurePrimitive::Fill(1)),
        ];
        draw(&mut gpu, &mut service, &scene, &requests, &items);
        let old = gpu.readback().unwrap().rgba;
        scene
            .set_style(
                a,
                FillStyle {
                    color: [0, 255, 0, 255],
                    clip: None,
                },
            )
            .unwrap();
        requests[1].transform =
            LinearTransform::new([1e15, 1e15 + 2.], [0., 1.], [128., 64.]).unwrap();
        assert!(
            gpu.draw_figure_with_resources(
                FigureFrame {
                    strokes: &[],
                    labels: &[],
                    items: &items
                },
                &mut service,
                FigureResources {
                    fills: Some(FigureFills {
                        scene: &scene,
                        requests: &requests
                    }),
                    ..Default::default()
                }
            )
            .is_err()
        );
        assert_eq!(old, gpu.readback().unwrap().rgba);
        requests[1].transform = view(true);
        draw(&mut gpu, &mut service, &scene, &requests, &items);
        let retry = gpu.readback().unwrap().rgba;
        let (mut cold, mut cold_service) = setup(aa);
        draw(&mut cold, &mut cold_service, &scene, &requests, &items);
        assert_eq!(retry, cold.readback().unwrap().rgba);
    }
}

#[cfg(feature = "gpu-image")]
#[test]
fn figure_fills_staged_upload_then_image_failure_is_retryable() {
    use matplotlib_gx_core::render::chart::figure::{FigureImage, FigureImages};
    use matplotlib_gx_core::render::primitives::image::{
        ImageData, ImageDraw, ImageScene, ImageStyle, InterpMode, LutSpec, Origin,
    };
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let (mut gpu, mut service) = setup(aa);
        let mut scene = FillScene::new();
        let a = insert(&mut scene, [255, 0, 0, 255]);
        let requests = [FigureFill {
            handle: a,
            transform: view(false),
        }];
        let mut images = ImageScene::new();
        let b = images
            .insert(
                (1, 1),
                ImageData::Rgba8(vec![0, 0, 255, 255]),
                ImageStyle {
                    vmin: 0.,
                    vmax: 1.,
                    clip: false,
                    interp: InterpMode::Nearest,
                    origin: Origin::Lower,
                    lut: LutSpec::from_packed(2, vec![255; 20]).unwrap(),
                },
            )
            .unwrap();
        let mut image_requests = [FigureImage {
            handle: b,
            draw: ImageDraw::new([0.25, 0.75, 0.25, 0.75]),
            transform: view(true),
        }];
        let items = [
            item(FigurePrimitive::Fill(0)),
            item(FigurePrimitive::Image(0)),
        ];
        gpu.draw_figure_with_resources(
            FigureFrame {
                strokes: &[],
                labels: &[],
                items: &items,
            },
            &mut service,
            FigureResources {
                fills: Some(FigureFills {
                    scene: &scene,
                    requests: &requests,
                }),
                images: Some(FigureImages {
                    scene: &images,
                    requests: &image_requests,
                }),
                ..Default::default()
            },
        )
        .unwrap();
        let old = gpu.readback().unwrap().rgba;
        scene
            .set_mesh(
                a,
                FillMesh::polygon(&[[0.1, 0.1], [0.9, 0.1], [0.9, 0.9], [0.1, 0.9]]).unwrap(),
            )
            .unwrap();
        scene
            .set_style(
                a,
                FillStyle {
                    color: [0, 255, 0, 255],
                    clip: None,
                },
            )
            .unwrap();
        image_requests[0].draw.alpha = f32::NAN;
        assert!(
            gpu.draw_figure_with_resources(
                FigureFrame {
                    strokes: &[],
                    labels: &[],
                    items: &items
                },
                &mut service,
                FigureResources {
                    fills: Some(FigureFills {
                        scene: &scene,
                        requests: &requests
                    }),
                    images: Some(FigureImages {
                        scene: &images,
                        requests: &image_requests
                    }),
                    ..Default::default()
                }
            )
            .is_err()
        );
        assert_eq!(old, gpu.readback().unwrap().rgba);
        image_requests[0].draw.alpha = 1.;
        gpu.draw_figure_with_resources(
            FigureFrame {
                strokes: &[],
                labels: &[],
                items: &items,
            },
            &mut service,
            FigureResources {
                fills: Some(FigureFills {
                    scene: &scene,
                    requests: &requests,
                }),
                images: Some(FigureImages {
                    scene: &images,
                    requests: &image_requests,
                }),
                ..Default::default()
            },
        )
        .unwrap();
        let retry = gpu.readback().unwrap().rgba;
        let (mut cold, mut cold_service) = setup(aa);
        cold.draw_figure_with_resources(
            FigureFrame {
                strokes: &[],
                labels: &[],
                items: &items,
            },
            &mut cold_service,
            FigureResources {
                fills: Some(FigureFills {
                    scene: &scene,
                    requests: &requests,
                }),
                images: Some(FigureImages {
                    scene: &images,
                    requests: &image_requests,
                }),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(retry, cold.readback().unwrap().rgba);
    }
}
