//! Three endpoints, three timers, never mixed.
//!
//! - `cpu_us` starts at frame-input construction and stops when the frame's
//!   `queue.submit` returns. It never includes a wait.
//! - `completion_us` starts at the same point and stops when that submission is
//!   confirmed complete. The CPU deadline is taken first, so the two are not
//!   derived from each other.
//! - `gpu_render_us` / `gpu_total_us` come from timestamp queries, and only
//!   from them. When the adapter has no timestamp feature these are `None` with
//!   a reason; they are never synthesised by subtracting CPU from completion.

use std::time::Instant;

/// A running CPU timer for one frame.
#[derive(Debug)]
pub struct CpuTimer {
    start: Instant,
    /// Phase marks, in the order they were taken.
    marks: Vec<(&'static str, f64)>,
}

impl CpuTimer {
    /// Begin a frame.
    pub fn start() -> Self {
        Self {
            start: Instant::now(),
            marks: Vec::with_capacity(8),
        }
    }

    /// Record the end of a named phase, in microseconds since the frame began.
    pub fn mark(&mut self, name: &'static str) {
        self.marks
            .push((name, self.start.elapsed().as_secs_f64() * 1e6));
    }

    /// Microseconds since the frame began.
    pub fn elapsed_us(&self) -> f64 {
        self.start.elapsed().as_secs_f64() * 1e6
    }

    /// Duration of a named phase, as the difference between its mark and the
    /// previous one. `None` when the phase was never marked.
    pub fn phase_us(&self, name: &str) -> Option<f64> {
        let mut previous = 0.0;
        for (mark_name, value) in &self.marks {
            if *mark_name == name {
                return Some(value - previous);
            }
            previous = *value;
        }
        None
    }

    /// Start instant, for a completion wait that shares this frame's origin.
    pub fn start_instant(&self) -> Instant {
        self.start
    }
}

/// The CPU deadline of one frame, kept separate from the completion deadline.
#[derive(Debug, Clone, Copy)]
pub struct FrameDeadlines {
    /// Frame start through the return of `queue.submit`.
    pub cpu_us: f64,
    /// Frame start through confirmed completion of that submission.
    pub completion_us: Option<f64>,
}

/// Percentile with the audit's exact convention: sorted, index
/// `ceil(q*N) - 1`.
///
/// A different convention than the audit's would make the report and the audit
/// disagree about the same samples.
pub fn percentile(samples: &[f64], q: f64) -> Option<f64> {
    if samples.is_empty() {
        return None;
    }
    let mut sorted: Vec<f64> = samples.iter().copied().filter(|v| v.is_finite()).collect();
    if sorted.is_empty() {
        return None;
    }
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let index = (q * sorted.len() as f64).ceil() as usize;
    let index = index.saturating_sub(1).min(sorted.len() - 1);
    Some(sorted[index])
}

/// Median.
pub fn p50(samples: &[f64]) -> Option<f64> {
    percentile(samples, 0.5)
}

/// 95th percentile.
pub fn p95(samples: &[f64]) -> Option<f64> {
    percentile(samples, 0.95)
}

/// Median of the per-pair ratios.
///
/// The task forbids conflating this with a ratio of pooled medians: they answer
/// different questions and the report keeps them apart.
pub fn median_ratio(ratios: &[f64]) -> Option<f64> {
    median(ratios)
}

/// Median of a small set.
pub fn median(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let mid = sorted.len() / 2;
    Some(if sorted.len() % 2 == 0 {
        (sorted[mid - 1] + sorted[mid]) / 2.0
    } else {
        sorted[mid]
    })
}

/// Timestamp query support state for one run.
#[derive(Debug, Clone)]
pub struct GpuTiming {
    /// `None` when the adapter has no timestamp feature.
    pub period_ns: Option<f32>,
    /// Why GPU timing is unavailable, when it is.
    pub reason: Option<String>,
}

impl GpuTiming {
    /// Describe the timing state from the device's own report.
    pub fn from_device(supported: bool, period: Option<f32>) -> Self {
        if supported {
            Self {
                period_ns: period,
                reason: None,
            }
        } else {
            Self {
                period_ns: None,
                reason: Some("adapter does not expose TIMESTAMP_QUERY".to_string()),
            }
        }
    }

    /// Whether timestamps can be used.
    pub fn available(&self) -> bool {
        self.period_ns.is_some()
    }

    /// Convert a raw tick delta to microseconds.
    pub fn ticks_to_us(&self, ticks: u64) -> Option<f64> {
        self.period_ns
            .map(|period| ticks as f64 * f64::from(period) / 1000.0)
    }
}
