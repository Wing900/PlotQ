//! Explicit hardware validation of the experimental offscreen scatter route.
#[path = "c10_local_upload.rs"]
mod c10_local_upload;
use std::time::{Duration, Instant};

use matplotlib_gx_core::{
    render::{Antialiasing, OffscreenRenderer, RendererConfig, Scatter3dPoint},
    solve::camera3d::{Camera3dRequest, Projection3d},
};

const WAIT: Duration = Duration::from_secs(10);

fn camera(azim_deg: f64, elev_deg: f64) -> Camera3dRequest {
    Camera3dRequest {
        limits: [[-1., 1.]; 3],
        box_aspect: [4., 4., 3.],
        zoom: 1.,
        elev_deg,
        azim_deg,
        roll_deg: 0.,
        distance: 10.,
        projection: Projection3d::Orthographic,
    }
}

fn renderer(side: u32, antialiasing: Antialiasing) -> OffscreenRenderer {
    OffscreenRenderer::new(RendererConfig {
        antialiasing,
        ..RendererConfig::new(side, side, [0, 0, 0, 255])
    })
    .unwrap()
}

fn center(renderer: &mut OffscreenRenderer) -> [u8; 4] {
    let image = renderer.readback().unwrap();
    let index = ((image.height / 2 * image.width + image.width / 2) * 4) as usize;
    image.rgba[index..index + 4].try_into().unwrap()
}

fn pixel_close(actual: [u8; 4], expected: [u8; 4]) {
    for (a, e) in actual.into_iter().zip(expected) {
        assert!(a.abs_diff(e) <= 1, "{actual:?} != {expected:?}");
    }
}

#[test]
#[ignore = "DX12 pixel and MSAA readback"]
fn scatter_overlap_lifecycle_and_cache() {
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let mut gx = renderer(128, aa);
        let view = camera(0., 0.);
        let mut points = [
            Scatter3dPoint {
                xyz: [0.; 3],
                rgba: [1., 0., 0., 0.5],
            },
            Scatter3dPoint {
                xyz: [0.; 3],
                rgba: [0., 1., 0., 0.5],
            },
        ];
        assert!(gx.draw_scatter3d(view).is_err());
        gx.set_scatter3d(&points, 8.).unwrap();
        let cold = gx.draw_scatter3d(view).unwrap();
        assert_eq!(
            (
                cold.geometry_upload_bytes,
                cold.index_upload_bytes,
                cold.camera_upload_bytes
            ),
            (0, 8, 80)
        );
        // Diagnostic tie order [1,0]. Linear source-over: red=.5, green=.25.
        pixel_close(center(&mut gx), [188, 137, 0, 255]);
        let cached = gx.draw_scatter3d(view).unwrap();
        assert_eq!(
            (cached.geometry_upload_bytes, cached.index_upload_bytes),
            (0, 0)
        );
        assert!(gx.set_scatter3d(&points, f32::NAN).is_err());
        assert_eq!(gx.draw_scatter3d(view).unwrap().index_upload_bytes, 0);
        pixel_close(center(&mut gx), [188, 137, 0, 255]);
        points[0].xyz[0] = -0.5;
        points[1].xyz[0] = 0.5;
        gx.set_scatter3d(&points, 8.).unwrap();
        assert_eq!(gx.draw_scatter3d(view).unwrap().index_upload_bytes, 8);
        pixel_close(center(&mut gx), [137, 188, 0, 255]);
        assert_eq!(
            gx.draw_scatter3d(camera(180., 0.))
                .unwrap()
                .index_upload_bytes,
            8
        );
        pixel_close(center(&mut gx), [188, 137, 0, 255]);
        assert_eq!(gx.draw_scatter3d(view).unwrap().index_upload_bytes, 8);
        pixel_close(center(&mut gx), [137, 188, 0, 255]);
        assert!(gx.remove_scatter3d());
        assert!(!gx.remove_scatter3d());
        assert!(gx.draw_scatter3d(view).is_err());
        pixel_close(center(&mut gx), [137, 188, 0, 255]);
    }
}

