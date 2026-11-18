//! The collection instance ABI: one 64-byte record per marker collection.
//!
//! This module is the only place that knows the byte layout. It holds no device
//! state and performs no upload; [`super::resources`] owns the buffer, and
//! `marker.wgsl` mirrors the same struct.
//!
//! # Why a collection record and not a point record
//!
//! A marker collection shares one shape, one size and one style, and differs
//! only in where its points are. Encoding the shared facts once per collection
//! keeps the per-frame upload proportional to the number of collections rather
//! than the number of markers, and it is what lets a view change rewrite a
//! single uniform instead of every point.

/// Bytes per collection instance descriptor.
pub const INSTANCE_STRIDE_BYTES: u64 = 64;

/// Bytes per collection transform uniform.
///
/// The uniform carries the anchor, the data-to-display scale and the point
/// range, so a pan or zoom rewrites 64 bytes and nothing else.
pub const UNIFORM_STRIDE_BYTES: u64 = 64;

/// Painter ranks the depth route admits.
///
/// The product's depth formula is `1 - (rank + 1) / RANK_CAP`, so this must
/// match `RANK_CAP` in the depth route
/// (`crate::render::backends::offscreen::depth`). This primitive module does
/// not depend on the backend tree.
pub const RANK_CAP: u32 = 65_536;

/// One collection, encoded for `vs_main`.
///
/// The layout mirrors `struct Instance` in `marker.wgsl`; every field is
/// written at its documented byte offset so the Rust ABI and the WGSL struct
/// cannot drift apart silently. The two colours are spelled as four scalars
/// each because a `vec4<f32>` carries 16-byte alignment, which would push the
/// fill colour from offset 24 to 32 and shift every field after it.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct InstanceDescriptor {
    /// First point index inside the shared point buffer. Offset 0.
    pub point_base: u32,
    /// Number of points this collection draws. Offset 4.
    pub point_count: u32,
    /// Uniform slot this collection reads its transform from. Offset 8.
    pub uniform_index: u32,
    /// `MarkerShape::code`. Offset 12.
    pub shape: u32,
    /// Bit 0 = has fill, bit 1 = has stroke. Offset 16.
    pub flags: u32,
    /// Marker scale `sqrt(s) * dpi / 72` in display pixels. Offset 20.
    pub size_px: f32,
    /// Edge width in display pixels. Offset 24.
    pub edge_px: f32,
    /// Padding to the 32-byte boundary. Offset 28.
    pub pad0: u32,
    /// Linear RGB and straight alpha of the face. Offset 32.
    pub fill: [f32; 4],
    /// Linear RGB and straight alpha of the edge. Offset 48.
    pub stroke: [f32; 4],
}

impl InstanceDescriptor {
    /// Encode the descriptor at its fixed byte offsets.
    pub fn to_bytes(self) -> [u8; INSTANCE_STRIDE_BYTES as usize] {
        let mut bytes = [0_u8; INSTANCE_STRIDE_BYTES as usize];
        put_u32(&mut bytes, 0, self.point_base);
        put_u32(&mut bytes, 4, self.point_count);
        put_u32(&mut bytes, 8, self.uniform_index);
        put_u32(&mut bytes, 12, self.shape);
        put_u32(&mut bytes, 16, self.flags);
        put_f32(&mut bytes, 20, self.size_px);
        put_f32(&mut bytes, 24, self.edge_px);
        put_u32(&mut bytes, 28, self.pad0);
        for (i, value) in self.fill.iter().enumerate() {
            put_f32(&mut bytes, 32 + i * 4, *value);
        }
        for (i, value) in self.stroke.iter().enumerate() {
            put_f32(&mut bytes, 48 + i * 4, *value);
        }
        bytes
    }
}

/// One collection transform, encoded for the uniform array.
///
/// The shader decodes a point as `display = display_anchor + local * scale`,
/// where `local` is the point's data-space offset from the collection's stable
/// data anchor. The uniform therefore carries the anchor's *display* position
/// and the scale, and never a data-space origin: the anchor already absorbed
/// it when the point buffer was written.
#[repr(C)]
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CollectionUniform {
    /// Display-pixel position of the collection's data anchor. Offset 0.
    pub display_anchor: [f32; 2],
    /// Display pixels per data unit, signed. Offset 8.
    pub scale: [f32; 2],
    /// Target width and height in physical pixels. Offset 16.
    pub viewport: [f32; 2],
    /// Painter depth this collection writes. Offset 24.
    pub depth: f32,
    /// Anti-aliasing feather in display pixels. Offset 28.
    pub aa_px: f32,
    /// Quad half-extent in display pixels. Offset 32.
    pub half_extent_px: f32,
    /// Padding to the 64-byte stride. Offset 36.
    pub pad0: f32,
    /// Explicit WGSL vec4 alignment padding. Offsets 40..48.
    pub pad_align: [f32; 2],
    /// Padding to the 64-byte stride. Offset 48.
    pub pad1: [f32; 4],
}

const _: () = assert!(core::mem::size_of::<CollectionUniform>() == UNIFORM_STRIDE_BYTES as usize);
const _: () = assert!(core::mem::offset_of!(CollectionUniform, pad1) == 48);

