//! Bounded shape cache with explicit hit/miss/eviction accounting.
//!
//! The cache stores `Arc<ShapedText>` handles keyed by (style, text). A hit
//! clones the `Arc`; the glyph vector is never copied. Capacity is a hard
//! entry count: when it is reached the least recently used entry is evicted
//! and counted, so an unbounded label stream cannot grow memory without
//! bound.
//!
//! The two-level key exists so a lookup does not have to build an owned key.
//! A [`ShapeKey`] owns its text as `Arc<str>`, so hashing a temporary key
//! allocates one string per request; at axis-label volumes that allocation
//! dominated the hit path. The outer map is keyed by the style (a small
//! `Copy` value) and the inner map is looked up by `&str`, so a resident label
//! costs one hash probe and one `Arc` clone with no heap traffic.
//!
//! Eviction order is a plain insertion-order queue over the key list. Labels
//! in a chart are revisited in bursts, so recency by insertion is enough to
//! keep the working set resident without a per-hit timestamp update.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use super::glyph::ShapedText;
use super::types::{ShapeKey, StyleKey};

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

/// One style's resident layouts.
struct StyleGroup {
    by_text: HashMap<Arc<str>, Arc<ShapedText>>,
}

/// Bounded LRU cache of shaped layouts.
///
/// Entries are grouped by style so a lookup can borrow its text. `order` holds
/// the global insertion order that eviction walks; it owns a key per entry,
/// which is the only allocation an insert performs beyond the layout itself.
pub(crate) struct ShapeCache {
    capacity: usize,
    groups: HashMap<StyleKey, StyleGroup>,
    order: VecDeque<ShapeKey>,
    stats: ShapeCacheStats,
}

impl std::fmt::Debug for ShapeCache {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShapeCache")
            .field("capacity", &self.capacity)
            .field("resident", &self.resident())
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
            groups: HashMap::new(),
            order: VecDeque::new(),
            stats: ShapeCacheStats::default(),
        }
    }

    /// Cumulative counters.
    pub(crate) fn stats(&self) -> ShapeCacheStats {
        ShapeCacheStats {
            resident: self.resident(),
            ..self.stats
        }
    }

    /// Entries currently resident across every style group.
    fn resident(&self) -> usize {
        self.groups.values().map(|g| g.by_text.len()).sum()
    }

    /// Return the resident handle for `key`, if any.
    ///
    /// The lookup borrows `key.text`, so a hit allocates nothing.
    pub(crate) fn get(&mut self, key: &ShapeKey) -> Option<Arc<ShapedText>> {
        let group = self.groups.get(&key.style_key())?;
        match group.by_text.get(key.text.as_ref()) {
            Some(handle) => {
                self.stats.hits += 1;
                Some(Arc::clone(handle))
            }
            None => None,
        }
    }

    /// Return the resident handle for a style and text pair, if any.
    ///
    /// This is the hot entry: it takes the text by reference, so the caller
    /// never builds an owned key to ask whether a layout is resident.
    pub(crate) fn get_by_text(
        &mut self,
        style: StyleKey,
        text: &str,
    ) -> Option<Arc<ShapedText>> {
        let group = self.groups.get(&style)?;
        match group.by_text.get(text) {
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
        if let Some(existing) = self.get(&key) {
            return (ShapeCacheStatus::Hit, existing);
        }

        let mut status = ShapeCacheStatus::Miss;
        while self.resident() >= self.capacity {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            if self.remove(&oldest) {
                self.stats.evictions += 1;
                status = ShapeCacheStatus::MissEvicted;
            }
        }

        self.stats.misses += 1;
        self.order.push_back(key.clone());
        self.groups
            .entry(key.style_key())
            .or_insert_with(|| StyleGroup {
                by_text: HashMap::new(),
            })
            .by_text
            .insert(Arc::clone(&key.text), Arc::clone(&value));
        (status, value)
    }

    /// Remove one entry, returning whether it was resident.
    fn remove(&mut self, key: &ShapeKey) -> bool {
        let style = key.style_key();
        let Some(group) = self.groups.get_mut(&style) else {
            return false;
        };
        let removed = group.by_text.remove(key.text.as_ref()).is_some();
        if group.by_text.is_empty() {
            self.groups.remove(&style);
        }
        removed
    }

    /// Drop every entry; counters are kept.
    pub(crate) fn clear(&mut self) {
        self.groups.clear();
        self.order.clear();
    }
}
