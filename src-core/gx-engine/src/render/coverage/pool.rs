//! Coverage target reuse: one scratch allocation, resize on key change only.
//!
//! Artists are composited in order, so a single coverage scratch is enough:
//! every artist clears it, rasterizes its geometry into it, resolves it and
//! composites the result. Nothing here allocates per frame. A key change
//! (resize, sample-count change) recreates the pair once and reports it.

use super::{CoverageError, CoverageTargetKey, CoverageTargetSpec};

/// Default byte budget for the coverage scratch pair.
///
/// 64 MiB covers a 3840x2160 4x target (33 MiB) with room to spare and keeps a
/// misconfigured size from allocating without bound.
pub const DEFAULT_COVERAGE_BUDGET_BYTES: u64 = 64 << 20;

/// What an acquire call did to the resident allocation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AcquireOutcome {
    /// The resident allocation already matched the request.
    Reused,
    /// No allocation was resident, so one was created.
    Created,
    /// A differently sized allocation was replaced.
    Recreated,
}

/// Result of one acquire call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoverageLease {
    /// Key of the allocation now resident.
    pub key: CoverageTargetKey,
    /// Whether it was reused, created or recreated.
    pub outcome: AcquireOutcome,
    /// Monotonic allocation generation; changes on create, recreate and release.
    pub generation: u64,
    /// Bytes held by the pair.
    pub bytes: u64,
}

/// Lifetime counters for one pool.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CoveragePoolStats {
    /// Acquisitions that matched the resident key.
    pub hits: u64,
    /// Acquisitions that created the first allocation.
    pub misses: u64,
    /// Acquisitions that replaced a differently keyed allocation.
    pub recreations: u64,
    /// Explicit releases.
    pub releases: u64,
    /// Bytes currently resident.
    pub resident_bytes: u64,
    /// Maximum bytes ever resident.
    pub peak_bytes: u64,
}

/// Device-independent coverage allocation bookkeeping.
///
/// The GPU half ([`super::CoverageTargets`]) owns the textures and drives this
/// pool, so the reuse decision and the allocation it describes live in one
/// place. The pool holds no device handle and can be exercised without a GPU.
///
/// [`CoveragePoolStats::resident_bytes`] and [`CoveragePoolStats::peak_bytes`]
/// are budget accounting, not a measurement of GPU memory. wgpu reference-counts
/// textures: a bind group or an in-flight command buffer created before a
/// recreate can keep the previous pair alive, so the process may hold more than
/// this counter reports, briefly two pairs. The pool never claims otherwise.
#[derive(Debug)]
pub struct CoveragePool {
    key: Option<CoverageTargetKey>,
    resident_bytes: u64,
    max_bytes: u64,
    generation: u64,
    stats: CoveragePoolStats,
}

impl CoveragePool {
    /// Create a pool with an explicit byte budget.
    pub const fn new(max_bytes: u64) -> Self {
        Self {
            key: None,
            resident_bytes: 0,
            max_bytes,
            generation: 0,
            stats: CoveragePoolStats {
                hits: 0,
                misses: 0,
                recreations: 0,
                releases: 0,
                resident_bytes: 0,
                peak_bytes: 0,
            },
        }
    }

    /// Create a pool with [`DEFAULT_COVERAGE_BUDGET_BYTES`].
    pub const fn with_default_budget() -> Self {
        Self::new(DEFAULT_COVERAGE_BUDGET_BYTES)
    }

    /// Configured byte budget.
    pub const fn max_bytes(&self) -> u64 {
        self.max_bytes
    }

    /// Key of the resident allocation, if any.
    pub const fn resident(&self) -> Option<CoverageTargetKey> {
        self.key
    }

    /// Bytes currently resident.
    pub const fn resident_bytes(&self) -> u64 {
        self.resident_bytes
    }

    /// Lifetime counters including current residency.
    pub const fn stats(&self) -> CoveragePoolStats {
        self.stats
    }

