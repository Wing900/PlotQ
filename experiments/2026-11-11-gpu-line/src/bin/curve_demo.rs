//! Simple GPU curve demonstration.
//!
//! Draws one quadratic path, one cubic path with an inflection, one mixed
//! line/curve path and one two-subpath path through the product
//! `OffscreenRenderer`. Each case is rendered into its own frame, read back and
//! written as a PNG. The generated point count and the limit status reported by
//! the GPU are printed so the expansion can be checked without reading pixels.

use std::error::Error;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::PathBuf;

use matplotlib_gx_core::model::{LineStyle, Path2D, PathCommand, PathData, PathId};
use matplotlib_gx_core::render::primitives::stroke::{
    CurveLimits, CurveRenderRequest, CurveTolerance, LineAppearance, LineCap, LineJoin, LineView,
};
use matplotlib_gx_core::render::{Antialiasing, OffscreenRenderer, RendererConfig};
use tiny_skia::{IntSize, Pixmap};

const WIDTH: u32 = 800;
const HEIGHT: u32 = 600;

struct Case {
    name: &'static str,
    commands: Vec<PathCommand>,
    appearance: LineAppearance,
}

fn main() -> Result<(), Box<dyn Error>> {
    let output = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .ok_or("usage: gx-curve-demo <output-directory>")?,
    );
    fs::create_dir_all(&output)?;
    let cases = [
        Case {
            name: "quadratic",
            commands: vec![
                PathCommand::MoveTo([1.0, 1.0]),
                PathCommand::QuadTo {
                    control: [5.0, 9.0],
                    to: [9.0, 1.0],
                },
            ],
            appearance: LineAppearance::default(),
        },
        Case {
            name: "cubic-inflection",
            commands: vec![
                PathCommand::MoveTo([1.0, 4.0]),
                PathCommand::CubicTo {
                    control1: [3.0, 10.0],
                    control2: [7.0, -2.0],
                    to: [9.0, 4.0],
                },
            ],
            appearance: LineAppearance::default(),
        },
        Case {
            name: "mixed-line-curve",
            commands: vec![
                PathCommand::MoveTo([1.0, 5.0]),
                PathCommand::LineTo([3.0, 5.0]),
                PathCommand::QuadTo {
                    control: [5.0, 9.0],
                    to: [7.0, 5.0],
                },
                PathCommand::CubicTo {
                    control1: [7.6, 1.0],
                    control2: [8.6, 9.0],
                    to: [9.0, 5.0],
                },
            ],
            appearance: LineAppearance::default(),
        },
        Case {
            name: "two-subpaths-round",
            commands: vec![
                PathCommand::MoveTo([1.0, 2.0]),
                PathCommand::CubicTo {
                    control1: [3.0, 8.0],
                    control2: [5.0, 8.0],
                    to: [6.0, 2.0],
                },
                PathCommand::MoveTo([6.5, 5.0]),
                PathCommand::QuadTo {
                    control: [7.5, 9.0],
                    to: [9.0, 5.0],
                },
            ],
            appearance: LineAppearance {
                cap: LineCap::Round,
                join: LineJoin::Round,
                miter_limit: 4.0,
            },
        },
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
    let size = IntSize::from_wh(WIDTH, HEIGHT).ok_or("invalid image size")?;

    for (index, case) in cases.iter().enumerate() {
        let path = Path2D::new(
            PathId::new(index as u64 + 1),
            PathData::new(case.commands.clone())?,
            LineStyle {
                color: [0.05, 0.15, 0.55, 1.0],
                width_points: 3.0,
                visible: true,
            },
        )?;
        renderer.draw_path(CurveRenderRequest {
            path: &path,
            view,
            appearance: case.appearance,
            tolerance: CurveTolerance::default(),
            limits: CurveLimits::default(),
            dash: None,
        })?;
        renderer.wait_for_last_draw(std::time::Duration::from_secs(30))?;
        let status = renderer
            .read_path_status(path.id())?
            .ok_or_else(|| format!("no resident state for {}", case.name))?;
        if !status.is_clean() {
            return Err(format!(
                "{} exceeded an expansion limit: bits={} points={}",
                case.name, status.bits, status.points
            )
            .into());
        }
        let stats = renderer
            .last_line_stats()
            .ok_or("missing frame stats for the curve frame")?;
        let image = renderer.readback()?;
        let pixmap = Pixmap::from_vec(image.rgba, size).ok_or("invalid RGBA image data")?;
        let png = pixmap.encode_png()?;
        let file = output.join(format!("{}-{}.png", index + 1, case.name));
        let mut handle = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&file)?;
        handle.write_all(&png)?;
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
    }
    Ok(())
}
