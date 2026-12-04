//! Fixed C04 phase execution, explicit opt-ins and a serialized GPU lease.
use super::{
    profile::Profile,
    receipt::{Receipt, Stage, inventory},
};
use crate::{Result, inventory_hash, runner, sha256, source_identity};
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
#[derive(Default, Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Flags {
    pub tests: bool,
    pub surface: bool,
    pub images: bool,
    pub resources: bool,
    pub benchmarks: bool,
}
impl Flags {
    pub fn any(&self) -> bool {
        self.tests || self.surface || self.images || self.resources || self.benchmarks
    }
}
struct Lease {
    path: PathBuf,
    bytes: Vec<u8>,
}
impl Lease {
    fn acquire(root: &Path) -> Result<Self> {
        use std::io::Write;
        let path = root.join("tmp/performance-investigation-tasks/gpu-benchmark.lock");
        fs::create_dir_all(path.parent().ok_or("GPU lease parent missing")?)?;
        let bytes = serde_json::to_vec(
            &serde_json::json!({"task":"cargo-accept-c04","pid":std::process::id()}),
        )?;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        file.write_all(&bytes)?;
        Ok(Self { path, bytes })
    }
}
impl Drop for Lease {
    fn drop(&mut self) {
        if fs::read(&self.path).ok().as_ref() == Some(&self.bytes) {
            let _ = fs::remove_file(&self.path);
        }
    }
}
use super::commands::Command;
fn phase(
    root: &Path,
    out: &Path,
    id: &str,
    commands: Vec<Command>,
    artifacts: &[&str],
) -> Result<Stage> {
    let mut records = Vec::new();
    for (index, (program, args)) in commands.into_iter().enumerate() {
        let name = if id == "semantics" {
            format!("c04-tests-{index}")
        } else {
            format!("c04-{id}-{index}")
        };
        println!("C04 execute {id}/{index}");
        let result = runner::launch(
            root,
            out,
            &name,
            Path::new(&program),
            &args,
            Duration::from_secs(300),
        )?;
        let good = !result.timed_out
            && (result.exit_code == Some(0) || id == "resources" && result.exit_code == Some(2));
        records.push(result);
        if !good {
            break;
        }
    }
    let mut files = Vec::new();
    for path in artifacts {
        files.extend(inventory(out, &out.join(path))?);
    }
    Ok(Stage {
        id: id.into(),
        commands: records,
        files,
    })
}
pub(super) fn stage_ok(stage: &Stage) -> bool {
    !stage.commands.is_empty()
        && stage.commands.iter().all(|c| {
            !c.timed_out
                && (c.exit_code == Some(0) || stage.id == "resources" && c.exit_code == Some(2))
        })
}
pub(super) fn run(
    root: &Path,
    standard: &Path,
    profile: &Profile,
    out: &Path,
    flags: Flags,
) -> Result<()> {
    let _lease = Lease::acquire(root)?;
    fs::create_dir(out.join("logs"))?;
    let label = std::process::Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(root)
        .output()?;
    if !label.status.success() {
        return Err("cannot identify C04 commit label".into());
    }
    let commit = String::from_utf8(label.stdout)?.trim().to_owned();
    let source_files = source_identity(root)?;
    let before = inventory_hash(&source_files)?;
    let mut stages = Vec::new();
    for step in super::commands::plan(root, out, profile, flags, &commit)? {
        let stage = phase(root, out, step.id, step.commands, &step.artifacts)?;
        let good = stage_ok(&stage);
        stages.push(stage);
        if !good {
            break;
        }
    }
    let receipt = Receipt {
        schema_version: 1,
        profile_sha256: sha256(standard)?,
        source_before: before,
        source_after: inventory_hash(&source_identity(root)?)?,
        source_files,
        stages,
        flags,
        commit_label: commit,
    };
    fs::write(
        out.join("c04-receipt.json"),
        serde_json::to_vec_pretty(&receipt)?,
    )?;
    Ok(())
}