#[test]
#[ignore = "DX12 synchronized release performance probe"]
fn dense_translucent_frame_latency() {
    let mut gx = renderer(512, Antialiasing::None);
    eprintln!("{:?}", gx.info());
    eprintln!("points,mode,p50_ms,p95_ms,index_bytes_per_frame");
    for n in [10_000u32, 100_000] {
        let mut seed = 0x51a7_cafe_1357_2468_u64;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f64 / (1_u64 << 53) as f64
        };
        let points: Vec<_> = (0..n)
            .map(|i| Scatter3dPoint {
                xyz: [
                    1.8 * ((f64::from(i) + random()) / f64::from(n) - 0.5),
                    1.8 * (random() - 0.5),
                    1.8 * (random() - 0.5),
                ],
                rgba: if i % 2 == 0 {
                    [1., 0., 0., 0.12]
                } else {
                    [0., 1., 0., 0.12]
                },
            })
            .collect();
        let fingerprint = points
            .iter()
            .flat_map(|p| p.xyz.into_iter().flat_map(f64::to_le_bytes))
            .fold(0xcbf29ce484222325_u64, |h, byte| {
                (h ^ u64::from(byte)).wrapping_mul(0x100000001b3)
            });
        eprintln!("cloud {n}: {fingerprint:016x}");
        gx.set_scatter3d(&points, 8.).unwrap();
        for rotate in [false, true] {
            let mut samples = Vec::new();
            let index_bytes = if rotate { u64::from(n) * 4 } else { 0 };
            for i in 0..144 {
                let request = camera(if rotate { f64::from(i) * 2.5 } else { 0. }, 30.);
                let start = Instant::now();
                let receipt = gx.draw_scatter3d(request).unwrap();
                gx.wait_for_last_draw(WAIT).unwrap();
                let elapsed = start.elapsed().as_secs_f64() * 1000.;
                if i >= 24 {
                    assert_eq!(
                        (receipt.geometry_upload_bytes, receipt.index_upload_bytes),
                        (0, index_bytes)
                    );
                    samples.push(elapsed);
                }
            }
            samples.sort_unstable_by(f64::total_cmp);
            eprintln!(
                "{n},{},{:.3},{:.3},{index_bytes}",
                if rotate { "rotate" } else { "static" },
                samples[59],
                samples[113]
            );
        }
        let rgba = center(&mut gx);
        assert!(
            rgba[0] > 0 && rgba[1] > 0,
            "expected dense mixed coverage: {rgba:?}"
        );
    }
}

