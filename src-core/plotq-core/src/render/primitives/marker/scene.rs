//! Persistent CPU marker collection.
//!
//! [`MarkerScene`] owns the data coordinates, the shape, the size and the style
//! of every collection. A handle is an owner id, a slot and a slot generation,
//! so a removed or recycled handle cannot address a live collection.
//!
//! # Data coordinates, never display pixels
//!
//! A collection stores `f64` data coordinates. The transform lives in the
//! renderer's uniform, so a pan, a zoom or a resize rewrites one 64-byte block
//! per collection and never re-maps a point on the CPU. This is the property
//! the frame contract calls "static data stays resident": the point buffer is
//! uploaded when the data changes and at no other time.
//!
//! # Revisions
//!
//! Four independent revisions let the renderer decide what to re-upload:
//!
//! * `data_revision` moves when the point list changes, which is the only
//!   reason to re-upload the point buffer;
//! * `style_revision` moves when a colour, an edge width or the collection
//!   alpha changes, which rewrites only the instance descriptor;
//! * `shape_revision` moves when the shape, the size or the dpi changes, which
//!   rewrites the instance descriptor and the quad half-extent;
//! * `revision` moves on every change and is the renderer's cache key.
//!
//! A view change moves none of them.

use std::sync::atomic::{AtomicU64, Ordering};

use super::error::MarkerError;
use super::style::{MarkerShape, MarkerStyle};

/// Identity of one collection; an old handle cannot address a reused slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct MarkerHandle {
    pub(super) owner: u64,
    pub(super) slot: u32,
    pub(super) generation: u64,
}

impl MarkerHandle {
    /// Slot generation, for the renderer's cache key.
    pub fn generation_key(self) -> u64 {
        self.generation
    }

    /// Slot index this handle addresses.
    pub fn slot(self) -> u32 {
        self.slot
    }
}

/// Shape, size and dpi of one collection.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarkerGeometry {
    /// Which shape every marker in the collection draws.
    pub shape: MarkerShape,
    /// Matplotlib `s` in points squared.
    pub size: f64,
    /// Target resolution, used for `sqrt(s) * dpi / 72`.
    pub dpi: f64,
}

/// Where one collection is drawn in one frame.
///
/// The clip is a display-space rectangle in physical pixels, matching the fill
/// and image primitives.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MarkerDraw {
    /// Display-space clip rectangle, in physical pixels.
    pub clip: Option<crate::draw::clip::ClipRect>,
}

impl MarkerDraw {
    /// Unclipped draw.
    pub fn new() -> Self {
        Self::default()
    }
}

pub(crate) struct Entry {
    points: Vec<[f64; 2]>,
    point_styles: Option<Vec<super::MarkerPointStyle>>,
    pub(super) glyph: Option<(super::glyph::Template, super::glyph::GlyphEdges)>,
    pub(super) alternate_face: Option<super::MarkerColor>,
    pub(super) glyph_revision: u64,
    max_attribute_size: f64,
    geometry: MarkerGeometry,
    style: MarkerStyle,
    data_revision: u64,
    style_revision: u64,
    shape_revision: u64,
    anchor: [f64; 2],
    max_local: f64,
}

/// Data-space bounding box, anchor and largest local magnitude of one point set.
///
/// The anchor is the bounding-box centre, which halves the largest local
/// magnitude relative to an origin anchor. An empty set reports a zero box at
/// the origin with a zero local magnitude.
fn measure(points: &[[f64; 2]]) -> ([[f64; 2]; 2], [f64; 2], f64) {
    let Some(first) = points.first() else {
        return ([[0.0, 0.0], [0.0, 0.0]], [0.0, 0.0], 0.0);
    };
    let mut min = *first;
    let mut max = *first;
    for point in points {
        min[0] = min[0].min(point[0]);
        min[1] = min[1].min(point[1]);
        max[0] = max[0].max(point[0]);
        max[1] = max[1].max(point[1]);
    }
    let anchor = [(min[0] + max[0]) * 0.5, (min[1] + max[1]) * 0.5];
    let mut max_local: f64 = 0.0;
    for point in points {
        max_local = max_local
            .max((point[0] - anchor[0]).abs())
            .max((point[1] - anchor[1]).abs());
    }
    ([min, max], anchor, max_local)
}

