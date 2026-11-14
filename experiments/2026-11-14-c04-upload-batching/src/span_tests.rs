use super::*;
use crate::input::{
    Layout, LeaseLayout, POINT_STRIDE_BYTES, POINTS_PER_LINE, SceneSpec, UpdateMode, frame_writes,
    point_high_water,
};

fn spec(lines: usize, layout: Layout) -> SceneSpec {
    SceneSpec {
        lines,
        mode: UpdateMode::Dense,
        layout,
        leases: LeaseLayout::Contiguous,
    }
}

fn sizes(scene: &SceneSpec) -> [u64; 4] {
    [
        point_high_water(scene) * POINT_STRIDE_BYTES,
        point_high_water(scene) * crate::input::RUN_ID_STRIDE_BYTES,
        scene.lines as u64 * crate::input::UNIFORM_SLOT_BYTES,
        scene.lines as u64 * crate::input::INSTANCE_STRIDE_BYTES,
    ]
}

#[test]
fn u0_emits_one_span_per_non_empty_write() {
    let writes = frame_writes(&spec(10, Layout::Sequential), 0);
    let plan = plan_u0(&writes);
    assert_eq!(plan.copy_count(), writes.len() as u64);
    assert_eq!(plan.empty_writes, 0);
}

#[test]
fn u0_skips_empty_writes() {
    let writes = frame_writes(&spec(30, Layout::WithEmptyWrites), 0);
    let empty = writes.iter().filter(|w| w.len == 0).count() as u64;
    let plan = plan_u0(&writes);
    assert_eq!(plan.empty_writes, empty);
    assert_eq!(plan.copy_count(), writes.len() as u64 - empty);
}

#[test]
fn u0_accounting_is_exact() {
    let writes = frame_writes(&spec(50, Layout::Sequential), 0);
    let plan = plan_u0(&writes);
    assert_eq!(plan.requested_bytes, plan.effective_bytes);
    assert_eq!(plan.arena_bytes(), plan.requested_bytes);
    assert_eq!(plan.fill_bytes, 0);
}

#[test]
fn u2_without_ownership_never_fills_gaps() {
    let writes = frame_writes(&spec(500, Layout::Sequential), 0);
    let u2 = plan_u2(&writes, &[]);
    assert_eq!(u2.fill_bytes, 0);
    assert_eq!(u2.arena_bytes(), u2.effective_bytes);
    assert_eq!(u2.requested_bytes, u2.effective_bytes);
}

#[test]
fn u2_with_padding_ownership_folds_point_holes() {
    let scene = spec(500, Layout::Sequential);
    let writes = frame_writes(&scene, 0);
    let initial = prior_frame(sizes(&scene));
    let owned = padding_ranges(&scene, &initial);
    let u2 = plan_u2(&writes, &owned);
    assert!(u2.fill_bytes > 0, "owned padding must be covered");
    assert_eq!(u2.arena_bytes(), u2.effective_bytes + u2.fill_bytes);
    let point_copies = u2
        .spans
        .iter()
        .filter(|s| s.target == Target::Points)
        .count();
    assert_eq!(point_copies, 1, "points fold into one bulk copy");
}

#[test]
fn u2_uniforms_keep_per_slot_copies() {
    let scene = spec(500, Layout::Sequential);
    let writes = frame_writes(&scene, 0);
    let initial = prior_frame(sizes(&scene));
    let u2 = plan_u2(&writes, &padding_ranges(&scene, &initial));
    let uniform_copies = u2
        .spans
        .iter()
        .filter(|s| s.target == Target::Uniforms)
        .count();
    assert_eq!(uniform_copies, 500, "176-byte uniform holes are not owned");
}

/// Padding this frame owns, carrying the bytes already in the buffer.
fn padding_ranges(scene: &SceneSpec, initial: &[Vec<u8>; 4]) -> Vec<OwnedRange> {
    let leases = crate::input::leases_for(scene);
    let mut owned = Vec::new();
    for lease in &leases {
        let payload_end = lease.point_offset + POINTS_PER_LINE;
        let lease_end = lease.point_offset + lease.point_capacity;
        if lease_end <= payload_end {
            continue;
        }
        let points_start = (payload_end * POINT_STRIDE_BYTES) as usize;
        let points_end = (lease_end * POINT_STRIDE_BYTES) as usize;
        owned.push(OwnedRange::known(
            Target::Points,
            points_start as u64,
            initial[0][points_start..points_end].to_vec(),
        ));
        let run_start = (payload_end * crate::input::RUN_ID_STRIDE_BYTES) as usize;
        let run_end = (lease_end * crate::input::RUN_ID_STRIDE_BYTES) as usize;
        owned.push(OwnedRange::known(
            Target::RunIds,
            run_start as u64,
            initial[1][run_start..run_end].to_vec(),
        ));
    }
    owned
}