    /// Decide whether `spec` reuses the resident allocation.
    ///
    /// The budget is checked before any allocation, so an oversized request
    /// fails with [`CoverageError::BudgetExceeded`] instead of growing the
    /// process.
    pub fn acquire(&mut self, spec: CoverageTargetSpec) -> Result<CoverageLease, CoverageError> {
        let bytes = spec.total_bytes();
        if bytes > self.max_bytes {
            return Err(CoverageError::BudgetExceeded {
                required: bytes,
                budget: self.max_bytes,
            });
        }
        let key = spec.key();
        let outcome = match self.key {
            Some(resident) if resident == key => {
                self.stats.hits += 1;
                AcquireOutcome::Reused
            }
            Some(_) => {
                self.stats.recreations += 1;
                self.generation += 1;
                AcquireOutcome::Recreated
            }
            None => {
                self.stats.misses += 1;
                self.generation += 1;
                AcquireOutcome::Created
            }
        };
        self.key = Some(key);
        self.resident_bytes = bytes;
        self.stats.resident_bytes = bytes;
        self.stats.peak_bytes = self.stats.peak_bytes.max(bytes);
        Ok(CoverageLease {
            key,
            outcome,
            generation: self.generation,
            bytes,
        })
    }

    /// Drop the resident allocation. Returns whether one existed.
    pub fn release(&mut self) -> bool {
        if self.key.take().is_none() {
            return false;
        }
        self.resident_bytes = 0;
        self.generation += 1;
        self.stats.releases += 1;
        self.stats.resident_bytes = 0;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CoverageFormat, CoverageTargetSpec};
    use super::{AcquireOutcome, CoveragePool};

    fn spec(width: u32, height: u32) -> CoverageTargetSpec {
        match CoverageTargetSpec::new(width, height, 4, CoverageFormat::R8Unorm) {
            Ok(spec) => spec,
            Err(error) => panic!("{error}"),
        }
    }

    #[test]
    fn reuses_identical_key_without_new_generation() {
        let mut pool = CoveragePool::with_default_budget();
        let first = pool.acquire(spec(64, 64));
        let second = pool.acquire(spec(64, 64));
        match (first, second) {
            (Ok(a), Ok(b)) => {
                assert_eq!(a.outcome, AcquireOutcome::Created);
                assert_eq!(b.outcome, AcquireOutcome::Reused);
                assert_eq!(a.generation, b.generation);
                assert_eq!(pool.stats().hits, 1);
            }
            (_, Err(error)) | (Err(error), _) => panic!("{error}"),
        }
    }

    #[test]
    fn resize_recreates_and_counts_once() {
        let mut pool = CoveragePool::with_default_budget();
        let _first = pool.acquire(spec(64, 64));
        let resized = pool.acquire(spec(128, 64));
        match resized {
            Ok(lease) => {
                assert_eq!(lease.outcome, AcquireOutcome::Recreated);
                assert_eq!(pool.stats().recreations, 1);
                assert_eq!(pool.stats().misses, 1);
            }
            Err(error) => panic!("{error}"),
        }
    }

    #[test]
    fn oversized_request_fails_without_residency() {
        let mut pool = CoveragePool::new(1024);
        assert!(pool.acquire(spec(640, 480)).is_err());
        assert_eq!(pool.resident(), None);
        assert_eq!(pool.stats().peak_bytes, 0);
    }

    #[test]
    fn release_frees_and_bumps_generation() {
        let mut pool = CoveragePool::with_default_budget();
        let lease = match pool.acquire(spec(32, 32)) {
            Ok(lease) => lease,
            Err(error) => panic!("{error}"),
        };
        assert!(pool.release());
        assert_eq!(pool.resident_bytes(), 0);
        assert_eq!(pool.stats().releases, 1);
        let next = match pool.acquire(spec(32, 32)) {
            Ok(lease) => lease,
            Err(error) => panic!("{error}"),
        };
        assert!(next.generation > lease.generation);
    }
}
