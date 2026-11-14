//! Driver for the C04 upload batching experiment.
//!
//! Three arms share one frozen input per scene:
//!
//! - `u0` reproduces the product's one-copy-per-span upload;
//! - `u1` only analyses which neighbouring spans could legally merge;
//! - `u2` packs writes per target buffer into dirty ranges and emits bulk
//!   copies.
//!
//! `u0` and `u2` are compared byte for byte on the host, and optionally on the
//! device. Every timing endpoint is recorded separately; see `metrics.rs` for
//! the semantics.
//!
//! Run authorization: this binary is built and statically checked only. The
//! recorded matrix in `reports/2026-11-14-c04-upload-batching.md` is marked
//! NOT_RUN until the user authorizes execution.

mod cli;
mod correctness;
mod input;
mod metrics;
mod report;
mod resources;
mod runs;
mod span;
mod trace;
mod upload;

use cli::Config;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let config = match cli::parse(&args) {
        Ok(Some(config)) => config,
        Ok(None) => {
            print!("{}", cli::USAGE);
            return;
        }
        Err(error) => {
            eprintln!("error: {error}\n\n{}", cli::USAGE);
            std::process::exit(2);
        }
    };
    if let Err(error) = run(&config) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

fn run(config: &Config) -> Result<(), String> {
    if let Some(path) = config.emit_trace.as_deref() {
        return runs::emit_trace(config, path);
    }
    if let Some(path) = config.trace.as_deref() {
        return runs::run_trace(config, path);
    }
    if !config.device_check {
        return runs::run_host_only(config);
    }
    runs::run_device(config)
}
