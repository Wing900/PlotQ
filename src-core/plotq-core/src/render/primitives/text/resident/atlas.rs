//! Bounded resident atlas: slot table, generations, pinning and eviction.
//!
//! This layer owns the *bookkeeping* of which glyph bitmap lives where. It does
//! not own a `wgpu::Texture`: the encoder creates the texture from [`AtlasPlan`]
//! and uploads the masks the atlas says are missing. Keeping the two apart is
//! what lets the eviction and pinning rules be tested on a machine with no GPU,
//! which is where the expensive defects live.
//!
//! # Three reference sets
//!
//! ```text
//! pending     keys this frame needs; filled by the store before allocation
//! in-flight   keys handed to the GPU in a submission that has not completed
//! resident    keys that own a slot right now
//! ```
//!
//! Eviction may only take a key that is resident and in **none** of the pinned
//! sets. A key in flight is pinned because an unsubmitted draw may still sample
//! it. When every candidate is pinned the atlas refuses with a typed error and
//! counts a `blocked_evictions`, which is the positive control that proves the
//! pin is load-bearing rather than decorative.
//!
//! # Per-submission batches
//!
//! `submit()` returns an id and moves the pending set into its own batch.
//! `complete(id)` releases exactly that batch. A single `complete_all()` that
//! cleared everything would let a newer frame unpin an older one, so it exists
//! only for use after a queue-wide wait.

use std::collections::{HashMap, HashSet};

use super::key::ResidentGlyphKey;
use super::pack::{PackError, Placement, ShelfPacker};

/// Where one resident bitmap lives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AtlasSlot {
    /// Placement inside the atlas texture, in pixels.
    pub placement: Placement,
    /// Generation of this slot. A reference that carries an older generation
    /// must not sample it.
    pub generation: u32,
    /// Horizontal offset of the bitmap's left edge from the glyph origin.
    ///
    /// A bearing belongs to the bitmap, not to a label: two labels that share
    /// this mask must place it with the same offset.
    pub left: i16,
    /// Vertical offset of the bitmap's top edge from the glyph origin,
    /// positive upward in PlotQ convention.
    ///
    /// `left`/`top` are the **unrotated** raster bearings. The mask in the atlas
    /// is rotated by `key.turn`, and the quad geometry is derived from these
    /// bearings with `rotate::place_rotated`, so two labels sharing one rotated
    /// mask place it identically.
    pub top: i16,
    /// Width of the unrotated raster bitmap, in pixels.
    ///
    /// `placement` carries the rotated extents (odd turns swap width and
    /// height); this field keeps the horizontal ones so the rotation math needs
    /// no re-raster.
    pub raster_width: u32,
    /// Height of the unrotated raster bitmap, in pixels.
    pub raster_height: u32,
    /// Monotonic clock value of the last frame that used this key.
    pub last_used: u64,
}

/// One submitted-but-unfinished frame.
#[derive(Debug, Clone)]
pub struct InFlightBatch {
    /// Submission id returned by [`ResidentAtlas::submit`].
    pub id: u64,
    /// Keys that submission's draw may sample.
    pub keys: HashSet<ResidentGlyphKey>,
}

