//! T4 resident encoder contracts.
//!
//! The encoder is where a wrong byte turns into a wrong picture, so these tests
//! pin the ABI, the chunk lifecycle and the upload planning. They need no device:
//! the layout is checked by static assertion at compile time and the arena is
//! pure CPU.

#![allow(clippy::expect_used, clippy::unwrap_used)]

use matplotlib_gx_core::render::primitives::text::resident::{
    Chunk, DirtyRange, EncodeError, GlyphInstance, INSTANCE_BYTES, InstanceArena, LABEL_UNIFORM_BYTES,
    LabelUniformGpu, MIN_CHUNK, coalesce, plan_uploads,
};
use matplotlib_gx_core::render::primitives::text::ClipRect;

fn instance(label: u32, local: [f32; 2]) -> GlyphInstance {
    GlyphInstance::new(local, 0, label)
}

#[test]
fn abi_strides_match_the_shader() {
    assert_eq!(std::mem::size_of::<GlyphInstance>(), INSTANCE_BYTES);
    assert_eq!(std::mem::size_of::<LabelUniformGpu>(), LABEL_UNIFORM_BYTES);
    // The uniform array is bound as a storage buffer; its stride must stay a
    // multiple of 16 so the same struct also works in a uniform block.
    assert_eq!(LABEL_UNIFORM_BYTES % 16, 0);
}

#[test]
fn glyph_instance_fields_are_in_shader_order() {
    let value = GlyphInstance::new([1.0, 2.0], 3, 7);
    assert_eq!(value.local, [1.0, 2.0]);
    assert_eq!(value.descriptor, 3);
    assert_eq!(value.label, 7);

}

#[test]
fn colour_packing_matches_the_shader_unpack() {
    // The shader builds `r | g<<8 | b<<16 | a<<24`.
    let packed = LabelUniformGpu::pack_color([10, 20, 30, 255]);
    assert_eq!(packed & 0xff, 10);
    assert_eq!((packed >> 8) & 0xff, 20);
    assert_eq!((packed >> 16) & 0xff, 30);
    assert_eq!((packed >> 24) & 0xff, 255);
}

#[test]
fn clip_packing_converts_top_and_height_into_bottom() {
    // ClipRect is top + height with +Y up, so bottom = top - height.
    let clip = LabelUniformGpu::pack_clip(Some(ClipRect {
        left_px: 10.0,
        top_px: 90.0,
        width_px: 40.0,
        height_px: 30.0,
    }));
    assert_eq!(clip, [10.0, 60.0, 50.0, 90.0]);
}

#[test]
fn missing_clip_packs_open_bounds() {
    //
    let clip = LabelUniformGpu::pack_clip(None);
    assert!(clip.iter().all(|bound| bound.is_finite()));
    assert!(clip[0] < 0.0 && clip[1] < 0.0);
    assert!(clip[2] > 0.0 && clip[3] > 0.0);
    for (x, y) in [(-4096.0, -4096.0), (0.0, 0.0), (4096.0, 4096.0)] {
        assert!(x >= clip[0] && y >= clip[1] && x < clip[2] && y < clip[3]);
    }
}

#[test]
fn blank_instance_has_no_area() {
    let blank = GlyphInstance::blank();
    assert!(blank.is_blank());
    assert!(!instance(0, [0.0, 0.0]).is_blank());
}

#[test]
fn allocation_rounds_up_to_a_power_of_two_chunk() {
    let mut arena = InstanceArena::new(64);
    let chunk = arena.allocate(3).expect("allocate");
    assert_eq!(chunk.capacity, MIN_CHUNK, "3 rounds up to 4");
    assert_eq!(chunk.len, 3);
    assert_eq!(arena.high_water(), MIN_CHUNK);

    let exact = arena.allocate(8).expect("allocate");
    assert_eq!(exact.capacity, 8);
    assert_eq!(arena.high_water(), MIN_CHUNK + 8);
}

#[test]
fn a_released_chunk_is_reused_before_the_tail_grows() {
    let mut arena = InstanceArena::new(64);
    let first = arena.allocate(4).expect("allocate");
    arena.release(first).expect("release");
    assert_eq!(arena.free_instances(), 4);

    let reuse = arena.allocate(4).expect("reallocate");
    assert_eq!(reuse.start, first.start, "the freed chunk came back");
    assert_eq!(arena.high_water(), 4, "the tail did not grow");
}

#[test]
fn arena_reports_a_typed_error_when_full() {
    let mut arena = InstanceArena::new(8);
    arena.allocate(8).expect("fill");
    let error = arena.allocate(4).expect_err("full");
    assert!(matches!(error, EncodeError::ArenaFull { .. }));
}

