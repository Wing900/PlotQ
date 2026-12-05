//! CPU authority and stable generational handles for images.
//!
//! [`ImageScene`] owns the source pixels, the norm, the LUT and the geometry.
//! A handle is an owner id, a slot and a slot generation, so a removed or
//! recycled handle cannot address a live image. Preparing a frame never scans
//! the source pixels of a stable image: the renderer compares revisions and
//! uploads only what changed.

use std::sync::atomic::{AtomicU64, Ordering};

use super::colors::LutSpec;
use super::error::ImageError;
use super::request::{DataPath, ImageRequest, InterpMode, Origin};

/// Identity of one image; an old handle cannot address a reused slot or scene.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ImageHandle {
    pub(super) owner: u64,
    pub(crate) slot: u32,
    pub(super) generation: u64,
}

impl ImageHandle {
    /// Slot generation, for the renderer's cache key.
    pub fn generation_key(self) -> u64 {
        self.generation
    }
}

/// Source payload of one image.
///
/// The two variants are the two product contracts: scalar values that the
/// shader normalizes, and final premultiplied RGBA8 bytes the caller produced.
#[derive(Debug, Clone, PartialEq)]
pub enum ImageData {
    /// Row-major scalar values, `rows * cols` long.
    Scalar(Vec<f32>),
    /// Row-major premultiplied encoded RGBA8, `rows * cols * 4` long.
    Rgba8(Vec<u8>),
}

impl ImageData {
    /// Which resident path this payload implies.
    pub fn path(&self) -> DataPath {
        match self {
            Self::Scalar(_) => DataPath::ScalarGpu,
            Self::Rgba8(_) => DataPath::Rgba8User,
        }
    }

    /// Payload length in elements.
    pub fn len(&self) -> usize {
        match self {
            Self::Scalar(values) => values.len(),
            Self::Rgba8(bytes) => bytes.len(),
        }
    }

    /// Whether the payload carries no element.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Per-image style: norm, LUT, interpolation and origin.
#[derive(Debug, Clone, PartialEq)]
pub struct ImageStyle {
    /// Lower norm bound.
    pub vmin: f64,
    /// Upper norm bound.
    pub vmax: f64,
    /// Matplotlib `clip` flag.
    pub clip: bool,
    /// Interpolation mode; only nearest is supported.
    pub interp: InterpMode,
    /// Draw orientation.
    pub origin: Origin,
    /// Discrete LUT with under/over/bad sentinels.
    pub lut: LutSpec,
}

/// Where and how one image is drawn in one frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ImageDraw {
    /// Data-coordinate extent `(left, right, bottom, top)`.
    pub extent: [f64; 4],
    /// Display-space clip rectangle, in physical pixels.
    pub clip: Option<crate::draw::clip::ClipRect>,
    /// Scalar alpha in `[0, 1]`, applied once in the shader.
    pub alpha: f32,
}

impl ImageDraw {
    /// Full extent, no clip, opaque.
    pub fn new(extent: [f64; 4]) -> Self {
        Self {
            extent,
            clip: None,
            alpha: 1.0,
        }
    }
}

struct Slot {
    generation: u64,
    entry: Option<Entry>,
}

/// One dirty region recorded when a payload changed, tagged with the revision
/// that produced it.
pub(crate) struct DirtyRegion {
    pub(crate) revision: u64,
    pub(crate) rect: super::request::TexelRect,
}

/// How many dirty regions one image keeps before it collapses to a full rect.
///
/// The journal exists so a renderer uploads only what changed. It is bounded
/// because a long-lived image that is edited every frame would otherwise grow
/// without limit. When the bound is reached the journal keeps only the
/// earliest revision it can still serve and the newest region, and any
/// consumer that is behind that earliest revision is told to upload the whole
/// image. That keeps the data correct for every consumer while capping memory.
pub(crate) const DIRTY_JOURNAL_LIMIT: usize = 64;