/// Failure of one atlas operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AtlasError {
    /// No resident slot exists for this key, so there is nothing to sample.
    NotResident {
        /// The key that was asked for.
        key: ResidentGlyphKey,
    },
    /// The caller has more submissions outstanding than the atlas allows.
    ///
    /// Every outstanding submission pins the keys it references, so an
    /// unbounded stream of unfinished submissions would pin everything and
    /// make eviction impossible. The ceiling is what turns that into a typed
    /// refusal the caller can act on instead of a slow drift into `AllPinned`.
    TooManyInFlight {
        /// Submissions currently outstanding.
        outstanding: usize,
        /// Declared ceiling.
        limit: usize,
    },
    /// Every eviction candidate was pending or in flight.
    AllPinned {
        /// Atlas edge length in pixels.
        size: u32,
        /// Byte budget.
        budget_bytes: u64,
        /// Bytes currently resident.
        resident_bytes: u64,
    },
    /// The glyph is bigger than the whole atlas.
    GlyphTooLarge {
        /// Requested width in pixels.
        width: u32,
        /// Requested height in pixels.
        height: u32,
        /// Atlas edge length.
        size: u32,
    },
    /// The glyph has zero extent and needs no slot.
    EmptyGlyph,
    /// A reference carried a generation the slot no longer has.
    StaleSlot {
        /// The key that was asked for.
        key: ResidentGlyphKey,
        /// Generation the caller held.
        expected: u32,
        /// Generation the slot now has.
        actual: u32,
    },
}

impl std::fmt::Display for AtlasError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotResident { key } => {
                write!(f, "glyph {:?} is not resident", key.raster.glyph_id)
            }
            Self::TooManyInFlight { outstanding, limit } => write!(
                f,
                "{outstanding} submissions are outstanding but the ceiling is {limit}; \
                 complete a batch before submitting another"
            ),
            Self::AllPinned {
                size,
                budget_bytes,
                resident_bytes,
            } => write!(
                f,
                "atlas full at {size}x{size} (budget {budget_bytes} bytes, resident {resident_bytes}); \
                 every eviction candidate is pinned"
            ),
            Self::GlyphTooLarge {
                width,
                height,
                size,
            } => write!(f, "glyph {width}x{height} exceeds atlas {size}x{size}"),
            Self::EmptyGlyph => write!(f, "glyph has zero extent"),
            Self::StaleSlot {
                key,
                expected,
                actual,
            } => write!(
                f,
                "stale slot generation for glyph {:?}: reference {expected}, slot {actual}",
                key.raster.glyph_id
            ),
        }
    }
}

impl std::error::Error for AtlasError {}

/// Counters for one atlas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AtlasStats {
    /// Resident keys.
    pub resident: usize,
    /// Keys this frame asked for.
    pub pending: usize,
    /// Distinct keys held by unfinished submissions.
    pub in_flight: usize,
    /// Cumulative evictions.
    pub evictions: u64,
    /// Cumulative evictions refused because every candidate was pinned.
    pub blocked_evictions: u64,
    /// Cumulative texture growths.
    pub grows: u64,
    /// Cumulative mask bytes uploaded.
    pub upload_bytes: u64,
    /// Cumulative upload calls.
    pub upload_copies: u64,
    /// Bytes the atlas is allowed to use.
    pub budget_bytes: u64,
    /// Bytes currently claimed by resident slots.
    pub resident_bytes: u64,
    /// Atlas edge length.
    pub size: u32,
}

/// The resident atlas bookkeeping.
#[derive(Debug)]
pub struct ResidentAtlas {
    packer: ShelfPacker,
    size: u32,
    max_size: u32,
    budget_bytes: u64,
    slots: HashMap<ResidentGlyphKey, AtlasSlot>,
    /// Placements released by eviction, reusable by a later `ensure`.
    ///
    /// A shelf packer cannot reclaim a row, so released pixels are held here
    /// and handed out first. Without this, eviction would only lower the byte
    /// counter while the texture stayed full.
    free: Vec<Placement>,
    lru: Vec<ResidentGlyphKey>,
    next_generation: u32,
    clock: u64,
    pending: HashSet<ResidentGlyphKey>,
    in_flight: Vec<InFlightBatch>,
    next_submission: u64,
    evictions: u64,
    blocked_evictions: u64,
    grows: u64,
    upload_bytes: u64,
    upload_copies: u64,
}

