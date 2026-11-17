//! Release benchmark for the image primitive. Cold creation, hot prepare and
//! completed frames have separate endpoints. This program is never invoked by
//! compile checks.
use matplotlib_gx_core::render::primitives::image::{
    ImageData, ImageDraw, ImageHandle, ImageScene, ImageStyle, InterpMode, LutSpec, Origin,
    TexelRect,
};
use matplotlib_gx_core::render::{OffscreenRenderer, RendererConfig, SceneFrame, SceneItem};
use matplotlib_gx_core::solve::LinearTransform;
use std::io::Write;
use std::time::{Duration, Instant};

fn percentile(values: &[u128], p: f64) -> u128 {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

fn ramp_lut(bins: u32) -> LutSpec {
    let mut data = Vec::with_capacity((bins as usize + 3) * 4);
    for i in 0..bins {
        let v = ((i * 255) / (bins - 1).max(1)) as u8;
        data.extend_from_slice(&[v, 0, 255 - v, 255]);
    }
    data.extend_from_slice(&[10, 20, 30, 40]);
    data.extend_from_slice(&[50, 60, 70, 80]);
    data.extend_from_slice(&[200, 210, 220, 0]);
    LutSpec::from_packed(bins, data).unwrap_or_else(|| panic!("ramp lut"))
}

fn style(origin: Origin) -> ImageStyle {
    ImageStyle {
        vmin: 0.0,
        vmax: 1.0,
        clip: false,
        interp: InterpMode::Nearest,
        origin,
        lut: ramp_lut(8),
    }
}

fn field(rows: u32, cols: u32, seed: u64) -> Vec<f32> {
    const MASK: u64 = u64::MAX;
    let mut state = seed | 1;
    let mut values = Vec::with_capacity((rows * cols) as usize);
    for r in 0..rows {
        for c in 0..cols {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407)
                & MASK;
            let u = (state >> 33) as f64 / ((1u64 << 31) - 1) as f64;
            let v =
                c as f64 / (cols.max(2) - 1) as f64 * 0.75 + r as f64 / (rows.max(2) - 1) as f64;
            values.push((u * 0.25 + v * 0.75).clamp(0.0, 1.2) as f32);
        }
    }
    values
}