#[test]
#[ignore = "DX12 readback of pinned Matplotlib tie-order witnesses"]
fn official_tie_order_can_change_overlap_pixels() {
    let mut gx = renderer(128, Antialiasing::None);
    let view = camera(0., 0.);
    for row in include_str!("../fixtures/c09-sort3d/tie-overlap.csv").lines() {
        let values: Vec<usize> = row.split(',').map(|value| value.parse().unwrap()).collect();
        let [n, red, green, ar, ag, ab, aa, official @ ..] = values.as_slice() else {
            panic!("malformed tie fixture");
        };
        let n = *n;
        assert_eq!(official.len(), n);
        let points: Vec<_> = (0..n)
            .map(|i| Scatter3dPoint {
                xyz: [if n == 2 { 0. } else { (i % 2) as f64 * 0.5 }, 0., 0.],
                rgba: if i == *red {
                    [1., 0., 0., 0.5]
                } else if i == *green {
                    [0., 1., 0., 0.5]
                } else {
                    [0.; 4]
                },
            })
            .collect();
        gx.set_scatter3d(&points, 8.).unwrap();
        gx.draw_scatter3d(view).unwrap();
        let actual = center(&mut gx);
        let official: Vec<_> = official.iter().map(|&id| id as u32).collect();
        let replay = gx.draw_scatter3d_ordered(view, &official).unwrap();
        assert_eq!(replay.geometry_upload_bytes, 0);
        assert_eq!(
            replay.index_upload_bytes,
            if n == 2 { 0 } else { n as u64 * 4 }
        );
        let reference = center(&mut gx);
        assert_eq!(
            gx.draw_scatter3d_ordered(view, &official)
                .unwrap()
                .index_upload_bytes,
            0
        );

        let mut invalid = official.clone();
        invalid[0] = invalid[1];
        assert!(gx.draw_scatter3d_ordered(view, &invalid).is_err());
        invalid[0] = n as u32;
        assert!(gx.draw_scatter3d_ordered(view, &invalid).is_err());
        assert!(gx.draw_scatter3d_ordered(view, &official[..n - 1]).is_err());
        let perspective = Camera3dRequest {
            projection: Projection3d::Perspective { focal_length: 1.0 },
            ..view
        };
        assert!(gx.draw_scatter3d_ordered(perspective, &official).is_err());
        assert_eq!(center(&mut gx), reference);
        assert_eq!(
            gx.draw_scatter3d_ordered(view, &official)
                .unwrap()
                .index_upload_bytes,
            0
        );
        assert_eq!(
            gx.draw_scatter3d(view).unwrap().index_upload_bytes,
            n as u64 * 4
        );
        assert_eq!(center(&mut gx), actual);
        assert_eq!(gx.draw_scatter3d(view).unwrap().index_upload_bytes, 0);
        assert_eq!((*ab, *aa), (0, 255));
        let expected = if ar > ag {
            [188, 137, 0, 255]
        } else {
            [137, 188, 0, 255]
        };
        pixel_close(reference, expected);
        pixel_close(actual, [188, 137, 0, 255]);
        assert_eq!(actual == reference, n == 2);
        eprintln!(
            "{n} points: Agg={:?}, GX official order={reference:?}, GX current order={actual:?}",
            &values[3..7]
        );
    }
}

#[test]
#[ignore = "DX12 center pixel comparison against pinned Agg blend fixtures"]
fn scatter_blend_with_fixed_official_order() {
    fn decode(x: f64) -> f64 {
        if x <= 0.04045 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    }
    fn encode(x: f64) -> f64 {
        if x <= 0.0031308 {
            x * 12.92
        } else {
            1.055 * x.powf(1. / 2.4) - 0.055
        }
    }
    let mut worst = 0;
    let mut encoded_worst = 0;
    let mut cases = 0;
    for row in include_str!("../fixtures/c09-sort3d/blend-overlap.csv").lines() {
        let mut fields = row.split(',');
        let background: [u8; 3] = std::array::from_fn(|_| fields.next().unwrap().parse().unwrap());
        let alpha: f32 = fields.next().unwrap().parse().unwrap();
        let order: [u32; 2] = std::array::from_fn(|_| fields.next().unwrap().parse().unwrap());
        let agg: [u8; 4] = std::array::from_fn(|_| fields.next().unwrap().parse().unwrap());
        assert!(fields.next().is_none());
        assert_eq!(order, [1, 0]);
        let mut gx = OffscreenRenderer::new(RendererConfig {
            antialiasing: Antialiasing::None,
            ..RendererConfig::new(128, 128, [background[0], background[1], background[2], 255])
        })
        .unwrap();
        let points = [
            Scatter3dPoint {
                xyz: [0.; 3],
                rgba: [1., 0., 0., alpha],
            },
            Scatter3dPoint {
                xyz: [0.; 3],
                rgba: [0., 1., 0., alpha],
            },
        ];
        gx.set_scatter3d(&points, 8.).unwrap();
        gx.draw_scatter3d_ordered(camera(0., 0.), &order).unwrap();
        let pixel = center(&mut gx);
        gx.set_scatter3d_with_blend(
            &points,
            8.,
            matplotlib_gx_core::render::Scatter3dBlend::EncodedSrgb,
        )
        .unwrap();
        gx.draw_scatter3d_ordered(camera(0., 0.), &order).unwrap();
        let encoded_pixel = center(&mut gx);
        for (actual, expected) in encoded_pixel.into_iter().zip(agg) {
            encoded_worst = encoded_worst.max(actual.abs_diff(expected));
        }
        eprintln!("encoded GX={encoded_pixel:?}, Agg={agg:?}");
        let a = f64::from(alpha);
        let b = 1. - a;
        let source = [a, a * b, 0.];
        let mut delta = [0_i16; 3];
        for ch in 0..3 {
            let bg = f64::from(background[ch]) / 255.;
            let encoded_space = (255. * (source[ch] + bg * b * b)).round() as u8;
            let linear_light = (255. * encode(source[ch] + decode(bg) * b * b)).round() as u8;
            assert!(
                agg[ch].abs_diff(encoded_space) <= 3,
                "Agg {agg:?}, encoded channel {encoded_space}"
            );
            assert!(
                pixel[ch].abs_diff(linear_light) <= 2,
                "GX {pixel:?}, linear channel {linear_light}"
            );
            delta[ch] = i16::from(pixel[ch]) - i16::from(agg[ch]);
            worst = worst.max(delta[ch].abs());
        }
        assert_eq!((pixel[3], agg[3]), (255, 255));
        if alpha == 0. || alpha == 1. {
            assert_eq!(pixel, agg);
        }
        eprintln!(
            "background={background:?}, alpha={alpha}: GX={pixel:?}, Agg={agg:?}, delta RGB={delta:?}"
        );
        cases += 1;
    }
    assert_eq!(cases, 15);
    assert!(
        encoded_worst <= 3,
        "encoded GX maximum channel delta: {encoded_worst}"
    );
    eprintln!("encoded GX maximum channel delta: {encoded_worst}");
    assert!(worst >= 50, "expected visible blend-space discrepancy");
    eprintln!("maximum absolute RGB delta: {worst}");
}

