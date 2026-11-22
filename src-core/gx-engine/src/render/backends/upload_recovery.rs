//! Upload recovery submissions — the one backend file that completes parked
//! upload transactions.
//!
//! Core parks leftover staged bytes as recovery work and never submits. This
//! module is the named recovery submit site: every claim runs here, right
//! before or inside the frame's own submission, so an abandoned transaction's
//! bytes reach the GPU before any later submission could read a target buffer
//! without them.

use crate::render::primitives::stroke::LineRenderer;
#[cfg(all(feature = "gpu", feature = "text"))]
use crate::render::primitives::text::resident::ResidentText;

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

/// RECOVERY SUBMIT SITE for the resident text overlay.
///
/// The resident path parks its staged bytes exactly like the stroke path does:
/// `abort_uploads`, a refused `commit_uploads` or a `Parked` flush all leave a
/// recovery batch on the overlay. Nothing submits it until a backend asks, so
/// without this call site the work accumulates and the bytes never reach the
/// GPU while later frames draw over stale content.
///
/// Recovery is encoded into the frame's own encoder **before** the resident
/// draw pass, so the copies that make a buffer or atlas texture current land
/// before the draw that reads them. The stroke entry above submits parked work
/// on its own because a line plan may already have encoded draws against the
/// old buffer; the resident overlay encodes its flush and its draw together,
/// in that order, so the frame encoder is the correct carrier and one extra
/// submission is not needed.
///
/// When no staging slot can be acquired the native `Queue::write_buffer` /
/// `Queue::write_texture` fallback runs, in span order, at this site. Both
/// branches are decided here, never in Core.
#[cfg(all(feature = "gpu", feature = "text"))]
pub(crate) fn encode_resident_upload_recovery(
    resident: &mut ResidentText,
    queue: &wgpu::Queue,
    encoder: &mut wgpu::CommandEncoder,
) {
    let Some(work) = resident.take_upload_recovery() else {
        return;
    };
    if work.is_empty() {
        return;
    }
    if !resident.stage_upload_recovery(&work, encoder) {
        work.write_direct(queue);
    }
}
