//! Offscreen GPU line caller for the first 2D subset.
//!
//! This is an experiment entry point, not a product algorithm. It draws two
//! lines in one frame (one NaN-broken miter line and one bevel line), reads the
//! resolved target back, and writes a PNG. Running it requires explicit user
//! authorization for GPU rendering.

use std::error::Error;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;

use matplotlib_gx_core::model::{Line2D, LineData, LineId, LineStyle};
use matplotlib_gx_core::render::primitives::stroke::{LineAppearance, LineCap, LineJoin, LineView};
use matplotlib_gx_core::render::{
    Antialiasing, LineRenderRequest, OffscreenRenderer, RendererConfig,
};
use tiny_skia::{IntSize, Pixmap};

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = std::env::args_os().skip(1);
    let output = PathBuf::from(
        arguments
            .next()
            .ok_or("usage: gx-gpu-line <new-png-path>")?,
    );
    if arguments.next().is_some() {
        return Err("unexpected extra arguments".into());
    }

    let mut renderer = OffscreenRenderer::new(RendererConfig {
        width: WIDTH,
        height: HEIGHT,
        background_srgb8: [255, 255, 255, 255],
        antialiasing: Antialiasing::Msaa4,
        ..RendererConfig::default()
    })?;
    let view = LineView::from_ranges(
        [0.0, 10.0],
        [0.0, 10.0],
        [f64::from(WIDTH), f64::from(HEIGHT)],
        100.0,
    )?;
    let base = LineAppearance {
        cap: LineCap::Butt,
        join: LineJoin::Miter,
        miter_limit: 4.0,
    };
    let line1 = Line2D::new(
        LineId::new(1),
        LineData::from_points(vec![
            [0.5, 2.0],
            [3.0, 7.0],
            [5.0, 3.0],
            [f64::NAN, f64::NAN],
            [6.0, 8.0],
            [9.0, 4.0],
        ]),
        LineStyle {
            color: [0.0, 0.0, 0.0, 1.0],
            width_points: 4.0,
            visible: true,
        },
    )?;
    let line2 = Line2D::new(
        LineId::new(2),
        LineData::from_points(vec![[1.0, 1.0], [5.0, 1.0], [9.0, 5.0]]),
        LineStyle {
            color: [0.8, 0.1, 0.1, 1.0],
            width_points: 3.0,
            visible: true,
        },
    )?;

    renderer.draw_frame(&[
        LineRenderRequest {
            line: &line1,
            view,
            appearance: base,
            dash: None,
        },
        LineRenderRequest {
            line: &line2,
            view,
            appearance: LineAppearance {
                join: LineJoin::Bevel,
                ..base
            },
            dash: None,
        },
    ])?;
    let stats = renderer
        .last_line_stats()
        .ok_or("missing line frame stats")?;
    let image = renderer.readback()?;
    if image.width != WIDTH || image.height != HEIGHT {
        return Err("readback size differs from target".into());
    }
    let size = IntSize::from_wh(WIDTH, HEIGHT).ok_or("invalid image size")?;
    let pixmap = Pixmap::from_vec(image.rgba, size).ok_or("invalid RGBA image data")?;
    let png = pixmap.encode_png()?;
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&output)?;
    file.write_all(&png)?;
    println!("wrote {} stats={stats:?}", output.display());
    Ok(())
}
