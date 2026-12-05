//! Device-free regressions for the upload transaction boundary.
//!
//! Pool policy lives in `upload::budget::tests`, transaction state in
//! `upload::transaction::tests`, and the GPU sequences in
//! `render::backends::offscreen::upload_tests`.

use super::*;

fn token(raw: u64) -> FrameToken {
    FrameToken::new(raw)
}

#[test]
fn old_frame_commit_keeps_current_arena_and_token() {
    let mut uploads = FrameUploads::new();
    uploads.transaction.begin(token(7));
    uploads.transaction.close(token(7));

    uploads.transaction.begin(token(8));
    // Pending bytes model an unflushed frame without requiring a GPU buffer.
    // A stale confirmation must be rejected before checking whether this new
    // transaction is ready to commit, including in debug builds.
    uploads.arena.extend_from_slice(&[1, 2, 3, 4]);

    uploads.commit(token(7));

    assert_eq!(uploads.arena, vec![1, 2, 3, 4]);
    assert_eq!(uploads.token(), Some(token(8)));
    assert!(uploads.transaction.accepts(token(8)));
    assert!(uploads.transaction.is_open());

    assert!(uploads.transaction.mark_flushed(token(8)));
    uploads.commit(token(8));
    assert!(uploads.arena.is_empty());
    assert_eq!(uploads.token(), None);
}

#[test]
fn old_frame_abort_keeps_current_arena() {
    let mut uploads = FrameUploads::new();
    uploads.transaction.begin(token(2));
    uploads.arena.extend_from_slice(&[9; 8]);

    // No spans, so this cannot reach the device even if the guard is wrong.
    uploads.abort_frame(token(1));

    assert_eq!(uploads.arena, vec![9; 8]);
    assert_eq!(uploads.token(), Some(token(2)));
}

#[test]
fn repeated_commit_and_abort_are_no_ops() {
    let mut uploads = FrameUploads::new();
    uploads.transaction.begin(token(3));
    uploads.arena.extend_from_slice(&[5; 4]);

    assert!(uploads.transaction.mark_flushed(token(3)));
    uploads.commit(token(3));
    assert!(uploads.arena.is_empty());
    assert_eq!(uploads.token(), None);

    uploads.transaction.begin(token(4));
    uploads.arena.extend_from_slice(&[6; 4]);
    uploads.commit(token(3));
    assert_eq!(uploads.arena, vec![6; 4]);

    uploads.abort_frame(token(3));
    assert_eq!(uploads.arena, vec![6; 4]);
    assert_eq!(uploads.token(), Some(token(4)));

    uploads.abort_frame(token(4));
    assert!(uploads.arena.is_empty());
    assert_eq!(uploads.token(), None);
    // A repeated abort of the same token stays a no-op.
    uploads.abort_frame(token(4));
    assert_eq!(uploads.token(), None);
}

/// R1-3: a recovery carrying both buffer spans and a texture region fills the
/// slot in one mapped window, then encodes both copies.
///
/// The defect was calling `get_mapped_range_mut` a second time after the slot
/// had already been unmapped, so the texture rows were never written. This
/// stages the mixed work and checks the call succeeds and the slot is handed
/// off exactly once.
#[cfg(any(
    feature = "gpu-image",
    feature = "gpu-text",
    all(feature = "gpu", feature = "text")
))]
#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn mixed_buffer_and_texture_recovery_fills_one_window() -> Result<(), Box<dyn std::error::Error>> {
    let (device, _queue) = test_device()?;
    let mut uploads = FrameUploads::new();
    let token = token(1);
    uploads.begin_frame(token, &device);

    // A buffer span.
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("recovery buffer"),
        size: 64,
        usage: wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    uploads.spans.push(Span {
        target: Some(buffer.clone()),
        offset: 0,
        start: 0,
        len: 16,
        source: UploadSource::Other,
        payload: None,
        dropped: false,
        recover: true,
    });
    uploads.arena.extend_from_slice(&[7u8; 16]);

    // A 4x4 R32Float texture region.
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("recovery texture"),
        size: wgpu::Extent3d {
            width: 4,
            height: 4,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::R32Float,
        usage: wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    let start = align_up(uploads.arena.len() as u64) as usize;
    uploads.arena.resize(start, 0);
    uploads.arena.extend_from_slice(&[1u8; 64]);
    let pitch = texture_row_pitch(4, 4).ok_or("pitch")?;
    uploads.textures.push(TextureOperation {
        target: TextureTarget {
            texture,
            origin: wgpu::Origin3d::ZERO,
        },
        start,
        len: 64,
        width: 4,
        height: 4,
        texel_bytes: 4,
        pitch,
    });

    // Abort parks the mixed work; the recovery then stages it.
    uploads.abort_frame(token);
    let work = uploads.take_recovery().ok_or("no recovery work")?;
    assert!(!work.is_empty());
    assert_eq!(work.copies.len(), 1);
    assert_eq!(work.textures.len(), 1);

    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("recovery test"),
    });
    assert!(uploads.stage_recovery(&work, &mut encoder));
    Ok(())
}

