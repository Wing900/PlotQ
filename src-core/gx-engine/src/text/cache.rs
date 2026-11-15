//! Bounded shape cache with explicit hit/miss/eviction accounting.
//!
//! The cache stores `Arc<ShapedText>` handles keyed by [`ShapeKey`]. A hit
//! clones the `Arc`; the glyph vector is never copied. Capacity is a hard
//! entry count: when it is reached the least recently used entry is evicted
//! and counted, so an unbounded label stream cannot grow memory without
//! bound.
//!
//! Eviction order is a plain insertion-order queue over the key list. Labels
//! in a chart are revisited in bursts, so recency by insertion is enough to
//! keep the working set resident without a per-hit timestamp update.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use super::glyph::ShapedText;
use super::types::ShapeKey;

/// Outcome of one cache lookup or insertion.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShapeCacheStatus {
    /// The key was already resident; the stored handle was returned.
    Hit,
    /// The key was absent and a new layout was inserted.
    Miss,
    /// The key was absent, the cache was full and one entry was evicted.
    MissEvicted,
}

/// Cumulative counters of the shape cache.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ShapeCacheStats {
    /// Lookups answered from the cache.
    pub hits: u64,
    /// Lookups that required shaping.
    pub misses: u64,
    /// Entries dropped because the cache was full.
    pub evictions: u64,
    /// Entries currently resident.
    pub resident: usize,
}

impl ShapeCacheStats {
    /// Fraction of lookups answered without shaping, or `None` before any
    /// lookup happened.
    pub fn hit_rate(&self) -> Option<f64> {
        let total = self.hits + self.misses;
        (total > 0).then(|| self.hits as f64 / total as f64)
    }
}

/// Bounded LRU cache of shaped layouts.
pub(crate) struct ShapeCache {
    capacity: usize,
    entries: HashMap<ShapeKey, Arc<ShapedText>>,
    order: VecDeque<ShapeKey>,
    stats: ShapeCacheStats,
}

impl std::fmt::Debug for ShapeCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShapeCache")
            .field("capacity", &self.capacity)
            .field("resident", &self.entries.len())
            .finish_non_exhaustive()
    }
}

impl ShapeCache {
    /// Create a cache holding at most `capacity` entries.
    ///
    /// A zero capacity is raised to one: a cache that can never store a layout
    /// would re-shape every request while still reporting misses.
    pub(crate) fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: HashMap::new(),
            order: VecDeque::new(),
            stats: ShapeCacheStats::default(),
        }
    }

    /// Cumulative counters.
    pub(crate) fn stats(&self) -> ShapeCacheStats {
        ShapeCacheStats {
            resident: self.entries.len(),
            ..self.stats
        }
    }

    /// Return the resident handle for `key`, if any.
    pub(crate) fn get(&mut self, key: &ShapeKey) -> Option<Arc<ShapedText>> {
        match self.entries.get(key) {
            Some(handle) => {
                self.stats.hits += 1;
                Some(Arc::clone(handle))
            }
            None => None,
        }
    }

    /// Insert a freshly shaped layout, evicting the oldest entry if needed.
    ///
    /// Returns the status and the stored handle. When the same key is already
    /// resident the new value is dropped and the existing handle wins, so two
    /// callers racing on the same label still share one layout.
    pub(crate) fn insert(
        &mut self,
        key: ShapeKey,
        value: Arc<ShapedText>,
    ) -> (ShapeCacheStatus, Arc<ShapedText>) {
        if let Some(existing) = self.entries.get(&key) {
            self.stats.hits += 1;
            return (ShapeCacheStatus::Hit, Arc::clone(existing));
        }

        let mut status = ShapeCacheStatus::Miss;
        while self.entries.len() >= self.capacity {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if self.entries.remove(&oldest).is_some() {
                self.stats.evictions += 1;
                status = ShapeCacheStatus::MissEvicted;
            }
        }

        self.stats.misses += 1;
        self.order.push_back(key.clone());
        self.entries.insert(key, Arc::clone(&value));
        (status, value)
    }

    /// Drop every entry; counters are kept.
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}