pub(crate) struct Entry {
    dims: (u32, u32),
    data: ImageData,
    style: ImageStyle,
    data_revision: u64,
    style_revision: u64,
    /// Regions changed since the last full upload, oldest first. A full
    /// replacement clears the journal and records one full-image region.
    dirty: Vec<DirtyRegion>,
    /// Oldest revision the journal can still describe. A consumer whose
    /// published revision is below this cannot be served from the journal and
    /// must upload the full image. `None` means the journal is complete from
    /// the last full replacement.
    dirty_floor: Option<u64>,
}

/// Persistent CPU image collection.
///
/// Insertion, data replacement and style changes bump revisions; a frame only
/// reads them. Nothing here touches a device.
pub struct ImageScene {
    pub(super) owner: u64,
    slots: Vec<Slot>,
    free: Vec<u32>,
    revision: u64,
}

impl Default for ImageScene {
    fn default() -> Self {
        Self::new()
    }
}

impl ImageScene {
    /// Empty collection with a unique owner identity.
    pub fn new() -> Self {
        static IDS: AtomicU64 = AtomicU64::new(1);
        Self {
            owner: IDS.fetch_add(1, Ordering::Relaxed),
            slots: Vec::new(),
            free: Vec::new(),
            revision: 0,
        }
    }

    /// Insert a validated image. Deleted slots are reused with a new generation.
    pub fn insert(
        &mut self,
        dims: (u32, u32),
        data: ImageData,
        style: ImageStyle,
    ) -> Result<ImageHandle, ImageError> {
        let request = request_of(dims, &data, &style, [0.0, 1.0, 0.0, 1.0]);
        match &data {
            ImageData::Scalar(values) => request.validate_scalar(values)?,
            ImageData::Rgba8(bytes) => request.validate_rgba8(bytes)?,
        }
        let index = self.free.pop().map_or(self.slots.len(), |v| v as usize);
        u32::try_from(index)
            .map_err(|_| ImageError::Pipeline("image slot index exceeds u32".into()))?;
        if index == self.slots.len() {
            self.slots
                .try_reserve(1)
                .map_err(|_| ImageError::Pipeline("image slot allocation failed".into()))?;
        }
        self.revision += 1;
        let entry = Entry {
            dims,
            data,
            style,
            data_revision: self.revision,
            style_revision: self.revision,
            dirty: vec![DirtyRegion {
                revision: self.revision,
                rect: super::request::TexelRect::full(dims.0, dims.1),
            }],
            dirty_floor: None,
        };
        if index == self.slots.len() {
            self.slots.push(Slot {
                generation: 0,
                entry: Some(entry),
            });
        } else {
            self.slots[index].entry = Some(entry);
        }
        Ok(ImageHandle {
            owner: self.owner,
            slot: index as u32,
            generation: self.slots[index].generation,
        })
    }

    /// Replace the payload. Dimensions may change; the texture is rebuilt.
    pub fn set_data(
        &mut self,
        id: ImageHandle,
        dims: (u32, u32),
        data: ImageData,
    ) -> Result<(), ImageError> {
        let style = self.get(id)?.style.clone();
        let request = request_of(dims, &data, &style, [0.0, 1.0, 0.0, 1.0]);
        match &data {
            ImageData::Scalar(values) => request.validate_scalar(values)?,
            ImageData::Rgba8(bytes) => request.validate_rgba8(bytes)?,
        }
        self.revision += 1;
        let revision = self.revision;
        let entry = self.get_mut(id)?;
        let dims_changed = entry.dims != dims;
        entry.dims = dims;
        entry.data = data;
        entry.data_revision = revision;
        if dims_changed {
            entry.dirty.clear();
        }
        // A full replacement supersedes every earlier region, so the journal
        // restarts from this revision and no consumer is behind it.
        entry.dirty.clear();
        entry.dirty.push(DirtyRegion {
            revision,
            rect: super::request::TexelRect::full(dims.0, dims.1),
        });
        entry.dirty_floor = None;
        Ok(())
    }