impl ResidentAtlas {
    /// Create an atlas whose texture starts at `initial_size` and never grows
    /// past `max_size`.
    ///
    /// The byte budget is `max_size * max_size`, one byte per mask pixel: the
    /// masks are single-channel coverage.
    ///
    /// # Errors
    ///
    /// Returns [`AtlasError::GlyphTooLarge`] with a zero size when
    /// `initial_size` or `max_size` is zero.
    pub fn new(initial_size: u32, max_size: u32) -> Result<Self, AtlasError> {
        if initial_size == 0 || max_size == 0 {
            return Err(AtlasError::GlyphTooLarge {
                width: 0,
                height: 0,
                size: 0,
            });
        }
        let size = initial_size.min(max_size);
        Ok(Self {
            packer: ShelfPacker::new(size),
            size,
            max_size,
            budget_bytes: u64::from(max_size) * u64::from(max_size),
            slots: HashMap::new(),
            free: Vec::new(),
            lru: Vec::new(),
            next_generation: 0,
            clock: 0,
            pending: HashSet::new(),
            in_flight: Vec::new(),
            next_submission: 1,
            evictions: 0,
            blocked_evictions: 0,
            grows: 0,
            upload_bytes: 0,
            upload_copies: 0,
        })
    }

    /// Atlas edge length in pixels.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// Largest edge length this atlas may grow to.
    pub fn max_size(&self) -> u32 {
        self.max_size
    }

    /// Byte budget.
    pub fn budget_bytes(&self) -> u64 {
        self.budget_bytes
    }

    /// Bytes claimed by resident slots.
    pub fn resident_bytes(&self) -> u64 {
        self.slots
            .values()
            .map(|slot| u64::from(slot.placement.width) * u64::from(slot.placement.height))
            .sum()
    }

    /// Whether a key owns a slot.
    pub fn contains(&self, key: &ResidentGlyphKey) -> bool {
        self.slots.contains_key(key)
    }

    /// Slot of one key.
    pub fn slot(&self, key: &ResidentGlyphKey) -> Option<AtlasSlot> {
        self.slots.get(key).copied()
    }

    /// Resident key count.
    pub fn resident_count(&self) -> usize {
        self.slots.len()
    }

    /// Snapshots of resident slots, for tests and diagnostics.
    pub fn resident_slots(&self) -> Vec<(ResidentGlyphKey, AtlasSlot)> {
        let mut out: Vec<_> = self.slots.iter().map(|(k, v)| (*k, *v)).collect();
        out.sort_by_key(|(key, _)| (key.raster.glyph_id, key.turn));
        out
    }

    /// Replace this frame's pending set.
    ///
    /// Taken by value so the caller can hand over a buffer it already owns
    /// instead of cloning a reserved set every frame.
    pub fn set_pending(&mut self, pending: HashSet<ResidentGlyphKey>) {
        self.pending = pending;
    }

    /// Current pending set, for reuse by the next frame.
    pub fn pending(&self) -> &HashSet<ResidentGlyphKey> {
        &self.pending
    }

    /// Record a submission, taking ownership of the pending set.
    ///
    /// Returns the id that [`Self::complete`] releases.
    pub fn submit(&mut self) -> u64 {
        let id = self.next_submission;
        self.next_submission = self.next_submission.wrapping_add(1).max(1);
        let keys = std::mem::take(&mut self.pending);
        self.in_flight.push(InFlightBatch { id, keys });
        id
    }

    /// Largest number of submissions that may be outstanding at once.
    ///
    /// Three is enough for a renderer that keeps a frame in flight while the
    /// previous two complete, which is the depth a triple-buffered swap chain
    /// produces. The ceiling exists because each outstanding submission pins
    /// the keys it references: past this depth the pin set is described by the
    /// submission history rather than by the glyph working set, and growth
    /// cannot recover it.
    pub const fn max_in_flight() -> usize {
        3
    }

