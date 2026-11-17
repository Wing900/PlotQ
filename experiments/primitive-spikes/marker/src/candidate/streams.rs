//! Instance attribute streams: position, size, colour and rank.
//!
//! # Why four streams
//!
//! A Collection of a million markers changes in four independent ways, and the
//! contract requires the upload bytes of each to be counted separately:
//!
//! | stream | stride | changes when |
//! |---|---|---|
//! | position | 8 B | a point moved, or the view moved |
//! | size | 4 B | a per-point size changed |
//! | colour | 16 B | a per-point colour changed |
//! | rank | 4 B | the painter order changed |
//!
//! A uniform Collection style lives in the 64-byte uniform block, so a
//! style-only frame rewrites 64 bytes and no stream at all. A per-point style
//! rewrites the colour stream only.
//!
//! # Packing
//!
//! Each stream packs into one contiguous `Vec<u8>` with a fixed stride, so the
//! upload is one `Queue::write_buffer` per changed stream and the buffer
//! offsets are `stream_index * stride`. The packed vectors are reused across
//! frames, so a steady-state frame allocates nothing.

use super::precision::{Anchor, encode_local};
use super::request::{MarkerColor, MarkerError, MarkerShape, MarkerStyle};

/// Bytes per position record: two `f32`.
pub const POSITION_STRIDE_BYTES: u64 = 8;

/// Bytes per size record: one `f32`.
pub const SIZE_STRIDE_BYTES: u64 = 4;

/// Bytes per colour record: four `f32`.
pub const COLOR_STRIDE_BYTES: u64 = 16;

/// Bytes per rank record: one `u32`.
pub const RANK_STRIDE_BYTES: u64 = 4;

/// Bytes per instance descriptor, the M2 and uniform-style path.
pub const INSTANCE_STRIDE_BYTES: u64 = 64;

/// Which streams a frame rewrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StreamRevisions {
    /// Position stream revision.
    pub position: u64,
    /// Size stream revision.
    pub size: u64,
    /// Colour stream revision.
    pub color: u64,
    /// Rank stream revision.
    pub rank: u64,
    /// Shape stream revision; a shape change rebuilds the descriptor list.
    pub shape: u64,
}

/// Counters from one stream pack.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StreamStats {
    /// Position bytes packed.
    pub position_bytes: u64,
    /// Size bytes packed.
    pub size_bytes: u64,
    /// Colour bytes packed.
    pub color_bytes: u64,
    /// Rank bytes packed.
    pub rank_bytes: u64,
    /// Points whose position was packed.
    pub points_packed: u64,
}

/// The packed attribute streams of one Collection.
#[derive(Debug, Clone, Default)]
pub struct MarkerStreams {
    /// Packed positions, `POSITION_STRIDE_BYTES` each.
    pub positions: Vec<u8>,
    /// Packed sizes, `SIZE_STRIDE_BYTES` each.
    pub sizes: Vec<u8>,
    /// Packed colours, `COLOR_STRIDE_BYTES` each.
    pub colors: Vec<u8>,
    /// Packed ranks, `RANK_STRIDE_BYTES` each.
    pub ranks: Vec<u8>,
    /// Packed shape codes, `4` bytes each.
    pub shapes: Vec<u8>,
    /// Point count the streams describe.
    pub count: usize,
}

impl MarkerStreams {
    /// Empty streams.
    pub fn new() -> Self {
        Self::default()
    }

    /// Drop every packed byte while keeping the allocations.
    pub fn reset(&mut self) {
        self.positions.clear();
        self.sizes.clear();
        self.colors.clear();
        self.ranks.clear();
        self.shapes.clear();
        self.count = 0;
    }

    /// Total bytes across every stream.
    pub fn total_bytes(&self) -> u64 {
        (self.positions.len()
            + self.sizes.len()
            + self.colors.len()
            + self.ranks.len()
            + self.shapes.len()) as u64
    }

