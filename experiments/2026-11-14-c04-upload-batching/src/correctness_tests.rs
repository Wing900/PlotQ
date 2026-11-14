use super::*;
use crate::input::{
    INSTANCE_STRIDE_BYTES, Layout, LeaseLayout, POINT_STRIDE_BYTES, RUN_ID_STRIDE_BYTES, SceneSpec,
    UNIFORM_SLOT_BYTES, UpdateMode, frame_writes, leases_for,
};
use crate::span::{OwnedRange, analyse_u1, plan_u0, plan_u2, prior_frame};

fn sizes(scene: &SceneSpec) -> [u64; 4] {
    let leases = leases_for(scene);
    let high = leases
        .iter()
        .map(|lease| lease.point_offset + lease.point_capacity)
        .max()
        .unwrap_or(0)
        .max(crate::input::MIN_POINT_CAPACITY);
    [
        high * POINT_STRIDE_BYTES,
        high * RUN_ID_STRIDE_BYTES,
        scene.lines as u64 * UNIFORM_SLOT_BYTES,
        scene.lines as u64 * INSTANCE_STRIDE_BYTES,
    ]
}

/// Padding this frame owns, with the bytes already in the buffer.
///
/// The lease tail holds whatever the previous frame left there, so the
/// declaration carries that content. Zeroing it instead would be a
/// different claim and the comparison would catch it.
fn padding_ranges(scene: &SceneSpec, initial: &[Vec<u8>; 4]) -> Vec<OwnedRange> {
    let mut owned = Vec::new();
    for lease in leases_for(scene) {
        let payload_end = lease.point_offset + crate::input::POINTS_PER_LINE;
        let lease_end = lease.point_offset + lease.point_capacity;
        if lease_end <= payload_end {
            continue;
        }
        let points_start = (payload_end * POINT_STRIDE_BYTES) as usize;
        let points_end = (lease_end * POINT_STRIDE_BYTES) as usize;
        owned.push(OwnedRange::known(
            crate::input::Target::Points,
            points_start as u64,
            initial[0][points_start..points_end].to_vec(),
        ));
        let run_start = (payload_end * RUN_ID_STRIDE_BYTES) as usize;
        let run_end = (lease_end * RUN_ID_STRIDE_BYTES) as usize;
        owned.push(OwnedRange::known(
            crate::input::Target::RunIds,
            run_start as u64,
            initial[1][run_start..run_end].to_vec(),
        ));
    }
    owned
}

fn check(lines: usize, layout: Layout, mode: UpdateMode, leases: LeaseLayout, owned: bool) {
    let scene = SceneSpec {
        lines,
        mode,
        layout,
        leases,
    };
    let writes = frame_writes(&scene, 0);
    let u0 = plan_u0(&writes);
    let initial = prior_frame(sizes(&scene));
    let owned_ranges = if owned {
        padding_ranges(&scene, &initial)
    } else {
        Vec::new()
    };
    let u2 = plan_u2(&writes, &owned_ranges);
    for report in compare_plans(&scene.name(), &u0, &u2, &initial) {
        assert!(
            report.u0_vs_u2_equal,
            "{} {} differs at {:?} ({} bytes)",
            scene.name(),
            report.target,
            report.first_difference,
            report.differing_bytes
        );
    }
}

#[test]
fn sequential_contiguous_matches() {
    check(
        500,
        Layout::Sequential,
        UpdateMode::Dense,
        LeaseLayout::Contiguous,
        false,
    );
}

#[test]
fn sequential_contiguous_with_padding_matches() {
    check(
        500,
        Layout::Sequential,
        UpdateMode::Dense,
        LeaseLayout::Contiguous,
        true,
    );
}

#[test]
fn fragmented_leases_match() {
    check(
        500,
        Layout::Sequential,
        UpdateMode::Dense,
        LeaseLayout::Fragmented,
        true,
    );
}

#[test]
fn regrown_leases_match() {
    check(
        500,
        Layout::Sequential,
        UpdateMode::Dense,
        LeaseLayout::Regrown,
        true,
    );
}

#[test]
fn by_target_layout_matches() {
    check(
        500,
        Layout::ByTarget,
        UpdateMode::Dense,
        LeaseLayout::Contiguous,
        true,
    );
}

#[test]
fn shuffled_layout_matches() {
    check(
        500,
        Layout::Shuffled,
        UpdateMode::Dense,
        LeaseLayout::Contiguous,
        true,
    );
}

#[test]
fn empty_writes_change_nothing() {
    check(
        300,
        Layout::WithEmptyWrites,
        UpdateMode::Dense,
        LeaseLayout::Contiguous,
        true,
    );
}

#[test]
fn sparse_update_matches() {
    check(
        1000,
        Layout::Sequential,
        UpdateMode::Sparse10,
        LeaseLayout::Fragmented,
        true,
    );
}

#[test]
fn single_update_matches() {
    check(
        1000,
        Layout::Sequential,
        UpdateMode::Single,
        LeaseLayout::Contiguous,
        true,
    );
}

#[test]
fn static_frame_plans_nothing() {
    let scene = SceneSpec {
        lines: 500,
        mode: UpdateMode::Static,
        layout: Layout::Sequential,
        leases: LeaseLayout::Contiguous,
    };
    let writes = frame_writes(&scene, 0);
    let u0 = plan_u0(&writes);
    let u2 = plan_u2(&writes, &[]);
    assert_eq!(u0.copy_count(), 0);
    assert_eq!(u2.copy_count(), 0);
    assert_eq!(analyse_u1(&u0).merged_spans, 0);
}
