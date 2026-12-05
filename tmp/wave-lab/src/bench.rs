//! Measurements of the two actual demo scenes, with no window or simulation loop owner.
use super::{Model, State, paint, setup};
use plotq::*;
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
    time::{Duration, Instant},
};

enum Scene {
    Waves(State),
    Dot(ScatterId),
}

pub fn run(directory: &str, scene: &str, mode: &str) -> Result<(), AppError> {
    if !["plain", "timed", "spin", "gpu", "gpu-spin"].contains(&mode) {
        return Err(AppError::new("unknown capture probe"));
    }
    let timed = mode != "plain";
    let gpu = mode.starts_with("gpu");
    let spin = mode.contains("spin");
    let started = Instant::now();
    let directory = Path::new(directory);
    std::fs::create_dir_all(directory).map_err(|e| AppError::new(e.to_string()))?;
    let size = if scene == "dot" {
        [1280, 720]
    } else {
        [1280, 800]
    };
    let background = if scene == "dot" {
        Color::WHITE
    } else {
        Color::rgba(253, 253, 250, 255)
    };
    let init_start = Instant::now();
    let (mut canvas, mut state) = App::new("", size[0], size[1])
        .background(background)
        .offscreen(|ctx| {
            if scene == "dot" {
                ctx.add_scatter([[1., 0.]], ScatterStyle::new().size(12.).color(Color::RED))
                    .map(Scene::Dot)
            } else {
                setup(ctx, Model::default()).map(Scene::Waves)
            }
        })?;
    let canvas_init = init_start.elapsed();
    let encode_init_start = Instant::now();
    let mut video = VideoWriter::new(
        directory.join("video.mp4"),
        VideoOptions {
            size,
            ..Default::default()
        },
    )?;
    let encoder_init = encode_init_start.elapsed();
    let csv =
        File::create(directory.join("frames.csv")).map_err(|e| AppError::new(e.to_string()))?;
    let mut csv = BufWriter::new(csv);
    writeln!(csv, "frame,update_ns,render_submit_ns,capture_ns,readback_wait_ns,conversion_ns,encoding_ns,packetize_write_ns,total_ns,rb_prepare_ns,rb_block_ns,rb_copy_ns,gpu_frame_ns,gpu_copy_ns,draw_completion_wait_ns,draw_cpu_submit_ns,draw_query_ns,copy_query_ns,gpu_valid").map_err(|e| AppError::new(e.to_string()))?;
    let frame_loop = Instant::now();
    for frame in 0..600 {
        let frame_start = Instant::now();
        let time = f64::from(frame) / 60.;
        canvas.update(1. / 60., |ctx| match &mut state {
            Scene::Waves(s) => {
                s.model.time = time;
                paint(ctx, &s.model, &s.drawing, 0)
            }
            Scene::Dot(point) => ctx.set_scatter(*point, &[[time.cos(), time.sin()]]),
        })?;
        let update = frame_start.elapsed();
        let submit_start = Instant::now();
        let render_profile = if gpu {
            Some(canvas.render_profiled()?)
        } else {
            canvas.render()?;
            None
        };
        let submit = submit_start.elapsed();
        let capture_start = Instant::now();
        let phases = if gpu || spin {
            video.capture_profiled(
                &mut canvas,
                VideoCaptureProbe {
                    spin_wait: spin,
                    gpu_timestamps: gpu,
                },
            )?
        } else if timed {
            video.capture_timed(&canvas)?
        } else {
            video.capture(&canvas)?;
            VideoCaptureTiming::default()
        };
        let capture = capture_start.elapsed();
        let total = frame_start.elapsed();
        write!(
            csv,
            "{frame},{},{},{},{},{},{},{},{}",
            update.as_nanos(),
            submit.as_nanos(),
            capture.as_nanos(),
            phases.readback_wait.as_nanos(),
            phases.conversion.as_nanos(),
            phases.encoding.as_nanos(),
            phases.packetize_write.as_nanos(),
            total.as_nanos()
        )
        .map_err(|e| AppError::new(e.to_string()))?;
        let rb = phases.readback_profile;
        let zero = Duration::ZERO;
        writeln!(
            csv,
            ",{},{},{},{},{},{},{},{},{},{}",
            rb.cpu.prepare.as_nanos(),
            rb.cpu.wait.as_nanos(),
            rb.cpu.copy.as_nanos(),
            rb.gpu.map_or(zero, |t| t.draw).as_nanos(),
            rb.gpu.map_or(zero, |t| t.copy).as_nanos(),
            render_profile
                .map_or(zero, |t| t.completion_wait)
                .as_nanos(),
            render_profile.map_or(zero, |t| t.cpu_submit).as_nanos(),
            render_profile.map_or(zero, |t| t.timestamp_read).as_nanos(),
            rb.timestamp_read.as_nanos(),
            u8::from(rb.gpu.is_some()),
        )
        .map_err(|e| AppError::new(e.to_string()))?;
    }
    let frame_loop = frame_loop.elapsed();
    let finish_start = Instant::now();
    let summary = video.finish()?;
    let finish = finish_start.elapsed();
    csv.flush().map_err(|e| AppError::new(e.to_string()))?;
    let total = started.elapsed();
    let metadata = format!(
        "{{\"scene\":\"{scene}\",\"mode\":\"{mode}\",\"timed\":{timed},\"size\":[{},{}],\"frames\":{},\"fps\":60,\"canvas_init_ns\":{},\"encoder_init_ns\":{},\"frame_loop_ns\":{},\"finish_ns\":{},\"total_ns\":{}}}",
        size[0],
        size[1],
        summary.frames,
        canvas_init.as_nanos(),
        encoder_init.as_nanos(),
        frame_loop.as_nanos(),
        finish.as_nanos(),
        total.as_nanos()
    );
    std::fs::write(directory.join("run.json"), metadata)
        .map_err(|e| AppError::new(e.to_string()))?;
    Ok(())
}
