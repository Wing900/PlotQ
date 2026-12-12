//! Bounded capture and a single ordered encoding worker.
use super::{
    AppError, Canvas, FrameReadback, VideoOptions, VideoSink, VideoSummary, validate_capture,
};
use plotq_core::render::PendingReadback;
use std::{path::Path, sync::mpsc, thread, time::Duration};

#[cfg(feature = "video-diagnostics")]
use super::{Instant, ReadbackProfile, VideoCaptureProbe, VideoCaptureTiming};

enum Job {
    #[cfg(feature = "video-diagnostics")]
    Measure {
        slot: FrameReadback,
        wait: Duration,
        profile: ReadbackProfile,
        reply: mpsc::Sender<VideoCaptureTiming>,
    },
    Frame(PendingReadback),
    Finish,
}

/// Passive, ordered video output with two or three in-flight readback slots.
/// Call finish to observe deferred failures and finalize the MP4.
pub struct VideoWriter {
    options: VideoOptions,
    accepted: u32,
    free: mpsc::Receiver<FrameReadback>,
    retry: Option<FrameReadback>,
    jobs: Option<mpsc::SyncSender<Job>>,
    worker: Option<thread::JoinHandle<Result<VideoSummary, AppError>>>,
}

impl VideoWriter {
    /// Start an ordered pipeline without overwriting an existing file.
    pub fn new(path: impl AsRef<Path>, options: VideoOptions) -> Result<Self, AppError> {
        let slots = options.slots;
        if !(2..=3).contains(&slots) {
            return Err(AppError::input("video pipeline requires 2 or 3 slots"));
        }
        let mut sink = VideoSink::new(path, options)?;
        let (jobs, pending) = mpsc::sync_channel(slots);
        let (recycle, free) = mpsc::sync_channel(slots);
        for _ in 0..slots {
            recycle
                .send(FrameReadback::default())
                .map_err(AppError::backend)?;
        }
        let worker = thread::Builder::new()
            .name("plotq-video".into())
            .spawn(move || {
                while let Ok(job) = pending.recv() {
                    match job {
                        Job::Finish => return sink.finish(),
                        #[cfg(feature = "video-diagnostics")]
                        Job::Measure {
                            slot,
                            wait,
                            profile,
                            reply,
                        } => {
                            let timing = sink.write_rgba(
                                slot.pixels(),
                                Some(Instant::now()),
                                wait,
                                profile,
                            )?;
                            recycle.send(slot).map_err(AppError::backend)?;
                            reply.send(timing).map_err(AppError::backend)?;
                        }
                        Job::Frame(frame) => {
                            let (slot, encoded) = frame
                                .complete(|rgba| {
                                    sink.write_rgba(rgba, None, Duration::ZERO, Default::default())
                                })
                                .map_err(AppError::backend)?;
                            encoded?;
                            recycle.send(slot).map_err(AppError::backend)?;
                        }
                    }
                }
                Err(AppError::backend("video dropped before finish"))
            })
            .map_err(AppError::backend)?;
        Ok(Self {
            options,
            accepted: 0,
            free,
            retry: None,
            jobs: Some(jobs),
            worker: Some(worker),
        })
    }

    /// Queue exactly one snapshot, waiting for a free slot under pressure.
    /// Success means accepted. Encoding errors surface on a later capture or finish.
    pub fn capture(&mut self, canvas: &Canvas) -> Result<(), AppError> {
        self.enqueue(canvas, |slot| {
            slot.submit(&canvas.renderer)
                .map(Job::Frame)
                .map_err(AppError::backend)
        })
    }

    #[cfg(feature = "video-diagnostics")]
    /// Diagnostic barrier. Wait for this frame's encoding to collect stage timings.
    pub fn capture_timed(&mut self, canvas: &Canvas) -> Result<VideoCaptureTiming, AppError> {
        self.measure(canvas, VideoCaptureProbe::default())
    }

    #[cfg(feature = "video-diagnostics")]
    /// Diagnostic barrier with optional spin wait and profiled GPU timestamp reads.
    pub fn capture_profiled(
        &mut self,
        canvas: &mut Canvas,
        probe: VideoCaptureProbe,
    ) -> Result<VideoCaptureTiming, AppError> {
        if probe.gpu_timestamps && !canvas.profile_ready {
            return Err(AppError::input("GPU capture requires render_profiled"));
        }
        self.measure(canvas, probe)
    }

    #[cfg(feature = "video-diagnostics")]
    fn measure(
        &mut self,
        canvas: &Canvas,
        probe: VideoCaptureProbe,
    ) -> Result<VideoCaptureTiming, AppError> {
        let (reply, result) = mpsc::channel();
        self.enqueue(canvas, |slot| {
            let start = Instant::now();
            let (_, profile) = slot
                .read_profiled(&canvas.renderer, probe.spin_wait, probe.gpu_timestamps)
                .map_err(AppError::backend)?;
            let wait = start.elapsed().saturating_sub(profile.timestamp_read);
            Ok(Job::Measure {
                slot: std::mem::take(slot),
                wait,
                profile,
                reply,
            })
        })?;
        result.recv().map_err(|_| self.worker_error())
    }

    fn enqueue(
        &mut self,
        canvas: &Canvas,
        prepare: impl FnOnce(&mut FrameReadback) -> Result<Job, AppError>,
    ) -> Result<(), AppError> {
        validate_capture(canvas, self.options, self.accepted)?;
        let Some(jobs) = self.jobs.as_ref() else {
            return Err(AppError::backend("video worker has stopped"));
        };
        let Some(mut slot) = self.retry.take().or_else(|| self.free.recv().ok()) else {
            return Err(self.worker_error());
        };
        let job = match prepare(&mut slot) {
            Ok(job) => job,
            Err(error) => {
                self.retry = Some(slot);
                return Err(error);
            }
        };
        if jobs.send(job).is_err() {
            return Err(self.worker_error());
        }
        self.accepted += 1;
        Ok(())
    }

    fn worker_error(&mut self) -> AppError {
        self.join()
            .err()
            .unwrap_or_else(|| AppError::backend("video worker stopped unexpectedly"))
    }

    /// Drain in submission order, finalize, flush and verify the sample count.
    pub fn finish(mut self) -> Result<VideoSummary, AppError> {
        if let Some(jobs) = self.jobs.take() {
            // Join reports the original worker error if the receiver is gone.
            let _ = jobs.send(Job::Finish);
        }
        let summary = self.join()?;
        if summary.frames != self.accepted {
            return Err(AppError::backend("video frame count mismatch"));
        }
        Ok(summary)
    }

    fn join(&mut self) -> Result<VideoSummary, AppError> {
        self.jobs.take();
        self.worker
            .take()
            .ok_or_else(|| AppError::backend("video worker has stopped"))?
            .join()
            .map_err(|_| AppError::backend("video worker panicked"))?
    }
}

impl Drop for VideoWriter {
    fn drop(&mut self) {
        if self.worker.is_some() {
            let _ = self.join();
        }
    }
}
