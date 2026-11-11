use std::{
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use super::{OffscreenRenderer, RenderError};

/// Observed split between fence-callback firing and the main wait return.
#[derive(Debug, Clone, Copy, Default)]
pub struct ObservedWait {
    /// Main-thread blocking wait.
    pub wait: Duration,
    /// Time from wait start until another thread's poll ran the completion callback.
    pub observer_fire: Option<Duration>,
    /// Main wait minus observer firing time. Large values mean CPU wake-up delay.
    pub wake_gap: Option<Duration>,
    /// Number of observer poll iterations before completion.
    pub observer_polls: u64,
    /// Largest gap between observer poll iterations.
    pub observer_max_gap: Duration,
}

/// CPU stages of one diagnostic draw submission.
#[derive(Debug, Clone, Copy, Default)]
pub struct DrawCpuStages {
    /// Line request validation and CPU preparation/encoding work.
    pub pack: Duration,
    /// `Queue::write_buffer` calls for resident line points and uniforms.
    pub write: Duration,
    /// `Queue::submit` call.
    pub submit: Duration,
}

mod timestamps;
pub(super) use timestamps::TimestampProbe;
pub use timestamps::{GpuTiming, SplitTiming};

impl OffscreenRenderer {
    /// Diagnostic: wait for the most recent [`Self::draw`] submission.
    ///
    /// Returns CPU wall-clock time spent in the wait. The normal draw path
    /// never calls this; the experiment uses it to separate draw completion
    /// from the later texture-copy and mapping wait. The wait is bounded by
    /// the same 10 s timeout as the explicit readback.
    pub fn wait_last_draw(&self) -> Result<Duration, RenderError> {
        let submission = self
            .last_draw_submission
            .clone()
            .ok_or_else(|| RenderError::Poll("no draw submission to wait for".into()))?;
        let started = Instant::now();
        self.device
            .poll(wgpu::PollType::Wait {
                submission_index: Some(submission),
                timeout: Some(Duration::from_secs(10)),
            })
            .map_err(|error| RenderError::Poll(error.to_string()))?;
        Ok(started.elapsed())
    }

    /// Diagnostic: spin on the most recent draw submission with a zero timeout.
    ///
    /// This avoids `WaitForSingleObject` sleep/wake-up latency on DX12. It is a
    /// hypothesis probe for the transient slow frames, not a production path.
    pub fn wait_last_draw_spin(&self) -> Result<Duration, RenderError> {
        let submission = self
            .last_draw_submission
            .clone()
            .ok_or_else(|| RenderError::Poll("no draw submission to wait for".into()))?;
        wait_spin(&self.device, &submission)
    }

    /// Diagnostic: callback completion wait that yields between polls.
    ///
    /// This avoids `SetEventOnCompletion`/`WaitForSingleObject` and avoids a
    /// pure CPU spin. It probes whether the blocking completion path owns the
    /// transient stall.
    pub fn wait_last_draw_yield(&self) -> Result<Duration, RenderError> {
        if self.last_draw_submission.is_none() {
            return Err(RenderError::Poll("no draw submission to wait for".into()));
        }
        let started = Instant::now();
        let done = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&done);
        self.queue
            .on_submitted_work_done(move || signal.store(true, Ordering::Release));
        let deadline = started + Duration::from_secs(10);
        loop {
            self.device
                .poll(wgpu::PollType::Poll)
                .map_err(|error| RenderError::Poll(error.to_string()))?;
            if done.load(Ordering::Acquire) {
                return Ok(started.elapsed());
            }
            if Instant::now() >= deadline {
                return Err(RenderError::Poll(
                    "yield callback wait timed out after 10 s".into(),
                ));
            }
            std::thread::yield_now();
        }
    }

    /// Diagnostic: block on the fence while a second thread observes completion.
    ///
    /// The observer thread polls `Device::poll(Poll)` and records when the
    /// `on_submitted_work_done` callback runs. Comparing that time with the
    /// blocking wait separates fence-signal latency from main-thread wake-up.
    pub fn wait_last_draw_observed(&self) -> Result<ObservedWait, RenderError> {
        if self.last_draw_submission.is_none() {
            return Err(RenderError::Poll("no draw submission to wait for".into()));
        }
        let fired = Arc::new(Mutex::new(None));
        let callback_fired = Arc::clone(&fired);
        self.queue.on_submitted_work_done(move || {
            if let Ok(mut slot) = callback_fired.lock()
                && slot.is_none()
            {
                *slot = Some(Instant::now());
            }
        });
        let stop = Arc::new(AtomicBool::new(false));
        let stop_observer = Arc::clone(&stop);
        let observer_fired = Arc::clone(&fired);
        let polls = Arc::new(AtomicU64::new(0));
        let max_gap = Arc::new(AtomicU64::new(0));
        let observer_polls = Arc::clone(&polls);
        let observer_max_gap = Arc::clone(&max_gap);
        let device = self.device.clone();
        let observer = std::thread::spawn(move || {
            let mut last = Instant::now();
            while !stop_observer.load(Ordering::Acquire) {
                let _ = device.poll(wgpu::PollType::Poll);
                let now = Instant::now();
                observer_polls.fetch_add(1, Ordering::Relaxed);
                observer_max_gap.fetch_max(
                    u64::try_from(now.duration_since(last).as_nanos()).unwrap_or(u64::MAX),
                    Ordering::Relaxed,
                );
                last = now;
                let done = observer_fired
                    .lock()
                    .map(|slot| slot.is_some())
                    .unwrap_or(false);
                if done {
                    break;
                }
                std::hint::spin_loop();
            }
        });
        let wait_started = Instant::now();
        self.wait_last_draw()?;
        let wait = wait_started.elapsed();
        let fired_at = fired.lock().ok().and_then(|slot| *slot);
        stop.store(true, Ordering::Release);
        observer
            .join()
            .map_err(|_| RenderError::Poll("observer thread panicked".into()))?;
        let observer_fire = fired_at.map(|time| time.saturating_duration_since(wait_started));
        Ok(ObservedWait {
            wait,
            observer_fire,
            wake_gap: observer_fire.map(|fire| wait.saturating_sub(fire)),
            observer_polls: polls.load(Ordering::Relaxed),
            observer_max_gap: Duration::from_nanos(max_gap.load(Ordering::Relaxed)),
        })
    }

    /// Diagnostic: bounded spin, then blocking wait.
    ///
    /// Covers the common short completion with polling and falls back to the
    /// blocking fence wait for long work. This probes whether a bounded spin is
    /// enough to avoid the wake-up latency without burning CPU for milliseconds.
    pub fn wait_last_draw_hybrid(&self) -> Result<Duration, RenderError> {
        if self.last_draw_submission.is_none() {
            return Err(RenderError::Poll("no draw submission to wait for".into()));
        }
        let started = Instant::now();
        let done = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&done);
        self.queue
            .on_submitted_work_done(move || signal.store(true, Ordering::Release));
        let spin_deadline = started + Duration::from_micros(500);
        loop {
            self.device
                .poll(wgpu::PollType::Poll)
                .map_err(|error| RenderError::Poll(error.to_string()))?;
            if done.load(Ordering::Acquire) {
                return Ok(started.elapsed());
            }
            if Instant::now() >= spin_deadline {
                break;
            }
            std::hint::spin_loop();
        }
        self.wait_last_draw()?;
        Ok(started.elapsed())
    }

    /// Diagnostic: callback completion wait with a pure spin between polls.
    ///
    /// Uses `on_submitted_work_done` and `Device::poll(Poll)` without the
    /// per-iteration fence-event path. It trades CPU cycles for lower latency.
    pub fn wait_last_draw_callback(&self) -> Result<Duration, RenderError> {
        if self.last_draw_submission.is_none() {
            return Err(RenderError::Poll("no draw submission to wait for".into()));
        }
        let started = Instant::now();
        let done = Arc::new(AtomicBool::new(false));
        let signal = Arc::clone(&done);
        self.queue
            .on_submitted_work_done(move || signal.store(true, Ordering::Release));
        let deadline = started + Duration::from_secs(10);
        loop {
            self.device
                .poll(wgpu::PollType::Poll)
                .map_err(|error| RenderError::Poll(error.to_string()))?;
            if done.load(Ordering::Acquire) {
                return Ok(started.elapsed());
            }
            if Instant::now() >= deadline {
                return Err(RenderError::Poll(
                    "callback wait timed out after 10 s".into(),
                ));
            }
            std::hint::spin_loop();
        }
    }

    /// CPU stages recorded for the most recent draw.
    pub fn last_draw_cpu(&self) -> Option<DrawCpuStages> {
        self.last_draw_cpu
    }
}

/// Zero-timeout poll loop shared by the diagnostic wait probes.
pub(super) fn wait_spin(
    device: &wgpu::Device,
    submission: &wgpu::SubmissionIndex,
) -> Result<Duration, RenderError> {
    let started = Instant::now();
    let deadline = started + Duration::from_secs(10);
    loop {
        match device.poll(wgpu::PollType::Wait {
            submission_index: Some(submission.clone()),
            timeout: Some(Duration::ZERO),
        }) {
            Ok(_) => return Ok(started.elapsed()),
            Err(wgpu::PollError::Timeout) => {
                if Instant::now() >= deadline {
                    return Err(RenderError::Poll("spin wait timed out".into()));
                }
                std::hint::spin_loop();
            }
            Err(error) => return Err(RenderError::Poll(error.to_string())),
        }
    }
}
