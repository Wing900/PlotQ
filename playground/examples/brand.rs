//! PlotQ README artwork. Render one high-resolution frame with PlotQ, then extract it as PNG.
//! Run from the repository root with the commands in docs/plotq-video.md.
use plotq::*;

const HEIGHT: f64 = 328.;
const INK: Color = Color([33, 35, 49, 255]);
const SIZE: [u32; 2] = [3200, 960];

fn stroke(width: f64, color: Color) -> LineStyle {
    LineStyle::new()
        .color(color)
        .width(width * SIZE[1] as f64 / HEIGHT)
        .cap(LineCap::Round)
        .join(LineJoin::Round)
}

fn wordmark(ctx: &mut InitCtx) -> Result<(), AppError> {
    use PathCommand::{CubicTo, LineTo, MoveTo};
    let pen = stroke(21., INK);
    ctx.add_path(
        [
            MoveTo([138., 208.]),
            LineTo([138., 338.]),
            LineTo([190., 338.]),
            CubicTo {
                control1: [253., 338.],
                control2: [253., 256.],
                to: [190., 256.],
            },
            LineTo([138., 256.]),
        ],
        pen,
    )?;
    ctx.add_line([[273., 342.], [273., 208.]], pen)?;
    ctx.add_path(
        [
            MoveTo([359., 301.]),
            CubicTo {
                control1: [386., 301.],
                control2: [405., 282.],
                to: [405., 254.],
            },
            CubicTo {
                control1: [405., 226.],
                control2: [386., 207.],
                to: [359., 207.],
            },
            CubicTo {
                control1: [332., 207.],
                control2: [313., 226.],
                to: [313., 254.],
            },
            CubicTo {
                control1: [313., 282.],
                control2: [332., 301.],
                to: [359., 301.],
            },
        ],
        pen,
    )?;
    ctx.add_path(
        [
            MoveTo([450., 332.]),
            LineTo([450., 235.]),
            CubicTo {
                control1: [450., 209.],
                control2: [463., 204.],
                to: [483., 209.],
            },
        ],
        pen,
    )?;
    ctx.add_line([[429., 299.], [481., 299.]], pen)?;

    ctx.add_text(
        "Fast. Interactive. Beautiful.",
        [129., 127.],
        TextStyle {
            size: 136.,
            color: Color([74, 77, 98, 255]),
        },
    )?;
    Ok(())
}

// Offset each layer of the two cubic paths from PlotCat's empty-canvas.svg.
// At the middle layer the original silhouette is preserved exactly.
fn cat_q(ctx: &mut InitCtx) -> Result<(), AppError> {
    use PathCommand::{CubicTo, MoveTo};
    let palette = [
        [30., 158., 151.],
        [48., 114., 204.],
        [125., 82., 206.],
        [215., 75., 147.],
        [243., 137., 69.],
    ];
    const LAYERS: usize = 19;
    for i in 0..LAYERS {
        let t = i as f64 / (LAYERS - 1) as f64;
        let phase = t * (palette.len() - 1) as f64;
        let k = (phase as usize).min(palette.len() - 2);
        let [r, g, b] = std::array::from_fn(|j| {
            (palette[k][j] + (phase - k as f64) * (palette[k + 1][j] - palette[k][j])) as u8
        });
        let outline = stroke(0.87, Color([r, g, b, 218]));
        let u = 2. * t - 1.;
        let cat = |x: f64, y: f64| {
            let (x, y) = (x - 115., 90. - y);
            [
                600. + 1.34 * x + u * (0.21 * x - 0.14 * y) + 7. * u * u,
                282. + 1.34 * y + u * (0.18 * y + 0.15 * x) - 6. * u * u,
            ]
        };
        let curve = |a, b, c, d, e, f| CubicTo {
            control1: cat(a, b),
            control2: cat(c, d),
            to: cat(e, f),
        };

        ctx.add_path(
            [
                MoveTo(cat(118., 46.)),
                curve(113., 46., 108., 30., 104., 30.),
                curve(100., 30., 96., 44., 93., 49.),
                curve(69., 59., 60., 85., 66., 113.),
                curve(72., 139., 95., 150., 121., 150.),
                curve(147., 150., 168., 134., 164., 106.),
                curve(161., 84., 148., 70., 141., 59.),
                curve(139., 48., 138., 30., 134., 30.),
                curve(130., 30., 124., 46., 118., 46.),
            ],
            outline,
        )?;
        ctx.add_path(
            [
                MoveTo(cat(134., 127.)),
                curve(149., 144., 167., 149., 180., 139.),
            ],
            outline,
        )?;
    }
    Ok(())
}

fn main() -> Result<(), AppError> {
    let (mut canvas, ()) = App::new("PlotQ", SIZE[0], SIZE[1])
        .background(Color([255, 252, 246, 255]))
        .view_world([421., 247.], HEIGHT)
        .offscreen(|ctx| {
            wordmark(ctx)?;
            cat_q(ctx)
        })?;
    let path = std::env::args_os()
        .nth(1)
        .unwrap_or_else(|| "output/brand.mp4".into());
    let mut writer = VideoWriter::new(
        path,
        VideoOptions {
            size: SIZE,
            quantizer: 6,
            ..Default::default()
        },
    )?;
    canvas.render()?;
    writer.capture(&canvas)?;
    writer.finish()?;
    Ok(())
}
