//! C03 resource-lifecycle probe and gate driver.
//!
//! Three entry points over one spec:
//!
//! * `probe <spec.json> <new-result.json> <standard-sha256> <source-sha256>
//!   <lock-sha256>` drives the GPU renderer through the cold / steady / update /
//!   release / rebuild / churn phases plus the expanded lifecycle scenarios and
//!   records the typed work counters of each frame. Release builds only. The
//!   hashes are written into the result at production time; they are never
//!   supplied by a later seal.
//! * `seal <result.json> <new-envelope.json>` binds a result to its own
//!   production provenance and exact bytes. It refuses results without
//!   production provenance.
//! * `gate <spec.json> <result.json> <standard-sha256> <source-sha256>
//!   [envelope.json] [budget.json]` re-derives the verdict from recorded
//!   evidence and the pending or frozen budget. It never touches the GPU.
//!
//! The gate module is the exact text of `tools/plotq-acceptance/src/resources/`,
//! included by path so the standalone driver and the adapter compile the same
//! source.
#[path = "../../../tools/plotq-acceptance/src/resources/mod.rs"]
mod resources;

mod probe;

use sha2::{Digest, Sha256};
use std::{env, error::Error, fs, io::Write};

const USAGE: &str = "usage: probe <spec.json> <new-result.json> <standard-sha256> <source-sha256> <lock-sha256> | seal <result.json> <new-envelope.json> | gate <spec.json> <result.json> <standard-sha256> <source-sha256> [envelope.json] [budget.json]";

fn main() -> Result<(), Box<dyn Error>> {
    let mut arguments = env::args().skip(1);
    let operation = arguments.next().ok_or(USAGE)?;
    match operation.as_str() {
        "probe" => {
            let spec_path = arguments.next().ok_or(USAGE)?;
            let result_path = arguments.next().ok_or(USAGE)?;
            let standard_sha256 = arguments.next().ok_or(USAGE)?;
            let source_sha256 = arguments.next().ok_or(USAGE)?;
            let lock_sha256 = arguments.next().ok_or(USAGE)?;
            if arguments.next().is_some() {
                return Err(USAGE.into());
            }
            for value in [&standard_sha256, &source_sha256, &lock_sha256] {
                if !valid_sha256(value) {
                    return Err(
                        "standard, source and lock identities must be SHA-256 values".into(),
                    );
                }
            }
            probe::run(
                fs::read(spec_path)?,
                &result_path,
                probe::Identities {
                    standard_sha256,
                    source_sha256,
                    lock_sha256,
                },
            )
        }
        "seal" => {
            let result_path = arguments.next().ok_or(USAGE)?;
            let envelope_path = arguments.next().ok_or(USAGE)?;
            if arguments.next().is_some() {
                return Err(USAGE.into());
            }
            seal(&result_path, &envelope_path)
        }
        "gate" => {
            let spec_path = arguments.next().ok_or(USAGE)?;
            let result_path = arguments.next().ok_or(USAGE)?;
            let standard_sha256 = arguments.next().ok_or(USAGE)?;
            let source_sha256 = arguments.next().ok_or(USAGE)?;
            if !valid_sha256(&standard_sha256) || !valid_sha256(&source_sha256) {
                return Err("expected standard/source identities must be SHA-256 values".into());
            }
            let envelope_path = arguments.next();
            let budget_path = arguments.next();
            if arguments.next().is_some() {
                return Err(USAGE.into());
            }
            let spec_bytes = fs::read(&spec_path)?;
            let result_bytes = fs::read(&result_path)?;
            let envelope = envelope_path
                .map(|path| -> Result<resources::Envelope, Box<dyn Error>> {
                    Ok(serde_json::from_slice(&fs::read(path)?)?)
                })
                .transpose()?;
            let budget = budget_path
                .map(
                    |path| -> Result<resources::ResourceBudget, Box<dyn Error>> {
                        Ok(serde_json::from_slice(&fs::read(path)?)?)
                    },
                )
                .transpose()?
                .unwrap_or_default();
            let verdict = gate(
                &spec_bytes,
                &result_bytes,
                envelope.as_ref(),
                budget,
                &standard_sha256,
                &source_sha256,
            )?;
            std::process::exit(match verdict {
                resources::Verdict::Pass => 0,
                resources::Verdict::Fail => 1,
                resources::Verdict::ReviewRequired => 2,
                resources::Verdict::NotRun => 3,
            });
        }
        _ => Err(USAGE.into()),
    }
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn expected_lock_sha256() -> Result<String, Box<dyn Error>> {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.lock");
    Ok(format!("{:x}", Sha256::digest(fs::read(path)?)))
}

fn seal(result_path: &str, envelope_path: &str) -> Result<(), Box<dyn Error>> {
    let result_bytes = fs::read(result_path)?;
    let result: resources::ProbeResult = serde_json::from_slice(&result_bytes)?;
    let provenance = result
        .provenance
        .as_ref()
        .ok_or("result has no production-time provenance; rerun the probe instead of sealing it")?;
    if !valid_sha256(&provenance.standard_sha256)
        || !valid_sha256(&provenance.source_sha256)
        || !valid_sha256(&provenance.spec_sha256)
        || !valid_sha256(&provenance.lock_sha256)
        || !valid_sha256(&provenance.program_sha256)
    {
        return Err("result provenance contains an invalid identity".into());
    }
    let envelope = serde_json::json!({
        "schema_version": result.schema_version,
        "standard_sha256": provenance.standard_sha256,
        "source_sha256": provenance.source_sha256,
        "spec_sha256": provenance.spec_sha256,
        "result_sha256": format!("{:x}", Sha256::digest(&result_bytes)),
        "program_sha256": provenance.program_sha256,
        "lock_sha256": provenance.lock_sha256,
        "produced_unix_seconds": provenance.produced_unix_seconds,
    });
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(envelope_path)?;
    file.write_all(&serde_json::to_vec_pretty(&envelope)?)?;
    Ok(())
}

fn gate(
    spec_bytes: &[u8],
    result_bytes: &[u8],
    envelope: Option<&resources::Envelope>,
    budget: resources::ResourceBudget,
    standard: &str,
    source: &str,
) -> Result<resources::Verdict, Box<dyn Error>> {
    let spec: resources::ProbeSpec = serde_json::from_slice(spec_bytes)?;
    let result: resources::ProbeResult = serde_json::from_slice(result_bytes)?;
    let spec_sha256 = format!("{:x}", Sha256::digest(spec_bytes));
    let result_sha256 = format!("{:x}", Sha256::digest(result_bytes));
    let frozen = resources::FrozenProbe {
        spec_sha256: spec_sha256.clone(),
        path_count: u32::try_from(spec.paths.len() + spec.lines.len())?,
        rounds: spec.rounds,
    };
    let expected_lock = expected_lock_sha256()?;
    let (verdict, details) = resources::assess(
        &frozen,
        budget,
        envelope,
        &spec,
        &spec_sha256,
        &result_sha256,
        Some(&result),
        standard,
        source,
        &expected_lock,
    );
    println!("{}", verdict.id());
    for detail in details {
        println!("  {detail}");
    }
    Ok(verdict)
}