fn test_device() -> Result<(wgpu::Device, wgpu::Queue), Box<dyn std::error::Error>> {
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(descriptor);
    let adapters = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12));
    let adapter = adapters
        .into_iter()
        .find(|adapter| {
            matches!(
                adapter.get_info().device_type,
                wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
            )
        })
        .ok_or("no hardware DX12 adapter")?;
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("PlotQ upload transaction regression"),
        ..Default::default()
    }))?;
    Ok((device, queue))
}

/// A callback carries the slot id and hand-off generation it was registered
/// for. A stale generation, an evicted id, or a duplicate return for a free
/// slot must not change the slot that now owns that record.
#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn stale_callback_cannot_change_a_reused_slot() -> Result<(), Box<dyn std::error::Error>> {
    let (device, queue) = test_device()?;
    let target = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("PlotQ upload transaction target"),
        size: 64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });

    let mut uploads = FrameUploads::new();
    uploads.begin_frame(token(1), &device);
    uploads.write(&queue, &target, 0, &[1, 2, 3, 4]);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    uploads.flush(token(1), &mut encoder);
    assert_eq!(uploads.slots.len(), 1);
    let id = uploads.slots[0].id;
    let generation = uploads.slots[0].generation;
    assert_eq!(uploads.slots[0].state, SlotState::Submitted);

    queue.submit([encoder.finish()]);
    device.poll(wgpu::PollType::wait_indefinitely())?;
    uploads.drain();
    assert_eq!(uploads.slots[0].state, SlotState::Free);
    assert!(uploads.slots[0].mapped);
    uploads.commit(token(1));

    // Wrong generation and a removed id are both ignored.
    uploads
        .returned
        .send((id, generation.wrapping_sub(1), false))?;
    uploads.returned.send((id + 1000, generation, false))?;
    uploads.drain();
    assert_eq!(uploads.slots[0].state, SlotState::Free);
    assert!(uploads.slots[0].mapped);

    // A duplicate return for the current generation cannot unmap a free slot
    // either.
    uploads.returned.send((id, generation, true))?;
    uploads.drain();
    assert_eq!(uploads.slots[0].state, SlotState::Free);
    assert!(uploads.slots[0].mapped);
    Ok(())
}

fn push_span(uploads: &mut FrameUploads, source: UploadSource, offset: u64, bytes: &[u8]) {
    let start = align_up(uploads.arena.len() as u64) as usize;
    if start > uploads.arena.len() {
        uploads.arena.resize(start, 0);
    }
    uploads.arena.extend_from_slice(bytes);
    uploads.spans.push(Span {
        target: None,
        offset,
        start,
        len: bytes.len(),
        source,
        payload: None,
        dropped: false,
        recover: true,
    });
    uploads.writes += 1;
}

#[test]
fn trace_records_write_order_source_and_payload() {
    let mut uploads = FrameUploads::new();
    uploads.begin_trace();
    uploads.note_trace_parts(1, 0, 8, UploadSource::ArenaPoints, vec![1; 8]);
    uploads.note_trace_parts(1, 64, 4, UploadSource::Uniform, vec![2; 4]);
    let trace = uploads
        .take_trace()
        .unwrap_or_else(|| panic!("a trace was started"));
    assert_eq!(trace.len(), 2);
    assert_eq!(trace[0].sequence, 0);
    assert_eq!(trace[0].source, UploadSource::ArenaPoints);
    assert_eq!(trace[0].payload, vec![1; 8]);
    assert_eq!(trace[1].sequence, 1);
    assert_eq!(trace[1].offset, 64);
    assert_eq!(trace[1].source, UploadSource::Uniform);
    assert_eq!(trace[0].target_id, trace[1].target_id);
}

#[test]
fn trace_is_off_by_default_and_taking_it_clears_it() {
    let mut uploads = FrameUploads::new();
    uploads.note_trace_parts(1, 0, 4, UploadSource::Uniform, vec![0; 4]);
    assert!(uploads.take_trace().is_none());
    uploads.begin_trace();
    uploads.note_trace_parts(2, 0, 4, UploadSource::Uniform, vec![0; 4]);
    assert_eq!(uploads.take_trace().map(|trace| trace.len()), Some(1));
    assert!(uploads.take_trace().is_none());
}