struct Slot {
    generation: u64,
    entry: Option<Entry>,
}

/// Persistent CPU marker collection set.
///
/// Insertion, data replacement and style changes bump revisions; a frame only
/// reads them. Nothing here touches a device.
pub struct MarkerScene {
    pub(super) owner: u64,
    slots: Vec<Slot>,
    free: Vec<u32>,
    revision: u64,
}

impl Default for MarkerScene {
    fn default() -> Self {
        Self::new()
    }
}

impl MarkerScene {
    /// Empty collection set with a unique owner identity.
    pub fn new() -> Self {
        static IDS: AtomicU64 = AtomicU64::new(1);
        Self {
            owner: IDS.fetch_add(1, Ordering::Relaxed),
            slots: Vec::new(),
            free: Vec::new(),
            revision: 0,
        }
    }

    /// Unique owner identity of this scene.
    ///
    /// Part of the renderer's cache key, so two scenes that both use slot 0
    /// with generation 0 cannot alias each other's resident buffers.
    pub fn owner_id(&self) -> u64 {
        self.owner
    }

    /// Insert a validated collection. Deleted slots are reused with a new
    /// generation.
    ///
    /// # Errors
    ///
    /// [`MarkerError::NonFinitePosition`] for a non-finite point,
    /// [`MarkerError::InvalidSize`] for a negative or non-finite size,
    /// [`MarkerError::InvalidStyle`] for an out-of-range style and
    /// [`MarkerError::LimitExceeded`] when the slot table is full.
    pub fn insert(
        &mut self,
        points: Vec<[f64; 2]>,
        geometry: MarkerGeometry,
        style: MarkerStyle,
    ) -> Result<MarkerHandle, MarkerError> {
        validate(&points, &geometry, &style)?;
        let index = self.free.last().map_or(self.slots.len(), |v| *v as usize);
        let slot = u32::try_from(index).map_err(|_| MarkerError::LimitExceeded {
            resource: "marker slots",
            required: index as u64 + 1,
            limit: u64::from(u32::MAX),
        })?;
        if index == self.slots.len() {
            self.slots
                .try_reserve(1)
                .map_err(|_| MarkerError::LimitExceeded {
                    resource: "marker slot allocation",
                    required: index as u64 + 1,
                    limit: u64::from(u32::MAX),
                })?;
        } else {
            self.free.pop();
        }
        self.revision += 1;
        let revision = self.revision;
        let (_, anchor, max_local) = measure(&points);
        let entry = Entry {
            points,
            point_styles: None,
            glyph: None,
            alternate_face: None,
            glyph_revision: revision,
            max_attribute_size: 0.,
            geometry,
            style,
            data_revision: revision,
            style_revision: revision,
            shape_revision: revision,
            anchor,
            max_local,
        };
        if index == self.slots.len() {
            self.slots.push(Slot {
                generation: 0,
                entry: Some(entry),
            });
        } else {
            self.slots[index].entry = Some(entry);
        }
        Ok(MarkerHandle {
            owner: self.owner,
            slot,
            generation: self.slots[index].generation,
        })
    }

