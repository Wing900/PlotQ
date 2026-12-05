//! Fill compatibility wrappers around shared native path geometry.
use super::{FillError, FillMesh};
pub use crate::render::primitives::path_geometry::PathRing;
use crate::render::primitives::path_geometry::{self, OwnedPathGeometry, PathGeometryError};
type Point = [f64; 2];
/// Owned official commands retaining the established Fill error contract.
#[derive(Clone, Debug)]
pub struct OwnedPath(OwnedPathGeometry);
/// View-bounded geometry usable by the existing Fill mesh and outline routes.
#[derive(Clone, Debug)]
pub struct FlattenedPath {
    /// Connected subpaths in official painter order, preserving CLOSEPOLY.
    pub rings: Vec<PathRing>,
}
impl OwnedPath {
    /// Copy and validate official vertices/codes; ignore CLOSEPOLY's dummy coordinate.
    pub fn new(vertices: &[Point], codes: Option<&[u8]>) -> Result<Self, FillError> {
        OwnedPathGeometry::new(vertices, codes)
            .map(Self)
            .map_err(error)
    }
    /// Subdivide curves against the requested display scale and error bound.
    pub fn flatten(&self, scale: Point, error_px: f64) -> Result<FlattenedPath, FillError> {
        self.0
            .flatten(scale, error_px)
            .map(|path| FlattenedPath { rings: path.rings })
            .map_err(error)
    }
}
impl FlattenedPath {
    /// Triangulate noncrossing subpaths using the established nonzero-winding route.
    pub fn fill_mesh(&self) -> Result<FillMesh, FillError> {
        FillMesh::compound(
            &self
                .rings
                .iter()
                .map(|r| r.points.clone())
                .collect::<Vec<_>>(),
        )
    }
    /// Emit NaN-separated native line payloads with closed seams inside an edge.
    pub fn outline_points(&self) -> Result<Vec<Point>, FillError> {
        path_geometry::outline_points(&self.rings).map_err(error)
    }
}
fn error(error: PathGeometryError) -> FillError {
    match error {
        PathGeometryError::Invalid(reason) => FillError::Invalid(reason),
        PathGeometryError::Limit(reason) => FillError::Limit(reason),
        PathGeometryError::Precision { error_px } => FillError::Precision { error_px },
    }
}

pub(super) fn compound(rings: &[Vec<Point>]) -> Result<(Vec<Point>, Vec<u32>), FillError> {
    let mut clean = Vec::new();
    let mut areas = Vec::new();
    for ring in rings {
        match FillMesh::polygon(ring) {
            Ok(mesh) => {
                areas.push(area(&mesh.points));
                clean.push(mesh.points);
            }
            Err(FillError::Invalid(
                "polygon needs three distinct points" | "zero polygon area",
            )) => {}
            Err(e) => return Err(e),
        }
    }
    let n = clean.len();
    let mut parents = vec![None; n];
    for i in 0..n {
        for j in 0..i {
            for a in 0..clean[i].len() {
                for b in 0..clean[j].len() {
                    if super::mesh::intersects(
                        clean[i][a],
                        clean[i][(a + 1) % clean[i].len()],
                        clean[j][b],
                        clean[j][(b + 1) % clean[j].len()],
                    ) {
                        return Err(FillError::Invalid("crossing or touching path rings"));
                    }
                }
            }
        }
        let mut smallest = f64::INFINITY;
        for j in 0..n {
            if i != j
                && areas[j].abs() > areas[i].abs()
                && contains(&clean[j], clean[i][0])
                && areas[j].abs() < smallest
            {
                smallest = areas[j].abs();
                parents[i] = Some(j);
            }
        }
    }
    let mut outside = vec![0_i64; n];
    let mut inside = vec![0_i64; n];
    for i in 0..n {
        let mut parent = parents[i];
        let mut winding = 0_i64;
        while let Some(p) = parent {
            winding += if areas[p] > 0. { 1 } else { -1 };
            parent = parents[p];
        }
        outside[i] = winding;
        inside[i] = winding + if areas[i] > 0. { 1 } else { -1 };
    }
    let mut points = Vec::new();
    let mut indices = Vec::new();
    for i in 0..n {
        if outside[i] != 0 || inside[i] == 0 {
            continue;
        }
        let mut polygon = clean[i].clone();
        let mut holes = Vec::new();
        for j in 0..n {
            if outside[j] == 0 || inside[j] != 0 {
                continue;
            }
            let mut p = parents[j];
            let mut owner = None;
            while let Some(k) = p {
                if outside[k] == 0 && inside[k] != 0 {
                    owner = Some(k);
                    break;
                }
                p = parents[k];
            }
            if owner == Some(i) {
                holes.push(
                    u32::try_from(polygon.len()).map_err(|_| FillError::Limit("hole index"))?,
                );
                polygon
                    .try_reserve(clean[j].len())
                    .map_err(|_| FillError::Limit("hole allocation"))?;
                polygon.extend_from_slice(&clean[j]);
            }
        }
        let base = u32::try_from(points.len()).map_err(|_| FillError::Limit("compound indices"))?;
        let origin = polygon[0];
        let local: Vec<_> = polygon
            .iter()
            .map(|p| [p[0] - origin[0], p[1] - origin[1]])
            .collect();
        let mut triangles = Vec::new();
        earcut::Earcut::<f64>::new().earcut_slice::<u32>(&local, &holes, &mut triangles);
        if triangles.is_empty() {
            return Err(FillError::Invalid("compound triangulation empty"));
        }
        indices
            .try_reserve(triangles.len())
            .map_err(|_| FillError::Limit("compound index allocation"))?;
        for index in triangles {
            indices.push(
                base.checked_add(index)
                    .ok_or(FillError::Limit("compound indices"))?,
            );
        }
        points
            .try_reserve(polygon.len())
            .map_err(|_| FillError::Limit("compound point allocation"))?;
        points.extend(polygon);
    }
    Ok((points, indices))
}
fn area(p: &[Point]) -> f64 {
    let o = p[0];
    p.iter()
        .zip(p.iter().cycle().skip(1))
        .take(p.len())
        .map(|(a, b)| (a[0] - o[0]) * (b[1] - o[1]) - (b[0] - o[0]) * (a[1] - o[1]))
        .sum::<f64>()
        * 0.5
}
fn contains(ring: &[Point], p: Point) -> bool {
    let mut inside = false;
    for (a, b) in ring
        .iter()
        .zip(ring.iter().cycle().skip(1))
        .take(ring.len())
    {
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            inside = !inside;
        }
    }
    inside
}

#[cfg(test)]
#[path = "path_tests.rs"]
mod tests;
