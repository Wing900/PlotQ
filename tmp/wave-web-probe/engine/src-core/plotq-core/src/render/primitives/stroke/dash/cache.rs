//! Resident/pending dash cache state and transition protocol.
use super::super::LineError;
use super::{GeometryKey, PhaseKey};

/// Tracks which dash compute outputs are actually resident on the GPU.
///
/// `resident_*` is updated only after `encode_compute` has encoded the passes.
/// `pending_*` records the latest prepared request. Preparing the same request
/// twice must not clear the first request's unencoded work, so comparisons
/// always use the resident keys rather than the pending keys.
#[derive(Default)]
pub(super) struct DashKeyState {
    resident_phase: Option<PhaseKey>,
    resident_geometry: Option<GeometryKey>,
    pending_phase: Option<PhaseKey>,
    pending_geometry: Option<GeometryKey>,
    pub(super) needs_scan: bool,
    pub(super) needs_tessellate: bool,
}

impl DashKeyState {
    pub(super) fn request(
        &mut self,
        buffers_missing: bool,
        point_epoch_changed: bool,
        phase: PhaseKey,
        geometry: GeometryKey,
    ) -> (bool, bool) {
        self.needs_scan =
            buffers_missing || point_epoch_changed || self.resident_phase != Some(phase);
        self.needs_tessellate = self.needs_scan || self.resident_geometry != Some(geometry);
        self.pending_phase = Some(phase);
        self.pending_geometry = Some(geometry);
        (self.needs_scan, self.needs_tessellate)
    }

    pub(super) fn invalidate_all(&mut self) {
        self.resident_phase = None;
        self.resident_geometry = None;
        self.needs_scan = true;
        self.needs_tessellate = true;
    }

    pub(super) fn invalidate_geometry(&mut self) {
        self.resident_geometry = None;
        self.needs_tessellate = true;
    }

    pub(super) fn commit(&mut self) -> Result<(), LineError> {
        if self.needs_scan {
            self.resident_phase =
                Some(self.pending_phase.ok_or(LineError::InvalidConfiguration {
                    name: "dash pending phase key",
                })?);
        }
        if self.needs_tessellate {
            self.resident_geometry = Some(self.pending_geometry.ok_or(
                LineError::InvalidConfiguration {
                    name: "dash pending geometry key",
                },
            )?);
        }
        self.needs_scan = false;
        self.needs_tessellate = false;
        Ok(())
    }
}