#[test]
fn reverse_overlap_keeps_the_later_write() {
    let writes = vec![
        Write::new(Target::Points, 4, 8, 1),
        Write::new(Target::Points, 0, 8, 2),
    ];
    let u0 = plan_u0(&writes);
    let u2 = plan_u2(&writes, &[]);
    let initial = prior_frame([64, 64, 64, 64]);
    assert_eq!(simulate(&u0, &initial), simulate(&u2, &initial));
    // Bytes 4..8 must come from the second write.
    let expected = writes[1].payload();
    let final_bytes = simulate(&u2, &initial);
    assert_eq!(&final_bytes[0][4..8], &expected[4..8]);
}

#[test]
fn nested_write_keeps_both_sides() {
    let writes = vec![
        Write::new(Target::Points, 0, 16, 1),
        Write::new(Target::Points, 4, 4, 2),
    ];
    let u0 = plan_u0(&writes);
    let u2 = plan_u2(&writes, &[]);
    let initial = prior_frame([64, 64, 64, 64]);
    let left = simulate(&u0, &initial);
    let right = simulate(&u2, &initial);
    assert_eq!(left, right);
    assert_eq!(&right[0][0..4], &writes[0].payload()[0..4]);
    assert_eq!(&right[0][4..8], &writes[1].payload()[0..4]);
    assert_eq!(&right[0][8..16], &writes[0].payload()[8..16]);
}

#[test]
fn three_range_overlap_keeps_last_writer_per_byte() {
    let writes = vec![
        Write::new(Target::Points, 0, 8, 11),
        Write::new(Target::Points, 16, 8, 12),
        Write::new(Target::Points, 4, 16, 13),
    ];
    let u0 = plan_u0(&writes);
    let u2 = plan_u2(&writes, &[]);
    let initial = prior_frame([64, 64, 64, 64]);
    assert_eq!(simulate(&u0, &initial), simulate(&u2, &initial));
}

#[test]
fn non_zero_prior_frame_is_preserved() {
    let scene = spec(64, Layout::Sequential);
    let writes = frame_writes(&scene, 0);
    let u0 = plan_u0(&writes);
    let initial = prior_frame(sizes(&scene));
    let u2 = plan_u2(&writes, &padding_ranges(&scene, &initial));
    let left = simulate(&u0, &initial);
    let right = simulate(&u2, &initial);
    assert_eq!(left, right, "unwritten bytes must survive the copy");
}

#[test]
fn unknown_gap_splits_the_range() {
    let writes = vec![
        Write::new(Target::Points, 0, 8, 1),
        Write::new(Target::Points, 32, 8, 2),
    ];
    let u2 = plan_u2(&writes, &[]);
    assert_eq!(u2.copy_count(), 2, "an unowned gap must split the range");
}

#[test]
fn known_content_gap_is_filled_with_its_bytes() {
    let writes = vec![
        Write::new(Target::Points, 0, 8, 1),
        Write::new(Target::Points, 16, 8, 2),
    ];
    let middle = vec![0xAB; 8];
    let owned = vec![OwnedRange::known(Target::Points, 8, middle.clone())];
    let u2 = plan_u2(&writes, &owned);
    assert_eq!(u2.copy_count(), 1);
    let initial = prior_frame([64, 64, 64, 64]);
    let out = simulate(&u2, &initial);
    assert_eq!(&out[0][8..16], &middle[..]);
}

#[test]
fn u1_finds_contiguous_point_spans() {
    let writes = frame_writes(&spec(500, Layout::ByTarget), 0);
    let u0 = plan_u0(&writes);
    let analysis = analyse_u1(&u0);
    // Product leases leave a hole between payloads, so destination ranges
    // are never adjacent: U1 reports gaps, not merges.
    assert_eq!(analysis.candidates.len(), 0);
    assert!(analysis.reason_count(BlockReason::DestGap) > 0);
}

#[test]
fn u1_never_merges_overlaps() {
    let writes = vec![
        Write::new(Target::Points, 0, 16, 1),
        Write::new(Target::Points, 4, 8, 2),
    ];
    let u0 = plan_u0(&writes);
    let analysis = analyse_u1(&u0);
    assert_eq!(analysis.reason_count(BlockReason::Overlap), 1);
    assert!(analysis.candidates.is_empty());
}

#[test]
fn u1_does_not_plan_anything() {
    let writes = frame_writes(&spec(100, Layout::Sequential), 0);
    let u0 = plan_u0(&writes);
    let before = u0.copy_count();
    let _ = analyse_u1(&u0);
    assert_eq!(u0.copy_count(), before);
}
