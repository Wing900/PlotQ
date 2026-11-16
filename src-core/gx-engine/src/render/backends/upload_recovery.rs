//! Upload recovery submissions — the one backend file that completes parked
//! upload transactions.
//!
//! Core parks leftover staged bytes as recovery work and never submits. This
//! module is the named recovery submit site: every claim runs here, right
//! before the frame's own `queue.submit`, so an abandoned transaction's bytes
//! reach the GPU before any later submission could read a target buffer
//! without them.

use crate::render::primitives::stroke::LineRenderer;

/// RECOVERY SUBMIT SITE: complete one parked upload transaction.
///
/// The backend frame coordinators call this immediately before their own
/// submit. Slot acquisition happens only after the backend claims the work,
/// so a later frame cannot reuse a slot reserved by parked bytes. The work is
/// staged into a dedicated command encoder and submitted on its own; when no
/// slot can be acquired the same native `Queue::write_buffer` fallback runs,
/// in span order, at this submit site. Both paths are decided here, never in
/// Core.
pub(crate) fn submit_upload_recovery(
    line: &mut LineRenderer,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
) {
    let Some(work) = line.take_upload_recovery() else {
        return;
    };
    if work.is_empty() {
        return;
    }
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("GX upload recovery encoder"),
    });
    if line.stage_upload_recovery(&work, &mut encoder) {
        queue.submit([encoder.finish()]);
    } else {
        work.write_direct(queue);
    }
}
