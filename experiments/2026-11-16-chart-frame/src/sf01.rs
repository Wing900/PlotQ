//! SF01 window trace.
//!
//! A minimize/restore session is observed by a person, so the evidence has to
//! be the numbers the renderer reported at each event rather than a
//! screenshot. `GX_SF01_TRACE=<path>` enables the trace; every resize and
//! every redraw appends one record. F9 and process exit flush it.
use std::io::Write;
use std::path::PathBuf;

/// One observed event: the window size, the resident text target and the
/// cumulative skipped-frame counter, before and after the event.
pub struct Trace {
    path: PathBuf,
    file: Option<std::fs::File>,
    records: u64,
}

impl Trace {
    /// Open the trace named by `GX_SF01_TRACE`, or nothing when it is unset.
    pub fn from_env() -> Option<Self> {
        let path = PathBuf::from(std::env::var_os("GX_SF01_TRACE")?);
        let file = std::fs::File::create(&path).ok()?;
        eprintln!("SF01_TRACE={}", path.display());
        Some(Self {
            path,
            file: Some(file),
            records: 0,
        })
    }

    /// Record a resize: the size the caller asked for, the renderer state
    /// before it, and the renderer state after it.
    #[allow(clippy::too_many_arguments)]
    pub fn record(
        &mut self,
        event: &str,
        asked_width: u32,
        asked_height: u32,
        window_before: Option<(u32, u32)>,
        text_before: Option<(u32, u32)>,
        window_after: (u32, u32),
        text_after: Option<(u32, u32)>,
        skipped: u64,
    ) {
        self.write_record(serde_json::json!({
            "event": event,
            "asked": [asked_width, asked_height],
            "window_before": window_before,
            "text_before": text_before,
            "window_after": window_after,
            "text_after": text_after,
            "text_matches_window": text_after == Some(window_after),
            "skipped": skipped,
        }));
    }

    /// Record one redraw at the current renderer state.
    pub fn record_redraw(&mut self, window: (u32, u32), text: Option<(u32, u32)>, skipped: u64) {
        self.write_record(serde_json::json!({
            "event": "redraw",
            "window_after": window,
            "text_after": text,
            "text_matches_window": text == Some(window),
            "skipped": skipped,
        }));
    }

    fn write_record(&mut self, value: serde_json::Value) {
        let Some(file) = self.file.as_mut() else {
            return;
        };
        if writeln!(file, "{value}").is_err() {
            self.file = None;
            return;
        }
        self.records += 1;
    }

    /// Flush the trace and report where it went.
    pub fn write(&mut self) -> std::io::Result<()> {
        if let Some(file) = self.file.as_mut() {
            file.flush()?;
            file.sync_all()?;
        }
        eprintln!(
            "SF01_TRACE_WRITTEN records={} path={}",
            self.records,
            self.path.display()
        );
        Ok(())
    }
}

impl Drop for Trace {
    fn drop(&mut self) {
        let _ = self.write();
    }
}
