//! Render and time a native mixed 3D frame; save a portable RGB image.
use matplotlib_gx_core::{
    render::{
        Antialiasing, Mesh3dVertex, OffscreenRenderer, RendererConfig, Scatter3dPoint,
        primitives::stroke::{LineAppearance, projected3d::Stroke3dStyle},
    },
    solve::camera3d::{Camera3dRequest, Projection3d},
};
use std::{
    io::Write,
    time::{Duration, Instant},
};

fn wave(x: f64, y: f64) -> f64 {
    0.30 * (12. * x.hypot(y)).cos() * (-0.8 * x.hypot(y)).exp()
}

#[cfg(feature = "gpu-text")]
#[allow(dead_code)]
#[path = "../../../tests/fixtures/gx-t1-text/manifest.rs"]
mod manifest;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut gx = OffscreenRenderer::new(RendererConfig {
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::new(960, 720, [13, 20, 34, 255])
    })?;
    let n = 129u32;
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for j in 0..n {
        for i in 0..n {
            let x = 2. * f64::from(i) / f64::from(n - 1) - 1.;
            let y = 2. * f64::from(j) / f64::from(n - 1) - 1.;
            let z = wave(x, y);
            let t = (z + 0.3) as f32 / 0.6;
            vertices.push(Mesh3dVertex {
                xyz: [x, y, z],
                rgb: [0.10 + t * 0.63, 0.33 + t * 0.5, 0.80 + t * 0.12],
            });
            if i + 1 < n && j + 1 < n {
                let a = j * n + i;
                indices.extend([a, a + 1, a + n, a + n, a + 1, a + n + 1]);
            }
        }
    }
    gx.set_mesh3d(&vertices, &indices)?;
    let slice: Vec<_> = (0..n)
        .map(|i| {
            let x = 2. * f64::from(i) / f64::from(n - 1) - 1.;
            [x, 0., wave(x, 0.) + 0.025]
        })
        .collect();
    gx.set_line3d(
        &slice,
        Stroke3dStyle {
            width_px: 3.,
            rgb_srgb: [1., 0.77, 0.26],
            appearance: LineAppearance::default(),
            projected_bounds: [[-0.125, 0.125]; 2],
        },
    )?;
    let points: Vec<_> = slice
        .iter()
        .step_by(8)
        .map(|&xyz| Scatter3dPoint {
            xyz,
            rgba: [1., 0.95, 0.77, 1.],
        })
        .collect();
    gx.set_scatter3d(&points, 6.)?;
    let camera = Camera3dRequest {
        limits: [[-1.2, 1.2], [-1.2, 1.2], [-0.6, 0.6]],
        box_aspect: [4., 4., 2.],
        zoom: 1.,
        elev_deg: 36.,
        azim_deg: -56.,
        roll_deg: 0.,
        distance: 10.,
        projection: Projection3d::Orthographic,
    };
    gx.set_axes3d(camera.limits, 5, [0.65, 0.74, 0.88])?;
    #[cfg(feature = "gpu-text")]
    let (mut service, titles) = {
        use matplotlib_gx_core::text::{TextLimits, TextService, TextStyle, TextWrap};
        gx.init_text()?;
        let mut service = TextService::new(&manifest::latin_only(), TextLimits::default())?;
        let style = TextStyle {
            font_size_pt: 15.,
            dpi: 96.,
            weight: 400,
            italic: false,
            wrap: TextWrap::None,
        };
        let titles = [
            service.measure_handle("X", style.clone())?.0,
            service.measure_handle("Y", style.clone())?.0,
            service.measure_handle("Z", style)?.0,
        ];
        (service, titles)
    };
    #[allow(unused_mut)]
    let mut draw = |gx: &mut OffscreenRenderer, view| {
        #[cfg(feature = "gpu-text")]
        return gx.draw_scene3d_with_labels(view, &mut service, &titles, [217, 231, 250, 255]);
        #[cfg(not(feature = "gpu-text"))]
        gx.draw_scene3d(view)
    };
    let wait = Duration::from_secs(10);
    let mut elapsed = Vec::new();
    for i in 0..132 {
        let start = Instant::now();
        let receipt = draw(
            &mut gx,
            Camera3dRequest {
                azim_deg: camera.azim_deg + f64::from(i) * 1.25,
                ..camera
            },
        )?;
        gx.wait_for_last_draw(wait)?;
        assert_eq!(receipt.geometry_upload_bytes, 0);
        if i >= 12 {
            elapsed.push(start.elapsed().as_secs_f64());
        }
    }
    let fps = elapsed.len() as f64 / elapsed.iter().sum::<f64>();
    elapsed.sort_unstable_by(f64::total_cmp);
    println!(
        "{} triangles, {} line vertices, {} circles; 960x720 MSAA4: {fps:.1} completed FPS, p95 {:.2} ms (offscreen, one frame in flight)",
        indices.len() / 3,
        slice.len(),
        points.len(),
        elapsed[113] * 1000.
    );
    draw(&mut gx, camera)?;
    let image = gx.readback()?;
    let out = std::env::args_os()
        .nth(1)
        .ok_or("pass an output .ppm path")?;
    let mut file = std::io::BufWriter::new(std::fs::File::create(out)?);
    write!(file, "P6\n{} {}\n255\n", image.width, image.height)?;
    for px in image.rgba.chunks_exact(4) {
        file.write_all(&px[..3])?;
    }
    file.flush()?;
    Ok(())
}
