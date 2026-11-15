//! One source of truth for fixed C04 execution and receipt validation.
use super::{collect::Flags, profile::Profile};
use crate::Result;
use std::path::Path;
pub(super) type Command = (String, Vec<String>);
pub(super) struct StagePlan {
    pub id: &'static str,
    pub commands: Vec<Command>,
    pub artifacts: Vec<&'static str>,
}
fn cargo(args: &[&str]) -> Command {
    ("cargo".into(), args.iter().map(|v| (*v).into()).collect())
}
fn engineering(flags: Flags) -> Vec<Command> {
    let mut commands = vec![
        cargo(&["fmt", "--all", "--", "--check"]),
        cargo(&["build", "-p", "matplotlib-gx-core", "--lib", "--locked"]),
        cargo(&[
            "clippy",
            "-p",
            "matplotlib-gx-core",
            "--all-features",
            "--all-targets",
            "--locked",
            "--",
            "-D",
            "warnings",
        ]),
    ];
    if flags.surface {
        commands.push(cargo(&[
            "build",
            "--manifest-path",
            "experiments/2026-11-15-c04-surface-probe/Cargo.toml",
            "--locked",
            "--target-dir",
            "output/build/cargo",
        ]));
    }
    if flags.images || flags.benchmarks {
        commands.push(cargo(&[
            "build",
            "--release",
            "--manifest-path",
            "experiments/2026-11-12-c04-order-clip/gx-driver/Cargo.toml",
            "--locked",
            "--bins",
            "--target-dir",
            "output/build/cargo",
        ]));
    }
    commands
}
fn semantics() -> Vec<Command> {
    let common = [
        "test",
        "-p",
        "matplotlib-gx-core",
        "--all-features",
        "--locked",
    ];
    let commands = vec![
        cargo(&[common.as_slice(), &["--lib", "--", "--test-threads=1"]].concat()),
        cargo(
            &[
                common.as_slice(),
                &[
                    "--test",
                    "c04_order_contract",
                    "--test",
                    "c04_clip_contract",
                    "--test",
                    "c04_frame_contract",
                    "--test",
                    "c04_order_clip_contract",
                    "--test",
                    "c04_composite_contract",
                    "--test",
                    "depth_route_contract",
                    "--test",
                    "scheduling_abi_contract",
                    "--test",
                    "scheduling_policy_contract",
                    "--",
                    "--test-threads=1",
                ],
            ]
            .concat(),
        ),
        cargo(
            &[
                common.as_slice(),
                &["--lib", "--", "--ignored", "--test-threads=1"],
            ]
            .concat(),
        ),
        cargo(
            &[
                common.as_slice(),
                &[
                    "--test",
                    "depth_route_contract",
                    "--",
                    "--ignored",
                    "--test-threads=1",
                ],
            ]
            .concat(),
        ),
        cargo(
            &[
                common.as_slice(),
                &[
                    "--test",
                    "gpu_line_contract",
                    "--test",
                    "gpu_curve_contract",
                    "--",
                    "--test-threads=1",
                ],
            ]
            .concat(),
        ),
    ];
    commands
}
fn image_commands(root: &Path, out: &Path, profile: &Profile, commit: &str) -> Vec<Command> {
    let mut commands = Vec::new();
    let python = root
        .join(".venv-baseline/Scripts/python.exe")
        .to_string_lossy()
        .into_owned();
    for suite in &profile.image_suites {
        let directory = out.join(&suite.id).to_string_lossy().into_owned();
        commands.push((
            python.clone(),
            vec![
                "experiments/2026-11-12-c04-order-clip/reference/agg_image_reference.py".into(),
                suite.input.path.clone(),
                "--run".into(),
                directory.clone(),
                "--source-commit".into(),
                commit.to_owned(),
            ],
        ));
        let binary = if suite.id == "order" {
            "c04-order-clip-driver.exe"
        } else {
            "c04-composite-driver.exe"
        };
        commands.push((
            root.join("output/build/cargo/release")
                .join(binary)
                .to_string_lossy()
                .into(),
            vec![
                suite.input.path.clone(),
                directory.clone(),
                "--source-commit".into(),
                commit.to_owned(),
            ],
        ));
        commands.push((
            python.clone(),
            vec![
                "experiments/2026-11-12-c04-order-clip/compare/compare_c04_images.py".into(),
                suite.input.path.clone(),
                "--run".into(),
                directory,
            ],
        ));
    }
    commands
}
pub(super) fn plan(
    root: &Path,
    out: &Path,
    profile: &Profile,
    flags: Flags,
    commit: &str,
) -> Result<Vec<StagePlan>> {
    let mut stages = vec![StagePlan {
        id: "engineering",
        commands: engineering(flags),
        artifacts: vec![],
    }];
    if flags.tests {
        stages.push(StagePlan {
            id: "semantics",
            commands: semantics(),
            artifacts: vec![],
        });
    }
    if flags.surface {
        stages.push(StagePlan {
            id: "surface",
            commands: vec![(
                root.join("output/build/cargo/debug/gx-c04-surface-probe.exe")
                    .to_string_lossy()
                    .into(),
                vec![out.join("surface.json").to_string_lossy().into()],
            )],
            artifacts: vec!["surface.json"],
        });
    }
    if flags.images {
        stages.push(StagePlan {
            id: "images",
            commands: image_commands(root, out, profile, commit),
            artifacts: vec!["order", "composite"],
        });
    }
    if flags.resources {
        stages.push(StagePlan {
            id: "resources",
            commands: vec![(
                std::env::current_exe()?.to_string_lossy().into(),
                vec![
                    "resources".into(),
                    "--standard".into(),
                    profile.resources_standard.path.clone(),
                    "--output".into(),
                    out.join("resources").to_string_lossy().into(),
                    "--execute".into(),
                ],
            )],
            artifacts: vec!["resources"],
        });
    }
    if flags.benchmarks {
        stages.push(StagePlan {
            id: "performance",
            commands: vec![(
                root.join(".venv-baseline/Scripts/python.exe")
                    .to_string_lossy()
                    .into(),
                vec![
                    "experiments/2026-11-12-c04-order-clip/benchmark/run_paired.py".into(),
                    "--run".into(),
                    out.join("performance").to_string_lossy().into(),
                    "--rounds".into(),
                    profile.min_paired_rounds.to_string(),
                ],
            )],
            artifacts: vec!["performance"],
        });
    }
    Ok(stages)
}