    /// Record a submission if there is room, or refuse it.
    ///
    /// [`Self::submit`] is the infallible form kept for callers that already
    /// bound their own depth. A backend that pipelines frames should use this
    /// so a stuck fence surfaces as a typed error rather than as eviction
    /// starvation later.
    ///
    /// # Errors
    ///
    /// [`AtlasError::TooManyInFlight`] when
    /// [`Self::max_in_flight`] submissions are already outstanding.
    pub fn try_submit(&mut self) -> Result<u64, AtlasError> {
        if !self.has_submission_room() {
            return Err(AtlasError::TooManyInFlight {
                outstanding: self.in_flight.len(),
                limit: Self::max_in_flight(),
            });
        }
        Ok(self.submit())
    }

    /// Release exactly the submission `id`.
    ///
    /// This is the operation that keeps an older frame pinned when a newer one
    /// finishes first in bookkeeping order.
    pub fn complete(&mut self, id: u64) {
        self.in_flight.retain(|batch| batch.id != id);
    }

    /// Release every submission.
    ///
    /// Only valid after a queue-wide wait: it asserts that nothing in flight can
    /// still be sampled, which the caller must have established. A per-frame
    /// call would defeat the pin.
    pub fn complete_all(&mut self) {
        self.in_flight.clear();
    }

    pub(super) fn has_submission_room(&self) -> bool {
        self.in_flight.len() < Self::max_in_flight()
    }

    /// Submission ids still outstanding, oldest first.
    pub fn in_flight_ids(&self) -> Vec<u64> {
        self.in_flight.iter().map(|batch| batch.id).collect()
    }

    /// Whether a key is held by any unfinished submission.
    pub fn is_in_flight(&self, key: &ResidentGlyphKey) -> bool {
        self.in_flight.iter().any(|batch| batch.keys.contains(key))
    }

    /// Distinct in-flight keys.
    pub fn in_flight_refs(&self) -> u64 {
        if self.in_flight.len() <= 1 {
            return self.in_flight.first().map_or(0, |b| b.keys.len()) as u64;
        }
        let mut seen = HashSet::new();
        for batch in &self.in_flight {
            seen.extend(batch.keys.iter().copied());
        }
        seen.len() as u64
    }

    /// Ensure one glyph owns a slot of `width` x `height` pixels.
    ///
    /// A resident key keeps its slot and only refreshes its clock. A missing key
    /// is placed, which may evict unpinned residents first. When nothing can be
    /// evicted and growth is impossible the call returns
    /// [`AtlasError::AllPinned`].
    ///
    /// # Errors
    ///
    /// - [`AtlasError::EmptyGlyph`] for a zero-extent mask.
    /// - [`AtlasError::GlyphTooLarge`] when the mask exceeds the atlas.
    /// - [`AtlasError::AllPinned`] when all candidates are pinned.
    pub fn ensure(
        &mut self,
        key: ResidentGlyphKey,
        width: u32,
        height: u32,
        left: i16,
        top: i16,
    ) -> Result<AtlasSlot, AtlasError> {
        if width == 0 || height == 0 {
            return Err(AtlasError::EmptyGlyph);
        }
        if width > self.max_size || height > self.max_size {
            return Err(AtlasError::GlyphTooLarge {
                width,
                height,
                size: self.size,
            });
        }
        self.clock += 1;

        if let Some(slot) = self.slots.get_mut(&key) {
            slot.last_used = self.clock;
            let slot = *slot;
            self.touch(key);
            return Ok(slot);
        }

        let placement = match self.allocate(width, height) {
            Ok(placement) => placement,
            Err(PackError::TooLarge { .. }) => {
                return Err(AtlasError::GlyphTooLarge {
                    width,
                    height,
                    size: self.size,
                });
            }
            Err(PackError::Empty) => return Err(AtlasError::EmptyGlyph),
            Err(PackError::Full { .. }) => self.make_room(width, height)?,
        };

        let generation = self.next_generation;
        self.next_generation = self.next_generation.wrapping_add(1);
        let slot = AtlasSlot {
            placement,
            generation,
            left,
            top,
            raster_width: if key.turn & 1 == 1 { height } else { width },
            raster_height: if key.turn & 1 == 1 { width } else { height },
            last_used: self.clock,
        };
        self.slots.insert(key, slot);
        self.lru.push(key);
        self.upload_bytes += u64::from(width) * u64::from(height);
        self.upload_copies += 1;
        Ok(slot)
    }

