use super::{EXPERIMENT, binary, checked_command, execute, python, read, write};
use crate::evidence::Receipt;
use crate::standard::ENDPOINT_RENDER_COMPLETION;
use crate::{Result, Standard, sha256, workspace_path};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{fs, path::Path};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Specification {
    schema_version: u32,
    generator: String,
    mode: String,
    points: usize,
    warmup_frames: usize,
    measured_frames: usize,
    #[serde(default = "default_cap")]
    cap: String,
    #[serde(default = "default_join")]
    join: String,
    #[serde(default = "default_width_points")]
    width_points: f64,
    #[serde(default)]
    dash: Option<DashSpec>,
    #[serde(default = "default_pan_zoom")]
    pan_zoom: bool,
    #[serde(default)]
    curves: usize,
    #[serde(default = "default_curvature")]
    curvature: f64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct DashSpec {
    pattern: Vec<f64>,
    offset: f64,
    cap: String,
    join: String,
    miter_limit: f32,
}

fn default_cap() -> String {
    "butt".into()
}

fn default_join() -> String {
    "bevel".into()
}

fn default_width_points() -> f64 {
    2.0
}

fn default_pan_zoom() -> bool {
    true
}

fn default_curvature() -> f64 {
    0.3
}

fn input(root: &Path, spec: &crate::PerformanceWorkload) -> Result<Value> {
    let path = workspace_path(
        root,
        spec.input_path
            .as_deref()
            .ok_or("paired input_path required")?,
    )?;
    if sha256(&path)? != spec.input_sha256 {
        return Err("frozen workload hash mismatch".into());
    }
    let spec: Specification = serde_json::from_slice(&fs::read(path)?)?;
    // Both curve generators expand on the GPU. The closed variant appends one
    // CLOSEPOLY to the same chain, so the two profiles share one workload
    // shape and differ only in the seam work.
    let closed = spec.generator == "curve-closed-v1";
    let curve = closed || spec.generator == "curve-chain-v1";
    if spec.schema_version != 1
        || (!curve && spec.generator != "triangle-wave-v1")
        || !matches!(spec.mode.as_str(), "static" | "pan" | "scale" | "update")
        || !(2..=100_000).contains(&spec.points)
        || !(1..=1000).contains(&spec.warmup_frames)
        || !(20..=1000).contains(&spec.measured_frames)
        || !matches!(spec.cap.as_str(), "butt" | "square" | "round")
        || !matches!(spec.join.as_str(), "miter" | "bevel" | "round")
        || !spec.width_points.is_finite()
        || spec.width_points <= 0.0
        || (curve && (spec.curves == 0 || spec.curves > 4096 || spec.dash.is_some()))
        || !spec.curvature.is_finite()
        || spec.curvature <= 0.0
        || spec.curvature >= 0.5
        || spec.dash.as_ref().is_some_and(|dash| {
            dash.pattern.is_empty()
                || !dash.offset.is_finite()
                || !dash.miter_limit.is_finite()
                || dash.miter_limit <= 0.0
                || !matches!(dash.cap.as_str(), "butt" | "square" | "round")
                || !matches!(dash.join.as_str(), "miter" | "bevel" | "round")
                || dash
                    .pattern
                    .iter()
                    .any(|value| !value.is_finite() || *value < 0.0)
                || dash.pattern.iter().sum::<f64>() <= 0.0
        })
    {
        return Err("unsupported paired specification".into());
    }
    let frames = spec.warmup_frames + spec.measured_frames;
    let views: Vec<[f64; 4]> = (0..frames)
        .map(|frame| match spec.mode.as_str() {
            "pan" => {
                let phase = frame as f64 * 0.04;
                let width = if spec.pan_zoom {
                    1.0 / (1.0 + 0.15 * phase.sin().abs())
                } else {
                    0.8
                };
                let center = 0.5 + 0.02 * phase.sin();
                [center - width * 0.5, center + width * 0.5, 0.0, 1.0]
            }
            "scale" => {
                let width = 1.0 / (1.0 + 0.02 * frame as f64);
                let center = 0.5;
                [center - width * 0.5, center + width * 0.5, 0.0, 1.0]
            }
            _ => [0.0, 1.0, 0.0, 1.0],
        })
        .collect();
    let mut value = json!({"schema_version":1,"mode":spec.mode,"warmup_frames":spec.warmup_frames,
        "measured_frames":spec.measured_frames,"views":views,
        "cap":spec.cap,"join":spec.join,"width_points":spec.width_points});
    if curve {
        value["paths"] = json!(curve_paths(spec.curves, spec.curvature, 0.0, closed));
        if spec.mode == "update" {
            value["paths_alt"] = json!(curve_paths(spec.curves, spec.curvature, 0.35, closed));
        }
    } else {
        let span = spec.points - 1;
        let data: Vec<Vec<[f64; 2]>> = [0, spec.points / 3]
            .iter()
            .map(|phase| {
                (0..spec.points)
                    .map(|i| {
                        let t = (8 * i + phase) % (2 * span);
                        [
                            0.125 + 0.75 * i as f64 / span as f64,
                            0.25 + 0.5 * t.min(2 * span - t) as f64 / span as f64,
                        ]
                    })
                    .collect()
            })
            .collect();
        value["data"] = json!(data);
    }
    if let Some(dash) = &spec.dash {
        value["dash"] = json!({
            "pattern": dash.pattern,
            "offset": dash.offset,
            "cap": dash.cap,
            "join": dash.join,
            "miter_limit": dash.miter_limit,
        });
    }
    Ok(value)
}

/// One open cubic chain. The control points are the cubic Hermite form of
/// `y(t) = 0.5 + curvature * sin(2*pi*3*t + phase)`, so the chain is C1 and the
/// per-command curvature is uniform; `curves` counts the draw commands.
fn curve_paths(curves: usize, curvature: f64, phase: f64, closed: bool) -> Value {
    let y = |t: f64| 0.5 + curvature * (std::f64::consts::TAU * 3.0 * t + phase).sin();
    let slope = |t: f64| {
        curvature * std::f64::consts::TAU * 3.0 * (std::f64::consts::TAU * 3.0 * t + phase).cos()
    };
    let x = |t: f64| 0.05 + 0.9 * t;
    let mut commands = vec![json!({"code":"move","points":[[x(0.0), y(0.0)]]})];
    for index in 0..curves {
        let t0 = index as f64 / curves as f64;
        let t1 = (index + 1) as f64 / curves as f64;
        let dx = (x(t1) - x(t0)) / 3.0;
        commands.push(json!({"code":"cubic","points":[
            [x(t0) + dx, y(t0) + slope(t0) * dx],
            [x(t1) - dx, y(t1) - slope(t1) * dx],
            [x(t1), y(t1)]
        ]}));
    }
    if closed {
        commands.push(json!({"code":"close","points":[]}));
    }
    json!([{
        "id": 1,
        "color": [0.0, 0.0, 0.0, 1.0],
        "width_points": 2.0,
        "visible": true,
        "tolerance_px": 0.25,
        "commands": commands
    }])
}

pub(super) fn validate_inputs(root: &Path, standard: &Standard) -> Result<()> {
    let mut modes = std::collections::HashSet::new();
    for spec in &standard.performance.workloads {
        let value = input(root, spec)?;
        if value["measured_frames"].as_u64() != Some(spec.frames_per_round as u64) {
            return Err("profile measured frames differ from workload".into());
        }
        modes.insert((
            spec.small,
            value["mode"]
                .as_str()
                .ok_or("workload mode missing")?
                .to_string(),
        ));
        let curve = value.get("paths").is_some();
        if curve != close_profile(&standard.id) {
            return Err("workload generator does not match the profile kind".into());
        }
    }
    let expected = if close_profile(&standard.id) { 8 } else { 6 };
    if modes.len() != expected || standard.performance.workloads.len() != expected {
        return Err(if expected == 8 {
            "GPU curve profile requires small and target sizes for static/pan/scale/update"
        } else {
            "GPU line profile requires small and target sizes for static/pan/update"
        }
        .into());
    }
    Ok(())
}

/// Profiles whose workloads are GPU-expanded curve paths.
fn close_profile(id: &str) -> bool {
    id.starts_with("gpu-line-curve") || id.starts_with("gpu-line-close")
}

fn command(
    root: &Path,
    output: &Path,
    id: &str,
    round: usize,
    side: &str,
    endpoint: &str,
) -> (String, std::path::PathBuf, Vec<String>) {
    let input = output.join("benchmark-inputs").join(format!("{id}.json"));
    let result = output
        .join("paired")
        .join(format!("{id}-{round}-{side}.json"));
    let mut args = Vec::new();
    let program = if side == "baseline" {
        args.push("-I".into());
        args.push(
            root.join(format!("{EXPERIMENT}/validation/paired_agg.py"))
                .display()
                .to_string(),
        );
        python(root)
    } else {
        binary(root, "paired")
    };
    args.push(input.display().to_string());
    args.push(result.display().to_string());
    if endpoint == ENDPOINT_RENDER_COMPLETION {
        args.push(endpoint.to_string());
    }
    (format!("benchmark-{id}-{round}-{side}"), program, args)
}

pub(super) fn collect(
    root: &Path,
    standard: &Standard,
    output: &Path,
    receipt: &mut Receipt,
) -> Result<()> {
    let args = [
        "build",
        "--release",
        "--locked",
        "-p",
        "gx-gpu-line",
        "--bin",
        "paired",
    ]
    .map(str::to_string)
    .to_vec();
    if !execute(
        root,
        output,
        receipt,
        "benchmark-build",
        Path::new("cargo"),
        args,
    )? {
        return Ok(());
    }
    fs::create_dir(output.join("benchmark-inputs"))?;
    fs::create_dir(output.join("paired"))?;
    let endpoint = standard.performance.endpoint.as_str();
    let mut workloads = Vec::new();
    let mut baseline_identity = None;
    let mut environment = None;
    let mut files = serde_json::Map::new();
    let mut first_appearance = None;
    for spec in &standard.performance.workloads {
        let input_value = input(root, spec)?;
        if first_appearance.is_none() {
            first_appearance = Some(json!({
                "cap": input_value["cap"].as_str().unwrap_or("butt"),
                "join": input_value["join"].as_str().unwrap_or("bevel"),
                "width_points": input_value["width_points"].as_f64().unwrap_or(2.0),
            }));
        }
        let input_path = output
            .join("benchmark-inputs")
            .join(format!("{}.json", spec.id));
        write(&input_path, &input_value)?;
        let input_hash = sha256(&input_path)?;
        files.insert(
            format!("benchmark-inputs/{}.json", spec.id),
            json!(input_hash),
        );
        let mut rounds = Vec::new();
        for round in 0..standard.performance.min_paired_rounds {
            let sides = if round % 2 == 0 {
                ["baseline", "candidate"]
            } else {
                ["candidate", "baseline"]
            };
            for side in sides {
                let (id, program, args) = command(root, output, &spec.id, round, side, endpoint);
                if !execute(root, output, receipt, &id, &program, args)? {
                    return Ok(());
                }
            }
            let baseline_path = format!("paired/{}-{round}-baseline.json", spec.id);
            let candidate_path = format!("paired/{}-{round}-candidate.json", spec.id);
            let baseline = read(&output.join(&baseline_path))?;
            let candidate = read(&output.join(&candidate_path))?;
            validate_raw(
                &baseline,
                &candidate,
                &input_value,
                &input_hash,
                spec.frames_per_round,
                endpoint,
            )?;
            for (previous, current) in [
                (&mut baseline_identity, &baseline["identity"]),
                (&mut environment, &candidate["identity"]),
            ] {
                if previous.as_ref().is_some_and(|value| value != current) {
                    return Err("paired process environment changed".into());
                }
                *previous = Some(current.clone());
            }
            files.insert(
                baseline_path,
                json!(sha256(
                    &output.join(format!("paired/{}-{round}-baseline.json", spec.id))
                )?),
            );
            files.insert(
                candidate_path,
                json!(sha256(
                    &output.join(format!("paired/{}-{round}-candidate.json", spec.id))
                )?),
            );
            rounds.push(json!({"id":format!("round-{round}"),
                "order":if round % 2 == 0 {"baseline_first"} else {"candidate_first"},
                "baseline_ns":baseline["samples_ns"],"candidate_ns":candidate["samples_ns"],
                "candidate_peak_rss_bytes":candidate["peak_rss_bytes"]}));
        }
        workloads.push(json!({"id":spec.id,"input_sha256":spec.input_sha256,"rounds":rounds}));
    }
    write(
        &output.join("performance-baseline.json"),
        &baseline_identity.ok_or("no paired baseline")?,
    )?;
    write(
        &output.join("performance-environment.json"),
        &json!({
            "gpu":environment.ok_or("no paired candidate")?, "os":std::env::consts::OS,
            "arch":std::env::consts::ARCH, "cpu":std::env::var("PROCESSOR_IDENTIFIER").ok(),
            "endpoint": if endpoint == ENDPOINT_RENDER_COMPLETION {
                "render-target completion; PlotQ draw + Queue::submit + Device::poll Wait on that submission; Agg draw return; no pixel readback; no window present/vsync"
            } else {
                "CPU-readable RGBA; PlotQ normal draw + readback; Agg draw + RGBA copy; no timestamps or display"
            },
            "dimensions":[640,480],"dpi":100,"msaa":4,
            "cap":first_appearance.as_ref().and_then(|value| value["cap"].as_str()).unwrap_or("butt"),
            "join":first_appearance.as_ref().and_then(|value| value["join"].as_str()).unwrap_or("bevel"),
            "width_points":first_appearance.as_ref().and_then(|value| value["width_points"].as_f64()).unwrap_or(2.0),
        }),
    )?;
    write(
        &output.join("paired-evidence.json"),
        &json!({"schema_version":1,"files":files}),
    )?;
    write(
        &output.join("performance.json"),
        &json!({
            "schema_version":1,"standard_sha256":receipt.standard_sha256,"source_sha256":receipt.source_sha256,
            "baseline_sha256":sha256(&output.join("performance-baseline.json"))?,
            "environment_sha256":sha256(&output.join("performance-environment.json"))?,
            "endpoint":endpoint,"workloads":workloads
        }),
    )?;
    Ok(())
}

fn validate_raw(
    baseline: &Value,
    candidate: &Value,
    input: &Value,
    hash: &str,
    frames: usize,
    endpoint: &str,
) -> Result<()> {
    for raw in [baseline, candidate] {
        let samples = raw["samples_ns"]
            .as_array()
            .ok_or("missing paired samples")?;
        if raw["schema_version"] != 1
            || raw["input_sha256"] != hash
            || raw["endpoint"] != endpoint
            || samples.len() != frames
            || samples
                .iter()
                .any(|sample| sample.as_u64().is_none_or(|n| n == 0))
        {
            return Err("invalid paired input identity, endpoint or samples".into());
        }
    }
    if endpoint == ENDPOINT_RENDER_COMPLETION {
        for raw in [baseline, candidate] {
            if raw["pixel_readback_bytes"] != 0 || raw["readback_calls"] != 0 {
                return Err("render-completion endpoint performed pixel readback".into());
            }
        }
    }
    if baseline["identity"]["matplotlib"] != "3.11.2"
        || baseline["identity"]["backend"] != "Agg"
        || baseline["identity"]["agg_sha256"]
            .as_str()
            .is_none_or(|hash| !crate::standard::valid_sha256(hash))
        || candidate["identity"]["release"] != true
        || candidate["identity"]["sample_count"] != 4
        || candidate["identity"]["format"] != "Rgba8UnormSrgb"
        || !matches!(
            candidate["identity"]["device_type"].as_str(),
            Some("IntegratedGpu" | "DiscreteGpu")
        )
        || candidate["peak_rss_bytes"]
            .as_u64()
            .is_none_or(|rss| rss == 0)
    {
        return Err("invalid official or hardware candidate identity".into());
    }
    let work = candidate["work"]
        .as_array()
        .ok_or("missing work counters")?;
    if work.len() != frames {
        return Err("work counter inventory mismatch".into());
    }
    if input.get("paths").is_some_and(Value::is_array) {
        let paths = input["paths"].as_array().ok_or("curve paths missing")?;
        let mode = input["mode"].as_str().unwrap_or("");
        for frame in work {
            if frame["buffer_creations"] != 0
                || frame["curve_count"].as_u64() != Some(paths.len() as u64)
            {
                return Err("curve resident resource invariant violated".into());
            }
            match mode {
                "static" | "pan" => {
                    if frame["curve_expansions"] != 0
                        || frame["curve_command_upload_bytes"] != 0
                        || frame["curve_bound_upload_bytes"] != 0
                        || frame["curve_cap_upload_bytes"] != 0
                        || frame["curve_scanned_commands"] != 0
                    {
                        return Err("curve static/pan path performed GPU or CPU work".into());
                    }
                }
                "scale" => {
                    if frame["curve_expansions"] != 1
                        || frame["curve_command_upload_bytes"] != 0
                        || frame["curve_bound_upload_bytes"]
                            .as_u64()
                            .is_none_or(|value| value == 0)
                        || frame["curve_cap_upload_bytes"] != 0
                        || frame["curve_scanned_commands"] != 0
                    {
                        return Err("curve scale path did not recompute only the expansion".into());
                    }
                }
                "update" => {
                    if frame["curve_expansions"] != 1
                        || frame["curve_command_upload_bytes"]
                            .as_u64()
                            .is_none_or(|value| value == 0)
                        || frame["curve_scanned_commands"]
                            .as_u64()
                            .is_none_or(|value| value == 0)
                    {
                        return Err("curve update work counters mismatch".into());
                    }
                }
                other => return Err(format!("unknown curve workload mode: {other}").into()),
            }
            if endpoint == ENDPOINT_RENDER_COMPLETION
                && (frame["pixel_readback_bytes"] != 0 || frame["readback_calls"] != 0)
            {
                return Err("render-completion frame performed pixel readback".into());
            }
        }
        return Ok(());
    }
    let points = input["data"][0].as_array().ok_or("points missing")?.len() as u64;
    let cap = input["cap"].as_str().unwrap_or("butt");
    let join = input["join"].as_str().unwrap_or("bevel");
    let round = cap == "round" || join == "round";
    let dashed = input.get("dash").is_some_and(|value| !value.is_null());
    for frame in work {
        if frame["buffer_creations"] != 0 {
            return Err("resident resource/draw count invariant violated".into());
        }
        if dashed {
            if frame["dash_line_count"] != 1
                || frame["draw_calls"].as_u64().is_none_or(|value| value == 0)
                || frame["dash_vertex_bound"]
                    .as_u64()
                    .is_none_or(|value| value == 0)
            {
                return Err("dash draw/resource invariant violated".into());
            }
            if input["mode"] == "update" {
                if frame["dash_scan_points"] != points || frame["dash_tessellations"] != 1 {
                    return Err("dash update work counters mismatch".into());
                }
            } else if frame["dash_scan_points"] != 0 || frame["dash_tessellations"] != 0 {
                return Err("dash static/pan path recomputed the phase or geometry".into());
            }
        } else if round {
            if frame["vertices"].as_u64().is_none_or(|value| value == 0)
                || frame["draw_calls"].as_u64().is_none_or(|value| value == 0)
                || frame["segment_vertex_count"].as_u64() != Some(points * 6)
                || (join == "round" && frame["join_vertex_count"] != 0)
            {
                return Err("Round geometry/draw count invariant violated".into());
            }
            let disc_expected = cap == "round" || (join == "round" && points >= 3);
            if disc_expected
                && frame["disc_vertex_count"]
                    .as_u64()
                    .is_none_or(|value| value == 0)
            {
                return Err("Round disc geometry missing".into());
            }
            if !disc_expected && frame["disc_vertex_count"] != 0 {
                return Err("unexpected Round disc geometry".into());
            }
        } else if frame["vertices"] != points * 12 || frame["draw_calls"] != 2 {
            return Err("resident resource/draw count invariant violated".into());
        }
        if endpoint == ENDPOINT_RENDER_COMPLETION
            && (frame["pixel_readback_bytes"] != 0 || frame["readback_calls"] != 0)
        {
            return Err("render-completion frame performed pixel readback".into());
        }
        if input["mode"] != "update" {
            if frame["point_upload_bytes"] != 0
                || frame["run_id_upload_bytes"] != 0
                || frame["data_point_scans"] != 0
            {
                return Err("view/static path performed per-point CPU work or upload".into());
            }
        } else if frame["point_upload_bytes"] != points * 8
            || frame["run_id_upload_bytes"] != points * 4
            || frame["data_point_scans"] != points
        {
            return Err("full update work counters mismatch".into());
        }
    }
    Ok(())
}

pub(crate) fn verify(root: &Path, output: &Path, standard: &Standard) -> Result<()> {
    let receipt = super::receipt(root, output, standard)?;
    if !receipt.execute_benchmarks {
        return Err("paired execution not enabled".into());
    }
    let builds: Vec<_> = receipt
        .commands
        .iter()
        .filter(|c| c.id == "benchmark-build")
        .collect();
    if builds.len() != 1 {
        return Err("missing/duplicate paired build command".into());
    }
    checked_command(
        builds[0],
        Path::new("cargo"),
        &[
            "build",
            "--release",
            "--locked",
            "-p",
            "gx-gpu-line",
            "--bin",
            "paired",
        ]
        .map(str::to_string),
        output,
    )?;
    let record = read(&output.join("paired-evidence.json"))?;
    if record["schema_version"] != 1 {
        return Err("invalid paired evidence schema".into());
    }
    let files = record["files"].as_object().ok_or("paired hashes missing")?;
    let mut expected_paths = std::collections::HashSet::new();
    let mut expected_commands = vec!["benchmark-build".to_string()];
    for spec in &standard.performance.workloads {
        expected_paths.insert(format!("benchmark-inputs/{}.json", spec.id));
        for round in 0..standard.performance.min_paired_rounds {
            let sides = if round % 2 == 0 {
                ["baseline", "candidate"]
            } else {
                ["candidate", "baseline"]
            };
            for side in sides {
                expected_paths.insert(format!("paired/{}-{round}-{side}.json", spec.id));
                expected_commands.push(format!("benchmark-{}-{round}-{side}", spec.id));
            }
        }
    }
    if files
        .keys()
        .cloned()
        .collect::<std::collections::HashSet<_>>()
        != expected_paths
        || receipt
            .commands
            .iter()
            .filter(|c| c.id.starts_with("benchmark-"))
            .map(|c| c.id.clone())
            .collect::<Vec<_>>()
            != expected_commands
    {
        return Err("paired file inventory or serial execution order mismatch".into());
    }
    let expected_files =
        standard.performance.workloads.len() * (1 + standard.performance.min_paired_rounds * 2);
    if files.len() != expected_files {
        return Err("paired evidence inventory mismatch".into());
    }
    for (relative, hash) in files {
        if hash.as_str() != Some(sha256(&workspace_path(output, relative)?)?.as_str()) {
            return Err("paired raw/input hash mismatch".into());
        }
    }
    let endpoint = standard.performance.endpoint.as_str();
    let performance = read(&output.join("performance.json"))?;
    if performance["endpoint"] != endpoint {
        return Err("performance endpoint differs from profile".into());
    }
    let baseline_identity = read(&output.join("performance-baseline.json"))?;
    let environment = read(&output.join("performance-environment.json"))?;
    for spec in &standard.performance.workloads {
        let generated = input(root, spec)?;
        let input_path = output
            .join("benchmark-inputs")
            .join(format!("{}.json", spec.id));
        if read(&input_path)? != generated {
            return Err("shared points/views differ from workload generator".into());
        }
        let workloads = performance["workloads"]
            .as_array()
            .ok_or("performance workloads missing")?;
        let workload = workloads
            .iter()
            .find(|w| w["id"] == spec.id)
            .ok_or("paired workload missing")?;
        let rounds = workload["rounds"]
            .as_array()
            .ok_or("paired rounds missing")?;
        if rounds.len() != standard.performance.min_paired_rounds {
            return Err("paired round inventory mismatch".into());
        }
        for (round, item) in rounds.iter().enumerate() {
            for side in ["baseline", "candidate"] {
                let (id, program, args) = command(root, output, &spec.id, round, side, endpoint);
                let matches: Vec<_> = receipt.commands.iter().filter(|c| c.id == id).collect();
                if matches.len() != 1 {
                    return Err("missing/duplicate paired command".into());
                }
                checked_command(matches[0], &program, &args, output)?;
            }
            let baseline = read(&output.join(format!("paired/{}-{round}-baseline.json", spec.id)))?;
            let candidate =
                read(&output.join(format!("paired/{}-{round}-candidate.json", spec.id)))?;
            validate_raw(
                &baseline,
                &candidate,
                &generated,
                &sha256(&input_path)?,
                spec.frames_per_round,
                endpoint,
            )?;
            if baseline["identity"] != baseline_identity
                || candidate["identity"] != environment["gpu"]
            {
                return Err("raw identity differs from performance environment".into());
            }
            if item["id"] != format!("round-{round}")
                || item["baseline_ns"] != baseline["samples_ns"]
                || item["candidate_ns"] != candidate["samples_ns"]
                || item["candidate_peak_rss_bytes"] != candidate["peak_rss_bytes"]
                || item["order"]
                    != if round % 2 == 0 {
                        "baseline_first"
                    } else {
                        "candidate_first"
                    }
            {
                return Err("aggregate measurements differ from raw paired records".into());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::standard::ENDPOINT_READBACK;

    fn records() -> (Value, Value, Value) {
        let input = json!({"mode":"static","data":[[[0.0,0.0],[1.0,1.0]]]});
        let baseline = json!({"schema_version":1,"input_sha256":"input",
            "endpoint":ENDPOINT_READBACK,"samples_ns":vec![100_u64;20],
            "pixel_readback_bytes":640*480*4,"readback_calls":1,
            "identity":{"matplotlib":"3.11.2","backend":"Agg","agg_sha256":"a".repeat(64)}});
        let candidate = json!({"schema_version":1,"input_sha256":"input",
            "endpoint":ENDPOINT_READBACK,"samples_ns":vec![80_u64;20],
            "pixel_readback_bytes":640*480*4,"readback_calls":1,
            "identity":{"release":true,"sample_count":4,"format":"Rgba8UnormSrgb","device_type":"IntegratedGpu"},
            "peak_rss_bytes":1000,"work":vec![json!({"buffer_creations":0,"vertices":24,"draw_calls":2,
                "point_upload_bytes":0,"run_id_upload_bytes":0,"data_point_scans":0});20]});
        (baseline, candidate, input)
    }

    #[test]
    fn rejects_hidden_point_upload_and_mismatched_shared_input() {
        let (baseline, mut candidate, input) = records();
        assert!(
            validate_raw(
                &baseline,
                &candidate,
                &input,
                "input",
                20,
                ENDPOINT_READBACK
            )
            .is_ok()
        );
        candidate["work"][3]["point_upload_bytes"] = json!(8);
        assert!(
            validate_raw(
                &baseline,
                &candidate,
                &input,
                "input",
                20,
                ENDPOINT_READBACK
            )
            .is_err()
        );
        let (_, candidate, _) = records();
        assert!(
            validate_raw(
                &baseline,
                &candidate,
                &input,
                "different-input",
                20,
                ENDPOINT_READBACK
            )
            .is_err()
        );
    }

    fn render_completion_records() -> (Value, Value, Value) {
        let (mut baseline, mut candidate, input) = records();
        baseline["endpoint"] = json!(ENDPOINT_RENDER_COMPLETION);
        baseline["pixel_readback_bytes"] = json!(0);
        baseline["readback_calls"] = json!(0);
        candidate["endpoint"] = json!(ENDPOINT_RENDER_COMPLETION);
        candidate["pixel_readback_bytes"] = json!(0);
        candidate["readback_calls"] = json!(0);
        let Some(frames) = candidate["work"].as_array_mut() else {
            panic!("work frames");
        };
        for frame in frames {
            frame["pixel_readback_bytes"] = json!(0);
            frame["readback_calls"] = json!(0);
        }
        (baseline, candidate, input)
    }

    #[test]
    fn render_completion_rejects_readback_and_old_endpoint() {
        let (baseline, candidate, input) = render_completion_records();
        assert!(
            validate_raw(
                &baseline,
                &candidate,
                &input,
                "input",
                20,
                ENDPOINT_RENDER_COMPLETION
            )
            .is_ok()
        );
        let (mut old_baseline, candidate, input) = render_completion_records();
        old_baseline["endpoint"] = json!(ENDPOINT_READBACK);
        assert!(
            validate_raw(
                &old_baseline,
                &candidate,
                &input,
                "input",
                20,
                ENDPOINT_RENDER_COMPLETION
            )
            .is_err()
        );
        let (baseline, mut readback_candidate, input) = render_completion_records();
        readback_candidate["readback_calls"] = json!(1);
        readback_candidate["work"][2]["readback_calls"] = json!(1);
        assert!(
            validate_raw(
                &baseline,
                &readback_candidate,
                &input,
                "input",
                20,
                ENDPOINT_RENDER_COMPLETION
            )
            .is_err()
        );
    }

    #[test]
    fn rejects_software_adapter_and_missing_samples() {
        let (baseline, mut candidate, input) = records();
        candidate["identity"]["device_type"] = json!("Cpu");
        assert!(
            validate_raw(
                &baseline,
                &candidate,
                &input,
                "input",
                20,
                ENDPOINT_READBACK
            )
            .is_err()
        );
        let (_, mut candidate, _) = records();
        candidate["samples_ns"] = json!([]);
        assert!(
            validate_raw(
                &baseline,
                &candidate,
                &input,
                "input",
                20,
                ENDPOINT_READBACK
            )
            .is_err()
        );
    }
}
