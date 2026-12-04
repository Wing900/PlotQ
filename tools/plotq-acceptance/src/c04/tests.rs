use super::*;
use serde_json::json;
#[test]
fn image_inventory_distinguishes_frozen_logical_rows_and_rejects_missing_or_duplicate_frames() {
    let input = json!({"scenes":[{"name":"pixels","frames":[{}]}, {"name":"logic","image":false}]});
    let rows = vec![
        json!({"scene":"pixels","frame":0,"path":"pixels/frame-0","status":"REVIEW_REQUIRED"}),
        json!({"scene":"logic","status":"NOT_APPLICABLE"}),
    ];
    assert_eq!(
        image_inventory::validate(&input, &rows, 1)
            .unwrap_or_else(|error| panic!("inventory: {error}"))
            .len(),
        1
    );
    assert!(image_inventory::validate(&input, &rows[..1], 1).is_err());
    let mut duplicate = rows.clone();
    duplicate.push(rows[0].clone());
    assert!(image_inventory::validate(&input, &duplicate, 1).is_err());
    let mut hidden = rows;
    hidden[0]["status"] = json!("NOT_APPLICABLE");
    assert!(image_inventory::validate(&input, &hidden, 1).is_err());
}
#[test]
fn image_limits_reject_missing_and_nonfinite_metrics() {
    let limits = profile::ImageLimits {
        max_mae: 1.,
        max_rmse: 2.,
        max_changed_fraction: 0.1,
        max_bbox_px: 1.,
        min_ssim: 0.98,
    };
    assert!(images::check_limits(&json!({}), &limits).is_err());
    let good = json!({"rgb_mae":0.,"rgb_rmse":0.,"changed_pixel_fraction":0.,"bbox_px":0.,"ssim":1.,"alpha_equal":true});
    assert!(images::check_limits(&good, &limits).is_ok());
    let mut bad = good.clone();
    bad["ssim"] = json!(0.97);
    assert!(images::check_limits(&bad, &limits).is_err());
    let mut bad = good.clone();
    bad["bbox_px"] = json!(2.);
    assert!(images::check_limits(&bad, &limits).is_err());
    let mut bad = good;
    bad["alpha_equal"] = json!(false);
    assert!(images::check_limits(&bad, &limits).is_err());
}
#[test]
fn missing_receipt_is_never_accepted() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .unwrap_or(Path::new("."));
    let standard = root.join("acceptance/standards/c04-frame-v1.json");
    let profile = Profile::load(root, &standard).unwrap_or_else(|error| panic!("profile: {error}"));
    let report = assess::evaluate(root, &standard, &profile, &root.join("tmp/no-c04-evidence"))
        .unwrap_or_else(|error| panic!("evaluate: {error}"));
    assert_eq!(report.status, crate::Status::NotRun);
}

#[test]
fn surface_does_not_trust_a_pass_label() {
    assert!(
        assess::check_surface_report(
            &json!({"status":"PASS","completed_phases":20,"pixel_readback_calls":0,"records":[]})
        )
        .is_err()
    );
}

// These synthetic receipts exercise metadata validation only; no device or
// child command runs and all non-engineering acceptance phases remain NOT_RUN.
fn receipt_fixture(name: &str) -> crate::Result<(PathBuf, PathBuf, Profile, receipt::Receipt)> {
    use crate::{FileIdentity, inventory_hash, sha256, source_identity};
    let project = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .ok_or("project root missing")?;
    let root = project
        .join("tmp/c04-acceptance-fixtures")
        .join(format!("{}-{name}", std::process::id()));
    fs::create_dir_all(root.join("evidence/logs"))?;
    fs::write(
        root.join("Cargo.toml"),
        "[package]\nname = \"c04-receipt-fixture\"\nversion = \"0.0.0\"\n",
    )?;
    let standard = root.join("profile.json");
    let bytes = fs::read(project.join("acceptance/standards/c04-frame-v1.json"))?;
    fs::write(&standard, &bytes)?;
    let profile: Profile = serde_json::from_slice(&bytes)?;
    let flags = collect::Flags::default();
    let evidence = root.join("evidence");
    let expected = commands::plan(&root, &evidence, &profile, flags, &"0".repeat(40))?;
    let mut records = Vec::new();
    for (index, (program, args)) in expected[0].commands.iter().enumerate() {
        let stdout = format!("logs/c04-engineering-{index}.stdout.log");
        let stderr = format!("logs/c04-engineering-{index}.stderr.log");
        fs::write(
            evidence.join(&stdout),
            "synthetic metadata fixture; command NOT EXECUTED\n",
        )?;
        fs::write(evidence.join(&stderr), "")?;
        records.push(crate::evidence::CommandReceipt {
            id: format!("c04-engineering-{index}"),
            program: program.clone(),
            args: args.clone(),
            exit_code: Some(0),
            timed_out: false,
            stdout_sha256: sha256(&evidence.join(&stdout))?,
            stderr_sha256: sha256(&evidence.join(&stderr))?,
            stdout_path: stdout,
            stderr_path: stderr,
        });
    }
    let source_files: Vec<FileIdentity> = source_identity(&root)?;
    let source = inventory_hash(&source_files)?;
    let receipt = receipt::Receipt {
        schema_version: 1,
        profile_sha256: sha256(&standard)?,
        source_before: source.clone(),
        source_after: source,
        source_files,
        stages: vec![receipt::Stage {
            id: "engineering".into(),
            commands: records,
            files: Vec::new(),
        }],
        flags,
        commit_label: "0".repeat(40),
    };
    Ok((root, standard, profile, receipt))
}
#[test]
fn receipt_rejects_altered_command() -> crate::Result<()> {
    let (root, standard, profile, mut receipt) = receipt_fixture("command")?;
    assert!(
        receipt
            .verify(&root, &standard, &profile, &root.join("evidence"))
            .is_ok()
    );
    receipt.stages[0].commands[0]
        .args
        .push("--not-approved".into());
    assert!(
        receipt
            .verify(&root, &standard, &profile, &root.join("evidence"))
            .is_err()
    );
    Ok(())
}
#[test]
fn receipt_rejects_changed_log() -> crate::Result<()> {
    let (root, standard, profile, receipt) = receipt_fixture("log")?;
    fs::write(
        root.join("evidence")
            .join(&receipt.stages[0].commands[0].stdout_path),
        "changed",
    )?;
    assert!(
        receipt
            .verify(&root, &standard, &profile, &root.join("evidence"))
            .is_err()
    );
    Ok(())
}
#[test]
fn receipt_rejects_changed_source() -> crate::Result<()> {
    let (root, standard, profile, receipt) = receipt_fixture("source")?;
    fs::write(root.join("Cargo.toml"), "changed source")?;
    assert!(
        receipt
            .verify(&root, &standard, &profile, &root.join("evidence"))
            .is_err()
    );
    Ok(())
}
#[test]
fn receipt_rejects_omitted_successful_command() -> crate::Result<()> {
    let (root, standard, profile, mut receipt) = receipt_fixture("omitted")?;
    receipt.stages[0].commands.pop();
    assert!(
        receipt
            .verify(&root, &standard, &profile, &root.join("evidence"))
            .is_err()
    );
    Ok(())
}