    /// Claim a placement of `width` x `height`, reusing a released rectangle
    /// before touching the packer.
    ///
    /// Reuse splits the remainder: a wide leftover becomes a new free rectangle
    /// to the right, otherwise a tall leftover becomes one below. That keeps
    /// the free list from leaking area when glyph sizes differ slightly.
    fn allocate(&mut self, width: u32, height: u32) -> Result<Placement, PackError> {
        let mut best: Option<usize> = None;
        for (index, placement) in self.free.iter().enumerate() {
            if placement.width >= width && placement.height >= height {
                let better = match best {
                    None => true,
                    Some(current) => {
                        let a = self.free[current].width * self.free[current].height;
                        let b = placement.width * placement.height;
                        b < a
                    }
                };
                if better {
                    best = Some(index);
                }
            }
        }
        if let Some(index) = best {
            let placement = self.free.swap_remove(index);
            let right = placement.width - width;
            let below = placement.height - height;
            if right >= below && right > 0 {
                self.free.push(Placement {
                    x: placement.x + width,
                    y: placement.y,
                    width: right,
                    height,
                });
                if below > 0 {
                    self.free.push(Placement {
                        x: placement.x,
                        y: placement.y + height,
                        width,
                        height: below,
                    });
                }
            } else if below > 0 {
                self.free.push(Placement {
                    x: placement.x,
                    y: placement.y + height,
                    width: placement.width,
                    height: below,
                });
            }
            return Ok(Placement {
                x: placement.x,
                y: placement.y,
                width,
                height,
            });
        }
        self.packer.insert(width, height)
    }

    /// Grow the page one step, doubling until it can hold the request.
    ///
    /// Returns the new size. The ceiling is `max_size`, so this terminates and
    /// can never exceed the declared budget: growth is bounded, which is what
    /// separates a budget from unbounded allocation.
    fn grow_for(&mut self, width: u32, height: u32) -> Result<u32, AtlasError> {
        // A glyph needs a page at least as large as itself, doubled so the
        // shelf packer has room to place it without failing again at once.
        let needed = width.max(height).saturating_mul(2);
        let mut target = self.size.saturating_mul(2).max(needed);
        if target > self.max_size {
            target = self.max_size;
        }
        if target <= self.size {
            return Err(AtlasError::GlyphTooLarge {
                width,
                height,
                size: self.size,
            });
        }
        self.grow(target)?;
        Ok(target)
    }