    /// Attach a single owned path template without changing the point payload.
    pub fn set_glyph(
        &mut self,
        id: MarkerHandle,
        path: super::GlyphPath,
    ) -> Result<(), MarkerError> {
        self.install_glyph(id, super::glyph::Template(path, None), None)
    }
    /// Attach both official Line2D glyph paths to one retained point collection.
    pub fn set_glyph_halves(
        &mut self,
        id: MarkerHandle,
        primary: super::GlyphPath,
        alternate: super::GlyphPath,
        face: super::MarkerColor,
    ) -> Result<(), MarkerError> {
        self.install_glyph(
            id,
            super::glyph::Template(primary, Some(alternate)),
            Some(face),
        )
    }
    fn install_glyph(
        &mut self,
        id: MarkerHandle,
        path: super::glyph::Template,
        face: Option<super::MarkerColor>,
    ) -> Result<(), MarkerError> {
        let entry = self.get(id)?;
        if face.is_some() && entry.point_styles.is_some() {
            return Err(MarkerError::InvalidStyle {
                reason: "alternate glyph requires scalar Line2D paint",
            });
        }
        let px = super::size_px(
            entry.geometry.size.max(entry.max_attribute_size),
            entry.geometry.dpi,
        )?;
        let edges = path.derive(px)?;
        self.revision += 1;
        let rev = self.revision;
        let e = self.get_mut(id)?;
        e.glyph = Some((path, edges));
        e.alternate_face = face;
        e.glyph_revision = rev;
        e.shape_revision = rev;
        Ok(())
    }

    /// Replace the point list.
    ///
    /// The point count may change; the renderer grows the point buffer and
    /// re-uploads. Style and geometry are untouched, so their revisions stay.
    ///
    /// # Errors
    ///
    /// [`MarkerError::StaleHandle`] or [`MarkerError::NonFinitePosition`].
    pub fn set_positions(
        &mut self,
        id: MarkerHandle,
        points: Vec<[f64; 2]>,
    ) -> Result<(), MarkerError> {
        let geometry = self.get(id)?.geometry;
        let style = self.get(id)?.style;
        validate(&points, &geometry, &style)?;
        if let Some(styles) = &self.get(id)?.point_styles {
            super::attributes::validate(styles, points.len())?;
        }
        self.revision += 1;
        let revision = self.revision;
        let (_, anchor, max_local) = measure(&points);
        let entry = self.get_mut(id)?;
        entry.points = points;
        entry.data_revision = revision;
        entry.anchor = anchor;
        entry.max_local = max_local;
        Ok(())
    }

    /// Atomically replace optional positions and all per-point appearance.
    ///
    /// # Errors
    /// Stale handles, invalid positions, sizes, styles or mismatched counts.
    /// No field is mutated until all supplied payloads validate.
    pub fn set_point_styles(
        &mut self,
        id: MarkerHandle,
        points: Option<Vec<[f64; 2]>>,
        styles: Vec<super::MarkerPointStyle>,
    ) -> Result<(), MarkerError> {
        let entry = self.get(id)?;
        if entry.alternate_face.is_some() {
            return Err(MarkerError::InvalidStyle {
                reason: "alternate glyph requires scalar Line2D paint",
            });
        }
        let positions = points.as_deref().unwrap_or(&entry.points);
        if points.is_some() {
            validate(positions, &entry.geometry, &entry.style)?;
        }
        super::attributes::validate(&styles, positions.len())?;
        let max_size = styles.iter().map(|s| s.size).fold(0., f64::max);
        let rebuilt = entry.refine(entry.geometry, max_size)?;
        self.revision += 1;
        let revision = self.revision;
        let entry = self.get_mut(id)?;
        entry.max_attribute_size = max_size;
        entry.install_refinement(rebuilt, revision);
        if let Some(points) = points {
            let (_, anchor, max_local) = measure(&points);
            entry.points = points;
            entry.anchor = anchor;
            entry.max_local = max_local;
            entry.data_revision = revision;
        }
        if entry.point_styles.as_ref() != Some(&styles) {
            entry.point_styles = Some(styles);
            entry.style_revision = revision;
        }
        Ok(())
    }