    /// Pack one stream set.
    ///
    /// `display` holds the already-mapped display-pixel positions. `sizes_px`
    /// holds one `sqrt(s) * dpi / 72` per point. `colors` is `Some` only when
    /// the Collection uses a per-point style; otherwise the uniform block
    /// carries the colour and the stream stays empty. `ranks` holds one painter
    /// rank per point.
    ///
    /// # Errors
    ///
    /// [`MarkerError::InvalidSize`] when a per-point size is negative or not
    /// finite, and [`MarkerError::LimitExceeded`] when the streams disagree on
    /// length.
    pub fn pack(
        &mut self,
        anchor: &Anchor,
        display: &[[f64; 2]],
        sizes_px: &[f32],
        colors: Option<&[MarkerColor]>,
        ranks: &[u32],
        shapes: &[MarkerShape],
    ) -> Result<StreamStats, MarkerError> {
        let count = display.len();
        if sizes_px.len() != count || ranks.len() != count || shapes.len() != count {
            return Err(MarkerError::LimitExceeded {
                resource: "marker stream length",
                required: count as u64,
                limit: sizes_px.len().min(ranks.len()).min(shapes.len()) as u64,
            });
        }
        if let Some(colors) = colors
            && colors.len() != count
        {
            return Err(MarkerError::LimitExceeded {
                resource: "marker colour stream length",
                required: count as u64,
                limit: colors.len() as u64,
            });
        }
        self.reset();
        self.positions
            .reserve(count * POSITION_STRIDE_BYTES as usize);
        self.sizes.reserve(count * SIZE_STRIDE_BYTES as usize);
        self.ranks.reserve(count * RANK_STRIDE_BYTES as usize);
        self.shapes.reserve(count * 4);
        for (index, point) in display.iter().enumerate() {
            let local = encode_local(*point, anchor);
            self.positions.extend_from_slice(&local[0].to_le_bytes());
            self.positions.extend_from_slice(&local[1].to_le_bytes());
            let size = sizes_px[index];
            if !size.is_finite() || size < 0.0 {
                return Err(MarkerError::InvalidSize {
                    size: f64::from(size),
                });
            }
            self.sizes.extend_from_slice(&size.to_le_bytes());
            self.ranks.extend_from_slice(&ranks[index].to_le_bytes());
            self.shapes
                .extend_from_slice(&shapes[index].code().to_le_bytes());
        }
        if let Some(colors) = colors {
            self.colors.reserve(count * COLOR_STRIDE_BYTES as usize);
            for colour in colors {
                for channel in colour.linear() {
                    self.colors.extend_from_slice(&channel.to_le_bytes());
                }
            }
        }
        self.count = count;
        Ok(StreamStats {
            position_bytes: self.positions.len() as u64,
            size_bytes: self.sizes.len() as u64,
            color_bytes: self.colors.len() as u64,
            rank_bytes: self.ranks.len() as u64,
            points_packed: count as u64,
        })
    }

