//! Cold-path geometry. Earcut performs general simple-ring triangulation;
//! monotone non-crossing bands use a fixed two-triangle strip template.
use super::FillError;

/// Validated immutable mesh. Replacing it explicitly invalidates resident
/// geometry; equal point counts never imply equal polygon topology.
#[derive(Debug, Clone)]
pub struct FillMesh {
    pub(super) points: Vec<[f64; 2]>,
    pub(super) indices: Vec<u32>,
    pub(super) anchor: [f64; 2],
    pub(super) max_local: [f64; 2],
    pub(super) local_error: [f64; 2],
}
impl FillMesh {
    /// Triangulate one simple ring. Closing duplicates are removed exactly;
    /// non-finite, zero-area and self-intersecting input is rejected. Coordinates
    /// are translated in f64 before area evaluation and Earcut.
    pub fn polygon(points: &[[f64; 2]]) -> Result<Self, FillError> {
        let mut ring = Vec::with_capacity(points.len());
        for &p in points {
            if p.iter().any(|v| !v.is_finite()) {
                return Err(FillError::Invalid("non-finite polygon"));
            }
            if ring.last() != Some(&p) {
                ring.push(p);
            }
        }
        if ring.first() == ring.last() {
            ring.pop();
        }
        if ring.len() < 3 {
            return Err(FillError::Invalid("polygon needs three distinct points"));
        }
        u32::try_from(ring.len()).map_err(|_| FillError::Limit("polygon index count"))?;
        let origin = ring[0];
        let local: Vec<_> = ring
            .iter()
            .map(|p| [p[0] - origin[0], p[1] - origin[1]])
            .collect();
        for i in 0..local.len() {
            for j in i + 1..local.len() {
                if j == i + 1 || (i == 0 && j + 1 == local.len()) {
                    continue;
                }
                // Translating nearby source points by a distant first vertex
                // can round distinct vertices onto one local f64 coordinate.
                // Test source-space edges; orient() takes local differences.
                if intersects(
                    ring[i],
                    ring[(i + 1) % ring.len()],
                    ring[j],
                    ring[(j + 1) % ring.len()],
                ) {
                    return Err(FillError::Invalid("self-intersecting polygon"));
                }
            }
        }
        let area: f64 = local
            .iter()
            .zip(local.iter().cycle().skip(1))
            .take(local.len())
            .map(|(a, b)| a[0] * b[1] - b[0] * a[1])
            .sum();
        if !area.is_finite() || area == 0.0 {
            return Err(FillError::Invalid("zero polygon area"));
        }
        let mut indices = Vec::new();
        earcut::Earcut::<f64>::new().earcut_slice::<u32>(&local, &[], &mut indices);
        if indices.is_empty() {
            return Err(FillError::Invalid("triangulation empty"));
        }
        Self::build(ring, indices)
    }

    /// Triangulate disjoint/nested noncrossing rings with nonzero winding.
    pub fn compound(rings: &[Vec<[f64; 2]>]) -> Result<Self, FillError> {
        let (points, indices) = super::path::compound(rings)?;
        Self::build(points, indices)
    }

    /// Fixed-topology band with strictly increasing X. NaN boundary samples
    /// split runs; crossing upper/lower boundaries and infinities are rejected.
    /// General crossings need explicit intersection splitting before this API.
    pub fn band(x: &[f64], lower: &[f64], upper: &[f64]) -> Result<Self, FillError> {
        if x.len() < 2 || x.len() != lower.len() || x.len() != upper.len() {
            return Err(FillError::Invalid("band lengths"));
        }
        let mut points = Vec::new();
        let mut indices = Vec::new();
        let mut prev = None;
        for i in 0..x.len() {
            if !x[i].is_finite() || (i > 0 && x[i] <= x[i - 1]) {
                return Err(FillError::Invalid("band X"));
            }
            if lower[i].is_infinite() || upper[i].is_infinite() {
                return Err(FillError::Invalid("band infinity"));
            }
            if lower[i].is_nan() || upper[i].is_nan() {
                prev = None;
                continue;
            }
            if lower[i] > upper[i] {
                return Err(FillError::Invalid("crossing band"));
            }
            let base = u32::try_from(points.len()).map_err(|_| FillError::Limit("band points"))?;
            points.extend([[x[i], lower[i]], [x[i], upper[i]]]);
            if let Some(p) = prev {
                indices.extend([p, p + 1, base, p + 1, base + 1, base]);
            }
            prev = Some(base);
        }
        Self::build(points, indices)
    }

    /// Number of unique input vertices retained by the mesh.
    pub fn point_count(&self) -> usize {
        self.points.len()
    }
    /// Number of triangles in the fill.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    fn build(points: Vec<[f64; 2]>, indices: Vec<u32>) -> Result<Self, FillError> {
        let mut min = [f64::INFINITY; 2];
        let mut max = [f64::NEG_INFINITY; 2];
        for p in &points {
            for a in 0..2 {
                min[a] = min[a].min(p[a]);
                max[a] = max[a].max(p[a]);
            }
        }
        let anchor = if points.is_empty() {
            [0.0; 2]
        } else {
            [min[0] * 0.5 + max[0] * 0.5, min[1] * 0.5 + max[1] * 0.5]
        };
        let mut max_local = [0.0_f64; 2];
        let mut local_error = [0.0_f64; 2];
        for p in &points {
            for a in 0..2 {
                let v = p[a] - anchor[a];
                let encoded = v as f32;
                if !encoded.is_finite() {
                    return Err(FillError::Precision {
                        error_px: f64::INFINITY,
                    });
                }
                max_local[a] = max_local[a].max(v.abs());
                local_error[a] = local_error[a].max((f64::from(encoded) - v).abs());
            }
        }
        Ok(Self {
            points,
            indices,
            anchor,
            max_local,
            local_error,
        })
    }
}
fn orient(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}
fn on(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> bool {
    p[0] >= a[0].min(b[0])
        && p[0] <= a[0].max(b[0])
        && p[1] >= a[1].min(b[1])
        && p[1] <= a[1].max(b[1])
}
pub(super) fn intersects(a: [f64; 2], b: [f64; 2], c: [f64; 2], d: [f64; 2]) -> bool {
    let (x, y, z, w) = (
        orient(a, b, c),
        orient(a, b, d),
        orient(c, d, a),
        orient(c, d, b),
    );
    ((x > 0.0 && y < 0.0) || (x < 0.0 && y > 0.0)) && ((z > 0.0 && w < 0.0) || (z < 0.0 && w > 0.0))
        || (x == 0.0 && on(a, b, c))
        || (y == 0.0 && on(a, b, d))
        || (z == 0.0 && on(c, d, a))
        || (w == 0.0 && on(c, d, b))
}