    /// Replace the face, edge and collection alpha.
    ///
    /// The point list and the geometry are untouched, so a restyle uploads no
    /// point bytes and rewrites only the instance descriptor.
    ///
    /// # Errors
    ///
    /// [`MarkerError::StaleHandle`] or [`MarkerError::InvalidStyle`].
    pub fn set_style(&mut self, id: MarkerHandle, style: MarkerStyle) -> Result<(), MarkerError> {
        style.validate()?;
        self.revision += 1;
        let revision = self.revision;
        let entry = self.get_mut(id)?;
        if entry.style != style {
            entry.style = style;
            entry.style_revision = revision;
        }
        Ok(())
    }

    /// Replace the shape, the size or the dpi.
    ///
    /// # Errors
    ///
    /// [`MarkerError::StaleHandle`] or [`MarkerError::InvalidSize`].
    pub fn set_geometry(
        &mut self,
        id: MarkerHandle,
        geometry: MarkerGeometry,
    ) -> Result<(), MarkerError> {
        // Existing points were validated on insert/set_positions. Geometry changes
        // must neither clone nor traverse the unchanged coordinate payload.
        let style = self.get(id)?.style;
        validate(&[], &geometry, &style)?;
        let e = self.get(id)?;
        let rebuilt = e.refine(geometry, e.max_attribute_size)?;
        self.revision += 1;
        let revision = self.revision;
        let entry = self.get_mut(id)?;
        entry.install_refinement(rebuilt, revision);
        if entry.geometry != geometry {
            entry.geometry = geometry;
            entry.shape_revision = revision;
        }
        Ok(())
    }

    /// Remove one collection and invalidate its handle.
    ///
    /// # Errors
    ///
    /// [`MarkerError::StaleHandle`] when the handle is already dead.
    pub fn remove(&mut self, id: MarkerHandle) -> Result<(), MarkerError> {
        self.get(id)?;
        let slot = &mut self.slots[id.slot as usize];
        slot.entry = None;
        slot.generation += 1;
        self.free.push(id.slot);
        self.revision += 1;
        Ok(())
    }

    /// Data coordinates of a live collection.
    ///
    /// # Errors
    ///
    /// [`MarkerError::StaleHandle`].
    pub fn points(&self, id: MarkerHandle) -> Result<&[[f64; 2]], MarkerError> {
        Ok(&self.get(id)?.points)
    }

    /// Shape, size and dpi of a live collection.
    ///
    /// # Errors
    ///
    /// [`MarkerError::StaleHandle`].
    pub fn geometry(&self, id: MarkerHandle) -> Result<MarkerGeometry, MarkerError> {
        Ok(self.get(id)?.geometry)
    }

    /// Style of a live collection.
    ///
    /// # Errors
    ///
    /// [`MarkerError::StaleHandle`].
    pub fn style(&self, id: MarkerHandle) -> Result<MarkerStyle, MarkerError> {
        Ok(self.get(id)?.style)
    }

    /// Point-list revision; a style or geometry change never bumps it.
    ///
    /// # Errors
    ///
    /// [`MarkerError::StaleHandle`].
    pub fn data_revision(&self, id: MarkerHandle) -> Result<u64, MarkerError> {
        Ok(self.get(id)?.data_revision)
    }

    /// Style revision.
    ///
    /// # Errors
    ///
    /// [`MarkerError::StaleHandle`].
    pub fn style_revision(&self, id: MarkerHandle) -> Result<u64, MarkerError> {
        Ok(self.get(id)?.style_revision)
    }

    /// Shape/size revision.
    ///
    /// # Errors
    ///
    /// [`MarkerError::StaleHandle`].
    pub fn shape_revision(&self, id: MarkerHandle) -> Result<u64, MarkerError> {
        Ok(self.get(id)?.shape_revision)
    }

    /// Data-space anchor of a live collection.
    ///
    /// # Errors
    ///
    /// [`MarkerError::StaleHandle`].
    pub fn anchor(&self, id: MarkerHandle) -> Result<[f64; 2], MarkerError> {
        Ok(self.get(id)?.anchor)
    }

