//! Shared GPU mutex, matching the product probes' protocol.
//!
//! Atomic `create_new` on `tmp/primitive-spikes/gpu.lock`, an owner line with
//! task, PID and UTC, released in `Drop`. A lock held past the wait budget is
//! reported as a typed timeout and never deleted.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Default wait budget before a device step reports BLOCKED.
pub const DEFAULT_WAIT: Duration = Duration::from_secs(600);

/// Held GPU lock; removing it is the drop's job.
pub struct GpuLock {
    path: PathBuf,
    file: Option<File>,
}

impl GpuLock {
    /// Acquire the shared lock, waiting up to `wait` for another owner.
    ///
    /// # Errors
    ///
    /// The last OS error when the lock cannot be created for a reason other
    /// than contention, or a timeout message when `wait` elapses.
    pub fn acquire(task: &str, wait: Duration) -> Result<Self, String> {
        let path = PathBuf::from("tmp/primitive-spikes/gpu.lock");
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let deadline = Instant::now() + wait;
        let mut notified = false;
        loop {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    let stamp = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0);
                    let _ = writeln!(file, "task={task} pid={} utc_unix={stamp}", std::process::id());
                    let _ = file.flush();
                    return Ok(Self {
                        path,
                        file: Some(file),
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    if Instant::now() >= deadline {
                        return Err(format!(
                            "LOCK_TIMEOUT: {} held by another owner for {}s",
                            path.display(),
                            wait.as_secs()
                        ));
                    }
                    if !notified {
                        eprintln!("waiting for shared GPU lock; no owner is interrupted");
                        notified = true;
                    }
                    std::thread::sleep(Duration::from_secs(2));
                }
                Err(error) => return Err(format!("lock create failed: {error}")),
            }
        }
    }

    /// Path of the lock file this guard owns.
    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for GpuLock {
    fn drop(&mut self) {
        drop(self.file.take());
        let _ = std::fs::remove_file(&self.path);
    }
}
