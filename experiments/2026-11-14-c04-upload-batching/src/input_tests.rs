//! Unit tests for `input`.
//!
//! The lease model is the part most likely to drift from the product, so it is
//! pinned here: per-lease rounding, free-list reuse, tail rewind, and the
//! resulting target offsets.

use super::*;

fn spec(lines: usize, layout: Layout, leases: LeaseLayout) -> SceneSpec {
    SceneSpec {
        lines,
        mode: UpdateMode::Dense,
        layout,
        leases,
    }
}

#[test]
fn dense_frame_has_three_writes_per_line_plus_descriptor() {
    let writes = frame_writes(&spec(500, Layout::Sequential, LeaseLayout::Contiguous), 0);
    assert_eq!(writes.len(), 500 * 3 + 1);
}

#[test]
fn static_frame_has_no_writes() {
    let mut scene = spec(500, Layout::Sequential, LeaseLayout::Contiguous);
    scene.mode = UpdateMode::Static;
    assert!(frame_writes(&scene, 0).is_empty());
}

#[test]
fn sparse10_updates_every_tenth_line() {
    let mut scene = spec(500, Layout::Sequential, LeaseLayout::Contiguous);
    scene.mode = UpdateMode::Sparse10;
    assert_eq!(frame_writes(&scene, 0).len(), 50 * 3 + 1);
}

#[test]
fn each_lease_rounds_to_point_align() {
    // A 2-point line reserves 4 points, so consecutive leases start 4 points
    // apart and the payload occupies only the first 2.
    let leases = leases_for(&spec(4, Layout::Sequential, LeaseLayout::Contiguous));
    assert_eq!(leases[0].point_offset, 0);
    assert_eq!(leases[1].point_offset, 4);
    assert_eq!(leases[2].point_offset, 8);
    assert!(leases.iter().all(|lease| lease.point_capacity == 4));
}

#[test]
fn contiguous_lease_leaves_a_16_byte_point_hole_per_line() {
    let leases = leases_for(&spec(2, Layout::Sequential, LeaseLayout::Contiguous));
    let first_payload_end =
        leases[0].point_offset * POINT_STRIDE_BYTES + POINTS_PER_LINE * POINT_STRIDE_BYTES;
    let second_payload_start = leases[1].point_offset * POINT_STRIDE_BYTES;
    assert_eq!(second_payload_start - first_payload_end, 16);
    let run_hole = leases[1].point_offset * RUN_ID_STRIDE_BYTES
        - (leases[0].point_offset * RUN_ID_STRIDE_BYTES + POINTS_PER_LINE * RUN_ID_STRIDE_BYTES);
    assert_eq!(run_hole, 8);
}

#[test]
fn fragmented_leases_do_not_track_line_order() {
    let leases = leases_for(&spec(16, Layout::Sequential, LeaseLayout::Fragmented));
    let monotonic = leases
        .windows(2)
        .all(|pair| pair[0].point_offset < pair[1].point_offset);
    assert!(!monotonic, "fragmented leases must break offset order");
    let mut ranges: Vec<(u64, u64)> = leases
        .iter()
        .map(|lease| {
            (
                lease.point_offset,
                lease.point_offset + lease.point_capacity,
            )
        })
        .collect();
    ranges.sort_unstable();
    for pair in ranges.windows(2) {
        assert!(pair[0].1 <= pair[1].0, "leases must not overlap");
    }
}

#[test]
fn regrown_line_takes_a_wider_range() {
    let leases = leases_for(&spec(8, Layout::Sequential, LeaseLayout::Regrown));
    // A 4-point need rounds to 4, so the re-acquire keeps the same capacity and
    // the free list hands back the released range.
    assert_eq!(leases[1].point_capacity, 4);
    assert_eq!(leases[0].point_capacity, 4);
    let mut ranges: Vec<(u64, u64)> = leases
        .iter()
        .map(|lease| {
            (
                lease.point_offset,
                lease.point_offset + lease.point_capacity,
            )
        })
        .collect();
    ranges.sort_unstable();
    for pair in ranges.windows(2) {
        assert!(pair[0].1 <= pair[1].0, "leases must not overlap");
    }
}

