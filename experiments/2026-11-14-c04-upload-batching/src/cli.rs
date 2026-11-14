//! Command-line surface. Parsing and validation only.

use crate::input::{Layout, LeaseLayout, SceneSpec, UpdateMode};

/// Which arms to run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arms {
    /// U0 only: the reproduction baseline.
    Baseline,
    /// U0 and U2, with byte comparison.
    Compare,
    /// U0, U1 analysis and U2.
    All,
}

/// One invocation's settings.
#[derive(Debug, Clone)]
pub struct Config {
    pub scenes: Vec<SceneSpec>,
    pub arms: Arms,
    pub warmup: u64,
    pub frames: u64,
    /// Run the device readback comparison. Off keeps the run to host-only
    /// planning, which needs no GPU.
    pub device_check: bool,
    /// Plan from a recorded product trace instead of the lease model.
    pub trace: Option<String>,
    /// Write a synthetic trace for the selected scenes and exit.
    pub emit_trace: Option<String>,
}

pub const USAGE: &str = "\
c04-upload-batching [options]

  --scene <lines>:<mode>:<layout>:<leases>
                                    repeatable
                                    mode   = dense|single|sparse10|static
                                    layout = sequential|by-target|shuffled|empty-writes
                                    leases = contiguous|fragmented|regrown
  --matrix                          all 500/2000/5000 x 4 modes x 5 layouts
  --arms <baseline|compare|all>     default compare
  --warmup <n>                      default 3
  --frames <n>                      default 20
  --device-check                    run the readback byte comparison
  --trace <path>                    plan from a recorded frame (JSON):
                                    product upload-trace, or --emit-trace format
  --emit-trace <path>               write a synthetic trace for --scene/--matrix
  --json                            emit JSON (default)
  --help
";

/// Parse arguments. Returns `Ok(None)` when help was requested.
pub fn parse(args: &[String]) -> Result<Option<Config>, String> {
    let mut scenes = Vec::new();
    let mut matrix = false;
    let mut arms = Arms::Compare;
    let mut warmup = 3u64;
    let mut frames = 20u64;
    let mut device_check = false;
    let mut trace = None;
    let mut emit_trace = None;

    let mut index = 0;
    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "--help" | "-h" => return Ok(None),
            "--matrix" => matrix = true,
            "--device-check" => device_check = true,
            "--trace" => {
                index += 1;
                let value = args.get(index).ok_or("--trace needs a path")?;
                trace = Some(value.clone());
            }
            "--emit-trace" => {
                index += 1;
                let value = args.get(index).ok_or("--emit-trace needs a path")?;
                emit_trace = Some(value.clone());
            }
            "--json" => {}
            "--scene" => {
                index += 1;
                let value = args.get(index).ok_or("--scene needs a value")?;
                scenes.push(parse_scene(value)?);
            }
            "--arms" => {
                index += 1;
                let value = args.get(index).ok_or("--arms needs a value")?;
                arms = match value.as_str() {
                    "baseline" => Arms::Baseline,
                    "compare" => Arms::Compare,
                    "all" => Arms::All,
                    other => return Err(format!("unknown arm set: {other}")),
                };
            }
            "--warmup" => {
                index += 1;
                warmup = args
                    .get(index)
                    .ok_or("--warmup needs a value")?
                    .parse()
                    .map_err(|_| "--warmup must be a number".to_string())?;
            }
            "--frames" => {
                index += 1;
                frames = args
                    .get(index)
                    .ok_or("--frames needs a value")?
                    .parse()
                    .map_err(|_| "--frames must be a number".to_string())?;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
        index += 1;
    }

    if matrix {
        scenes = crate::input::matrix(&[500, 2000, 5000]);
    }
    if trace.is_some() && matrix {
        return Err("--trace and --matrix are separate runs".to_string());
    }
    if scenes.is_empty() && trace.is_none() {
        scenes.push(SceneSpec {
            lines: 500,
            mode: UpdateMode::Dense,
            layout: Layout::Sequential,
            leases: LeaseLayout::Contiguous,
        });
    }
    if frames == 0 {
        return Err("--frames must be at least 1".to_string());
    }

    Ok(Some(Config {
        scenes,
        arms,
        warmup,
        frames,
        device_check,
        trace,
        emit_trace,
    }))
}

