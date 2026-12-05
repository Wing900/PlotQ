//! Process-wide GPU resource creation counters (experimental, task B).
//!
//! The experiment needs the total number of wgpu buffers and bind groups a
//! workload created, across every path (solid, dash, curve, arena). The
//! creation helpers are free functions without access to a renderer, so the
//! counters are process statics. They only count creations; they never affect
//! rendering.

use std::sync::atomic::{AtomicU64, Ordering};

static BUFFERS_CREATED: AtomicU64 = AtomicU64::new(0);
static BIND_GROUPS_CREATED: AtomicU64 = AtomicU64::new(0);
static BUFFER_BYTES_REQUESTED: AtomicU64 = AtomicU64::new(0);
static UNIFORM_BUFFERS_CREATED: AtomicU64 = AtomicU64::new(0);

/// Record one buffer creation.
pub(crate) fn record_buffer(bytes: u64) {
    BUFFERS_CREATED.fetch_add(1, Ordering::Relaxed);
    BUFFER_BYTES_REQUESTED.fetch_add(bytes, Ordering::Relaxed);
}

/// Record one uniform buffer creation.
pub(crate) fn record_uniform_buffer(bytes: u64) {
    record_buffer(bytes);
    UNIFORM_BUFFERS_CREATED.fetch_add(1, Ordering::Relaxed);
}

/// Record one bind group creation.
pub(crate) fn record_bind_group() {
    BIND_GROUPS_CREATED.fetch_add(1, Ordering::Relaxed);
}

/// Snapshot of the counters.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ResourceCounters {
    /// Buffers created since process start.
    pub buffers_created: u64,
    /// Uniform buffers created since process start.
    pub uniform_buffers_created: u64,
    /// Bind groups created since process start.
    pub bind_groups_created: u64,
    /// Sum of requested buffer sizes in bytes.
    pub buffer_bytes_requested: u64,
}

/// Read the current counters.
pub fn snapshot() -> ResourceCounters {
    ResourceCounters {
        buffers_created: BUFFERS_CREATED.load(Ordering::Relaxed),
        uniform_buffers_created: UNIFORM_BUFFERS_CREATED.load(Ordering::Relaxed),
        bind_groups_created: BIND_GROUPS_CREATED.load(Ordering::Relaxed),
        buffer_bytes_requested: BUFFER_BYTES_REQUESTED.load(Ordering::Relaxed),
    }
}
