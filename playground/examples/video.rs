//! Explicit loop: `cargo run --manifest-path playground/Cargo.toml --features video --example video`.
use gx_app::*;

fn main() -> Result<(), AppError> {
    let size = [1280, 720];
    let (mut canvas, point) = App::new("orbit", size[0], size[1]).offscreen(|ctx| {
        ctx.add_scatter([[1., 0.]], ScatterStyle::new().size(12.).color(Color::RED))
    })?;
    let mut video = VideoWriter::new(
        "orbit.mp4",
        VideoOptions {
            size,
            ..Default::default()
        },
    )?;
    for frame in 0..600 {
        let t = f64::from(frame) / 60.;
        canvas.update(1. / 60., |ctx| {
            ctx.set_scatter(point, &[[t.cos(), t.sin()]])
        })?;
        canvas.render()?;
        video.capture(&canvas)?;
    }
    let result = video.finish()?;
    println!("{} frames at {} fps", result.frames, result.options.fps);
    Ok(())
}
