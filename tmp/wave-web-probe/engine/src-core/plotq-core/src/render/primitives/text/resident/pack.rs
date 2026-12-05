//! Bounded shelf packer for the resident atlas.
//!
//! Glyph masks are axis-aligned rectangles of very different heights, so a
//! shelf (row) packer is a good fit: each row is one glyph height, and a glyph
//! goes into the first row that is tall enough and has room left. Rows are
//! closed when no later glyph can fit, so the packer never leaves a row open
//! forever.
//!
//! # Why not a general rectangle packer
//!
//! A guillotine or skyline packer would waste less space, but both need a free
//! list and a merge step, and both make "where did this glyph go" harder to
//! explain in a diagnostic. A shelf packer is O(rows) per insert and its layout
//! is fully determined by the insertion order, which makes the result
//! reproducible in a test.
//!
//! # Determinism
//!
//! The packer is deterministic given the same insert sequence. Tests rely on
//! that: the same glyphs inserted twice must land in the same places.

/// One placed rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// Left edge in atlas pixels.
    pub x: u32,
    /// Top edge in atlas pixels.
    pub y: u32,
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
}

/// Why a placement failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PackError {
    /// The rectangle is larger than the whole atlas.
    TooLarge {
        /// Requested width.
        width: u32,
        /// Requested height.
        height: u32,
        /// Atlas edge length.
        size: u32,
    },
    /// The rectangle fits in principle but no open row has room and every row
    /// is closed.
    Full {
        /// Requested width.
        width: u32,
        /// Requested height.
        height: u32,
    },
    /// A rectangle of zero width or height was requested.
    Empty,
}

impl std::fmt::Display for PackError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TooLarge {
                width,
                height,
                size,
            } => write!(f, "glyph {width}x{height} exceeds atlas {size}x{size}"),
            Self::Full { width, height } => {
                write!(f, "atlas has no room for glyph {width}x{height}")
            }
            Self::Empty => write!(f, "glyph has zero extent"),
        }
    }
}

impl std::error::Error for PackError {}

/// One open row.
#[derive(Debug, Clone, Copy)]
struct Shelf {
    /// Top edge of this row.
    y: u32,
    /// Height of this row, fixed by the first glyph placed in it.
    height: u32,
    /// Next free x within the row.
    cursor_x: u32,
}

/// A bounded shelf packer over a square atlas of `size` pixels.
#[derive(Debug, Clone)]
pub struct ShelfPacker {
    size: u32,
    shelves: Vec<Shelf>,
    /// First y that no row has claimed yet.
    next_y: u32,
    /// Bytes currently placed.
    used_bytes: u64,
}

impl ShelfPacker {
    /// Create an empty packer for a `size` x `size` atlas.
    pub fn new(size: u32) -> Self {
        Self {
            size,
            shelves: Vec::new(),
            next_y: 0,
            used_bytes: 0,
        }
    }

    /// Atlas edge length.
    pub fn size(&self) -> u32 {
        self.size
    }

    /// Pixels currently claimed by placed rectangles.
    pub fn used_pixels(&self) -> u64 {
        self.used_bytes
    }

    /// Number of open rows.
    pub fn shelf_count(&self) -> usize {
        self.shelves.len()
    }

    /// Forget every placement, as after a texture is recreated.
    pub fn reset(&mut self, size: u32) {
        self.size = size;
        self.shelves.clear();
        self.next_y = 0;
        self.used_bytes = 0;
    }

    /// Place one rectangle.
    ///
    /// # Errors
    ///
    /// - [`PackError::Empty`] for a zero-extent glyph.
    /// - [`PackError::TooLarge`] when the glyph cannot fit the atlas at all.
    /// - [`PackError::Full`] when no row has room and a new row cannot start.
    pub fn insert(&mut self, width: u32, height: u32) -> Result<Placement, PackError> {
        if width == 0 || height == 0 {
            return Err(PackError::Empty);
        }
        if width > self.size || height > self.size {
            return Err(PackError::TooLarge {
                width,
                height,
                size: self.size,
            });
        }

        // First row that is tall enough and still has horizontal room.
        for shelf in &mut self.shelves {
            if shelf.height >= height && shelf.cursor_x + width <= self.size {
                let placement = Placement {
                    x: shelf.cursor_x,
                    y: shelf.y,
                    width,
                    height,
                };
                shelf.cursor_x += width;
                self.used_bytes += u64::from(width) * u64::from(height);
                return Ok(placement);
            }
        }

        // No row fits: start a new one if the vertical band is free.
        if self.next_y + height <= self.size {
            let placement = Placement {
                x: 0,
                y: self.next_y,
                width,
                height,
            };
            self.shelves.push(Shelf {
                y: self.next_y,
                height,
                cursor_x: width,
            });
            self.next_y += height;
            self.used_bytes += u64::from(width) * u64::from(height);
            return Ok(placement);
        }

        Err(PackError::Full { width, height })
    }

    /// Release a placement so its pixels can be reused.
    ///
    /// A shelf packer cannot split a row, so this only returns the bytes to the
    /// accounting total; the pixels become reusable when the whole row is
    /// rebuilt. The resident atlas keeps a free list on top of this rather than
    /// relying on the packer, which is why releases are not part of its API.
    pub fn release_accounting(&mut self, placement: Placement) {
        let bytes = u64::from(placement.width) * u64::from(placement.height);
        self.used_bytes = self.used_bytes.saturating_sub(bytes);
    }
}