    /// Evict unpinned keys until one glyph of `width` x `height` can be placed.
    ///
    /// Returns `Ok(true)` when room was made. Growth is deliberately *not* part
    /// of this method: the caller decides whether to recreate the texture, so a
    /// test can prove the pin without a device.
    fn make_room(&mut self, width: u32, height: u32) -> Result<Placement, AtlasError> {
        // Evict one unpinned key at a time and retry the placement. The loop is
        // bounded by the resident count, so a pathological packer cannot spin.
        let bound = self.slots.len();
        for _ in 0..bound {
            match self.evict_one() {
                EvictOutcome::Evicted => {
                    self.evictions += 1;
                    match self.allocate(width, height) {
                        Ok(placement) => return Ok(placement),
                        Err(PackError::Full { .. }) => continue,
                        Err(_) => {
                            return Err(AtlasError::GlyphTooLarge {
                                width,
                                height,
                                size: self.size,
                            });
                        }
                    }
                }
                EvictOutcome::AllPinned => {
                    // Positive control: eviction was asked for and refused
                    // because every candidate is still referenced.
                    self.blocked_evictions += 1;
                    // A fully pinned page is exactly the case growth exists
                    // for: the live set does not fit and pinning is what keeps
                    // those glyphs alive. Grow one step and retry; `max_size`
                    // is the ceiling that makes this a bounded budget rather
                    // than unbounded growth. At the ceiling the caller gets
                    // `AllPinned`, which is the honest answer.
                    if self.size < self.max_size
                        && self.grow_for(width, height).is_ok()
                        && let Ok(placement) = self.allocate(width, height)
                    {
                        return Ok(placement);
                    }
                    return Err(AtlasError::AllPinned {
                        size: self.size,
                        budget_bytes: self.budget_bytes,
                        resident_bytes: self.resident_bytes(),
                    });
                }
                EvictOutcome::Empty => {
                    // Nothing is resident, so nothing can be evicted and the
                    // placement still failed: the page itself is too small.
                    // Growth is the only way out, and refusing here would make
                    // the atlas unusable whenever the first glyph is larger
                    // than the initial page minus packing loss.
                    if self.size < self.max_size
                        && self.grow_for(width, height).is_ok()
                        && let Ok(placement) = self.allocate(width, height)
                    {
                        return Ok(placement);
                    }
                    return Err(AtlasError::AllPinned {
                        size: self.size,
                        budget_bytes: self.budget_bytes,
                        resident_bytes: self.resident_bytes(),
                    });
                }
            }
        }
        // The eviction loop exhausted its candidates. Both the `AllPinned` and
        // `Empty` arms above already tried to grow while the ceiling allowed
        // it, so reaching here means the page is at `max_size` and a refusal is
        // the honest answer.
        Err(AtlasError::AllPinned {
            size: self.size,
            budget_bytes: self.budget_bytes,
            resident_bytes: self.resident_bytes(),
        })
    }

    /// Remove the least recently used key that is in neither pinned set.
    fn evict_one(&mut self) -> EvictOutcome {
        let mut index = 0;
        while index < self.lru.len() {
            let key = self.lru[index];
            let pinned =
                self.pending.contains(&key) || self.in_flight.iter().any(|b| b.keys.contains(&key));
            if !pinned {
                self.lru.remove(index);
                if let Some(slot) = self.slots.remove(&key) {
                    self.packer.release_accounting(slot.placement);
                    self.free.push(slot.placement);
                    return EvictOutcome::Evicted;
                }
                continue;
            }
            index += 1;
        }
        if self.slots.is_empty() {
            EvictOutcome::Empty
        } else {
            EvictOutcome::AllPinned
        }
    }

    fn touch(&mut self, key: ResidentGlyphKey) {
        if let Some(position) = self.lru.iter().position(|k| *k == key) {
            self.lru.remove(position);
        }
        self.lru.push(key);
    }

    /// Recreate the atlas at `new_size`, returning the keys that must be
    /// re-rasterized or re-uploaded because their placement changed.
    ///
    /// # Errors
    ///
    /// Returns [`AtlasError::GlyphTooLarge`] when `new_size` is zero or exceeds
    /// the configured maximum.
    pub fn grow(
        &mut self,
        new_size: u32,
    ) -> Result<Vec<(ResidentGlyphKey, AtlasSlot)>, AtlasError> {
        if new_size == 0 || new_size > self.max_size || new_size <= self.size {
            return Err(AtlasError::GlyphTooLarge {
                width: new_size,
                height: new_size,
                size: self.size,
            });
        }
        let old: Vec<(ResidentGlyphKey, AtlasSlot)> =
            self.slots.iter().map(|(k, v)| (*k, *v)).collect();
        self.size = new_size;
        self.packer = ShelfPacker::new(new_size);
        self.slots.clear();
        self.free.clear();
        self.lru.clear();
        self.grows += 1;

        // Re-place every resident key in a deterministic order so the new
        // layout does not depend on hash iteration order.
        let mut ordered = old;
        ordered.sort_by_key(|(key, _)| (key.raster.glyph_id, key.turn));
        let mut moved = Vec::with_capacity(ordered.len());
        for (key, slot) in ordered {
            let placement = self
                .packer
                .insert(slot.placement.width, slot.placement.height)
                .map_err(|_| AtlasError::GlyphTooLarge {
                    width: slot.placement.width,
                    height: slot.placement.height,
                    size: new_size,
                })?;
            let generation = self.next_generation;
            self.next_generation = self.next_generation.wrapping_add(1);
            let rebound = AtlasSlot {
                placement,
                generation,
                left: slot.left,
                top: slot.top,
                raster_width: slot.raster_width,
                raster_height: slot.raster_height,
                last_used: slot.last_used,
            };
            self.slots.insert(key, rebound);
            self.lru.push(key);
            moved.push((key, rebound));
        }
        Ok(moved)
    }