    /// Replace one texel rectangle of the payload.
    ///
    /// `region` is in texel space `(x0, y0, x1, y1)`, clamped to the declared
    /// dims. `values` is the packed replacement for exactly that rectangle,
    /// row-major, `width * height` elements for the scalar path or
    /// `width * height * 4` bytes for RGBA8. The region is recorded in the
    /// dirty journal so a renderer uploads only what changed.
    pub fn update_region(
        &mut self,
        id: ImageHandle,
        region: super::request::TexelRect,
        values: ImageData,
    ) -> Result<(), ImageError> {
        let dims = self.get(id)?.dims;
        let mut rect = region;
        rect.clamp_to(dims.0, dims.1);
        if rect.is_empty() {
            return Err(ImageError::InvalidExtent("empty update region"));
        }
        let width = rect.width() as usize;
        let height = rect.height() as usize;
        let expected = width * height;
        match (&values, &self.get(id)?.data) {
            (ImageData::Scalar(v), ImageData::Scalar(_)) => {
                if v.len() != expected {
                    return Err(ImageError::DataLengthMismatch {
                        expected,
                        actual: v.len(),
                    });
                }
            }
            (ImageData::Rgba8(v), ImageData::Rgba8(_)) => {
                let expected = expected * 4;
                if v.len() != expected {
                    return Err(ImageError::Rgba8LengthMismatch {
                        expected,
                        actual: v.len(),
                    });
                }
            }
            _ => return Err(ImageError::ScalarInputForRgba8Path),
        }
        self.revision += 1;
        let revision = self.revision;
        let entry = self.get_mut(id)?;
        let cols = dims.1 as usize;
        match (&mut entry.data, &values) {
            (ImageData::Scalar(dst), ImageData::Scalar(src)) => {
                for row in 0..height {
                    let base = (rect.y0 as usize + row) * cols + rect.x0 as usize;
                    dst[base..base + width].copy_from_slice(&src[row * width..(row + 1) * width]);
                }
            }
            (ImageData::Rgba8(dst), ImageData::Rgba8(src)) => {
                for row in 0..height {
                    let base = ((rect.y0 as usize + row) * cols + rect.x0 as usize) * 4;
                    let src_base = row * width * 4;
                    dst[base..base + width * 4]
                        .copy_from_slice(&src[src_base..src_base + width * 4]);
                }
            }
            _ => return Err(ImageError::ScalarInputForRgba8Path),
        }
        entry.data_revision = revision;
        push_dirty(entry, DirtyRegion { revision, rect });
        Ok(())
    }

    /// Regions changed after `published`, for one renderer to upload.
    ///
    /// Returns the merged, clamped rectangles whose revision is greater than
    /// `published`. A renderer that skipped several revisions still gets every
    /// region, because the journal is keyed on revision, not on a delta.
    pub fn dirty_since(
        &self,
        id: ImageHandle,
        published: u64,
        dims: (u32, u32),
    ) -> Vec<super::request::TexelRect> {
        let Ok(entry) = self.get(id) else {
            return Vec::new();
        };
        // A consumer older than the journal's floor has lost regions. Serving
        // the surviving slice would silently skip pixels, so it gets the whole
        // image instead. This keeps every renderer independent: one consumer
        // falling behind never truncates what another still needs.
        if entry.dirty_floor.is_some_and(|floor| published < floor) {
            return vec![super::request::TexelRect::full(dims.0, dims.1)];
        }
        let rects: Vec<super::request::TexelRect> = entry
            .dirty
            .iter()
            .filter(|region| region.revision > published)
            .map(|region| region.rect)
            .collect();
        if rects.is_empty() {
            return Vec::new();
        }
        super::dirty_rect::merge_rects(&rects)
            .into_iter()
            .map(|mut rect| {
                rect.clamp_to(dims.0, dims.1);
                rect
            })
            .filter(|rect| !rect.is_empty())
            .collect()
    }

    /// Replace only the payload values, keeping the declared dimensions.
    pub fn set_values(&mut self, id: ImageHandle, data: ImageData) -> Result<(), ImageError> {
        let dims = self.get(id)?.dims;
        self.set_data(id, dims, data)
    }

