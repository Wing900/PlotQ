//! Owned affine marker template. Its size-dependent polyline is shared by all offsets.
use super::{DEFAULT_BUDGET_PX, InstanceDescriptor, MarkerError, check_size_budget};
use crate::render::primitives::path_geometry::{OwnedPathGeometry, PathGeometryError};

/// Validated official glyph in affine-transformed marker-local coordinates.
#[derive(Clone, Debug)]
pub struct GlyphPath(OwnedPathGeometry);
impl GlyphPath {
    /// Own the transformed f64 controls; CLOSEPOLY and STOP keep shared parser semantics.
    pub fn new(
        vertices: &[[f64; 2]],
        codes: Option<&[u8]>,
        m: [[f64; 3]; 3],
    ) -> Result<Self, MarkerError> {
        if !m.iter().flatten().all(|v| v.is_finite()) || m[2] != [0., 0., 1.] {
            return Err(MarkerError::InvalidStyle {
                reason: "marker glyph needs a finite affine",
            });
        }
        let mut v = Vec::new();
        v.try_reserve_exact(vertices.len())
            .map_err(|_| limit("marker affine controls"))?;
        for &[x, y] in vertices {
            v.push([
                m[0][0] * x + m[0][1] * y + m[0][2],
                m[1][0] * x + m[1][1] * y + m[1][2],
            ]);
        }
        OwnedPathGeometry::new(&v, codes).map(Self).map_err(error)
    }
    pub(super) fn derive(&self, px: f64) -> Result<GlyphEdges, MarkerError> {
        let scale = px.max(1.);
        let flat = self.0.flatten([scale; 2], 0.1).map_err(error)?;
        let mut edges = GlyphEdges {
            bytes: Vec::new(),
            primary_bytes: 0,
            extent: 0.,
            scale,
        };
        for ring in flat.rings {
            let Some((&first, others)) = ring.points.split_first() else {
                continue;
            };
            let mut prev = first;
            for &p in others {
                edges.push(prev, p, true)?;
                prev = p;
            }
            edges.push(prev, first, ring.closed)?;
        }
        Ok(edges)
    }
}
pub(super) struct Template(pub GlyphPath, pub Option<GlyphPath>);
impl Template {
    pub fn derive(&self, px: f64) -> Result<GlyphEdges, MarkerError> {
        let mut g = self.0.derive(px)?;
        g.primary_bytes = g.bytes.len();
        if let Some(path) = &self.1 {
            let alt = path.derive(px)?;
            g.bytes
                .try_reserve(alt.bytes.len())
                .map_err(|_| limit("alternate glyph edges"))?;
            g.bytes.extend_from_slice(&alt.bytes);
            g.extent = g.extent.max(alt.extent);
        }
        Ok(g)
    }
}
fn limit(resource: &'static str) -> MarkerError {
    MarkerError::LimitExceeded {
        resource,
        required: u64::MAX,
        limit: usize::MAX as u64,
    }
}
fn error(e: PathGeometryError) -> MarkerError {
    match e {
        PathGeometryError::Invalid(reason) => MarkerError::InvalidStyle { reason },
        PathGeometryError::Limit(reason) => limit(reason),
        PathGeometryError::Precision { error_px } => MarkerError::InvalidStyle {
            reason: if error_px > 0. {
                "glyph flatten precision exhausted"
            } else {
                "glyph error budget"
            },
        },
    }
}
pub(super) struct GlyphEdges {
    pub bytes: Vec<u8>,
    pub primary_bytes: usize,
    pub extent: f32,
    pub scale: f64,
}
impl GlyphEdges {
    fn push(&mut self, a: [f64; 2], b: [f64; 2], stroke: bool) -> Result<(), MarkerError> {
        if a == b {
            return Ok(());
        }
        let extent = a.into_iter().chain(b).map(f64::abs).fold(0., f64::max);
        check_size_budget(extent * self.scale, DEFAULT_BUDGET_PX)?;
        self.extent = self.extent.max(extent as f32);
        let record = InstanceDescriptor {
            flags: u32::from(stroke),
            fill: [a[0] as f32, a[1] as f32, b[0] as f32, b[1] as f32],
            ..Default::default()
        };
        let bytes = record.to_bytes();
        self.bytes
            .try_reserve(bytes.len())
            .map_err(|_| limit("glyph edge table"))?;
        self.bytes.extend_from_slice(&bytes);
        Ok(())
    }
}
