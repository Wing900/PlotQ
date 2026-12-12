//! Offscreen driver for the local wave-lab scene. Never starts its window.
use super::{Model, paint, setup};
use plotq::*;
use std::{path::Path, time::Instant};

pub fn run(directory: &str, scene: &str, mode: &str) -> Result<(), AppError> {
    let size = if scene == "dot" {
        [1280, 720]
    } else {
        [1280, 800]
    };
    let background = if scene == "dot" {
        Color::WHITE
    } else {
        Color([253, 253, 250, 255])
    };
    let (mut canvas, mut state) = App::new("export", size[0], size[1])
        .background(background)
        .offscreen(|ctx| {
            if scene == "dot" {
                Ok((
                    Some(ctx.add_scatter(
                        [[1., 0.]],
                        ScatterStyle::new().size(12.).color(Color::RED),
                    )?),
                    None,
                ))
            } else {
                Ok((None, Some(setup(ctx, Model::default())?)))
            }
        })?;
    let file = Path::new(directory).join("video.mp4");
    let slots = match mode {
        "two" => 2,
        "three" => 3,
        _ => return Err(AppError::new("unknown mode")),
    };
    let mut writer = VideoWriter::new(
        file,
        VideoOptions {
            size,
            slots,
            ..Default::default()
        },
    )?;
    let mut capture = std::time::Duration::ZERO;
    for frame in 0..600 {
        let t = f64::from(frame) / 60.;
        canvas.update(1. / 60., |ctx| {
            if let Some(s) = state.1.as_mut() {
                s.model.time = t;
                paint(ctx, &s.model, &s.drawing, 0)
            } else {
                ctx.set_scatter(state.0.unwrap(), &[[t.cos(), t.sin()]])
            }
        })?;
        canvas.render()?;
        let start = Instant::now();
        writer.capture(&canvas)?;
        capture += start.elapsed();
    }
    let start = Instant::now();
    let summary = writer.finish()?;
    let finish = start.elapsed();
    assert_eq!(summary.frames, 600);
    std::fs::write(
        Path::new(directory).join("times.txt"),
        format!("{} {}", capture.as_secs_f64(), finish.as_secs_f64()),
    )
    .map_err(|e| AppError::new(e.to_string()))
}