/// Replace a fraction of the field with a different payload, so a partial
/// update has something to upload.
fn perturb(values: &mut [f32], fraction: f64, salt: f32) {
    let stride = ((1.0 / fraction.max(1e-6)) as usize).max(1);
    for (i, v) in values.iter_mut().enumerate() {
        if i % stride == 0 {
            *v = (*v + salt).fract().abs();
        }
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let value = |flag: &str| {
        args.iter()
            .position(|v| v == flag)
            .and_then(|i| args.get(i + 1))
    };
    let side: u32 = value("--side").map_or(Ok(256), |v| v.parse())?;
    let frames: usize = value("--frames").map_or(Ok(30), |v| v.parse())?;
    let rounds: usize = value("--rounds").map_or(Ok(5), |v| v.parse())?;
    if !(16..=4096).contains(&side) || !(1..=1000).contains(&frames) || !(1..=20).contains(&rounds)
    {
        return Err("side must be 16..4096; frames 1..1000; rounds 1..20".into());
    }
    let output = value("--output")
        .map_or("output/image-integration/bench/image.json", String::as_str)
        .to_string();

    let lock_path = std::path::PathBuf::from("tmp/primitive-spikes/gpu.lock");
    let deadline = Instant::now() + Duration::from_secs(1200);
    let mut notified = false;
    let mut lock = loop {
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&lock_path)
        {
            Ok(file) => break file,
            Err(error)
                if error.kind() == std::io::ErrorKind::AlreadyExists
                    && Instant::now() < deadline =>
            {
                if !notified {
                    eprintln!("waiting for shared GPU lock; no owner is interrupted");
                    notified = true;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
            Err(error) => return Err(error.into()),
        }
    };
    writeln!(
        lock,
        "task=image-bench pid={} utc_unix={}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_secs()
    )?;
    lock.flush()?;
    let _gpu_lock = GpuLock {
        path: lock_path,
        file: Some(lock),
    };

    let start = Instant::now();
    let mut renderer = OffscreenRenderer::new(RendererConfig::new(side, side, [255; 4]))?;
    let device_ns = start.elapsed().as_nanos();
    eprintln!("renderer identity: {:?}", renderer.info());
    let transform = LinearTransform::new(
        [0.0, side as f64],
        [0.0, side as f64],
        [side as f64, side as f64],
    )?;

    let mut scene = ImageScene::new();
    let payload = field(side, side, 7);
    let id = scene.insert(
        (side, side),
        ImageData::Scalar(payload.clone()),
        style(Origin::Upper),
    )?;
    let handles = [id];
    let draws = [ImageDraw::new([0.0, side as f64, 0.0, side as f64])];
    let order = [SceneItem::Image(0)];

    let start = Instant::now();
    let cold = renderer.draw_scene_depth(frame_of(&scene, &handles, &draws, &order, transform))?;
    let cold_cpu_ns = start.elapsed().as_nanos();
    renderer.wait_for_last_draw(Duration::from_secs(60))?;
    let cold_complete_ns = start.elapsed().as_nanos();
    let cold_prepare_ns = cold.cpu.prepare.as_nanos();

    for _ in 0..20 {
        renderer.draw_scene_depth(frame_of(&scene, &handles, &draws, &order, transform))?;
        renderer.wait_for_last_draw(Duration::from_secs(60))?;
    }

    // Each workload states what it actually exercises. `data_region_*` builds
    // only the payload the region needs and calls `update_region`, so the
    // upload is a true partial update. `data_full_replace` calls `set_data`,
    // which records a full-image rect by contract. `zoom` changes the view
    // extent, so the image is resampled rather than merely translated.
    let workloads = [
        ("static", 0.0f64),
        ("zoom", 0.0),
        ("lut_norm", 0.0),
        ("data_region_1pct", 0.01),
        ("data_region_10pct", 0.10),
        ("data_full_replace", 1.0),
    ];
    let mut rows = Vec::new();
    for (workload, fraction) in workloads {
        let mut cpu = Vec::with_capacity(frames * rounds);
        let mut complete = Vec::with_capacity(frames * rounds);
        let mut pack = Vec::with_capacity(frames * rounds);
        let mut max_matrix = 0;
        let mut max_parameters = 0;
        let mut max_draws = 0;
        let mut max_uploads = 0;
        let mut max_staged = 0;
        let mut region_area = 0u64;
        for frame in 0..frames * rounds {
            // A zoom keeps the data window centred and shrinks it, so the
            // sampler has to pick different texels every frame.
            let view = if workload == "zoom" {
                let step = (frame % 20) as f64;
                let inset = 4.0 + step * 2.0;
                LinearTransform::new(
                    [inset, side as f64 - inset],
                    [inset, side as f64 - inset],
                    [side as f64, side as f64],
                )?
            } else {
                transform
            };
            let start = Instant::now();
            match workload {
                "lut_norm" => {
                    scene.set_style(
                        id,
                        ImageStyle {
                            vmin: if frame % 2 == 0 { 0.0 } else { 0.1 },
                            vmax: if frame % 2 == 0 { 1.0 } else { 0.9 },
                            ..style(Origin::Upper)
                        },
                    )?;
                }
                "data_region_1pct" | "data_region_10pct" => {
                    // A square region whose area is the requested fraction of
                    // the image. Only that region's payload is built, so the
                    // benchmark measures the partial path rather than a
                    // full-array clone.
                    let target = (side as f64 * side as f64 * fraction) as u64;
                    let edge = ((target as f64).sqrt().ceil() as u32).max(1).min(side);
                    let x0 = (frame as u32 * 7) % (side - edge + 1);
                    let y0 = (frame as u32 * 11) % (side - edge + 1);
                    let region = TexelRect {
                        x0,
                        y0,
                        x1: x0 + edge,
                        y1: y0 + edge,
                    };
                    let mut values = Vec::with_capacity((edge * edge) as usize);
                    for i in 0..(edge * edge) {
                        values.push(((i as f32 * 0.017 + frame as f32 * 0.013).fract()).abs());
                    }
                    scene.update_region(id, region, ImageData::Scalar(values))?;
                    region_area = u64::from(edge) * u64::from(edge);
                }
                "data_full_replace" => {
                    let mut next = payload.clone();
                    perturb(&mut next, fraction, 0.013 * (frame as f32 + 1.0));
                    scene.set_data(id, (side, side), ImageData::Scalar(next))?;
                    region_area = u64::from(side) * u64::from(side);
                }
                _ => {}
            }
            let report =
                renderer.draw_scene_depth(frame_of(&scene, &handles, &draws, &order, view))?;
            cpu.push(start.elapsed().as_nanos());
            pack.push(report.cpu.prepare.as_nanos());
            renderer.wait_for_last_draw(Duration::from_secs(60))?;
            complete.push(start.elapsed().as_nanos());
            max_matrix = max_matrix.max(report.image.matrix_bytes);
            max_parameters = max_parameters.max(report.image.params_bytes);
            max_draws = max_draws.max(report.image.draws);
            max_uploads = max_uploads.max(report.image.texture_ops);
            max_staged = max_staged.max(report.image.staged_texture_bytes);
        }
        rows.push(format!(
            "\"{workload}\":{{\"cpu_p50_ns\":{},\"cpu_p95_ns\":{},\"prepare_p50_ns\":{},\"prepare_p95_ns\":{},\"completion_p50_ns\":{},\"completion_p95_ns\":{},\"max_matrix_bytes\":{max_matrix},\"max_parameter_bytes\":{max_parameters},\"max_draws\":{max_draws},\"max_texture_ops\":{max_uploads},\"max_staged_texture_bytes\":{max_staged},\"region_area_px\":{region_area},\"cpu_samples_ns\":{cpu:?},\"prepare_samples_ns\":{pack:?},\"completion_samples_ns\":{complete:?}}}",
            percentile(&cpu, 0.5),
            percentile(&cpu, 0.95),
            percentile(&pack, 0.5),
            percentile(&pack, 0.95),
            percentile(&complete, 0.5),
            percentile(&complete, 0.95)
        ));
    }

    let text = format!(
        "{{\"schema\":\"gx-image-bench-v1\",\"side\":{side},\"frames_per_round\":{frames},\"rounds\":{rounds},\"device_ns\":{device_ns},\"cold_cpu_ns\":{cold_cpu_ns},\"cold_prepare_ns\":{cold_prepare_ns},\"cold_complete_ns\":{cold_complete_ns},\"cold_textures\":{},\"cold_bind_groups\":{},\"workloads\":{{{}}}}}",
        cold.image.textures_created,
        cold.image.bind_groups_created,
        rows.join(",")
    );
    let path = std::path::Path::new(&output);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(text.as_bytes())?;
    println!("bench evidence: {}", path.display());
    Ok(())
}

fn frame_of<'a>(
    scene: &'a ImageScene,
    handles: &'a [ImageHandle],
    draws: &'a [ImageDraw],
    order: &'a [SceneItem],
    view: LinearTransform,
) -> SceneFrame<'a> {
    let mut frame = SceneFrame::new(view, order);
    frame.images = scene;
    frame.image_order = handles;
    frame.image_draws = draws;
    frame
}

struct GpuLock {
    path: std::path::PathBuf,
    file: Option<std::fs::File>,
}

impl Drop for GpuLock {
    fn drop(&mut self) {
        self.file.take();
        let _ = std::fs::remove_file(&self.path);
    }
}
