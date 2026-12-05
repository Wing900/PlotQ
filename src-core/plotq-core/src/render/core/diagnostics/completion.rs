//! Explicit completion waits, shared by target diagnostics. Never used by draw.
use crate::render::RenderError;
use crate::render::core::clock::Duration;

pub(crate) fn wait_for_completion(
    device: &wgpu::Device,
    submission: Option<wgpu::SubmissionIndex>,
    timeout: Duration,
) -> Result<(), RenderError> {
    let status = device
        .poll(wgpu::PollType::Wait {
            submission_index: submission,
            timeout: Some(timeout),
        })
        .map_err(map_poll_error)?;
    ensure_wait_finished(status)
}

pub(crate) fn map_poll_error(error: wgpu::PollError) -> RenderError {
    RenderError::Poll(error.to_string())
}

pub(crate) fn ensure_wait_finished(status: wgpu::PollStatus) -> Result<(), RenderError> {
    if status.wait_finished() {
        Ok(())
    } else {
        Err(RenderError::Poll(format!(
            "submission completed without WaitSucceeded/QueueEmpty: {status:?}"
        )))
    }
}
