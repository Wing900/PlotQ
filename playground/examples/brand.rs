//! PlotQ README artwork. Render one 2x frame with PlotQ, then extract it as PNG.
//! Run from the repository root with the commands in docs/plotq-video.md.
use plotq::*;
use std::f64::consts::TAU;

const INK: Color = Color([33, 35, 49, 255]);
const SIZE: [u32; 2] = [3200, 960];

fn stroke(width: f64, color: Color) -> LineStyle {
    LineStyle::new()
        .color(color)
        .width(width * 2.)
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
    let ring: Vec<_> = (0..=128)
        .map(|i| {
            let t = TAU * i as f64 / 128.;
            [359. + 46. * t.cos(), 254. + 47. * t.sin()]
        })
        .collect();
    ctx.add_line(ring, pen)?;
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

    // PlotCat apps/web/assets/empty-canvas.svg. Keep both original cubic paths.
    let cat = |x: f64, y: f64| [432. + 1.22 * x, 386. - 1.22 * y];
    let curve = |a, b, c, d, e, f| CubicTo {
        control1: cat(a, b),
        control2: cat(c, d),
        to: cat(e, f),
    };
    let outline = stroke(7.2, INK);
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
    ctx.add_text(
        "Fast. Interactive. Beautiful.",
        [129., 119.],
        TextStyle {
            size: 75.,
            color: Color([74, 77, 98, 255]),
        },
    )?;
    Ok(())
}

// A closed family of tilted ellipses. Its center combines the first two harmonics.
fn orbits(ctx: &mut InitCtx) -> Result<(), AppError> {
    let palette = [
        [53., 169., 162.],
        [64., 130., 208.],
        [129., 95., 209.],
        [218., 96., 151.],
        [244., 149., 90.],
        [53., 169., 162.],
    ];
    const N: usize = 128;
    for i in 0..N {
        let t = TAU * i as f64 / N as f64;
        let phase = i as f64 / N as f64 * 5.;
        let k = phase as usize;
        let [r, g, b] = std::array::from_fn(|j| {
            (palette[k][j] + phase.fract() * (palette[k + 1][j] - palette[k][j])) as u8
        });
        let pts: Vec<_> = (0..=192)
            .map(|j| {
                let u = TAU * j as f64 / 192.;
                let x = 235. * t.cos() + 103. * u.cos() + 28. * (u + t).cos();
                let y = 80. * (2. * t).sin() + 40. * t.sin() + 70. * (u + 1.1 * t.sin()).sin();
                [1120. + x, 212. + y + 0.13 * x]
            })
            .collect();
        ctx.add_line(pts, stroke(1.55, Color([r, g, b, 186])))?;
    }
    Ok(())
}

fn main() -> Result<(), AppError> {
    let (mut canvas, ()) = App::new("PlotQ", SIZE[0], SIZE[1])
        .background(Color([255, 252, 246, 255]))
        .view_world([800., 240.], 480.)
        .offscreen(|ctx| {
            wordmark(ctx)?;
            orbits(ctx)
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
