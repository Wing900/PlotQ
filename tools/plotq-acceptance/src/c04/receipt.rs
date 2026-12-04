//! Content-bound execution receipts, shared with the existing acceptance runner.
use crate::evidence::CommandReceipt;
use crate::{FileIdentity, Result, inventory_hash, sha256, source_identity, workspace_path};
use serde::{Deserialize, Serialize};
use std::{fs, path::Path};
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Stage {
    pub id: String,
    pub commands: Vec<CommandReceipt>,
    pub files: Vec<FileIdentity>,
}
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Receipt {
    pub schema_version: u32,
    pub profile_sha256: String,
    pub source_before: String,
    pub source_after: String,
    pub source_files: Vec<FileIdentity>,
    pub stages: Vec<Stage>,
    pub flags: super::collect::Flags,
    pub commit_label: String,
}
impl Receipt {
    pub fn verify(
        &self,
        root: &Path,
        profile: &Path,
        configuration: &super::profile::Profile,
        evidence: &Path,
    ) -> Result<()> {
        if self.schema_version != 1 || self.profile_sha256 != sha256(profile)? {
            return Err("C04 profile identity differs".into());
        }
        let current = inventory_hash(&source_identity(root)?)?;
        if self.source_before != self.source_after
            || self.source_before != current
            || inventory_hash(&self.source_files)? != current
        {
            return Err("C04 source is stale or changed during execution".into());
        }
        let expected = super::commands::plan(
            root,
            evidence,
            configuration,
            self.flags,
            &self.commit_label,
        )?;
        let mut seen = std::collections::HashSet::new();
        for stage in &self.stages {
            if !seen.insert(&stage.id)
                || ![
                    "engineering",
                    "semantics",
                    "surface",
                    "images",
                    "resources",
                    "performance",
                ]
                .contains(&stage.id.as_str())
            {
                return Err("unknown/duplicate C04 stage".into());
            }
            if stage.commands.is_empty() {
                return Err("C04 stage has no commands".into());
            }
            let wanted = expected
                .iter()
                .find(|wanted| wanted.id == stage.id)
                .ok_or("C04 stage was not authorized")?;
            if stage.commands.len() > wanted.commands.len()
                || super::collect::stage_ok(stage) && stage.commands.len() != wanted.commands.len()
            {
                return Err("C04 fixed command inventory differs".into());
            }
            for (index, (actual, (program, args))) in
                stage.commands.iter().zip(&wanted.commands).enumerate()
            {
                let id = if stage.id == "semantics" {
                    format!("c04-tests-{index}")
                } else {
                    format!("c04-{}-{index}", stage.id)
                };
                if actual.program != *program || actual.args != *args || actual.id != id {
                    return Err("C04 command differs from fixed plan".into());
                }
            }
            let mut current = Vec::new();
            for path in &wanted.artifacts {
                current.extend(inventory(evidence, &evidence.join(path))?);
            }
            let mut declared: Vec<_> = stage.files.iter().map(|f| (&f.path, &f.sha256)).collect();
            let mut current: Vec<_> = current.iter().map(|f| (&f.path, &f.sha256)).collect();
            declared.sort();
            current.sort();
            if declared != current {
                return Err("C04 artifact inventory differs".into());
            }
            for command in &stage.commands {
                for (name, hash) in [
                    (&command.stdout_path, &command.stdout_sha256),
                    (&command.stderr_path, &command.stderr_sha256),
                ] {
                    if sha256(&workspace_path(evidence, name)?)? != *hash {
                        return Err("C04 command log was tampered".into());
                    }
                }
            }
            for f in &stage.files {
                if sha256(&workspace_path(evidence, &f.path)?)? != f.sha256 {
                    return Err(format!("C04 evidence differs: {}", f.path).into());
                }
            }
        }
        Ok(())
    }
}
pub(super) fn inventory(evidence: &Path, path: &Path) -> Result<Vec<FileIdentity>> {
    let mut items = Vec::new();
    fn visit(root: &Path, path: &Path, items: &mut Vec<FileIdentity>) -> Result<()> {
        if !path.exists() {
            return Ok(());
        }
        if path.symlink_metadata()?.file_type().is_symlink() {
            return Err("C04 evidence symlinks unsupported".into());
        }
        if path.is_dir() {
            for entry in fs::read_dir(path)? {
                visit(root, &entry?.path(), items)?;
            }
        } else {
            items.push(FileIdentity {
                path: path
                    .strip_prefix(root)?
                    .to_string_lossy()
                    .replace('\\', "/"),
                sha256: sha256(path)?,
            });
        }
        Ok(())
    }
    visit(evidence, path, &mut items)?;
    items.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(items)
}
