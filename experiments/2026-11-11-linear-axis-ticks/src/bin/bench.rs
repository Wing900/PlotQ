//! Standalone axis-tick microbenchmark.
//!
//! Setup and input construction are outside the timed region. The timed loop
//! performs only locator + formatter work; optional JSON output is written
//! afterwards. No performance threshold is applied.

use std::env;
use std::error::Error;
use std::fs;
use std::hint::black_box;
use std::path::PathBuf;
use std::time::Instant;

use matplotlib_gx_core::solve::{AutoLocator, AxisRange, ScalarFormatter};
use serde_json::json;

fn main() -> Result<(), Box<dyn Error>> {
    let config = Config::parse()?;
    let ranges = make_ranges(config.ranges)?;
    let locator = AutoLocator::with_tick_space(config.bins);
    let formatter = ScalarFormatter::new();

    for _ in 0..config.warmup {
        let checksum = workload(&ranges, &locator, &formatter)?;
        black_box(checksum);
    }

    let mut samples_ns = Vec::with_capacity(config.repetitions);
    let mut checksum = 0_usize;
    for _ in 0..config.repetitions {
        let started = Instant::now();
        checksum = workload(&ranges, &locator, &formatter)?;
        samples_ns.push(started.elapsed().as_nanos() as u64);
        black_box(checksum);
    }

    let mut sorted = samples_ns.clone();
    sorted.sort_unstable();
    let median_ns = median(&sorted);
    let p95_ns = nearest_rank(&sorted, 0.95);
    let p99_ns = nearest_rank(&sorted, 0.99);
    let result = json!({
        "schema_version": 1,
        "build_mode": if cfg!(debug_assertions) { "debug" } else { "release" },
        "package_version": env!("CARGO_PKG_VERSION"),
        "input": {
            "ranges": config.ranges,
            "bins": config.bins,
            "repetitions": config.repetitions,
            "warmup": config.warmup,
            "range_generation": "span=10^(i%9-4), offset=(i%3==0 ? 0 : i*1e6), i in 0..ranges",
        },
        "timed_operations": ["AutoLocator::tick_values", "ScalarFormatter::format"],
        "excluded": ["process startup", "range construction", "locator/formatter construction", "JSON output", "file I/O"],
        "samples_ns": samples_ns,
        "median_ns": median_ns,
        "p95_ns": p95_ns,
        "p99_ns": p99_ns,
        "ns_per_range_median": median_ns.map(|value| value / config.ranges as f64),
        "min_ns": sorted.first().copied(),
        "max_ns": sorted.last().copied(),
        "checksum": checksum,
        "status": "MEASURED_NOT_EVALUATED",
    });
    let text = serde_json::to_string_pretty(&result)?;
    if let Some(output) = config.output {
        if let Some(parent) = output.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&output, text.clone() + "\n")?;
        println!("wrote {}", output.display());
    }
    println!("{text}");
    Ok(())
}

struct Config {
    ranges: usize,
    repetitions: usize,
    warmup: usize,
    bins: usize,
    output: Option<PathBuf>,
}

impl Config {
    fn parse() -> Result<Self, Box<dyn Error>> {
        let mut config = Self {
            ranges: 1000,
            repetitions: 100,
            warmup: 10,
            bins: 9,
            output: None,
        };
        let mut args = env::args().skip(1);
        while let Some(argument) = args.next() {
            match argument.as_str() {
                "--ranges" => config.ranges = parse_usize(args.next(), "--ranges")?,
                "--repetitions" => config.repetitions = parse_usize(args.next(), "--repetitions")?,
                "--warmup" => config.warmup = parse_usize(args.next(), "--warmup")?,
                "--bins" => config.bins = parse_usize(args.next(), "--bins")?,
                "--output" => {
                    config.output = Some(PathBuf::from(
                        args.next().ok_or("missing value for --output")?,
                    ))
                }
                "--help" | "-h" => {
                    println!(
                        "usage: bench [--ranges N] [--repetitions N] [--warmup N] [--bins N] [--output PATH]"
                    );
                    std::process::exit(0);
                }
                other => return Err(format!("unknown argument: {other}").into()),
            }
        }
        if config.ranges == 0 || config.repetitions == 0 {
            return Err("ranges and repetitions must be positive".into());
        }
        if !(1..=9).contains(&config.bins) {
            return Err("bins must be in 1..=9 for AutoLocator".into());
        }
        Ok(config)
    }
}

fn parse_usize(value: Option<String>, name: &str) -> Result<usize, Box<dyn Error>> {
    let value = value.ok_or_else(|| format!("missing value for {name}"))?;
    value
        .parse()
        .map_err(|error| format!("invalid value for {name}: {error}").into())
}

fn make_ranges(count: usize) -> Result<Vec<AxisRange>, Box<dyn Error>> {
    let mut ranges = Vec::with_capacity(count);
    for index in 0..count {
        let span = 10.0_f64.powi((index % 9) as i32 - 4);
        let offset = if index % 3 == 0 {
            0.0
        } else {
            index as f64 * 1e6
        };
        ranges.push(AxisRange::new(offset, offset + span)?);
    }
    Ok(ranges)
}

fn workload(
    ranges: &[AxisRange],
    locator: &AutoLocator,
    formatter: &ScalarFormatter,
) -> Result<usize, Box<dyn Error>> {
    let mut checksum = 0_usize;
    for &range in ranges {
        let ticks = locator.tick_values(range)?;
        let formatted = formatter.format(&ticks, range)?;
        checksum = checksum.wrapping_add(ticks.len());
        checksum = checksum.wrapping_add(formatted.labels().iter().map(String::len).sum());
    }
    Ok(checksum)
}

fn median(sorted: &[u64]) -> Option<f64> {
    if sorted.is_empty() {
        return None;
    }
    let middle = sorted.len() / 2;
    if sorted.len().is_multiple_of(2) {
        Some((sorted[middle - 1] as f64 + sorted[middle] as f64) / 2.0)
    } else {
        Some(sorted[middle] as f64)
    }
}

fn nearest_rank(sorted: &[u64], fraction: f64) -> Option<u64> {
    if sorted.is_empty() {
        return None;
    }
    let rank = (fraction * sorted.len() as f64).ceil() as usize;
    let index = rank.saturating_sub(1).min(sorted.len() - 1);
    Some(sorted[index])
}