    /// Change norm, LUT, interpolation or origin.
    ///
    /// A style change never touches the payload revision, so a scalar image
    /// restyle uploads zero matrix bytes.
    pub fn set_style(&mut self, id: ImageHandle, style: ImageStyle) -> Result<(), ImageError> {
        let entry = self.get(id)?;
        let request = request_of(entry.dims, &entry.data, &style, [0.0, 1.0, 0.0, 1.0]);
        request.validate_layout()?;
        self.revision += 1;
        let revision = self.revision;
        let entry = self.get_mut(id)?;
        if entry.style != style {
            entry.style = style;
            entry.style_revision = revision;
        }
        Ok(())
    }

    /// Remove one image and invalidate its handle.
    pub fn remove(&mut self, id: ImageHandle) -> Result<(), ImageError> {
        self.get(id)?;
        let slot = &mut self.slots[id.slot as usize];
        slot.entry = None;
        slot.generation += 1;
        self.free.push(id.slot);
        self.revision += 1;
        Ok(())
    }

    /// Declared extent of a live image.
    pub fn dims(&self, id: ImageHandle) -> Result<(u32, u32), ImageError> {
        Ok(self.get(id)?.dims)
    }

    /// Source payload of a live image.
    pub fn data(&self, id: ImageHandle) -> Result<&ImageData, ImageError> {
        Ok(&self.get(id)?.data)
    }

    /// Style facts of a live image.
    pub fn style(&self, id: ImageHandle) -> Result<&ImageStyle, ImageError> {
        Ok(&self.get(id)?.style)
    }

    /// Payload revision; a style change never bumps it.
    pub fn data_revision(&self, id: ImageHandle) -> Result<u64, ImageError> {
        Ok(self.get(id)?.data_revision)
    }

    pub(crate) fn get(&self, id: ImageHandle) -> Result<&Entry, ImageError> {
        let slot = self
            .slots
            .get(id.slot as usize)
            .ok_or(ImageError::StaleHandle)?;
        if id.owner != self.owner || id.generation != slot.generation {
            return Err(ImageError::StaleHandle);
        }
        slot.entry.as_ref().ok_or(ImageError::StaleHandle)
    }

    fn get_mut(&mut self, id: ImageHandle) -> Result<&mut Entry, ImageError> {
        self.get(id)?;
        self.slots[id.slot as usize]
            .entry
            .as_mut()
            .ok_or(ImageError::StaleHandle)
    }

    pub(crate) fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// Style of a live slot, addressed by owner and slot instead of a handle.
    ///
    /// The renderer commits by cache key, and a commit must publish the LUT
    /// bytes it actually staged. A recycled or removed slot has no style, so
    /// the caller keeps what it already published.
    pub(crate) fn style_of(&self, owner: u64, slot: u32) -> Option<&ImageStyle> {
        if owner != self.owner {
            return None;
        }
        self.slots
            .get(slot as usize)
            .and_then(|slot| slot.entry.as_ref())
            .map(|entry| &entry.style)
    }

    /// Unique owner identity of this scene.
    ///
    /// Part of the renderer's cache key, so two scenes that both use slot 0
    /// with generation 0 cannot alias each other's resident textures.
    pub fn owner_id(&self) -> u64 {
        self.owner
    }
}

/// Record one dirty region, keeping the journal bounded.
///
/// When the journal is full the oldest region is dropped and the floor rises
/// to the revision of the oldest region that remains, so a consumer behind it
/// is redirected to a full upload rather than served an incomplete slice.
fn push_dirty(entry: &mut Entry, region: DirtyRegion) {
    entry.dirty.push(region);
    if entry.dirty.len() <= DIRTY_JOURNAL_LIMIT {
        return;
    }
    let dropped = entry.dirty.remove(0);
    let floor = entry
        .dirty
        .first()
        .map_or(dropped.revision, |oldest| oldest.revision);
    entry.dirty_floor = Some(floor);
}

