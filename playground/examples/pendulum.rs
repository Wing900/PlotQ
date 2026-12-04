//! Run with `cargo run --manifest-path playground/Cargo.toml --example pendulum --release`.
use plotq::*;

struct Pendulum {
    rod: Option<LineId>,
    bob: Option<ScatterId>,
    angle: f64,
    velocity: f64,
}

fn main() -> Result<(), AppError> {
    App::new("PlotQ Rust | drag/wheel | D: remove bob | C: clear", 1280, 720)
        .view_world([0., -1.], 4.)
        .run(
            |ctx| {
                let initial = [2. * 0.8_f64.sin(), -2. * 0.8_f64.cos()];
                let rod = ctx.add_line([[0., 0.], initial], LineStyle::new().width(2.))?;
                let bob =
                    ctx.add_scatter([initial], ScatterStyle::new().size(24.).color(Color::BLUE))?;
                Ok(Pendulum {
                    rod: Some(rod),
                    bob: Some(bob),
                    angle: 0.8,
                    velocity: 0.,
                })
            },
            |state, ctx| {
                if ctx.key_down(KeyCode::KeyC) {
                    ctx.clear()?;
                    state.rod = None;
                    state.bob = None;
                } else if ctx.key_down(KeyCode::KeyD) {
                    if let Some(bob) = state.bob.take() {
                        ctx.remove(bob)?;
                    }
                }
                // Fixed bounded substeps keep display stalls from destabilizing the simulation.
                let dt = f64::from(ctx.dt()).min(0.05) / 8.;
                for _ in 0..8 {
                    state.velocity -= (9.8 / 2.) * state.angle.sin() * dt;
                    state.angle += state.velocity * dt;
                }
                let point = [2. * state.angle.sin(), -2. * state.angle.cos()];
                if let Some(rod) = state.rod {
                    ctx.set_line(rod, &[[0., 0.], point])?;
                }
                if let Some(bob) = state.bob {
                    ctx.set_scatter(bob, &[point])?;
                }
                ctx.default_pan_zoom()?;
                Ok(())
            },
        )
}
