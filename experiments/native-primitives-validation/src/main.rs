//! CLI entry point for the native-primitives validation driver.
//!
//! ```text
//! npv-driver correctness --output <dir>
//! npv-driver performance --output <dir> [--scale small|formal]
//! npv-driver lifecycle   --output <dir>
//! ```
//!
//! Every mode takes the shared GPU lock itself and writes JSON evidence into
//! `--output`. Exit codes: 0 success, 1 product error, 2 usage error,
//! 75 lock timeout.

use std::path::PathBuf;

use npv_driver::json::Value;
use npv_driver::{correctness, lifecycle, perf_replay, performance};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let value = |flag: &str| {
        args.iter()
            .position(|item| item == flag)
            .and_then(|index| args.get(index + 1))
            .cloned()
    };
    let Some(mode) = args.get(1).cloned() else {
        eprintln!("usage: npv-driver <correctness|performance|lifecycle> --output <dir> [--no-lock]");
        std::process::exit(2);
    };
    let Some(output) = value("--output") else {
        eprintln!("--output <dir> is required");
        std::process::exit(2);
    };
    let output = PathBuf::from(output);
    if let Err(error) = std::fs::create_dir_all(&output) {
        eprintln!("cannot create {}: {error}", output.display());
        std::process::exit(2);
    }

    // An outer runner that already owns the shared GPU lock passes
    // `--no-lock`; the driver then renders without taking it a second time.
    let hold_lock = !args.iter().any(|item| item == "--no-lock");

    let result = match mode.as_str() {
        "correctness" => correctness::run(&output, hold_lock).map(|summary| {
            let map: Vec<Value> = summary.into_iter().map(|(_, value)| value).collect();
            write_summary(&output, "correctness-summary.json", Value::Array(map));
        }),
        "performance" => {
            let scale = value("--scale").unwrap_or_else(|| "small".to_owned());
            performance::run(&output, &scale, hold_lock).map(|()| ())
        }
        "lifecycle" => lifecycle::run(&output, hold_lock).map(|()| ()),
        "perf-replay" => {
            let Some(manifest) = value("--manifest") else {
                eprintln!("perf-replay needs --manifest <frames.json>");
                std::process::exit(2);
            };
            let round = value("--round")
                .and_then(|item| item.parse::<u64>().ok())
                .unwrap_or(0);
            let order = value("--order").unwrap_or_else(|| "AB".to_owned());
            perf_replay::run(std::path::Path::new(&manifest), round, &order, &output)
        }
        other => {
            eprintln!("unknown mode {other}");
            std::process::exit(2);
        }
    };

    match result {
        Ok(()) => println!("npv-driver {mode}: ok -> {}", output.display()),
        Err(error) => {
            eprintln!("npv-driver {mode}: {error}");
            if error.starts_with("LOCK_TIMEOUT") {
                std::process::exit(75);
            }
            std::process::exit(1);
        }
    }
}

fn write_summary(dir: &std::path::Path, name: &str, value: Value) {
    let path = dir.join(name);
    if let Err(error) = std::fs::write(&path, value.to_json_pretty()) {
        eprintln!("cannot write {}: {error}", path.display());
    }
}