    /// Number of slots ever allocated, live or free.
    pub fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// Every live slot with its generation and entry, in slot order.
    pub fn live(&self) -> impl Iterator<Item = (u32, u64, &[[f64; 2]])> {
        self.slots.iter().enumerate().filter_map(|(index, slot)| {
            slot.entry
                .as_ref()
                .map(|entry| (index as u32, slot.generation, entry.points.as_slice()))
        })
    }

    pub(crate) fn get(&self, id: MarkerHandle) -> Result<&Entry, MarkerError> {
        let slot = self
            .slots
            .get(id.slot as usize)
            .ok_or(MarkerError::StaleHandle)?;
        if id.owner != self.owner || id.generation != slot.generation {
            return Err(MarkerError::StaleHandle);
        }
        slot.entry.as_ref().ok_or(MarkerError::StaleHandle)
    }

    fn get_mut(&mut self, id: MarkerHandle) -> Result<&mut Entry, MarkerError> {
        self.get(id)?;
        self.slots[id.slot as usize]
            .entry
            .as_mut()
            .ok_or(MarkerError::StaleHandle)
    }
}

impl Entry {
    fn refine(
        &self,
        geom: MarkerGeometry,
        max_size: f64,
    ) -> Result<Option<super::glyph::GlyphEdges>, MarkerError> {
        if let Some((path, edges)) = &self.glyph {
            let px = super::size_px(geom.size.max(max_size), geom.dpi)?;
            if px > edges.scale {
                return path.derive(px).map(Some);
            }
        }
        Ok(None)
    }
    fn install_refinement(&mut self, new: Option<super::glyph::GlyphEdges>, rev: u64) {
        if let (Some((_, edges)), Some(new)) = (&mut self.glyph, new) {
            *edges = new;
            self.glyph_revision = rev;
        }
    }

    pub(crate) fn point_styles(&self) -> Option<&[super::MarkerPointStyle]> {
        self.point_styles.as_deref()
    }

    /// Point list.
    pub(crate) fn points(&self) -> &[[f64; 2]] {
        &self.points
    }

    /// Geometry.
    pub(crate) fn geometry(&self) -> MarkerGeometry {
        self.geometry
    }

    /// Style.
    pub(crate) fn style(&self) -> &MarkerStyle {
        &self.style
    }

    /// Point-list revision.
    pub(crate) fn data_revision(&self) -> u64 {
        self.data_revision
    }

    /// Style revision.
    pub(crate) fn style_revision(&self) -> u64 {
        self.style_revision
    }

    /// Shape/size revision.
    pub(crate) fn shape_revision(&self) -> u64 {
        self.shape_revision
    }

    /// Data-space anchor, the bounding-box centre.
    ///
    /// The anchor lives in data space, so a pan or a zoom never changes it and
    /// never invalidates the uploaded local coordinates.
    pub(crate) fn anchor(&self) -> [f64; 2] {
        self.anchor
    }

    /// Largest absolute local coordinate, in data units.
    pub(crate) fn max_local(&self) -> f64 {
        self.max_local
    }
}

fn validate(
    points: &[[f64; 2]],
    geometry: &MarkerGeometry,
    style: &MarkerStyle,
) -> Result<(), MarkerError> {
    for (index, point) in points.iter().enumerate() {
        if !point.iter().all(|value| value.is_finite()) {
            return Err(MarkerError::NonFinitePosition { index });
        }
    }
    if !geometry.size.is_finite() || geometry.size < 0.0 {
        return Err(MarkerError::InvalidSize {
            size: geometry.size,
        });
    }
    if !geometry.dpi.is_finite() || geometry.dpi <= 0.0 {
        return Err(MarkerError::InvalidSize { size: geometry.dpi });
    }
    style.validate()
}

#[cfg(test)]
mod tests;
