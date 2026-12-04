//! Renderer identity and prepared-plan binding checks.

use std::fmt;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::render::primitives::stroke::LineError;
use crate::render::primitives::stroke::pipeline::LineTargetInfo;
use crate::render::primitives::stroke::renderer::check_frame_id;

/// Process-local identity of one [`super::LineRenderer`].
///
/// The value is a monotonic counter assigned when the renderer is created. It
/// is stored by value and never derived from an object address, so moving the
/// renderer cannot change its identity. Two renderers in one process therefore
/// differ even when their frame id and target size are equal.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct LineRendererInstance(u64);

static NEXT_LINE_RENDERER_INSTANCE: AtomicU64 = AtomicU64::new(1);

impl LineRendererInstance {
    pub(in crate::render::primitives::stroke) fn allocate() -> Self {
        Self(NEXT_LINE_RENDERER_INSTANCE.fetch_add(1, Ordering::Relaxed))
    }

    #[cfg(test)]
    pub(in crate::render::primitives::stroke) const fn from_raw(raw: u64) -> Self {
        Self(raw)
    }
}

impl fmt::Debug for LineRendererInstance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("LineRendererInstance")
            .field(&self.0)
            .finish()
    }
}

impl fmt::Display for LineRendererInstance {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line-renderer#{}", self.0)
    }
}

/// Alpha policy a prepared frame was validated under.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum FrameAlphaMode {
    /// Product entry: every visible style alpha must be exactly `1.0`.
    Opaque,
    /// Ordered translucent entry: finite alpha in `0..=1`.
    Experimental,
}

/// Check that a plan belongs to this renderer instance.
///
/// This is the owner-only check used by submission confirmation: an owned old
/// generation must remain usable, so this deliberately ignores the frame id and
/// target that [`check_plan_binding`] also validates.
pub(crate) fn check_plan_owner(
    prepared_instance: LineRendererInstance,
    current_instance: LineRendererInstance,
) -> Result<(), LineError> {
    if prepared_instance == current_instance {
        Ok(())
    } else {
        Err(LineError::PlanInstanceMismatch {
            prepared: prepared_instance,
            current: current_instance,
        })
    }
}

/// Check that a plan still belongs to this renderer instance, generation and
/// target.
///
/// The instance check runs first: a plan from another renderer is always
/// reported as foreign, even when its generation id and size happen to match.
pub(crate) fn check_plan_binding(
    prepared_instance: LineRendererInstance,
    current_instance: LineRendererInstance,
    prepared_frame: u64,
    current_frame: u64,
    prepared_target: LineTargetInfo,
    current_target: LineTargetInfo,
) -> Result<(), LineError> {
    check_plan_owner(prepared_instance, current_instance)?;
    check_frame_id(prepared_frame, current_frame)?;
    if prepared_target != current_target {
        return Err(LineError::PlanTargetMismatch {
            prepared: prepared_target,
            current: current_target,
        });
    }
    Ok(())
}
