//! Compare PlotQ linear-axis ticks with an official Matplotlib fixture.
//!
//! Execution requires explicit user authorization. This binary never updates
//! the official fixture and writes only into a new output directory.

use std::env;
use std::error::Error;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use plotq_core::solve::{
    AutoLocator, AxisError, AxisRange, MaxNLocator, OffsetMode, Prune, ScalarFormatter,
};
use serde::{Deserialize, Serialize};

const TOLERANCE_POLICY: &str =
    "abs(rust-official) <= 32*f64::EPSILON*max(|rust|,|official|,f64::MIN_POSITIVE)";
const COMPARISON_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Deserialize)]
struct OfficialReport {
    schema_version: u32,
    reference: serde_json::Value,
    cases: Vec<OfficialCase>,
}

#[derive(Debug, Deserialize)]
struct OfficialCase {
    id: String,
    view: [f64; 2],
    tick_space: usize,
    locator: LocatorSpec,
    formatter: FormatterConfig,
    locs: Vec<f64>,
    locs_hex: Vec<String>,
    labels: Vec<String>,
    offset: String,
    offset_value: f64,
    order_of_magnitude: i32,
    format: String,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum LocatorSpec {
    Auto,
    MaxN {
        nbins: usize,
        #[serde(default)]
        steps: Option<Vec<f64>>,
        #[serde(default)]
        integer: bool,
        #[serde(default)]
        symmetric: bool,
        #[serde(default)]
        prune: PruneSpec,
        #[serde(default = "default_min_n_ticks")]
        min_n_ticks: usize,
    },
}

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
enum PruneSpec {
    #[default]
    None,
    Lower,
    Upper,
    Both,
}

#[derive(Debug, Deserialize)]
struct FormatterConfig {
    offset: OffsetSpec,
    scientific: bool,
    power_limits: [i32; 2],
    offset_threshold: usize,
    unicode_minus: bool,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum OffsetSpec {
    Auto,
    Disabled,
    Fixed { value: f64 },
}

#[derive(Debug, Serialize)]
struct ComparisonReport {
    schema_version: u32,
    official_report: String,
    official_reference: serde_json::Value,
    tolerance_policy: &'static str,
    acceptance: &'static str,
    summary: Summary,
    cases: Vec<CaseResult>,
}

#[derive(Debug, Serialize)]
struct Summary {
    total: usize,
    matched: usize,
    differed: usize,
}

#[derive(Debug, Serialize)]
struct CaseResult {
    id: String,
    status: &'static str,
    detail: String,
    official_ticks: usize,
    rust_ticks: usize,
    max_abs_error: Option<f64>,
    tick_values_match: bool,
    tick_values_exact: bool,
    official_locs: Vec<f64>,
    rust_locs: Vec<f64>,
    official_locs_hex: Vec<String>,
    rust_locs_hex: Vec<String>,
    labels_equal: bool,
    offset_equal: bool,
    offset_value_equal: bool,
    order_equal: bool,
    decimals_equal: bool,
    official_order: i32,
    rust_order: Option<i32>,
    official_format: String,
    official_labels: Vec<String>,
    rust_labels: Vec<String>,
    official_offset: String,
    rust_offset: String,
}

struct RustOutput {
    locs: Vec<f64>,
    labels: Vec<String>,
    offset: String,
    offset_value: f64,
    order: i32,
    decimals: usize,
}

fn default_min_n_ticks() -> usize {
    2
}

fn main() -> ExitCode {
    match run() {
        Ok(has_differences) => {
            if has_differences {
                ExitCode::from(1)
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(error) => {
            eprintln!("axis compare error: {error}");
            ExitCode::from(2)
        }
    }
}

fn run() -> Result<bool, Box<dyn Error>> {
    let mut args = env::args().skip(1);
    let input = args
        .next()
        .ok_or("usage: official_compare <official.json> <output-dir>")?;
    let output = args
        .next()
        .ok_or("usage: official_compare <official.json> <output-dir>")?;
    if args.next().is_some() {
        return Err("usage: official_compare <official.json> <output-dir>".into());
    }

    let input = PathBuf::from(input);
    let output = PathBuf::from(output);
    if output.exists() {
        return Err(format!("output directory already exists: {}", output.display()).into());
    }
    fs::create_dir_all(&output)?;

    let text = fs::read_to_string(&input)?;
    let official: OfficialReport = serde_json::from_str(&text)?;
    if official.schema_version != 1 {
        return Err(format!(
            "unsupported official fixture schema: {}",
            official.schema_version
        )
        .into());
    }

    let results: Vec<CaseResult> = official.cases.iter().map(compare_case).collect();
    let matched = results.iter().filter(|case| case.status == "MATCH").count();
    let differed = results.len() - matched;
    let report = ComparisonReport {
        schema_version: COMPARISON_SCHEMA_VERSION,
        official_report: input.display().to_string(),
        official_reference: official.reference,
        tolerance_policy: TOLERANCE_POLICY,
        acceptance: "NOT_EVALUATED",
        summary: Summary {
            total: results.len(),
            matched,
            differed,
        },
        cases: results,
    };

    let json_path = output.join("comparison.json");
    fs::write(&json_path, serde_json::to_string_pretty(&report)? + "\n")?;
    let markdown_path = output.join("comparison.md");
    fs::write(&markdown_path, render_markdown(&report))?;
    println!(
        "compared {} cases: {} match, {} differ; wrote {} and {}",
        report.summary.total,
        report.summary.matched,
        report.summary.differed,
        json_path.display(),
        markdown_path.display()
    );
    Ok(report.summary.differed != 0)
}

fn compare_case(case: &OfficialCase) -> CaseResult {
    let official_matches_labels = case.labels.clone();
    let official_offset = case.offset.clone();
    let official_order = case.order_of_magnitude;
    let official_format = case.format.clone();
    let official_ticks = case.locs.len();

    let run = || -> Result<RustOutput, AxisError> {
        let view = AxisRange::new(case.view[0], case.view[1])?;
        let locs = locator(case, view)?;
        let mut formatter = ScalarFormatter::new();
        formatter.set_use_offset(match &case.formatter.offset {
            OffsetSpec::Auto => OffsetMode::Auto,
            OffsetSpec::Disabled => OffsetMode::Disabled,
            OffsetSpec::Fixed { value } => OffsetMode::Fixed(*value),
        })?;
        formatter.set_scientific(case.formatter.scientific);
        formatter.set_power_limits((
            case.formatter.power_limits[0],
            case.formatter.power_limits[1],
        ));
        formatter.set_offset_threshold(case.formatter.offset_threshold);
        formatter.set_unicode_minus(case.formatter.unicode_minus);
        let formatted = formatter.format(&locs, view)?;
        Ok(RustOutput {
            locs,
            labels: formatted.labels().to_vec(),
            offset: formatted.offset().to_owned(),
            offset_value: formatted.offset_value(),
            order: formatted.order_of_magnitude(),
            decimals: formatted.decimals(),
        })
    };

    match run() {
        Ok(rust) => {
            let max_abs_error = max_error(&rust.locs, &case.locs);
            let tick_values_match = tick_values_match(&rust.locs, &case.locs);
            let tick_values_exact = rust.locs == case.locs;
            let labels_equal = rust.labels == case.labels;
            let offset_equal = rust.offset == case.offset;
            let offset_value_equal = close(rust.offset_value, case.offset_value);
            let order_equal = rust.order == case.order_of_magnitude;
            let official_decimals = parse_decimals(&case.format);
            let decimals_equal = official_decimals == Some(rust.decimals);
            let all_match = tick_values_match
                && labels_equal
                && offset_equal
                && offset_value_equal
                && order_equal
                && decimals_equal;

            let mut failures = Vec::new();
            if !tick_values_match {
                failures.push("tick values".to_owned());
            }
            if !labels_equal {
                failures.push("labels".to_owned());
            }
            if !offset_equal {
                failures.push("offset text".to_owned());
            }
            if !offset_value_equal {
                failures.push("offset value".to_owned());
            }
            if !order_equal {
                failures.push("order of magnitude".to_owned());
            }
            if !decimals_equal {
                failures.push("decimal precision".to_owned());
            }

            CaseResult {
                id: case.id.clone(),
                status: if all_match { "MATCH" } else { "DIFF" },
                detail: if all_match {
                    "all compared fields match".to_owned()
                } else {
                    format!("differences: {}", failures.join(", "))
                },
                official_ticks,
                rust_ticks: rust.locs.len(),
                max_abs_error,
                tick_values_match,
                tick_values_exact,
                official_locs: case.locs.clone(),
                rust_locs: rust.locs.clone(),
                official_locs_hex: case.locs_hex.clone(),
                rust_locs_hex: rust
                    .locs
                    .iter()
                    .map(|value| format!("{:016x}", value.to_bits()))
                    .collect(),
                labels_equal,
                offset_equal,
                offset_value_equal,
                order_equal,
                decimals_equal,
                official_order,
                rust_order: Some(rust.order),
                official_format,
                official_labels: official_matches_labels,
                rust_labels: rust.labels,
                official_offset,
                rust_offset: rust.offset,
            }
        }
        Err(error) => CaseResult {
            id: case.id.clone(),
            status: "DIFF",
            detail: format!("PlotQ error: {error}"),
            official_ticks,
            rust_ticks: 0,
            max_abs_error: None,
            tick_values_match: false,
            tick_values_exact: false,
            official_locs: case.locs.clone(),
            rust_locs: Vec::new(),
            official_locs_hex: case.locs_hex.clone(),
            rust_locs_hex: Vec::new(),
            labels_equal: false,
            offset_equal: false,
            offset_value_equal: false,
            order_equal: false,
            decimals_equal: false,
            official_order,
            rust_order: None,
            official_format,
            official_labels: official_matches_labels,
            rust_labels: Vec::new(),
            official_offset,
            rust_offset: String::new(),
        },
    }
}

fn locator(case: &OfficialCase, view: AxisRange) -> Result<Vec<f64>, AxisError> {
    match &case.locator {
        LocatorSpec::Auto => AutoLocator::with_tick_space(case.tick_space).tick_values(view),
        LocatorSpec::MaxN {
            nbins,
            steps,
            integer,
            symmetric,
            prune,
            min_n_ticks,
        } => {
            let mut locator = match steps {
                Some(steps) => MaxNLocator::with_steps(*nbins, steps)?,
                None => MaxNLocator::new(*nbins)?,
            };
            locator.set_integer(*integer);
            locator.set_symmetric(*symmetric);
            locator.set_prune(match prune {
                PruneSpec::None => Prune::None,
                PruneSpec::Lower => Prune::Lower,
                PruneSpec::Upper => Prune::Upper,
                PruneSpec::Both => Prune::Both,
            });
            locator.set_min_n_ticks(*min_n_ticks);
            locator.tick_values(view)
        }
    }
}

fn tolerance(actual: f64, expected: f64) -> f64 {
    32.0 * f64::EPSILON * actual.abs().max(expected.abs()).max(f64::MIN_POSITIVE)
}

fn close(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() <= tolerance(actual, expected)
}

fn tick_values_match(actual: &[f64], expected: &[f64]) -> bool {
    actual.len() == expected.len()
        && actual
            .iter()
            .zip(expected)
            .all(|(actual, expected)| close(*actual, *expected))
}

fn max_error(actual: &[f64], expected: &[f64]) -> Option<f64> {
    actual
        .iter()
        .zip(expected)
        .map(|(actual, expected)| (actual - expected).abs())
        .reduce(f64::max)
}

fn parse_decimals(format: &str) -> Option<usize> {
    let dot = format.find('.')?;
    let rest = &format[dot + 1..];
    let end = rest.find('f')?;
    rest[..end].parse().ok()
}

fn render_markdown(report: &ComparisonReport) -> String {
    let mut text = String::new();
    text.push_str("# PlotQ vs official Matplotlib linear ticks\n\n");
    text.push_str(&format!(
        "- Official fixture: `{}`\n",
        report.official_report
    ));
    text.push_str("- Acceptance: `NOT_EVALUATED` (comparison only)\n");
    text.push_str(&format!("- Tolerance: `{}`\n", report.tolerance_policy));
    text.push_str(&format!(
        "- Result: {} total, {} match, {} differ\n\n",
        report.summary.total, report.summary.matched, report.summary.differed
    ));
    text.push_str("| case | status | ticks official/PlotQ | max abs error | labels | offset | order | decimals |\n");
    text.push_str("|---|---|---:|---:|---|---|---|---|\n");
    for case in &report.cases {
        let error = case
            .max_abs_error
            .map(|value| format!("{value:.6e}"))
            .unwrap_or_else(|| "n/a".to_owned());
        text.push_str(&format!(
            "| `{}` | {} | {}/{} | {} | {} | {} | {} | {} |\n",
            case.id,
            case.status,
            case.official_ticks,
            case.rust_ticks,
            error,
            if case.labels_equal { "equal" } else { "DIFF" },
            if case.offset_equal { "equal" } else { "DIFF" },
            if case.order_equal { "equal" } else { "DIFF" },
            if case.decimals_equal { "equal" } else { "DIFF" },
        ));
    }
    text.push_str("\n`MATCH` means this comparison matched; it is not product acceptance or a performance claim.\n");
    text
}
