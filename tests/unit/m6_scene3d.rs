//! Real sample1/4 managed-scene depth, overlay and transaction contracts.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use plotq_core::{
    render::{
        Antialiasing, Mesh3dVertex, OffscreenRenderer, RendererConfig, Scatter3dPoint,
        backends::scene3d::{Scene3d, Scene3dChange, Scene3dFrame},
    },
    solve::camera3d::{Camera3dRequest, Projection3d},
    text::{TextLimits, TextService},
};
#[path = "../fixtures/gx-t1-text/manifest.rs"]
mod manifest;

fn camera() -> Camera3dRequest {
    Camera3dRequest {
        limits: [[-2., 2.]; 3],
        box_aspect: [1.; 3],
        zoom: 1.,
        elev_deg: 90.,
        azim_deg: -90.,
        roll_deg: 0.,
        distance: 10.,
        projection: Projection3d::Orthographic,
    }
}
fn plane(id: u64, z: f64, rgb: [f32; 3]) -> Scene3dChange {
    Scene3dChange::Mesh {
        id,
        alpha: 255,
        vertices: [[-1., -1., z], [1., -1., z], [1., 1., z], [-1., 1., z]]
            .map(|xyz| Mesh3dVertex { xyz, rgb })
            .to_vec(),
        indices: vec![0, 1, 2, 0, 2, 3],
    }
}
fn center(r: &mut OffscreenRenderer) -> [u8; 4] {
    let image = r.readback().unwrap();
    let at = ((image.height / 2 * image.width + image.width / 2) * 4) as usize;
    image.rgba[at..at + 4].try_into().unwrap()
}
#[test]
fn depth_foreground_resize_remove_and_atomic_failure() {
    for antialiasing in [Antialiasing::None, Antialiasing::Msaa4] {
        let mut renderer = OffscreenRenderer::new(RendererConfig {
            width: 128,
            height: 128,
            antialiasing,
            background_srgb8: [255; 4],
            ..Default::default()
        })
        .unwrap();
        let mut scene = Scene3d::new(&renderer).unwrap();
        let mut service =
            TextService::new(&manifest::latin_and_han(), TextLimits::default()).unwrap();
        let mut draw = |changes, active: &[u64], size| {
            renderer.draw_managed_scene3d(
                &mut scene,
                Scene3dFrame {
                    camera: camera(),
                    bounds: [[-0.125, 0.125]; 2],
                    clip: [0, 0, size, size],
                    changes,
                    active,
                    labels: &[],
                },
                &mut service,
                None,
            )
        };
        // The farther red plane is last in painter order: depth must keep blue.
        let receipt = draw(
            vec![plane(1, 1., [0., 0., 1.]), plane(2, -1., [1., 0., 0.])],
            &[1, 2],
            128,
        )
        .unwrap()
        .unwrap();
        assert!(receipt.geometry_upload_bytes > 0);
        assert_eq!(center(&mut renderer), [0, 0, 255, 255]);
        let invalid = renderer.draw_managed_scene3d(
            &mut scene,
            Scene3dFrame {
                camera: camera(),
                bounds: [[-0.125, 0.125]; 2],
                clip: [0, 0, 128, 128],
                changes: vec![plane(1, 1., [0., 1., 0.])],
                active: &[1, 99],
                labels: &[],
            },
            &mut service,
            None,
        );
        assert!(invalid.is_err());
        assert_eq!(center(&mut renderer), [0, 0, 255, 255]);
        let point = Scene3dChange::Scatter {
            id: 3,
            points: vec![Scatter3dPoint {
                xyz: [0., 0., -1.5],
                rgba: [1., 0., 0., 1.],
            }],
            diameter: 20.,
        };
        renderer
            .draw_managed_scene3d(
                &mut scene,
                Scene3dFrame {
                    camera: camera(),
                    bounds: [[-0.125, 0.125]; 2],
                    clip: [0, 0, 128, 128],
                    changes: vec![point],
                    active: &[1, 2, 3],
                    labels: &[],
                },
                &mut service,
                None,
            )
            .unwrap();
        assert_eq!(center(&mut renderer), [255, 0, 0, 255]);
        renderer.resize_target(160, 160).unwrap();
        let receipt = renderer
            .draw_managed_scene3d(
                &mut scene,
                Scene3dFrame {
                    camera: camera(),
                    bounds: [[-0.125, 0.125]; 2],
                    clip: [0, 0, 160, 160],
                    changes: vec![],
                    active: &[1, 2],
                    labels: &[],
                },
                &mut service,
                None,
            )
            .unwrap()
            .unwrap();
        assert_eq!(receipt.geometry_upload_bytes, 0);
        assert_eq!(receipt.object_count, 2);
        assert_eq!(center(&mut renderer), [0, 0, 255, 255]);
        renderer
            .draw_managed_scene3d(
                &mut scene,
                Scene3dFrame {
                    camera: camera(),
                    bounds: [[-0.125, 0.125]; 2],
                    clip: [0, 0, 160, 160],
                    changes: vec![],
                    active: &[],
                    labels: &[],
                },
                &mut service,
                None,
            )
            .unwrap();
        assert_eq!(center(&mut renderer), [255; 4]);
    }
}
