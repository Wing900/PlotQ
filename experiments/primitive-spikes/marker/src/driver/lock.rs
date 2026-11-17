//! GPU serial lock for the three primitive spikes.
//!
//! The contract (`docx/26-primitive-spike-execution-contract.md`) requires one
//! mutex file, `tmp/primitive-spikes/gpu.lock`, written with create-new
//! semantics. This module is the marker spike's own wrapper: it records the task,
//! PID and UTC time, holds the file for the duration of a GPU stage, and
//! removes it on release. It never deletes a lock it did not create, and it
//! reports the owner it found instead of stealing the file.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// One held lock; dropping it releases the file.
pub struct GpuLock {
    path: PathBuf,
    held: bool,
}

/// Why a lock could not be acquired.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LockError {
    /// Another task owns the lock. The string is the owner record.
    Held {
        /// Contents of the lock file.
        owner: String,
    },
    /// The lock file could not be created.
    Io(String),
    /// The wait deadline elapsed while another task held the lock.
    Timeout {
        /// Owner record at the deadline.
        owner: String,
    },
}

impl GpuLock {
    /// Acquire the lock, waiting up to `wait` for a holder to release it.
    ///
    /// # Errors
    ///
    /// [`LockError::Timeout`] when the deadline passes, [`LockError::Io`] when
    /// the file cannot be created.
    pub fn acquire(path: &Path, task: &str, wait: Duration) -> Result<Self, LockError> {
        let deadline = Instant::now() + wait;
        loop {
            match OpenOptions::new().write(true).create_new(true).open(path) {
                Ok(mut file) => {
                    let record = format!(
                        "task={task}\npid={}\nutc={}\n",
                        std::process::id(),
                        utc_now()
                    );
                    let _ = file.write_all(record.as_bytes());
                    let _ = file.flush();
                    return Ok(Self {
                        path: path.to_path_buf(),
                        held: true,
                    });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                    let owner = std::fs::read_to_string(path).unwrap_or_default();
                    if Instant::now() >= deadline {
                        return Err(LockError::Timeout { owner });
                    }
                    std::thread::sleep(Duration::from_millis(500));
                }
                Err(error) => return Err(LockError::Io(error.to_string())),
            }
        }
    }

    /// Release the lock file.
    pub fn release(mut self) {
        self.drop_lock();
    }

    fn drop_lock(&mut self) {
        if self.held {
            let _ = std::fs::remove_file(&self.path);
            self.held = false;
        }
    }
}

impl Drop for GpuLock {
    fn drop(&mut self) {
        self.drop_lock();
    }
}

/// Current UTC time as an ISO-8601 string.
pub fn utc_now() -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    let seconds = now.as_secs();
    let days = seconds / 86_400;
    let seconds_of_day = seconds % 86_400;
    let (year, month, day) = civil_from_days(days as i64);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        seconds_of_day / 3600,
        (seconds_of_day % 3600) / 60,
        seconds_of_day % 60
    )
}

fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u32, d as u32)
}

#[cfg(test)]
mod tests {
    use super::{GpuLock, LockError, utc_now};
    use std::time::Duration;

    #[test]
    fn utc_now_has_the_iso_shape() {
        let stamp = utc_now();
        assert_eq!(stamp.len(), 20, "{stamp}");
        assert!(stamp.ends_with('Z'));
        assert_eq!(&stamp[4..5], "-");
    }

    #[test]
    fn a_second_acquire_reports_the_owner() {
        let dir = std::env::temp_dir().join(format!("gx-marker-lock-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("gpu.lock");
        let _ = std::fs::remove_file(&path);
        let first = GpuLock::acquire(&path, "marker-test", Duration::from_millis(10));
        assert!(first.is_ok());
        let second = GpuLock::acquire(&path, "marker-test-2", Duration::from_millis(10));
        assert!(matches!(second, Err(LockError::Timeout { .. })));
        if let Ok(lock) = first {
            lock.release();
        }
        let third = GpuLock::acquire(&path, "marker-test-3", Duration::from_millis(10));
        assert!(third.is_ok());
        if let Ok(lock) = third {
            lock.release();
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
