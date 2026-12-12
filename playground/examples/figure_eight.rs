use plotq::*;
use std::f64::consts::TAU;

fn curve(t: f64) -> [f64; 2] {
    [t.cos(), 0.55 * (2.0 * t).sin()]
}

fn main() -> Result<(), AppError> {
    App::new("PlotQ", 800, 500).view_world([0., 0.], 1.6).run(
        |ctx| {
            let path: Vec<_> = (0..=360).map(|i| curve(TAU * i as f64 / 360.)).collect();
            ctx.add_line(path, LineStyle::new().width(3.).color(Color::BLUE))?;
            let dot =
                ctx.add_scatter([curve(0.)], ScatterStyle::new().size(16.).color(Color::RED))?;
            Ok((dot, 0_f64))
        },
        |(dot, time), ctx| {
            *time += f64::from(ctx.dt());
            ctx.set_scatter(*dot, &[curve(*time)])
        },
    )
}
