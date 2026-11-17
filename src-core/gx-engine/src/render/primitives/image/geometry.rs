//! Packing and geometry helpers for the image primitive.
//!
//! These functions turn an authoritative CPU payload plus a texel rectangle
//! into the bytes a resident texture wants, and a data extent into the NDC
//! quad the ordered route draws in. They hold no state and touch no device.

use super::error::ImageError;
use super::request::{ImageRequest, TexelRect};
use super::scene::{ImageData, ImageScene};
use crate::solve::LinearTransform;

/// Pack one texel region into the resident format.
///
/// The scalar path copies f32 bits; the RGBA8 path copies caller bytes. Neither
/// maps colours: the shader does that for scalars, and the caller already did
/// it for RGBA8.
pub(super) fn pack_region(data: &ImageData, dims: (u32, u32), rect: &TexelRect, out: &mut Vec<u8>) {
    let cols = dims.1 as usize;
    match data {
        ImageData::Scalar(values) => {
            out.reserve(rect.width() as usize * rect.height() as usize * 4);
            for row in rect.y0..rect.y1 {
                for col in rect.x0..rect.x1 {
                    let index = row as usize * cols + col as usize;
                    out.extend_from_slice(&values[index].to_le_bytes());
                }
            }
        }
        ImageData::Rgba8(bytes) => {
            let row_bytes = cols * 4;
            for row in rect.y0..rect.y1 {
                let start = row as usize * row_bytes + rect.x0 as usize * 4;
                let end = row as usize * row_bytes + rect.x1 as usize * 4;
                out.extend_from_slice(&bytes[start..end]);
            }
        }
    }
}

/// Map the draw's data extent onto the NDC quad the route draws in.
///
/// The extent is mapped in f64 and only the final NDC is narrowed to f32. A
/// screen-space error guard rejects a quad whose f32 rounding would move an
/// edge by more than half a target pixel, so a finite but imprecise quad fails
/// loudly instead of drawing a subtly wrong rectangle.
pub(super) fn quad_ndc(
    req: &ImageRequest,
    transform: LinearTransform,
    size: [u32; 2],
) -> Result<[f32; 4], ImageError> {
    let extent = req.ordered_extent();
    let span = transform.data_span();
    let viewport = transform.viewport();
    let origin = transform.data_origin();
    if span[0] <= 0.0 || span[1] <= 0.0 || size[0] == 0 || size[1] == 0 {
        return Err(ImageError::InvalidExtent("empty target"));
    }
    let scale = [viewport[0] / span[0], viewport[1] / span[1]];
    let to_ndc = |value: f64, axis: usize| -> Result<f32, ImageError> {
        let px = (value - origin[axis]) * scale[axis];
        let ndc = px / f64::from(size[axis]) * 2.0 - 1.0;
        let narrowed = ndc as f32;
        if !narrowed.is_finite() {
            return Err(ImageError::InvalidExtent("extent outside f32 precision"));
        }
        // Screen error guard: one NDC unit is size/2 pixels, so the f32 rounding
        // of this edge must stay under half a pixel. A finite NDC near the f32
        // ulp can still be off by more than that at large coordinates.
        let pixel_error = (narrowed as f64 - ndc).abs() * f64::from(size[axis]) / 2.0;
        if pixel_error > 0.5 {
            return Err(ImageError::InvalidExtent(
                "extent loses sub-pixel precision",
            ));
        }
        Ok(narrowed)
    };
    let x0 = to_ndc(extent.left, 0)?;
    let x1 = to_ndc(extent.right, 0)?;
    let y0 = to_ndc(extent.bottom, 1)?;
    let y1 = to_ndc(extent.top, 1)?;
    Ok([x0, y0, x1, y1])
}

/// Texel rectangles an image still has to upload this frame.
///
/// A dimension or format change forces the whole image; otherwise only the
/// dirty journal entries the renderer has not yet published are uploaded. The
/// journal is consumed relative to `resident_data`, so skipping revisions or
/// switching renderers cannot drop a region.
pub(super) fn pending_rects(
    scene: &ImageScene,
    handle: super::scene::ImageHandle,
    resident_data: u64,
    rows: u32,
    cols: u32,
) -> Vec<TexelRect> {
    scene.dirty_since(handle, resident_data, (rows, cols))
}