fn parse_scene(value: &str) -> Result<SceneSpec, String> {
    let mut parts = value.split(':');
    let lines = parts
        .next()
        .ok_or("scene needs <lines>")?
        .parse()
        .map_err(|_| "scene lines must be a number".to_string())?;
    let mode = match parts.next().ok_or("scene needs <mode>")? {
        "dense" => UpdateMode::Dense,
        "single" => UpdateMode::Single,
        "sparse10" => UpdateMode::Sparse10,
        "static" => UpdateMode::Static,
        other => return Err(format!("unknown mode: {other}")),
    };
    let layout = match parts.next().ok_or("scene needs <layout>")? {
        "sequential" => Layout::Sequential,
        "by-target" => Layout::ByTarget,
        "shuffled" => Layout::Shuffled,
        "empty-writes" => Layout::WithEmptyWrites,
        other => return Err(format!("unknown layout: {other}")),
    };
    let leases = match parts.next() {
        None => LeaseLayout::Contiguous,
        Some("contiguous") => LeaseLayout::Contiguous,
        Some("fragmented") => LeaseLayout::Fragmented,
        Some("regrown") => LeaseLayout::Regrown,
        Some(other) => return Err(format!("unknown lease layout: {other}")),
    };
    Ok(SceneSpec {
        lines,
        mode,
        layout,
        leases,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| v.to_string()).collect()
    }

    #[test]
    fn default_scene_is_one_dense_sequential_frame() {
        let config = parse(&args(&[])).unwrap().unwrap();
        assert_eq!(config.scenes.len(), 1);
        assert_eq!(config.frames, 20);
        assert_eq!(config.arms, Arms::Compare);
    }

    #[test]
    fn scene_flag_parses_all_four_fields() {
        let config = parse(&args(&[
            "--scene",
            "5000:sparse10:by-target:fragmented",
            "--frames",
            "5",
        ]))
        .unwrap()
        .unwrap();
        assert_eq!(config.scenes[0].lines, 5000);
        assert_eq!(config.scenes[0].mode, UpdateMode::Sparse10);
        assert_eq!(config.scenes[0].layout, Layout::ByTarget);
        assert_eq!(config.scenes[0].leases, LeaseLayout::Fragmented);
        assert_eq!(config.frames, 5);
    }

    #[test]
    fn scene_flag_defaults_to_contiguous_leases() {
        let config = parse(&args(&["--scene", "500:dense:sequential"]))
            .unwrap()
            .unwrap();
        assert_eq!(config.scenes[0].leases, LeaseLayout::Contiguous);
    }

    #[test]
    fn matrix_expands_to_144_scenes() {
        let config = parse(&args(&["--matrix"])).unwrap().unwrap();
        assert_eq!(config.scenes.len(), 3 * 4 * 4 * 3);
    }

    #[test]
    fn unknown_layout_is_rejected() {
        assert!(parse(&args(&["--scene", "500:dense:bogus"])).is_err());
    }

    #[test]
    fn trace_flag_is_parsed() {
        let config = parse(&args(&["--trace", "frame.json"])).unwrap().unwrap();
        assert_eq!(config.trace.as_deref(), Some("frame.json"));
    }

    #[test]
    fn trace_and_matrix_conflict() {
        assert!(parse(&args(&["--trace", "frame.json", "--matrix"])).is_err());
    }

    #[test]
    fn zero_frames_is_rejected() {
        assert!(parse(&args(&["--frames", "0"])).is_err());
    }

    #[test]
    fn help_returns_none() {
        assert!(parse(&args(&["--help"])).unwrap().is_none());
    }
}
