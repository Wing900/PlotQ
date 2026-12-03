//! Run with `cargo run -p gx-app --example pendulum --release`.
use gx_app::*;

struct Pendulum {
    rod: LineId,
    bob: ScatterId,
    angle: f64,
    velocity: f64,
}

fn main() -> Result<(), AppError> {
    App::new("GX Rust — Pendulum | drag: pan, wheel: zoom", 1280, 720)
        .view_world([0., -1.], 4.)
        .run(
            |ctx| {
                let rod = ctx.add_line(LineStyle::new().width(2.), 1, Space::World)?;
                let bob = ctx.add_scatter(
                    ScatterStyle::new()
                        .size(24.)
                        .color(Color::rgba(50, 110, 210, 255)),
                    2,
                    Space::World,
                )?;
                Ok(Pendulum {
                    rod,
                    bob,
                    angle: 0.8,
                    velocity: 0.,
                })
            },
            |state, ctx| {
                // Fixed bounded substeps keep display stalls from destabilizing the simulation.
                let dt = f64::from(ctx.dt()).min(0.05) / 8.;
                for _ in 0..8 {
                    state.velocity -= (9.8 / 2.) * state.angle.sin() * dt;
                    state.angle += state.velocity * dt;
                }
                let point = [2. * state.angle.sin(), -2. * state.angle.cos()];
                ctx.set_line(state.rod, &[[0., 0.], point])?;
                ctx.set_scatter(state.bob, &[point])?;
                ctx.default_pan_zoom()?;
                Ok(())
            },
        )
}
