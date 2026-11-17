//! Explicit product probe: cold creation, hot prepare and completed frames have
//! separate endpoints. This program is never invoked by compile checks.
use matplotlib_gx_core::render::primitives::fill::{FillMesh, FillScene, FillStyle};
use matplotlib_gx_core::render::{OffscreenRenderer, RendererConfig, SceneFrame, SceneItem};
use matplotlib_gx_core::solve::LinearTransform;
use std::io::Write;
use std::time::{Duration, Instant};

fn percentile(values: &[u128], p: f64) -> u128 {
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}
/// Frame borrowing one fill scene, built through the shared two-argument
/// constructor and then given its collection.
fn scene_frame<'a>(
    scene: &'a FillScene,
    view: LinearTransform,
    order: &'a [SceneItem],
) -> SceneFrame<'a> {
    let mut frame = SceneFrame::new(view, order);
    frame.fills = scene;
    frame
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().collect();
    let value = |flag: &str| {
        args.iter()
            .position(|v| v == flag)
            .and_then(|i| args.get(i + 1))
    };
    let count: usize = value("--count").map_or(Ok(1000), |v| v.parse())?;
    let frames: usize = value("--frames").map_or(Ok(150), |v| v.parse())?;
    let rounds: usize = value("--rounds").map_or(Ok(5), |v| v.parse())?;
    if !(1..=65536).contains(&count)
        || !(1..=10000).contains(&frames)
        || !(1..=20).contains(&rounds)
    {
        return Err("count must be 1..65536; frames 1..10000; rounds 1..20".into());
    }
    let output = value("--output").map_or("tmp/fill-product/metrics.json", String::as_str);
    let start = Instant::now();
    let mut scene = FillScene::new();
    let mut order = Vec::with_capacity(count);
    let columns = (count as f64).sqrt().ceil() as usize;
    let cell = [
        600.0 / columns as f64,
        440.0 / count.div_ceil(columns) as f64,
    ];
    for i in 0..count {
        let x = 20.0 + (i % columns) as f64 * cell[0];
        let y = 20.0 + (i / columns) as f64 * cell[1];
        let mesh = FillMesh::polygon(&[
            [x, y],
            [x + cell[0] * 0.7, y],
            [x + cell[0] * 0.7, y + cell[1] * 0.7],
            [x, y + cell[1] * 0.7],
        ])?;
        let id = scene.insert(
            mesh,
            FillStyle {
                color: [30, 120, 200, 128],
                clip: None,
            },
        )?;
        order.push(SceneItem::Fill(id));
    }
    let model_ns = start.elapsed().as_nanos();
    std::fs::create_dir_all("tmp/primitive-spikes")?;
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
        "task=fill-product-screening pid={} utc_unix={}",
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
    let mut renderer = OffscreenRenderer::new(RendererConfig::new(640, 480, [255; 4]))?;
    let device_ns = start.elapsed().as_nanos();
    eprintln!("renderer identity: {:?}", renderer.info());
    let transform = LinearTransform::new([0.0, 640.0], [0.0, 480.0], [640.0, 480.0])?;
    let start = Instant::now();
    let cold = renderer.draw_scene_depth(scene_frame(&scene, transform, &order))?;
    let cold_cpu_ns = start.elapsed().as_nanos();
    renderer.wait_for_last_draw(Duration::from_secs(30))?;
    let cold_complete_ns = start.elapsed().as_nanos();
    for _ in 0..20 {
        renderer.draw_scene_depth(scene_frame(&scene, transform, &order))?;
        renderer.wait_for_last_draw(Duration::from_secs(30))?;
    }
    let mut rows = Vec::new();
    for workload in ["static", "view", "style"] {
        let mut cpu = Vec::with_capacity(frames * rounds);
        let mut complete = Vec::with_capacity(frames * rounds);
        let mut pack = Vec::with_capacity(frames * rounds);
        let mut max_geometry = 0;
        let mut max_parameters = 0;
        let mut max_draws = 0;
        for frame in 0..frames * rounds {
            let view = if workload == "view" {
                let shift = (frame % 20) as f64 * 0.25;
                LinearTransform::new([shift, 640.0 + shift], [0.0, 480.0], [640.0, 480.0])?
            } else {
                transform
            };
            let start = Instant::now();
            if workload == "style" {
                for item in &order {
                    if let SceneItem::Fill(id) = *item {
                        scene.set_style(
                            id,
                            FillStyle {
                                color: if frame % 2 == 0 {
                                    [200, 80, 40, 128]
                                } else {
                                    [30, 120, 200, 128]
                                },
                                clip: None,
                            },
                        )?;
                    }
                }
            }
            let report = renderer.draw_scene_depth(scene_frame(&scene, view, &order))?;
            cpu.push(start.elapsed().as_nanos());
            pack.push(report.cpu.prepare.as_nanos());
            renderer.wait_for_last_draw(Duration::from_secs(30))?;
            complete.push(start.elapsed().as_nanos());
            max_geometry = max_geometry.max(report.fill.geometry_bytes);
            max_parameters = max_parameters.max(report.fill.parameter_bytes);
            max_draws = max_draws.max(report.fill.draws);
        }
        rows.push(format!("\"{workload}\":{{\"cpu_p50_ns\":{},\"cpu_p95_ns\":{},\"prepare_p50_ns\":{},\"prepare_p95_ns\":{},\"completion_p50_ns\":{},\"completion_p95_ns\":{},\"max_geometry_bytes\":{max_geometry},\"max_parameter_bytes\":{max_parameters},\"max_draws\":{max_draws},\"cpu_samples_ns\":{cpu:?},\"prepare_samples_ns\":{pack:?},\"completion_samples_ns\":{complete:?}}}",percentile(&cpu,0.5),percentile(&cpu,0.95),percentile(&pack,0.5),percentile(&pack,0.95),percentile(&complete,0.5),percentile(&complete,0.95)));
    }
    let cold_prepare_ns = cold.cpu.prepare.as_nanos();
    let text = format!(
        "{{\"schema\":\"gx-fill-product-screening-v1\",\"count\":{count},\"frames_per_round\":{frames},\"rounds\":{rounds},\"model_ns\":{model_ns},\"device_ns\":{device_ns},\"cold_cpu_ns\":{cold_cpu_ns},\"cold_prepare_ns\":{cold_prepare_ns},\"cold_complete_ns\":{cold_complete_ns},\"cold_buffers\":{},\"cold_bind_groups\":{},\"workloads\":{{{}}}}}",
        cold.fill.buffer_creations,
        cold.fill.bind_group_creations,
        rows.join(",")
    );
    let path = std::path::Path::new(output);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?
        .write_all(text.as_bytes())?;
    println!("screening evidence: {}", path.display());
    Ok(())
}

struct GpuLock {
    path: std::path::PathBuf,
    file: Option<std::fs::File>,
}
impl Drop for GpuLock {
    fn drop(&mut self) {
        drop(self.file.take());
        let _ = std::fs::remove_file(&self.path);
    }
}