#[test]
#[ignore = "DX12 native mesh and overlay pixels"]
fn native_mesh3d_depth_and_mixed_frame() {
    use matplotlib_gx_core::render::{
        Mesh3dVertex,
        primitives::stroke::{LineAppearance, projected3d::Stroke3dStyle},
    };
    let vertices: Vec<_> = [(0.25, [1., 0., 0.]), (-0.25, [0., 1., 0.])]
        .into_iter()
        .flat_map(|(x, rgb)| {
            [[-0.8, -0.8], [0.8, -0.8], [0., 0.8]].map(|[y, z]| Mesh3dVertex {
                xyz: [x, y, z],
                rgb,
            })
        })
        .collect();
    for aa in [Antialiasing::None, Antialiasing::Msaa4] {
        let mut gx = renderer(128, aa);
        let front = camera(0., 0.);
        assert!(gx.draw_scene3d(front).is_err());
        for indices in [[0, 1, 2, 3, 4, 5], [3, 4, 5, 0, 1, 2]] {
            gx.set_mesh3d(&vertices, &indices).unwrap();
            assert!(gx.set_mesh3d(&vertices, &[0, 1, 6]).is_err());
            let receipt = gx.draw_scene3d(front).unwrap();
            assert_eq!(
                (
                    receipt.geometry_upload_bytes,
                    receipt.index_upload_bytes,
                    receipt.camera_upload_bytes
                ),
                (0, 0, 80)
            );
            pixel_close(center(&mut gx), [255, 0, 0, 255]);
            gx.draw_scene3d(camera(180., 0.)).unwrap();
            pixel_close(center(&mut gx), [0, 255, 0, 255]);
            gx.draw_scene3d(Camera3dRequest {
                projection: Projection3d::Perspective { focal_length: 1. },
                ..front
            })
            .unwrap();
            pixel_close(center(&mut gx), [255, 0, 0, 255]);
        }
        gx.set_line3d(
            &[[0., -0.8, 0.4], [0., 0.8, 0.4]],
            Stroke3dStyle {
                width_px: 6.,
                rgb_srgb: [1.; 3],
                appearance: LineAppearance::default(),
                projected_bounds: [[-0.125, 0.125]; 2],
            },
        )
        .unwrap();
        gx.set_scatter3d(
            &[Scatter3dPoint {
                xyz: [0.; 3],
                rgba: [0., 0., 1., 1.],
            }],
            10.,
        )
        .unwrap();
        let receipt = gx.draw_scene3d(front).unwrap();
        assert_eq!(
            (receipt.geometry_upload_bytes, receipt.camera_upload_bytes),
            (0, 240)
        );
        pixel_close(center(&mut gx), [0, 0, 255, 255]);
        let image = gx.readback().unwrap();
        for rgb in [[255, 0, 0], [255, 255, 255]] {
            assert!(
                image.rgba.chunks_exact(4).any(|p| p[..3] == rgb),
                "missing {rgb:?}, {aa:?}"
            );
        }
        assert_eq!(gx.draw_scene3d(front).unwrap().index_upload_bytes, 0);
        assert!(gx.remove_mesh3d());
        assert!(!gx.remove_mesh3d());
    }
}

