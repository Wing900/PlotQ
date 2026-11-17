//! GPU serial lock per the contract: one holder at a time across A/B/C.
//!
//! `tmp/primitive-spikes/gpu.lock` is acquired with atomic create-new
//! semantics; the holder records task, pid and UTC time. Dropping the guard
//! releases the file (RAII); the file is never deleted by others.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Guard: hold the lock until dropped.
pub struct GpuLock {
    _file: std::fs::File,
    path: PathBuf,
}

impl Drop for GpuLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Try to acquire the lock once; `None` means someone else holds it.
pub fn try_acquire(root: &Path, task: &str) -> Option<GpuLock> {
    let path = root.join("tmp").join("primitive-spikes").join("gpu.lock");
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .ok()?;
    let pid = std::process::id();
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let mut file = file;
    let _ = writeln!(file, "task={task} pid={pid} utc_unix={secs}");
    Some(GpuLock { _file: file, path })
}

/// Acquire with bounded waiting, reporting every 60 seconds.
///
/// Returns `Err(minutes_waited)` after the bound; the caller reports the
/// blocker and keeps the stage undrawn, per the contract's 10-minute rule.
pub fn acquire_or_report(
    root: &Path,
    task: &str,
    max_wait: std::time::Duration,
) -> Result<GpuLock, u64> {
    let start = std::time::Instant::now();
    let mut waited_min = 0_u64;
    loop {
        if let Some(lock) = try_acquire(root, task) {
            return Ok(lock);
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
        let waited = start.elapsed().as_secs() / 60;
        if waited > waited_min {
            waited_min = waited;
            if let Ok(content) =
                std::fs::read_to_string(root.join("tmp").join("primitive-spikes").join("gpu.lock"))
            {
                eprintln!("waiting for gpu.lock (held by: {})", content.trim());
            }
        }
        if start.elapsed() >= max_wait {
            return Err(waited_min);
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)] // unwrap on infallible test fixtures
mod tests {
    use super::*;

    #[test]
    fn lock_is_exclusive_and_released() {
        let dir = std::env::temp_dir().join("image-spike-lock-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        {
            let first = try_acquire(&dir, "image-test");
            assert!(first.is_some());
            let second = try_acquire(&dir, "image-test-2");
            assert!(second.is_none(), "second acquisition must fail");
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        let again = try_acquire(&dir, "image-test");
        assert!(again.is_some(), "lock released after drop");
    }
}
