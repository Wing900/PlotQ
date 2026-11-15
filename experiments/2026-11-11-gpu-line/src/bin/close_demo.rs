//! Simple closed-path demonstration.
//!
//! Draws one closed path that mixes a straight edge, a cubic and a quadratic
//! through the product `OffscreenRenderer`. The closing segment runs from the
//! last vertex back to the subpath start and meets it with the configured join,
//! so the seam has no cap. The generated point count, run count and limit
//! status reported by the GPU are printed so the topology can be checked
//! without reading pixels.

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use matplotlib_gx_core::model::{LineStyle, Path2D, PathCommand, PathData, PathId};
use matplotlib_gx_core::render::primitives::stroke::{
    CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineJoin, LineView,
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};
use tiny_skia::{IntSize, Pixmap};

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;

fn main() -> Result<(), Box<dyn Error>> {
    let output = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("usage: gx-close-demo <output-directory>")?,
    );
    fs::create_dir_all(&output)?;

    let commands = vec![
        PathCommand::MoveTo([1.5, 2.0]),
        PathCommand::LineTo([8.0, 2.5]),
        PathCommand::CubicTo {
            control1: [9.5, 5.0],
            control2: [8.5, 8.5],
            to: [6.0, 8.0],
        },
        PathCommand::QuadTo {
            control: [3.0, 9.5],
            to: [2.0, 6.0],
        },
        PathCommand::ClosePath,
    ];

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
    let path = Path2D::new(
        PathId::new(1),
        PathData::new(commands)?,
        LineStyle {
            color: [0.05, 0.15, 0.55, 1.0],
            width_points: 4.0,
            visible: true,
        },
    )?;
    renderer.draw_path(CurveRenderRequest {
        path: &path,
        view,
        appearance: LineAppearance {
            join: LineJoin::Round,
            miter_limit: 4.0,
            ..LineAppearance::default()
        },
        tolerance: CurveTolerance::default(),
        limits: CurveLimits::default(),
        dash: None,
    })?;
    renderer.wait_for_last_draw(std::time::Duration::from_secs(30))?;
    let status = renderer
        .read_path_status(path.id())?
        .ok_or("no resident state for the closed path")?;
    if !status.is_clean() {
        return Err(format!(
            "the closed path exceeded an expansion limit: bits={} points={}",
            status.bits, status.points
        )
        .into());
    }
    let stats = renderer
        .last_line_stats()
        .ok_or("missing frame stats for the closed path")?;
    let image = renderer.readback()?;
    let size = IntSize::from_wh(WIDTH, HEIGHT).ok_or("invalid image size")?;
    let pixmap = Pixmap::from_vec(image.rgba, size).ok_or("invalid RGBA image data")?;
    let file = output.join("closed-path.png");
    let mut handle = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)?;
    handle.write_all(&pixmap.encode_png()?)?;
    println!(
        "wrote {} commands={} points={} capacity={} runs={} expansions={} status={}",
        file.display(),
        stats.curve_command_count,
        status.points,
        stats.curve_point_capacity,
        stats.curve_run_count,
        stats.curve_expansions,
        status.bits
    );
    Ok(())
}