#[test]
#[ignore = "DX12 resident axes and rotation"]
fn native_axes3d_rotate_without_geometry_upload() {
    let mut gx = renderer(128, Antialiasing::Msaa4);
    gx.set_axes3d([[-1., 1.]; 3], 4, [1.; 3]).unwrap();
    assert!(gx.set_axes3d([[0., 0.]; 3], 4, [1.; 3]).is_err());
    let a = camera(-45., 25.);
    let b = camera(25., 40.);
    let anchors = gx.axis3d_labels(a).unwrap();
    assert_eq!(anchors.iter().map(|p| p.axis).collect::<String>(), "XYZ");
    for view in [a, b] {
        let receipt = gx.draw_scene3d(view).unwrap();
        assert_eq!(
            (
                receipt.geometry_upload_bytes,
                receipt.index_upload_bytes,
                receipt.camera_upload_bytes
            ),
            (0, 0, 80)
        );
    }
    assert_ne!(anchors, gx.axis3d_labels(b).unwrap());
    let rotated = gx.readback().unwrap();
    gx.draw_scene3d(a).unwrap();
    let first = gx.readback().unwrap();
    assert!(first.rgba.chunks_exact(4).filter(|p| p[0] > 127).count() > 40);
    assert_ne!(rotated.rgba, first.rgba);
    assert!(gx.remove_axes3d());
    assert!(gx.axis3d_labels(a).unwrap().is_empty());
    assert!(gx.draw_scene3d(a).is_err());
}

#[cfg(feature = "gpu-text")]
#[test]
#[ignore = "DX12 text and native axes share a submission"]
fn native_axes3d_titles_add_text_pixels() {
    use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};
    #[allow(dead_code)]
    #[path = "../fixtures/gx-t1-text/manifest.rs"]
    mod manifest;

    let mut gx = renderer(256, Antialiasing::Msaa4);
    gx.set_axes3d([[-1., 1.]; 3], 4, [1.; 3]).unwrap();
    gx.init_text().unwrap();
    let mut service = TextService::new(&manifest::latin_only(), TextLimits::default()).unwrap();
    let titles = ["X", "Y", "Z"].map(|title| {
        service
            .measure_handle(
                title,
                TextStyle {
                    font_size_pt: 12.,
                    dpi: 96.,
                    weight: 400,
                    italic: false,
                    wrap: TextWrap::None,
                },
            )
            .unwrap()
            .0
    });
    for view in [camera(-45., 25.), camera(25., 40.)] {
        gx.draw_scene3d(view).unwrap();
        let bare = gx.readback().unwrap();
        let receipt = gx
            .draw_scene3d_with_labels(view, &mut service, &titles, [255, 0, 0, 255])
            .unwrap();
        assert_eq!(receipt.geometry_upload_bytes, 0);
        let labeled = gx.readback().unwrap();
        assert!(
            labeled
                .rgba
                .chunks_exact(4)
                .filter(|p| p[0] > 100 && p[1] < 32)
                .count()
                > 20
        );
        assert!(
            bare.rgba
                .chunks_exact(4)
                .zip(labeled.rgba.chunks_exact(4))
                .any(|(a, b)| a == b && a[1] > 127)
        );
    }
}