    /// Pack the full 64-byte descriptor list the M2 arms upload.
    ///
    /// Every field is written at the offset `pipeline::InstanceDescriptor`
    /// documents, so this function and the WGSL struct cannot drift apart.
    ///
    /// # Errors
    ///
    /// [`MarkerError::InvalidSize`] when a per-point size is negative or not
    /// finite.
    pub fn pack_descriptors(
        &mut self,
        anchor: &Anchor,
        display: &[[f64; 2]],
        sizes_px: &[f32],
        edge_px: &[f32],
        style: &MarkerStyle,
        colors: Option<&[MarkerColor]>,
        ranks: &[u32],
        shapes: &[MarkerShape],
    ) -> Result<Vec<u8>, MarkerError> {
        let count = display.len();
        let fill = style.resolved_face().unwrap_or([0.0; 4]);
        let stroke = style.resolved_edge().unwrap_or([0.0; 4]);
        let mut out = Vec::with_capacity(count * INSTANCE_STRIDE_BYTES as usize);
        for index in 0..count {
            let local = encode_local(display[index], anchor);
            let size = sizes_px[index];
            if !size.is_finite() || size < 0.0 {
                return Err(MarkerError::InvalidSize {
                    size: f64::from(size),
                });
            }
            let mut record = [0_u8; INSTANCE_STRIDE_BYTES as usize];
            put_f32(&mut record, 0, local[0]);
            put_f32(&mut record, 4, local[1]);
            put_f32(&mut record, 8, size);
            put_f32(&mut record, 12, edge_px.get(index).copied().unwrap_or(0.0));
            put_u32(&mut record, 16, shapes[index].code());
            let flags = u32::from(style.has_fill()) | (u32::from(style.has_stroke()) << 1);
            put_u32(&mut record, 20, flags);
            let face = match colors {
                Some(colors) => {
                    let mut linear = colors[index].linear();
                    linear[3] *= style.alpha;
                    linear
                }
                None => fill,
            };
            for (slot, channel) in face.iter().enumerate() {
                put_f32(&mut record, 24 + slot * 4, *channel);
            }
            for (slot, channel) in stroke.iter().enumerate() {
                put_f32(&mut record, 40 + slot * 4, *channel);
            }
            put_u32(&mut record, 56, ranks[index]);
            out.extend_from_slice(&record);
        }
        Ok(out)
    }
}