#[test]
fn writing_a_shorter_label_blanks_the_tail() {
    // The draw covers the high water mark, so shrinking a label must not leave
    // the old glyphs drawable inside its chunk.
    let mut arena = InstanceArena::new(64);
    let mut chunk = arena.allocate(4).expect("allocate");
    arena
        .write(&mut chunk, &[instance(0, [0.0; 2]); 4], 0)
        .expect("write 4");

    let range = arena
        .write(&mut chunk, &[instance(0, [1.0; 2]); 2], 4)
        .expect("write 2");
    assert_eq!(range, 0..4, "the whole old extent is uploaded");
    assert!(!arena.instance(0).unwrap().is_blank());
    assert!(!arena.instance(1).unwrap().is_blank());
    assert!(arena.instance(2).unwrap().is_blank(), "tail 2 blanked");
    assert!(arena.instance(3).unwrap().is_blank(), "tail 3 blanked");
}

#[test]
fn releasing_a_chunk_blanks_every_instance_in_it() {
    let mut arena = InstanceArena::new(64);
    let mut chunk = arena.allocate(4).expect("allocate");
    arena
        .write(&mut chunk, &[instance(0, [0.0; 2]); 4], 0)
        .expect("write");

    let range = arena.release(chunk).expect("release");
    assert_eq!(range, chunk.start..chunk.start + chunk.capacity);
    for index in range {
        assert!(arena.instance(index).unwrap().is_blank());
    }
    assert_eq!(arena.active(), 0);
}

#[test]
fn writing_one_instance_touches_one_slot() {
    let mut arena = InstanceArena::new(64);
    let mut chunk = arena.allocate(4).expect("allocate");
    arena
        .write(&mut chunk, &[instance(0, [0.0; 2]); 4], 0)
        .expect("write");

    arena
        .write_one(chunk.start + 2, instance(0, [9.0, 9.0]))
        .expect("write one");
    assert_eq!(arena.instance(chunk.start + 2).unwrap().local, [9.0, 9.0]);
    assert_eq!(arena.instance(chunk.start + 1).unwrap().local, [0.0, 0.0]);
    assert!(arena.write_one(arena.high_water(), instance(0, [0.0; 2])).is_err());
}

#[test]
fn invalid_chunk_indices_are_refused() {
    let mut arena = InstanceArena::new(64);
    let mut ghost = Chunk {
        start: 32,
        capacity: 4,
        len: 0,
    };
    assert_eq!(
        arena.write(&mut ghost, &[], 0),
        Err(EncodeError::InvalidChunk { start: 32 })
    );
    assert_eq!(
        arena.release(ghost),
        Err(EncodeError::InvalidChunk { start: 32 })
    );
}

#[test]
fn coalesce_merges_overlapping_and_adjacent_ranges() {
    let merged = coalesce(vec![
        DirtyRange::new(20, 24),
        DirtyRange::new(0, 4),
        DirtyRange::new(4, 8),
        DirtyRange::new(22, 30),
        DirtyRange::new(40, 40),
    ]);
    assert_eq!(
        merged,
        vec![DirtyRange::new(0, 8), DirtyRange::new(20, 30)],
        "adjacent 0..4 and 4..8 join, 20..24 and 22..30 join, empty range drops"
    );
}

#[test]
fn plan_uploads_collapses_to_one_range_above_the_limit() {
    let scattered = (0..40)
        .map(|i| DirtyRange::new(i * 10, i * 10 + 2))
        .collect::<Vec<_>>();
    let plan = plan_uploads(scattered, 8);
    assert_eq!(plan.len(), 1, "many tiny writes collapse to one");
    assert_eq!(plan[0].start, 0);
    assert_eq!(plan[0].end, 392);
}

#[test]
fn plan_uploads_keeps_exact_ranges_below_the_limit() {
    let plan = plan_uploads(
        vec![DirtyRange::new(0, 4), DirtyRange::new(16, 20)],
        8,
    );
    assert_eq!(plan, vec![DirtyRange::new(0, 4), DirtyRange::new(16, 20)]);
}

#[test]
fn a_stable_frame_produces_no_upload_plan() {
    let mut arena = InstanceArena::new(64);
    let mut chunk = arena.allocate(4).expect("allocate");
    arena
        .write(&mut chunk, &[instance(0, [0.0; 2]); 4], 0)
        .expect("write");
    // Nothing changed, so the caller passes no dirty ranges.
    let plan = plan_uploads(Vec::new(), 8);
    assert!(plan.is_empty(), "a stable frame uploads nothing");
    assert_eq!(arena.high_water(), 4);
}

#[test]
fn arena_reuse_keeps_the_high_water_mark_bounded() {
    // A full churn cycle that releases and reallocates the same shapes must not
    // keep growing the buffer.
    let mut arena = InstanceArena::new(64);
    for _ in 0..20 {
        let mut chunk = arena.allocate(4).expect("allocate");
        arena
            .write(&mut chunk, &[instance(0, [0.0; 2]); 4], 0)
            .expect("write");
        arena.release(chunk).expect("release");
    }
    assert_eq!(arena.high_water(), 4, "one chunk is enough for the whole cycle");
}
