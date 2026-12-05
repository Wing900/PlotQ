use plotq_core::{
    render::{
        Mesh3dVertex, OffscreenRenderer, RendererConfig,
        backends::scene3d::{Scene3d, Scene3dChange, Scene3dFrame},
    },
    solve::camera3d::{Camera3dRequest, Projection3d, solve_camera3d},
    text::{FontFaceRecord, FontManifest, FontRole, TextLimits, TextService},
};
use std::{error::Error, path::PathBuf};
fn main() -> Result<(), Box<dyn Error>> {
    let root = PathBuf::from(std::env::args().nth(1).ok_or("output root required")?);
    let bytes = std::fs::read(root.join("mesh.bin"))?;
    let vertices = bytes
        .chunks_exact(24)
        .map(|c| {
            let p = (0..6)
                .map(|i| f32::from_le_bytes(c[i * 4..i * 4 + 4].try_into().unwrap()))
                .collect::<Vec<_>>();
            Mesh3dVertex {
                xyz: [p[0] as f64, p[1] as f64, p[2] as f64],
                rgb: [p[3], p[4], p[5]],
            }
        })
        .collect::<Vec<_>>();
    let indices = (0..vertices.len() as u32).collect::<Vec<_>>();
    let fontroot = root.join("../raster-quality");
    let font: serde_json::Value =
        serde_json::from_slice(&std::fs::read(fontroot.join("font.json"))?)?;
    let manifest = FontManifest::new().with_face(FontFaceRecord {
        role: FontRole::Primary,
        family: "DejaVu Sans".into(),
        path: fontroot.join("font.ttf"),
        sha256: font["sha256"].as_str().unwrap().into(),
        face_index: 0,
        weight: 400,
        license: "DejaVu".into(),
        covers_han: false,
    })?;
    let mut service = TextService::new(&manifest, TextLimits::default())?;
    let mut renderer = OffscreenRenderer::new(RendererConfig::new(1920, 1080, [255; 4]))?;
    let mut scene = Scene3d::new(&renderer)?;
    let bounds = [
        [-0.125 * 1920. / 1080., 0.125 * 1920. / 1080.],
        [-0.125, 0.125],
    ];
    let mut changes = Some(vec![Scene3dChange::Mesh {
        id: 1,
        vertices,
        indices,
    }]);
    let mut cameras = Vec::new();
    for (index, (elev, azim)) in [(30., -55.), (30., 25.), (55., 100.)]
        .into_iter()
        .enumerate()
    {
        let request = Camera3dRequest {
            limits: [[-2., 2.], [-2., 2.], [-1.25, 1.25]],
            box_aspect: [4., 4., 2.5],
            zoom: 1.9,
            elev_deg: elev,
            azim_deg: azim,
            roll_deg: 0.,
            distance: 10.,
            projection: Projection3d::Orthographic,
        };
        let camera = solve_camera3d(request)
            .map_err(|e| format!("camera: {e:?}"))?
            .with_projected_bounds(bounds)
            .map_err(|e| format!("viewport: {e:?}"))?;
        let m = camera.data_to_clip_matrix();
        let half_range = (0..3)
            .map(|i| (m[2][i] * (request.limits[i][1] - request.limits[i][0])).abs() * 0.5)
            .sum::<f64>();
        let center = request.limits.map(|[lo, hi]| (lo + hi) * 0.5);
        let z_center = camera.project_homogeneous(center).ok_or("bad center")?[2];
        let factor = 0.49 * m[3][3] / half_range;
        let mut depth = m[2].map(|v| v * factor);
        depth[3] -= z_center * factor;
        depth[3] += 0.5 * m[3][3];
        let clip = [m[0].map(|v| v * 8.), m[1].map(|v| v * 8.), depth, m[3]];
        cameras.push(serde_json::json!({"elev":elev,"azim":azim,"data_to_clip":m,"wgpu_clip":clip,"bounds":bounds}));
        let receipt = renderer.draw_managed_scene3d(
            &mut scene,
            Scene3dFrame {
                camera: request,
                bounds,
                clip: [0, 0, 1920, 1080],
                changes: changes.take().unwrap_or_default(),
                active: &[1],
                labels: &[],
            },
            &mut service,
            None,
        )?;
        std::fs::write(
            root.join(format!("gx-view{index}.rgba")),
            renderer.readback()?.rgba,
        )?;
        println!("view {index}: {receipt:?}");
    }
    std::fs::write(root.join("cameras.json"), serde_json::to_vec(&cameras)?)?;
    std::fs::write(
        root.join("gx-adapter.txt"),
        format!("{:?}", renderer.info()),
    )?;
    Ok(())
}