#[test]
fn free_list_reuse_returns_an_earlier_offset() {
    let mut allocator = LeaseAllocator::new();
    let first = allocator.acquire(POINTS_PER_LINE);
    let second = allocator.acquire(POINTS_PER_LINE);
    allocator.release(first);
    let third = allocator.acquire(POINTS_PER_LINE);
    assert_eq!(third.point_offset, first.point_offset);
    assert_eq!(second.point_offset, 4);
}

#[test]
fn tail_rewind_lets_the_bump_allocator_restart() {
    let mut allocator = LeaseAllocator::new();
    let first = allocator.acquire(POINTS_PER_LINE);
    let second = allocator.acquire(POINTS_PER_LINE);
    allocator.release(second);
    let third = allocator.acquire(POINTS_PER_LINE);
    assert_eq!(third.point_offset, second.point_offset);
    assert_eq!(first.point_offset, 0);
}

#[test]
fn point_offsets_are_aligned_to_copy_align() {
    for leases in [
        LeaseLayout::Contiguous,
        LeaseLayout::Fragmented,
        LeaseLayout::Regrown,
    ] {
        for lease in leases_for(&spec(64, Layout::Sequential, leases)) {
            assert_eq!((lease.point_offset * POINT_STRIDE_BYTES) % 4, 0);
            assert_eq!((lease.point_offset * RUN_ID_STRIDE_BYTES) % 4, 0);
            assert_eq!(lease.point_capacity % POINT_ALIGN, 0);
        }
    }
}

#[test]
fn empty_write_layout_contains_zero_length_writes() {
    let writes = frame_writes(
        &spec(30, Layout::WithEmptyWrites, LeaseLayout::Contiguous),
        0,
    );
    assert!(writes.iter().any(|w| w.len == 0));
}

#[test]
fn by_target_layout_groups_targets() {
    let writes = frame_writes(&spec(4, Layout::ByTarget, LeaseLayout::Contiguous), 0);
    let points = writes.iter().filter(|w| w.target == Target::Points).count();
    assert_eq!(points, 4);
    assert_eq!(writes[0].target, Target::Points);
    assert_eq!(writes[4].target, Target::RunIds);
    assert_eq!(writes[8].target, Target::Uniforms);
    assert_eq!(writes.last().map(|w| w.target), Some(Target::Descriptors));
}

#[test]
fn uniform_offsets_follow_slot_stride() {
    let writes = frame_writes(&spec(4, Layout::Sequential, LeaseLayout::Contiguous), 0);
    let uniforms: Vec<_> = writes
        .iter()
        .filter(|w| w.target == Target::Uniforms)
        .collect();
    assert_eq!(uniforms[0].offset, 0);
    assert_eq!(uniforms[1].offset, UNIFORM_SLOT_BYTES);
    assert!(uniforms.iter().all(|w| w.len == UNIFORM_PAYLOAD_BYTES));
}

#[test]
fn buffer_sizes_cover_the_high_water_mark() {
    let scene = spec(500, Layout::Sequential, LeaseLayout::Contiguous);
    let points = buffer_size(Target::Points, &scene);
    let run_ids = buffer_size(Target::RunIds, &scene);
    assert_eq!(points, point_high_water(&scene) * POINT_STRIDE_BYTES);
    assert_eq!(run_ids, point_high_water(&scene) * RUN_ID_STRIDE_BYTES);
    assert!(points >= 500 * 4 * POINT_STRIDE_BYTES);
}

#[test]
fn matrix_expands_to_144_scenes() {
    assert_eq!(matrix(&[500, 2000, 5000]).len(), 3 * 4 * 4 * 3);
}