fn put_f32(bytes: &mut [u8], offset: usize, value: f32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(bytes: &mut [u8], offset: usize, value: u32) {
    bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

#[cfg(test)]
#[allow(clippy::expect_used, clippy::unwrap_used)]
mod tests {
    use super::{
        COLOR_STRIDE_BYTES, INSTANCE_STRIDE_BYTES, MarkerStreams, POSITION_STRIDE_BYTES,
        RANK_STRIDE_BYTES, SIZE_STRIDE_BYTES,
    };
    use crate::candidate::precision::choose_anchor;
    use crate::candidate::request::{MarkerColor, MarkerError, MarkerShape, MarkerStyle};

    fn points() -> Vec<[f64; 2]> {
        vec![[10.0, 10.0], [20.0, 30.0], [30.0, 50.0]]
    }

    #[test]
    fn strides_match_the_shader_layout() {
        assert_eq!(POSITION_STRIDE_BYTES, 8);
        assert_eq!(SIZE_STRIDE_BYTES, 4);
        assert_eq!(COLOR_STRIDE_BYTES, 16);
        assert_eq!(RANK_STRIDE_BYTES, 4);
        assert_eq!(INSTANCE_STRIDE_BYTES, 64);
    }

    #[test]
    fn pack_writes_one_record_per_point_per_stream() {
        let display = points();
        let anchor = choose_anchor(&display);
        let sizes = [10.0_f32, 20.0, 30.0];
        let ranks = [0_u32, 1, 2];
        let shapes = [
            MarkerShape::Circle,
            MarkerShape::Square,
            MarkerShape::Triangle,
        ];
        let mut streams = MarkerStreams::new();
        let stats = streams
            .pack(&anchor, &display, &sizes, None, &ranks, &shapes)
            .expect("pack");
        assert_eq!(stats.points_packed, 3);
        assert_eq!(stats.position_bytes, 3 * POSITION_STRIDE_BYTES);
        assert_eq!(stats.size_bytes, 3 * SIZE_STRIDE_BYTES);
        assert_eq!(stats.rank_bytes, 3 * RANK_STRIDE_BYTES);
        assert_eq!(stats.color_bytes, 0, "uniform style packs no colour");
        assert_eq!(streams.colors.len(), 0);
    }

    #[test]
    fn per_point_colour_packs_the_colour_stream_only() {
        let display = points();
        let anchor = choose_anchor(&display);
        let sizes = [10.0_f32; 3];
        let ranks = [0_u32; 3];
        let shapes = [MarkerShape::Circle; 3];
        let colors = [
            MarkerColor::new(255, 0, 0, 255),
            MarkerColor::new(0, 255, 0, 255),
            MarkerColor::new(0, 0, 255, 255),
        ];
        let mut streams = MarkerStreams::new();
        let stats = streams
            .pack(&anchor, &display, &sizes, Some(&colors), &ranks, &shapes)
            .expect("pack");
        assert_eq!(stats.color_bytes, 3 * COLOR_STRIDE_BYTES);
        assert_eq!(streams.colors.len(), 3 * COLOR_STRIDE_BYTES as usize);
    }

    #[test]
    fn negative_size_is_rejected() {
        let display = points();
        let anchor = choose_anchor(&display);
        let sizes = [-1.0_f32; 3];
        let ranks = [0_u32; 3];
        let shapes = [MarkerShape::Circle; 3];
        let mut streams = MarkerStreams::new();
        assert!(matches!(
            streams.pack(&anchor, &display, &sizes, None, &ranks, &shapes),
            Err(MarkerError::InvalidSize { .. })
        ));
    }

    #[test]
    fn mismatched_lengths_are_rejected() {
        let display = points();
        let anchor = choose_anchor(&display);
        let sizes = [10.0_f32; 2];
        let ranks = [0_u32; 3];
        let shapes = [MarkerShape::Circle; 3];
        let mut streams = MarkerStreams::new();
        assert!(matches!(
            streams.pack(&anchor, &display, &sizes, None, &ranks, &shapes),
            Err(MarkerError::LimitExceeded { .. })
        ));
    }

    #[test]
    fn descriptor_records_carry_the_documented_fields() {
        let display = points();
        let anchor = choose_anchor(&display);
        let sizes = [10.0_f32; 3];
        let edges = [2.0_f32; 3];
        let style = MarkerStyle::outlined(
            MarkerColor::new(255, 255, 255, 255),
            MarkerColor::new(0, 0, 0, 255),
            1.0,
        );
        let ranks = [5_u32, 6, 7];
        let shapes = [MarkerShape::Square; 3];
        let mut streams = MarkerStreams::new();
        let bytes = streams
            .pack_descriptors(
                &anchor, &display, &sizes, &edges, &style, None, &ranks, &shapes,
            )
            .expect("descriptors");
        assert_eq!(bytes.len(), 3 * INSTANCE_STRIDE_BYTES as usize);
        let f32_at = |offset: usize| {
            let mut slot = [0_u8; 4];
            slot.copy_from_slice(&bytes[offset..offset + 4]);
            f32::from_le_bytes(slot)
        };
        let u32_at = |offset: usize| {
            let mut slot = [0_u8; 4];
            slot.copy_from_slice(&bytes[offset..offset + 4]);
            u32::from_le_bytes(slot)
        };
        assert_eq!(f32_at(8), 10.0);
        assert_eq!(f32_at(12), 2.0);
        assert_eq!(u32_at(16), MarkerShape::Square.code());
        assert_eq!(u32_at(20), 3, "fill and stroke flags");
        assert_eq!(u32_at(56), 5);
    }

    #[test]
    fn reset_keeps_capacity_and_clears_length() {
        let display = points();
        let anchor = choose_anchor(&display);
        let sizes = [10.0_f32; 3];
        let ranks = [0_u32; 3];
        let shapes = [MarkerShape::Circle; 3];
        let mut streams = MarkerStreams::new();
        streams
            .pack(&anchor, &display, &sizes, None, &ranks, &shapes)
            .expect("pack");
        let capacity = streams.positions.capacity();
        streams.reset();
        assert_eq!(streams.positions.len(), 0);
        assert_eq!(streams.positions.capacity(), capacity);
        assert_eq!(streams.count, 0);
    }
}