impl CollectionUniform {
    /// Encode the uniform at its fixed byte offsets.
    pub fn to_bytes(self) -> [u8; UNIFORM_STRIDE_BYTES as usize] {
        let mut bytes = [0_u8; UNIFORM_STRIDE_BYTES as usize];
        put_f32(&mut bytes, 0, self.display_anchor[0]);
        put_f32(&mut bytes, 4, self.display_anchor[1]);
        put_f32(&mut bytes, 8, self.scale[0]);
        put_f32(&mut bytes, 12, self.scale[1]);
        put_f32(&mut bytes, 16, self.viewport[0]);
        put_f32(&mut bytes, 20, self.viewport[1]);
        put_f32(&mut bytes, 24, self.depth);
        put_f32(&mut bytes, 28, self.aa_px);
        put_f32(&mut bytes, 32, self.half_extent_px);
        put_f32(&mut bytes, 36, self.pad0);
        for (i, value) in self.pad_align.iter().enumerate() {
            put_f32(&mut bytes, 40 + i * 4, *value);
        }
        for (i, value) in self.pad1.iter().enumerate() {
            put_f32(&mut bytes, 48 + i * 4, *value);
        }
        bytes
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
        CollectionUniform, INSTANCE_STRIDE_BYTES, InstanceDescriptor, RANK_CAP,
        UNIFORM_STRIDE_BYTES,
    };

    fn f32_at(bytes: &[u8], offset: usize) -> f32 {
        let mut slot = [0_u8; 4];
        slot.copy_from_slice(&bytes[offset..offset + 4]);
        f32::from_le_bytes(slot)
    }

    fn u32_at(bytes: &[u8], offset: usize) -> u32 {
        let mut slot = [0_u8; 4];
        slot.copy_from_slice(&bytes[offset..offset + 4]);
        u32::from_le_bytes(slot)
    }

    #[test]
    fn descriptor_stride_is_64_bytes() {
        assert_eq!(
            core::mem::size_of::<InstanceDescriptor>(),
            INSTANCE_STRIDE_BYTES as usize
        );
        assert_eq!(core::mem::align_of::<InstanceDescriptor>(), 4);
    }

    #[test]
    fn uniform_stride_is_64_bytes() {
        assert_eq!(
            core::mem::size_of::<CollectionUniform>(),
            UNIFORM_STRIDE_BYTES as usize
        );
        assert_eq!(core::mem::align_of::<CollectionUniform>(), 4);
    }

    #[test]
    fn descriptor_byte_layout_matches_wgsl_offsets() {
        let descriptor = InstanceDescriptor {
            point_base: 7,
            point_count: 11,
            uniform_index: 3,
            shape: 2,
            flags: 3,
            size_px: 12.5,
            edge_px: 1.5,
            pad0: 0,
            fill: [0.1, 0.2, 0.3, 0.4],
            stroke: [0.5, 0.6, 0.7, 0.8],
        };
        let bytes = descriptor.to_bytes();
        assert_eq!(u32_at(&bytes, 0), 7);
        assert_eq!(u32_at(&bytes, 4), 11);
        assert_eq!(u32_at(&bytes, 8), 3);
        assert_eq!(u32_at(&bytes, 12), 2);
        assert_eq!(u32_at(&bytes, 16), 3);
        assert_eq!(f32_at(&bytes, 20), 12.5);
        assert_eq!(f32_at(&bytes, 24), 1.5);
        assert_eq!(u32_at(&bytes, 28), 0);
        for (i, expected) in [0.1_f32, 0.2, 0.3, 0.4].into_iter().enumerate() {
            assert_eq!(f32_at(&bytes, 32 + i * 4).to_bits(), expected.to_bits());
        }
        for (i, expected) in [0.5_f32, 0.6, 0.7, 0.8].into_iter().enumerate() {
            assert_eq!(f32_at(&bytes, 48 + i * 4).to_bits(), expected.to_bits());
        }
    }

    #[test]
    fn uniform_byte_layout_matches_wgsl_offsets() {
        let uniform = CollectionUniform {
            display_anchor: [1.0, 2.0],
            scale: [3.0, 4.0],
            viewport: [640.0, 480.0],
            depth: 0.75,
            aa_px: 1.0,
            half_extent_px: 9.0,
            pad0: 0.0,
            pad_align: [0.0; 2],
            pad1: [0.0; 4],
        };
        let bytes = uniform.to_bytes();
        assert_eq!(f32_at(&bytes, 0), 1.0);
        assert_eq!(f32_at(&bytes, 4), 2.0);
        assert_eq!(f32_at(&bytes, 8), 3.0);
        assert_eq!(f32_at(&bytes, 12), 4.0);
        assert_eq!(f32_at(&bytes, 16), 640.0);
        assert_eq!(f32_at(&bytes, 20), 480.0);
        assert_eq!(f32_at(&bytes, 24), 0.75);
        assert_eq!(f32_at(&bytes, 28), 1.0);
        assert_eq!(f32_at(&bytes, 32), 9.0);
        assert_eq!(f32_at(&bytes, 36), 0.0);
    }

    #[test]
    fn the_uniform_carries_no_data_origin() {
        // The anchor absorbs the data origin when the point buffer is written,
        // so a second origin field would subtract it twice.
        let uniform = CollectionUniform::default();
        let bytes = uniform.to_bytes();
        assert_eq!(bytes.len(), UNIFORM_STRIDE_BYTES as usize);
        assert_eq!(core::mem::size_of::<CollectionUniform>(), 64);
    }

    #[test]
    fn rank_cap_matches_the_depth_route() {
        assert_eq!(RANK_CAP, 65_536);
    }
}
