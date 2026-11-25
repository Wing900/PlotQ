use super::*;
use matplotlib_gx_core::render::primitives::stroke::{LineAppearance, projected3d::Stroke3dStyle};
fn style() -> Stroke3dStyle {
    Stroke3dStyle {
        width_px: 3.,
        rgb_srgb: [0.2, 0.7, 1.],
        appearance: LineAppearance::default(),
        projected_bounds: [[-0.125, 0.125]; 2],
    }
}
#[test]
#[ignore = "DX12 sparse 3D uploads and image equivalence"]
fn sparse_updates_are_transactional_and_keep_resources() {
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
        let mut line = [[0., -0.5, -0.5], [0., 0.5, 0.5]];
        gx.set_scatter3d(&points, 12.).unwrap();
        gx.set_line3d(&line, style()).unwrap();
        gx.draw_scene3d(view).unwrap();
        let initial_center = center(&mut gx);
        let scatter = gx.scatter3d_transfer_stats();
        let stroke = gx.line3d_transfer_stats();
        points[0].xyz = [-0.5, 0., 0.];
        line[0] = [-0.5, -0.25, -0.5];
        gx.update_scatter3d_points(&[(0, points[0])]).unwrap();
        gx.update_line3d_points(&[(0, line[0])]).unwrap();
        let sd = gx.scatter3d_transfer_stats().delta_since(scatter).unwrap();
        let ld = gx.line3d_transfer_stats().delta_since(stroke).unwrap();
        assert_eq!(
            (
                sd.source_bytes,
                sd.source_writes,
                sd.buffer_creations,
                sd.bind_group_creations
            ),
            (32, 1, 0, 0)
        );
        assert_eq!(
            (
                ld.source_bytes,
                ld.source_writes,
                ld.buffer_creations,
                ld.bind_group_creations
            ),
            (16, 1, 0, 0)
        );
        gx.draw_scene3d(view).unwrap();
        let partial = gx.readback().unwrap().rgba;
        assert_ne!(
            center(&mut gx),
            initial_center,
            "position patch must change sorted overlap pixels"
        );
        let after = gx.scatter3d_transfer_stats();
        assert_eq!(after.delta_since(scatter).unwrap().sort_rebuilds, 1);
        assert_eq!(after.delta_since(scatter).unwrap().index_bytes, 8);
        let before_line = gx.line3d_transfer_stats();
        for invalid in [
            vec![(0, points[1]), (2, points[1])],
            vec![(0, points[1]), (0, points[0])],
            vec![
                (0, points[1]),
                (
                    1,
                    Scatter3dPoint {
                        xyz: [f64::MAX; 3],
                        ..points[0]
                    },
                ),
            ],
        ] {
            assert!(gx.update_scatter3d_points(&invalid).is_err());
            assert_eq!(gx.scatter3d_transfer_stats(), after);
        }
        assert!(
            gx.update_line3d_points(&[(0, line[1]), (2, line[0])])
                .is_err()
        );
        assert!(
            gx.update_line3d_points(&[(0, line[1]), (1, [f64::NAN; 3])])
                .is_err()
        );
        assert!(
            gx.update_line3d_points(&[(0, line[1]), (0, line[0])])
                .is_err()
        );
        assert_eq!(gx.line3d_transfer_stats(), before_line);
        gx.update_scatter3d_points(&[(0, points[0])]).unwrap();
        gx.update_line3d_points(&[(0, line[0])]).unwrap();
        assert_eq!(gx.scatter3d_transfer_stats(), after);
        assert_eq!(gx.line3d_transfer_stats(), before_line);
        gx.draw_scene3d(view).unwrap();
        assert_eq!(gx.readback().unwrap().rgba, partial);
        points[0].rgba = [0., 0., 1., 0.5];
        let before = gx.scatter3d_transfer_stats();
        gx.update_scatter3d_points(&[(0, points[0])]).unwrap();
        gx.draw_scene3d(view).unwrap();
        let color = gx.scatter3d_transfer_stats().delta_since(before).unwrap();
        assert_eq!(
            (
                color.source_bytes,
                color.index_bytes,
                color.sort_rebuilds,
                color.uniform_bytes
            ),
            (32, 0, 0, 80)
        );
        let patched = gx.readback().unwrap().rgba;
        let mut fresh = renderer(128, aa);
        fresh.set_scatter3d(&points, 12.).unwrap();
        fresh.set_line3d(&line, style()).unwrap();
        fresh.draw_scene3d(view).unwrap();
        let rebuilt = fresh.readback().unwrap().rgba;
        assert!(
            patched
                .iter()
                .zip(&rebuilt)
                .all(|(a, b)| a.abs_diff(*b) <= 2)
        );
        let before = gx.scatter3d_transfer_stats();
        assert!(gx.remove_scatter3d());
        assert_eq!(gx.scatter3d_transfer_stats(), before);
        gx.set_scatter3d(&points, 12.).unwrap();
        assert_eq!(
            gx.scatter3d_transfer_stats().buffer_creations,
            before.buffer_creations + 3
        );
        let before = gx.line3d_transfer_stats();
        assert!(gx.remove_line3d());
        assert_eq!(gx.line3d_transfer_stats(), before);
        gx.set_line3d(&line, style()).unwrap();
        assert_eq!(
            gx.line3d_transfer_stats().buffer_creations,
            before.buffer_creations + 9
        );
    }
}
#[test]
#[ignore = "DX12 100k single-record update accounting"]
fn hundred_thousand_points_update_one_record() {
    check_one_record(100_000);
}

