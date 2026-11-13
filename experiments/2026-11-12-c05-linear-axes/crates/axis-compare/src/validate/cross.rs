//! Cross-file identity checks between one oracle output and one candidate
//! output. Runs after each file has passed its own gates.

use std::collections::BTreeSet;

use crate::model::{CandidateFile, Issue, OracleFile};

pub(crate) fn cross_check(oracle: &OracleFile, candidate: &CandidateFile) -> Vec<Issue> {
    let mut issues = Vec::new();
    if oracle.suite_id != candidate.suite_id {
        issues.push(Issue::error(
            "cross_suite",
            "identity",
            "oracle and candidate suite ids differ",
        ));
    }
    if oracle.identity.scenes_sha256 != candidate.identity.scenes_sha256 {
        issues.push(Issue::error(
            "cross_scenes_sha",
            "identity.scenes_sha256",
            "oracle and candidate input hashes differ",
        ));
    }
    let oracle_ids: BTreeSet<&str> = oracle.scenes.iter().map(|s| s.id.as_str()).collect();
    let candidate_ids: BTreeSet<&str> = candidate.scenes.iter().map(|s| s.id.as_str()).collect();
    if oracle_ids != candidate_ids {
        issues.push(Issue::error(
            "cross_scene_ids",
            "scenes",
            "oracle and candidate scene ids differ",
        ));
    }
    let skipped: BTreeSet<&str> = oracle.skipped_rejects.iter().map(String::as_str).collect();
    let rejected: BTreeSet<&str> = candidate.rejections.iter().map(|r| r.id.as_str()).collect();
    if skipped != rejected {
        issues.push(Issue::error(
            "cross_rejects",
            "rejections",
            "oracle skipped rejects and candidate rejections differ",
        ));
    }
    issues
}