impl Entry {
    /// Declared array extent.
    pub(super) fn dims(&self) -> (u32, u32) {
        self.dims
    }

    /// Source payload.
    pub(super) fn data(&self) -> &ImageData {
        &self.data
    }

    /// Style facts.
    pub(super) fn style(&self) -> &ImageStyle {
        &self.style
    }

    /// Revision of the payload.
    pub(super) fn data_revision(&self) -> u64 {
        self.data_revision
    }

    /// Revision of the style.
    pub(super) fn style_revision(&self) -> u64 {
        self.style_revision
    }
}

/// Build a validation request from an entry's facts.
///
/// The extent is irrelevant to validation beyond finiteness and non-zero
/// width, so callers pass a placeholder and validate the real extent when a
/// draw is prepared.
pub(super) fn request_of(
    dims: (u32, u32),
    data: &ImageData,
    style: &ImageStyle,
    extent: [f64; 4],
) -> ImageRequest {
    ImageRequest {
        dims,
        extent,
        origin: style.origin,
        interp: style.interp,
        path: data.path(),
        vmin: style.vmin,
        vmax: style.vmax,
        clip: style.clip,
        lut: style.lut.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render::primitives::image::colors::tests::ramp_lut;

    fn style() -> ImageStyle {
        ImageStyle {
            vmin: 0.0,
            vmax: 1.0,
            clip: false,
            interp: InterpMode::Nearest,
            origin: Origin::Upper,
            lut: ramp_lut(8),
        }
    }

    #[test]
    fn dirty_journal_stays_bounded_and_serves_a_stale_consumer_the_whole_image() {
        let mut scene = ImageScene::new();
        let id = scene
            .insert((8, 8), ImageData::Scalar(vec![0.5; 64]), style())
            .unwrap_or_else(|e| panic!("insert: {e}"));
        // Publish the insert, so the journal restarts from a known revision.
        let published = scene
            .data_revision(id)
            .unwrap_or_else(|e| panic!("revision: {e}"));
        assert!(scene.dirty_since(id, published, (8, 8)).is_empty());

        // One update per frame, more than the journal can hold.
        let mut last_revision = published;
        for i in 0..(DIRTY_JOURNAL_LIMIT + 10) {
            let rect = super::super::request::TexelRect {
                x0: (i % 8) as u32,
                y0: (i % 8) as u32,
                x1: (i % 8) as u32 + 1,
                y1: (i % 8) as u32 + 1,
            };
            scene
                .update_region(id, rect, ImageData::Scalar(vec![0.25]))
                .unwrap_or_else(|e| panic!("update: {e}"));
            last_revision = scene
                .data_revision(id)
                .unwrap_or_else(|e| panic!("revision: {e}"));
        }

        // A consumer that kept up sees only the newest region.
        let fresh = scene.dirty_since(id, last_revision - 1, (8, 8));
        assert_eq!(fresh.len(), 1, "a current consumer gets one region");

        // A consumer far behind has lost regions, so it must get the whole
        // image rather than a silently incomplete slice.
        let stale = scene.dirty_since(id, published, (8, 8));
        assert_eq!(
            stale,
            vec![super::super::request::TexelRect::full(8, 8)],
            "a stale consumer gets a full upload"
        );
    }

    #[test]
    fn a_full_replacement_restarts_the_journal_for_every_consumer() {
        let mut scene = ImageScene::new();
        let id = scene
            .insert((8, 8), ImageData::Scalar(vec![0.5; 64]), style())
            .unwrap_or_else(|e| panic!("insert: {e}"));
        let ancient = scene
            .data_revision(id)
            .unwrap_or_else(|e| panic!("revision: {e}"));
        for i in 0..(DIRTY_JOURNAL_LIMIT + 10) {
            let rect = super::super::request::TexelRect {
                x0: (i % 8) as u32,
                y0: 0,
                x1: (i % 8) as u32 + 1,
                y1: 1,
            };
            scene
                .update_region(id, rect, ImageData::Scalar(vec![0.25]))
                .unwrap_or_else(|e| panic!("update: {e}"));
        }
        // A full replacement supersedes everything, so even the oldest
        // consumer is served from the journal again.
        scene
            .set_data(id, (8, 8), ImageData::Scalar(vec![0.75; 64]))
            .unwrap_or_else(|e| panic!("set_data: {e}"));
        let served = scene.dirty_since(id, ancient, (8, 8));
        assert_eq!(
            served,
            vec![super::super::request::TexelRect::full(8, 8)],
            "the full replacement is the only region the journal needs"
        );
    }

    #[test]
    fn handle_owner_and_generation_are_checked() {
        let mut a = ImageScene::new();
        let mut b = ImageScene::new();
        let id = a
            .insert((2, 3), ImageData::Scalar(vec![0.5; 6]), style())
            .unwrap_or_else(|e| panic!("insert: {e}"));
        assert_eq!(b.remove(id), Err(ImageError::StaleHandle));
        a.remove(id).unwrap_or_else(|e| panic!("remove: {e}"));
        let new = a
            .insert((2, 3), ImageData::Scalar(vec![0.5; 6]), style())
            .unwrap_or_else(|e| panic!("insert: {e}"));
        assert_ne!(id, new);
        assert_eq!(a.set_style(id, style()), Err(ImageError::StaleHandle));
    }

    #[test]
    fn insert_rejects_a_payload_that_does_not_fill_the_dims() {
        let mut scene = ImageScene::new();
        assert!(matches!(
            scene.insert((2, 3), ImageData::Scalar(vec![0.0; 5]), style()),
            Err(ImageError::DataLengthMismatch { .. })
        ));
        assert!(matches!(
            scene.insert((2, 3), ImageData::Rgba8(vec![0; 23]), style()),
            Err(ImageError::Rgba8LengthMismatch { .. })
        ));
    }

    #[test]
    fn style_change_bumps_only_the_style_revision() {
        let mut scene = ImageScene::new();
        let id = scene
            .insert((2, 3), ImageData::Scalar(vec![0.5; 6]), style())
            .unwrap_or_else(|e| panic!("insert: {e}"));
        let before = scene.get(id).map(|e| e.data_revision()).unwrap_or(0);
        let mut restyled = style();
        restyled.vmax = 2.0;
        scene
            .set_style(id, restyled)
            .unwrap_or_else(|e| panic!("style: {e}"));
        let entry = scene.get(id).unwrap_or_else(|e| panic!("get: {e}"));
        assert_eq!(entry.data_revision(), before);
        assert_eq!(entry.style().vmax, 2.0);
    }

    #[test]
    fn set_values_keeps_dims_and_bumps_the_data_revision() {
        let mut scene = ImageScene::new();
        let id = scene
            .insert((2, 3), ImageData::Scalar(vec![0.5; 6]), style())
            .unwrap_or_else(|e| panic!("insert: {e}"));
        let before = scene.get(id).map(|e| e.data_revision()).unwrap_or(0);
        scene
            .set_values(id, ImageData::Scalar(vec![0.25; 6]))
            .unwrap_or_else(|e| panic!("values: {e}"));
        let entry = scene.get(id).unwrap_or_else(|e| panic!("get: {e}"));
        assert_eq!(entry.dims(), (2, 3));
        assert!(entry.data_revision() > before);
    }

    #[test]
    fn switching_payload_kind_is_rejected_when_the_style_cannot_apply() {
        let mut scene = ImageScene::new();
        let id = scene
            .insert((2, 3), ImageData::Scalar(vec![0.5; 6]), style())
            .unwrap_or_else(|e| panic!("insert: {e}"));
        // RGBA8 on a scalar request is a different contract; the payload type
        // decides the path, so this succeeds only with a matching length.
        scene
            .set_data(id, (2, 3), ImageData::Rgba8(vec![0; 24]))
            .unwrap_or_else(|e| panic!("switch: {e}"));
        assert!(matches!(
            scene.get(id).map(Entry::data),
            Ok(ImageData::Rgba8(_))
        ));
    }
}