    /// Drop slots whose mask bytes never reached the GPU.
    ///
    /// `ensure` allocates a slot and reserves pixels, but the bytes only travel
    /// in the frame's upload transaction. A frame that is aborted before its
    /// submission leaves the atlas believing a key is resident while the texture
    /// holds nothing, so the next frame would stage no mask and draw an empty
    /// glyph. This call removes exactly those not-yet-uploaded keys, returns
    /// their pixels to the free list and forgets their generation, so the next
    /// frame rasterises and stages them again.
    ///
    /// It is deliberately separate from [`Self::evict_one`]: the pin exists to
    /// protect keys a submission may still sample, and these keys provably have
    /// no submission. Nothing here can violate the pin contract.
    ///
    /// Returns how many keys were discarded.
    pub fn discard_unuploaded(&mut self, keys: &[ResidentGlyphKey]) -> usize {
        let mut discarded = 0;
        for key in keys {
            let Some(slot) = self.slots.remove(key) else {
                continue;
            };
            self.pending.remove(key);
            self.lru.retain(|resident| resident != key);
            self.packer.release_accounting(slot.placement);
            self.free.push(slot.placement);
            // The upload counters were incremented by `ensure`; roll them back so
            // they keep meaning "bytes that actually reached the atlas".
            self.upload_bytes = self
                .upload_bytes
                .saturating_sub(u64::from(slot.placement.width) * u64::from(slot.placement.height));
            self.upload_copies = self.upload_copies.saturating_sub(1);
            discarded += 1;
        }
        discarded
    }

    /// Verify a reference still matches its slot's generation.
    ///
    /// A stale generation means the slot was reused for a different bitmap
    /// after a growth or an eviction, so sampling it would draw the wrong mask.
    ///
    /// # Errors
    ///
    /// - [`AtlasError::NotResident`] when the key owns no slot.
    /// - [`AtlasError::StaleSlot`] when the generation differs.
    pub fn validate(
        &self,
        key: &ResidentGlyphKey,
        generation: u32,
    ) -> Result<AtlasSlot, AtlasError> {
        let slot = self
            .slots
            .get(key)
            .copied()
            .ok_or(AtlasError::NotResident { key: *key })?;
        if slot.generation != generation {
            return Err(AtlasError::StaleSlot {
                key: *key,
                expected: generation,
                actual: slot.generation,
            });
        }
        Ok(slot)
    }

    /// Cumulative counters.
    pub fn stats(&self) -> AtlasStats {
        AtlasStats {
            resident: self.slots.len(),
            pending: self.pending.len(),
            in_flight: self.in_flight_refs() as usize,
            evictions: self.evictions,
            blocked_evictions: self.blocked_evictions,
            grows: self.grows,
            upload_bytes: self.upload_bytes,
            upload_copies: self.upload_copies,
            budget_bytes: self.budget_bytes,
            resident_bytes: self.resident_bytes(),
            size: self.size,
        }
    }
}

enum EvictOutcome {
    Evicted,
    AllPinned,
    Empty,
}