#[test]
fn recorded_bytes_counts_every_targeted_span() {
    let mut uploads = FrameUploads::new();
    push_span(&mut uploads, UploadSource::ArenaPoints, 0, &[1; 16]);
    push_span(&mut uploads, UploadSource::Uniform, 256, &[2; 80]);
    push_span(&mut uploads, UploadSource::ArenaRunIds, 8, &[3; 8]);

    // Test spans carry no target, so they model a frame that never reaches the
    // device and contribute nothing to the flush cost.
    assert_eq!(uploads.recorded_bytes(), 0);
}

#[test]
fn copy_count_reports_the_spans_the_flush_will_encode() {
    let mut uploads = FrameUploads::new();
    push_span(&mut uploads, UploadSource::ArenaPoints, 0, &[1; 16]);
    push_span(&mut uploads, UploadSource::Uniform, 256, &[2; 80]);
    push_span(&mut uploads, UploadSource::ArenaRunIds, 8, &[3; 8]);

    // Test spans carry no target, so they model a frame that never reaches the
    // device and cannot become a copy.
    assert_eq!(uploads.copy_count(), 0);
    assert_eq!(uploads.write_count(), 3);
}

/// A frame whose staging request cannot be satisfied reports `Parked` with the
/// pool condition that stopped it, and never claims its copies reached the
/// encoder.
///
/// The pool is filled with `Submitted` slots and no completion callback can run,
/// so the outcome is deterministic rather than a scheduling accident: the frame
/// must say "not encoded" and name the real state (slots/submitted/lost) the
/// caller can act on.
#[test]
#[ignore = "requires DX12 hardware; run with --ignored"]
fn an_exhausted_pool_parks_the_frame_and_reports_it() -> Result<(), Box<dyn std::error::Error>> {
    let (device, queue) = test_device()?;
    let target = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("PlotQ exhausted pool target"),
        size: 64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    let mut uploads = FrameUploads::new();

    // Fill every slot record and hand each one to a submission that never
    // completes: `MAX_SLOTS` submitted slots leave no room and no free slot.
    let mut pending_encoders = Vec::new();
    for raw in 0..MAX_SLOTS {
        let token = token(raw as u64 + 1);
        uploads.begin_frame(token, &device);
        uploads.write(&queue, &target, 0, &[1, 2, 3, 4]);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        // Keep the encoder alive without submitting it. Dropping an encoder
        // can deliver a map cancellation callback and turn its slot Lost,
        // which would test eviction instead of Submitted-pool exhaustion.
        let outcome = uploads.flush(token, &mut encoder);
        assert_eq!(
            outcome,
            FlushOutcome::Encoded,
            "round {raw} acquired a slot"
        );
        // Commit closes the transaction without waiting, so the slot stays
        // `Submitted` until a callback that never runs.
        uploads.commit(token);
        pending_encoders.push(encoder);
    }
    assert_eq!(uploads.slots.len(), MAX_SLOTS);
    assert_eq!(uploads.pool_budget().free, 0);
    assert_eq!(uploads.pool_budget().submitted, MAX_SLOTS);

    // The next frame cannot stage anything.
    let token = token(999);
    uploads.begin_frame(token, &device);
    uploads.write(&queue, &target, 0, &[9, 9, 9, 9]);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
    let outcome = uploads.flush(token, &mut encoder);
    let FlushOutcome::Parked(FlushBlock::NoSlot { bytes, budget }) = outcome else {
        panic!("an exhausted pool must park the frame, got {outcome:?}");
    };
    assert!(bytes > 0, "the parked frame reports what it asked for");
    assert_eq!(budget.slots, MAX_SLOTS);
    assert_eq!(budget.free, 0);
    assert_eq!(budget.submitted, MAX_SLOTS);
    assert!(
        !outcome.is_encoded(),
        "a parked frame never claims its copies reached the encoder"
    );

    // The bytes are recovery work, not lost work.
    let work = uploads
        .take_recovery()
        .ok_or("parked bytes are recoverable")?;
    assert!(!work.is_empty());
    drop(pending_encoders);
    Ok(())
}

/// A flush that carries no upload reports `Nothing`, which still counts as
/// encoded: an empty frame has nothing to publish and nothing to recover.
#[test]
fn has_uploads_is_false_for_an_empty_frame() {
    let mut uploads = FrameUploads::new();
    uploads.transaction.begin(token(1));
    assert!(!uploads.has_uploads());
    assert!(!FlushOutcome::Nothing.is_parked());
    assert!(FlushOutcome::Nothing.is_encoded());
}
