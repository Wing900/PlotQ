//! CLI entry point. Parses the fixed argument set and hands off to the suite.

mod baseline;
mod capacity;
mod clip_bounds;
mod config;
mod descriptors;
mod expanded;
mod fixtures;
mod gpu;
mod image;
mod indirect;
mod indirect_suite;
mod lifecycle;
mod metrics;
mod nan_semantics;
mod oracle;
mod phase_attribution;
mod records;
mod diagnose;
mod restore;
mod shared;
mod stream;
mod suite;
mod updates;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match parse(&args) {
        Ok(command) => {
            let code = match command {
                Command::Run { suite, out } => match suite::run(&suite, &out) {
                    Ok(report) => {
                        println!("{report}");
                        report.exit_code()
                    }
                    Err(error) => {
                        eprintln!("gx-text-core-route: {error}");
                        2
                    }
                },
                Command::Help => {
                    println!("{USAGE}");
                    0
                }
            };
            std::process::exit(code);
        }
        Err(error) => {
            eprintln!("gx-text-core-route: {error}\n\n{USAGE}");
            std::process::exit(2);
        }
    }
}

const USAGE: &str = "\
usage: gx-text-core-route run --suite <all|oracle|indirect|capacity|updates|lifecycle|stream|restore> --out <dir>

  --suite all        every experiment, failures isolated and recorded
  --suite oracle     experiment A only
  --suite clip       experiment A6 (open clip bounds) only
  --suite indirect   experiment B only
  --suite capacity   experiment C only
  --suite updates    experiment D only
  --suite lifecycle  the shared lifecycle and negative controls only
  --suite stream     the streaming B3 build-cost mode only
  --suite restore    the pixel-level change-and-restore check only
  --out <dir>        absolute output directory for this run
";

/// One parsed command.
enum Command {
    Run { suite: String, out: std::path::PathBuf },
    Help,
}

fn parse(args: &[String]) -> Result<Command, String> {
    let mut iter = args.iter();
    let Some(first) = iter.next() else {
        return Err("missing command".to_string());
    };
    if first == "--help" || first == "-h" || first == "help" {
        return Ok(Command::Help);
    }
    if first != "run" {
        return Err(format!("unknown command `{first}`"));
    }
    let mut suite: Option<String> = None;
    let mut out: Option<std::path::PathBuf> = None;
    while let Some(flag) = iter.next() {
        match flag.as_str() {
            "--suite" => {
                let value = iter.next().ok_or("--suite needs a value")?;
                suite = Some(value.clone());
            }
            "--out" => {
                let value = iter.next().ok_or("--out needs a value")?;
                out = Some(std::path::PathBuf::from(value));
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }
    let suite = suite.ok_or("missing --suite")?;
    let out = out.ok_or("missing --out")?;
    if !matches!(
        suite.as_str(),
        "all" | "oracle" | "clip" | "indirect" | "capacity" | "updates" | "lifecycle" | "stream" | "restore" | "diagnose" | "retained-motion" | "retained-reference"
    ) {
        return Err(format!("unknown suite `{suite}`"));
    }
    Ok(Command::Run { suite, out })
}