#[test]
#[ignore = "DX12 million-point single-record update accounting"]
fn million_points_update_one_record() {
    check_one_record(1_000_000);
}

fn check_one_record(n: usize) {
    let mut gx = renderer(128, Antialiasing::None);
    let view = camera(0., 0.);
    let mut points = vec![
        Scatter3dPoint {
            xyz: [0.; 3],
            rgba: [1., 0., 0., 1.]
        };
        n
    ];
    gx.set_scatter3d(&points, 2.).unwrap();
    gx.draw_scatter3d(view).unwrap();
    let before = gx.scatter3d_transfer_stats();
    points[n / 2].xyz = [-0.25, 0., 0.];
    gx.update_scatter3d_points(&[(n / 2, points[n / 2])])
        .unwrap();
    gx.draw_scatter3d(view).unwrap();
    let delta = gx.scatter3d_transfer_stats().delta_since(before).unwrap();
    assert_eq!(
        (delta.source_bytes, delta.index_bytes, delta.uniform_bytes),
        (32, 4 * n as u64, 80)
    );
    assert_eq!(
        (
            delta.buffer_creations,
            delta.bind_group_creations,
            delta.sort_rebuilds
        ),
        (0, 0, 1)
    );
    gx.update_scatter3d_points(&[(n / 2, points[n / 2])])
        .unwrap();
    assert!(
        gx.update_scatter3d_points(&[(0, points[n / 2]), (n, points[0])])
            .is_err()
    );
    assert_eq!(gx.scatter3d_transfer_stats(), before + delta);
    gx.draw_scatter3d(view).unwrap();
    let redraw = gx
        .scatter3d_transfer_stats()
        .delta_since(before + delta)
        .unwrap();
    assert_eq!(
        redraw,
        matplotlib_gx_core::render::Transfer3dStats {
            uniform_bytes: 80,
            uniform_writes: 1,
            ..Default::default()
        }
    );
    eprintln!("{n} one-record update: {delta:?}");
}

#[test]
#[ignore = "DX12 blend-preserving patches and f64 invalidation"]
fn patches_keep_blend_and_invalidate_f64_even_when_f32_is_unchanged() {
    use matplotlib_gx_core::render::Scatter3dBlend;
    for blend in [Scatter3dBlend::LinearLight, Scatter3dBlend::EncodedSrgb] {
        let mut gx = renderer(128, Antialiasing::None);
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
        gx.set_scatter3d_with_blend(&points, 12., blend).unwrap();
        gx.draw_scatter3d(view).unwrap();
        points[0].rgba = [0., 0., 1., 0.5];
        gx.update_scatter3d_points(&[(0, points[0])]).unwrap();
        gx.draw_scatter3d(view).unwrap();
        let actual = center(&mut gx);
        let expected = if blend == Scatter3dBlend::EncodedSrgb {
            [0, 64, 128, 255]
        } else {
            [0, 137, 188, 255]
        };
        pixel_close(actual, expected);
        let before = gx.scatter3d_transfer_stats();
        assert!(
            gx.update_scatter3d_points(&[(
                0,
                Scatter3dPoint {
                    rgba: [f32::NAN; 4],
                    ..points[0]
                }
            )])
            .is_err()
        );
        assert_eq!(gx.scatter3d_transfer_stats(), before);
        points[1].xyz[0] = 1.;
        gx.update_scatter3d_points(&[(1, points[1])]).unwrap();
        gx.draw_scatter3d(view).unwrap();
        let before = gx.scatter3d_transfer_stats();
        points[1].xyz[0] += f64::EPSILON;
        gx.update_scatter3d_points(&[(1, points[1])]).unwrap();
        gx.draw_scatter3d(view).unwrap();
        let delta = gx.scatter3d_transfer_stats().delta_since(before).unwrap();
        assert_eq!(
            (delta.source_bytes, delta.sort_rebuilds, delta.index_bytes),
            (0, 1, 8)
        );
    }
}
