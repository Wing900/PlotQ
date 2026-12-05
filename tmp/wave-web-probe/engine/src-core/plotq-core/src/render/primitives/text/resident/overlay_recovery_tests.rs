//! Parked recovery must be claimable, and a backend's encoder must carry it.
//!
//! The public surface cannot show this: an aborted frame rolls its masks
//! back, so the *next* frame restages and draws correctly whether or not the
//! parked batch was ever consumed — pixels are identical either way. The only
//! observable difference is that an unclaimed batch lives on inside the
//! uploader and is folded into the next transaction, so the test lives here
//! where the batch can be taken and inspected directly.

use super::*;
use crate::render::core::memory::upload::FlushBlock;
use crate::render::core::memory::upload::UploadRecovery;

fn device() -> Option<(wgpu::Device, wgpu::Queue)> {
    if !std::env::var("GX_GPU_TESTS").is_ok_and(|value| value == "1") {
        return None;
    }
    let mut descriptor = wgpu::InstanceDescriptor::new_without_display_handle();
    descriptor.backends = wgpu::Backends::DX12;
    let instance = wgpu::Instance::new(descriptor);
    let adapter = pollster::block_on(instance.enumerate_adapters(wgpu::Backends::DX12))
        .into_iter()
        .find(|adapter| {
            matches!(
                adapter.get_info().device_type,
                wgpu::DeviceType::IntegratedGpu | wgpu::DeviceType::DiscreteGpu
            )
        })?;
    pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("resident recovery test"),
        ..Default::default()
    }))
    .ok()
}

#[test]
fn an_abort_parks_recovery_that_a_backend_encoder_can_encode() {
    let Some((device, queue)) = device() else {
        eprintln!("gx-gpu-tests=off: resident recovery needs a device");
        return;
    };
    let mut overlay = ResidentText::new(
        &device,
        crate::render::TARGET_FORMAT,
        256,
        128,
        16,
        512,
        2048,
        8,
    )
    .expect("overlay");

    // Abort a transaction that staged real bytes, so `park_recovery` has a
    // live target to capture.
    let token = FrameToken::new(1);
    let target = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("resident recovery target"),
        size: 64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    overlay.uploads.begin_frame(token, &device);
    overlay.uploads.write(&queue, &target, 0, &[1, 2, 3, 4]);
    overlay.uploads.abort_frame(token);

    let work: UploadRecovery = overlay
        .take_upload_recovery()
        .expect("an aborted frame with a live target must park recovery work");
    assert!(
        !work.is_empty(),
        "parked work must carry the abandoned copies"
    );

    // The backend path: stage into an encoder. Whether a slot is available
    // decides the branch, but either way the work is consumed exactly once.
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("resident recovery encoder"),
    });
    if !overlay.stage_upload_recovery(&work, &mut encoder) {
        work.write_direct(&queue);
    }
    drop(encoder);

    assert!(
        overlay.take_upload_recovery().is_none(),
        "recovery is consumed once, so the queue cannot grow"
    );
}

#[test]
fn an_exhausted_pool_parks_the_frame_and_the_next_frame_recovers() {
    let Some((device, queue)) = device() else {
        eprintln!("gx-gpu-tests=off: resident recovery needs a device");
        return;
    };
    let mut overlay = ResidentText::new(
        &device,
        crate::render::TARGET_FORMAT,
        256,
        128,
        16,
        512,
        2048,
        8,
    )
    .expect("overlay");

    // Starve the pool: a staged request larger than any slot the pool may
    // open is refused outright by `acquire`, which is the deterministic
    // refusal branch. (Attrition by accumulating frames cannot reach it:
    // `begin_frame` parks and resets an unfinished transaction.)
    overlay.exhaust_pool_for_test(&device, &queue);

    // A frame that stages real bytes now cannot encode them. It must park
    // and report the budget, never pretend the copies were encoded.
    let token = crate::render::core::memory::upload::FrameToken::new(77_777);
    overlay.uploads.begin_frame(token, &device);
    let target = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("parked frame target"),
        size: 64,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::COPY_SRC,
        mapped_at_creation: false,
    });
    // The hook leaves an oversized staged batch; this small write joins the
    // same transaction, so the flush below reports the whole request.
    if let Some(extra) = overlay.forced_oversize_for_test.take() {
        overlay.uploads.force_oversize_for_test(extra);
    }
    overlay.uploads.write(&queue, &target, 0, &[7, 7, 7, 7]);
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("parked frame encoder"),
    });
    let outcome = overlay.uploads.flush(token, &mut encoder);
    match outcome {
        FlushOutcome::Parked(FlushBlock::NoSlot { bytes, budget }) => {
            assert!(bytes > 0, "a parked frame reports what it asked for");
            assert!(
                bytes > crate::render::core::memory::upload::MAX_SLOT_BYTES,
                "the request that was refused is larger than any legal slot"
            );
            let _ = budget;
        }
        other => panic!("an exhausted pool must park the frame, got {other:?}"),
    }
    assert!(
        !outcome.is_encoded(),
        "a parked frame never claims its copies reached the encoder"
    );
    // The encoder is dropped: the frame's bytes are not in any submission.
    drop(encoder);
    overlay.uploads.abort_frame(token);

    // The parked bytes are recoverable, and a backend encoder can carry
    // them. This is the "recover, then draw" half of the contract.
    let work = overlay
        .take_upload_recovery()
        .expect("a parked frame leaves recovery work");
    assert!(!work.is_empty(), "the parked copies are recoverable");
    let mut recovery = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("parked frame recovery"),
    });
    if !overlay.stage_upload_recovery(&work, &mut recovery) {
        work.write_direct(&queue);
    }
    queue.submit([recovery.finish()]);
    assert!(
        overlay.take_upload_recovery().is_none(),
        "recovery is consumed once, so the retry queue does not grow"
    );
}

#[test]
fn a_frame_without_an_abandoned_target_parks_nothing() {
    let Some((device, _queue)) = device() else {
        eprintln!("gx-gpu-tests=off: resident recovery needs a device");
        return;
    };
    let mut overlay = ResidentText::new(
        &device,
        crate::render::TARGET_FORMAT,
        64,
        64,
        4,
        256,
        1024,
        4,
    )
    .expect("overlay");
    // No transaction was ever opened, so there is nothing to recover and
    // the queue must not invent work.
    assert!(overlay.take_upload_recovery().is_none());
}
