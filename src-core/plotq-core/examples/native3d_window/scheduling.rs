//! Example-only policy; does not render or own a window.
use std::time::{Duration, Instant};
const RETRY: Duration = Duration::from_millis(16);
pub(super) fn smoke_budget(soak_seconds: Option<u64>) -> Duration {
    // The CLI validates soak duration as 10..=3600 seconds.
    Duration::from_secs(soak_seconds.unwrap_or(0) + 15)
}
pub(super) struct Schedule {
    pub(super) request_redraw: bool,
    pub(super) wake_at: Option<Instant>,
}
pub(super) struct FrameGate {
    dirty: bool,
    queued: bool,
    drawable: bool,
    retry_at: Option<Instant>,
    requests: u64,
}
impl Default for FrameGate {
    fn default() -> Self {
        Self {
            dirty: true,
            queued: false,
            drawable: true,
            retry_at: None,
            requests: 0,
        }
    }
}
impl FrameGate {
    pub(super) fn mark_dirty(&mut self) {
        self.dirty = true;
    }
    pub(super) fn set_drawable(&mut self, drawable: bool) {
        self.drawable = drawable;
        self.dirty = true;
        if !drawable {
            self.queued = false;
            self.retry_at = None;
        }
    }
    pub(super) fn frame_started(&mut self) {
        self.queued = false;
        self.dirty = false;
        self.retry_at = None;
    }
    pub(super) fn frame_finished(&mut self, now: Instant, submitted: bool) {
        if !submitted {
            self.dirty = true;
            self.retry_at = Some(now + RETRY);
        }
    }
    pub(super) fn clean(&self) -> bool {
        !self.dirty && !self.queued
    }
    pub(super) fn requests(&self) -> u64 {
        self.requests
    }
    pub(super) fn plan(
        &mut self,
        now: Instant,
        animation: bool,
        deadline: Option<Instant>,
    ) -> Schedule {
        let work = self.drawable && !self.queued && (self.dirty || animation);
        let ready = work && self.retry_at.is_none_or(|t| t <= now);
        let mut wake_at = deadline;
        if ready {
            self.queued = true;
            self.requests += 1;
        } else if work && let Some(retry) = self.retry_at {
            wake_at = Some(wake_at.map_or(retry, |t| t.min(retry)));
        }
        Schedule {
            request_redraw: ready,
            wake_at,
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn watchdog_preserves_long_soak_budget() {
        assert_eq!(smoke_budget(None), Duration::from_secs(15));
        assert_eq!(smoke_budget(Some(60)), Duration::from_secs(75));
        assert_eq!(smoke_budget(Some(3600)), Duration::from_secs(3615));
    }
    #[test]
    fn dirty_requests_coalesce_until_frame() {
        let now = Instant::now();
        let mut g = FrameGate::default();
        assert!(g.plan(now, false, None).request_redraw);
        for _ in 0..1000 {
            g.mark_dirty();
            assert!(!g.plan(now, false, None).request_redraw);
        }
        g.frame_started();
        g.frame_finished(now, true);
        assert!(!g.plan(now, false, None).request_redraw);
        assert_eq!(g.requests(), 1);
    }
    #[test]
    fn pending_owner_wakes_without_idle_redraws() {
        let now = Instant::now();
        let mut g = FrameGate::default();
        g.frame_started();
        g.frame_finished(now, true);
        let due = now + Duration::from_millis(600);
        let p = g.plan(now, false, Some(due));
        assert!(!p.request_redraw);
        assert_eq!(p.wake_at, Some(due));
        g.mark_dirty();
        assert!(g.plan(due, false, None).request_redraw);
    }
    #[test]
    fn zero_size_waits_for_owner_but_never_renders() {
        let now = Instant::now();
        let mut g = FrameGate::default();
        g.set_drawable(false);
        let due = now + Duration::from_millis(600);
        let p = g.plan(now, true, Some(due));
        assert!(!p.request_redraw);
        assert_eq!(p.wake_at, Some(due));
        g.set_drawable(true);
        assert!(g.plan(now, false, None).request_redraw);
    }
    #[test]
    fn skip_backoff_uses_earliest_deadline() {
        let now = Instant::now();
        let mut g = FrameGate::default();
        g.frame_started();
        g.frame_finished(now, false);
        let owner = now + Duration::from_millis(3);
        let p = g.plan(now, false, Some(owner));
        assert!(!p.request_redraw);
        assert_eq!(p.wake_at, Some(owner));
        assert_eq!(g.plan(owner, false, None).wake_at, Some(now + RETRY));
        assert!(
            !g.plan(now + RETRY - Duration::from_nanos(1), true, None)
                .request_redraw
        );
        assert!(g.plan(now + RETRY, true, None).request_redraw);
    }
    #[test]
    fn animation_stops_cleanly_and_os_exposure_is_honored() {
        let now = Instant::now();
        let mut g = FrameGate::default();
        g.frame_started();
        g.frame_finished(now, true);
        assert!(g.plan(now, true, None).request_redraw);
        g.frame_started();
        g.frame_finished(now, true);
        assert!(!g.plan(now, false, None).request_redraw);
        // An unsolicited OS exposure redraw can still begin/finish a frame.
        g.frame_started();
        g.frame_finished(now, true);
        assert!(g.clean());
    }
}
