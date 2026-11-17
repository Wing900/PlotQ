//! Mesh construction: the two triangulation arms and the fixed band template.
//!
//! # Arms
//!
//! - [`tessellate_earcut`]: `earcut` 0.4.12 on the normalised ring. The
//!   tessellator is reused across calls so its internal buffers keep their
//!   capacity; that reuse is the F0 arm's own CPU cost and is reported as
//!   `Tessellation` time.
//! - [`tessellate_lyon`]: `lyon_tessellation` 1.0.23 monotone fill on the same
//!   ring. Lyon emits its own vertex list, so the mesh is re-anchored onto the
//!   shared point buffer before it can be compared with earcut.
//! - [`band_mesh`]: the fixed template. Two triangles per sample interval, six
//!   indices per interval, built once from the run count. A band whose run
//!   count and sample count are unchanged reuses the index buffer and rewrites
//!   only vertex bytes.
//!
//! # Why the band path is separate
//!
//! A band is a strip: the triangulation is known from the topology, so the
//! index buffer is a function of the sample count alone. Re-running a general
//! tessellator on it would re-derive information the caller already has. The
//! template is the only arm that can claim a zero-cost topology update.

use super::request::{FillError, Tessellator};
use super::topology::Topology;
use earcut::Earcut;

/// One triangulated mesh in data space.
#[derive(Debug, Clone, PartialEq)]
pub struct Mesh {
    /// Ring points in data space, counter-clockwise.
    pub points: Vec<[f64; 2]>,
    /// Triangle indices into [`Self::points`], three per triangle.
    pub indices: Vec<u32>,
    /// Which tessellator produced the mesh.
    pub tessellator: Tessellator,
}

impl Mesh {
    /// Triangle count.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Sum of triangle areas in data units squared.
    ///
    /// A correct triangulation of a simple polygon reproduces the polygon's
    /// area exactly, so this value is the primary topological check: an
    /// overlapping or missing triangle changes it.
    pub fn triangle_area_sum(&self) -> f64 {
        let mut sum = 0.0;
        for triangle in self.indices.as_chunks::<3>().0 {
            let a = self.points[triangle[0] as usize];
            let b = self.points[triangle[1] as usize];
            let c = self.points[triangle[2] as usize];
            sum += ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() * 0.5;
        }
        sum
    }

    /// Whether any two triangles share a positive interior area.
    ///
    /// A whole-mesh pairwise test, so it is O(n^2) and belongs in tests and the
    /// comparison harness, never in a frame.
    pub fn has_overlapping_triangles(&self) -> bool {
        let triangles: Vec<[[f64; 2]; 3]> = self
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                [
                    self.points[t[0] as usize],
                    self.points[t[1] as usize],
                    self.points[t[2] as usize],
                ]
            })
            .collect();
        for i in 0..triangles.len() {
            for j in (i + 1)..triangles.len() {
                if triangles_overlap(triangles[i], triangles[j]) {
                    return true;
                }
            }
        }
        false
    }
}

fn triangles_overlap(a: [[f64; 2]; 3], b: [[f64; 2]; 3]) -> bool {
    for edge in 0..3 {
        let p0 = a[edge];
        let p1 = a[(edge + 1) % 3];
        let mid = [(p0[0] + p1[0]) * 0.5, (p0[1] + p1[1]) * 0.5];
        if point_in_triangle(mid, b) && !on_triangle_edge(mid, b) {
            return true;
        }
    }
    for edge in 0..3 {
        let p0 = b[edge];
        let p1 = b[(edge + 1) % 3];
        let mid = [(p0[0] + p1[0]) * 0.5, (p0[1] + p1[1]) * 0.5];
        if point_in_triangle(mid, a) && !on_triangle_edge(mid, a) {
            return true;
        }
    }
    false
}

fn point_in_triangle(p: [f64; 2], triangle: [[f64; 2]; 3]) -> bool {
    let d1 = orient(triangle[0], triangle[1], p);
    let d2 = orient(triangle[1], triangle[2], p);
    let d3 = orient(triangle[2], triangle[0], p);
    let has_negative = d1 < -1e-12 || d2 < -1e-12 || d3 < -1e-12;
    let has_positive = d1 > 1e-12 || d2 > 1e-12 || d3 > 1e-12;
    !(has_negative && has_positive)
}

fn on_triangle_edge(p: [f64; 2], triangle: [[f64; 2]; 3]) -> bool {
    for edge in 0..3 {
        let a = triangle[edge];
        let b = triangle[(edge + 1) % 3];
        if orient(a, b, p).abs() < 1e-9 {
            return true;
        }
    }
    false
}

fn orient(a: [f64; 2], b: [f64; 2], c: [f64; 2]) -> f64 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

/// Triangulate a normalised ring with earcut.
///
/// `scratch` is the caller's reusable tessellator, so a repeated call on a new
/// ring does not reallocate its node storage.
///
/// # Errors
///
/// [`FillError::Degenerate`] when earcut returns no triangle, which happens
/// only for input the normaliser already accepts as a ring but that has no
/// interior.
pub fn tessellate_earcut(
    topology: &Topology,
    scratch: &mut Earcut<f64>,
    out: &mut Vec<u32>,
) -> Result<Mesh, FillError> {
    let flat: Vec<[f64; 2]> = topology.points.clone();
    scratch.earcut_slice::<u32>(&flat, &[], out);
    if out.is_empty() {
        return Err(FillError::Degenerate {
            points: topology.points.len(),
        });
    }
    Ok(Mesh {
        points: flat,
        indices: out.clone(),
        tessellator: Tessellator::Earcut,
    })
}

/// Triangulate a normalised ring with lyon's monotone fill.
///
/// # Errors
///
/// [`FillError::Degenerate`] when lyon produces no triangle and
/// [`FillError::Pipeline`] when lyon reports a tessellation error.
pub fn tessellate_lyon(topology: &Topology) -> Result<Mesh, FillError> {
    use lyon_tessellation::FillVertex;
    use lyon_tessellation::geometry_builder::{BuffersBuilder, VertexBuffers};
    use lyon_tessellation::{FillOptions, FillTessellator};

    let mut buffers: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
    let mut tessellator = FillTessellator::new();
    let mut builder = lyon_path::Path::builder();
    builder.begin(to_lyon(topology.points[0]));
    for point in &topology.points[1..] {
        builder.line_to(to_lyon(*point));
    }
    builder.end(true);
    let path = builder.build();
    let options = FillOptions::default();
    tessellator
        .tessellate_path(
            &path,
            &options,
            &mut BuffersBuilder::new(&mut buffers, |vertex: FillVertex<'_>| {
                let position = vertex.position();
                [position.x, position.y]
            }),
        )
        .map_err(|error| FillError::Pipeline(format!("{error:?}")))?;
    if buffers.indices.is_empty() {
        return Err(FillError::Degenerate {
            points: topology.points.len(),
        });
    }
    let points: Vec<[f64; 2]> = buffers
        .vertices
        .iter()
        .map(|v| [f64::from(v[0]), f64::from(v[1])])
        .collect();
    Ok(Mesh {
        points,
        indices: buffers.indices,
        tessellator: Tessellator::Lyon,
    })
}

fn to_lyon(point: [f64; 2]) -> lyon_path::math::Point {
    lyon_path::math::point(point[0] as f32, point[1] as f32)
}

/// The band template: two triangles per sample interval.
///
/// Vertices alternate lower/upper per sample, so sample `i` owns vertices
/// `2i` and `2i + 1`. The index list depends only on the sample count, which is
/// what makes a band's topology update free.
#[derive(Debug, Clone, PartialEq)]
pub struct BandMesh {
    /// Lower boundary samples in data space.
    pub lower: Vec<[f64; 2]>,
    /// Upper boundary samples in data space, one per lower sample.
    pub upper: Vec<[f64; 2]>,
    /// Triangle indices into the interleaved lower/upper vertex list.
    pub indices: Vec<u32>,
}

impl BandMesh {
    /// Build the template for `samples` sample pairs.
    pub fn new(samples: usize) -> Self {
        let mut indices = Vec::with_capacity(samples.saturating_sub(1) * 6);
        for i in 0..samples.saturating_sub(1) {
            let base = (i * 2) as u32;
            indices.extend_from_slice(&[base, base + 1, base + 2, base + 1, base + 3, base + 2]);
        }
        Self {
            lower: vec![[0.0, 0.0]; samples],
            upper: vec![[0.0, 0.0]; samples],
            indices,
        }
    }

    /// Sample count.
    pub fn samples(&self) -> usize {
        self.lower.len()
    }

    /// Triangle count.
    pub fn triangle_count(&self) -> usize {
        self.indices.len() / 3
    }

    /// Interleaved display-space vertices, lower then upper per sample.
    pub fn interleaved(&self) -> Vec<[f64; 2]> {
        let mut out = Vec::with_capacity(self.lower.len() * 2);
        for (lo, hi) in self.lower.iter().zip(&self.upper) {
            out.push(*lo);
            out.push(*hi);
        }
        out
    }

    /// Sum of triangle areas in data units squared.
    pub fn triangle_area_sum(&self) -> f64 {
        let vertices = self.interleaved();
        let mut sum = 0.0;
        for triangle in self.indices.as_chunks::<3>().0 {
            let a = vertices[triangle[0] as usize];
            let b = vertices[triangle[1] as usize];
            let c = vertices[triangle[2] as usize];
            sum += ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() * 0.5;
        }
        sum
    }

    /// Exact band area by the trapezoid rule over the sample intervals.
    pub fn trapezoid_area(&self) -> f64 {
        let mut sum = 0.0;
        for i in 0..self.lower.len().saturating_sub(1) {
            let lo_a = self.lower[i][1];
            let lo_b = self.lower[i + 1][1];
            let hi_a = self.upper[i][1];
            let hi_b = self.upper[i + 1][1];
            let width = self.lower[i + 1][0] - self.lower[i][0];
            sum += width * ((hi_a - lo_a) + (hi_b - lo_b)) * 0.5;
        }
        sum.abs()
    }
}

/// Build a band from two sample arrays sharing one x array.
///
/// # Errors
///
/// [`FillError::BandLengthMismatch`] when the arrays differ in length.
pub fn band_from_samples(
    x: &[f64],
    lower_y: &[f64],
    upper_y: &[f64],
) -> Result<BandMesh, FillError> {
    if x.len() != lower_y.len() || x.len() != upper_y.len() {
        return Err(FillError::BandLengthMismatch {
            lower: lower_y.len(),
            upper: upper_y.len(),
        });
    }
    let mut mesh = BandMesh::new(x.len());
    for i in 0..x.len() {
        mesh.lower[i] = [x[i], lower_y[i]];
        mesh.upper[i] = [x[i], upper_y[i]];
    }
    Ok(mesh)
}

#[cfg(test)]
mod tests {
    use super::{BandMesh, Mesh, band_from_samples, tessellate_earcut, tessellate_lyon};
    use crate::candidate::request::Tessellator;
    use crate::candidate::topology::normalise;
    use earcut::Earcut;

    fn ok<T, E: std::fmt::Debug>(result: Result<T, E>) -> T {
        match result {
            Ok(value) => value,
            Err(error) => panic!("unexpected error: {error:?}"),
        }
    }

    fn square() -> Vec<[f64; 2]> {
        vec![[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]
    }

    fn concave() -> Vec<[f64; 2]> {
        vec![
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 4.0],
            [4.0, 4.0],
            [4.0, 10.0],
            [0.0, 10.0],
        ]
    }

    #[test]
    fn earcut_square_reproduces_the_area() {
        let topology = ok(normalise(&square()));
        let mut scratch = Earcut::<f64>::new();
        let mut indices = Vec::new();
        let mesh = ok(tessellate_earcut(&topology, &mut scratch, &mut indices));
        assert_eq!(mesh.triangle_count(), 2);
        assert!((mesh.triangle_area_sum() - 100.0).abs() < 1e-9);
        assert!(!mesh.has_overlapping_triangles());
    }

    #[test]
    fn earcut_concave_reproduces_the_area() {
        let topology = ok(normalise(&concave()));
        let mut scratch = Earcut::<f64>::new();
        let mut indices = Vec::new();
        let mesh = ok(tessellate_earcut(&topology, &mut scratch, &mut indices));
        assert_eq!(mesh.triangle_count(), 4);
        assert!((mesh.triangle_area_sum() - 64.0).abs() < 1e-9);
        assert!(!mesh.has_overlapping_triangles());
    }

    #[test]
    fn lyon_concave_reproduces_the_area() {
        let topology = ok(normalise(&concave()));
        let mesh = ok(tessellate_lyon(&topology));
        assert!((mesh.triangle_area_sum() - 64.0).abs() < 1e-4);
        assert_eq!(mesh.tessellator, Tessellator::Lyon);
    }

    #[test]
    fn earcut_and_lyon_agree_on_area() {
        let topology = ok(normalise(&concave()));
        let mut scratch = Earcut::<f64>::new();
        let mut indices = Vec::new();
        let earcut_mesh = ok(tessellate_earcut(&topology, &mut scratch, &mut indices));
        let lyon_mesh = ok(tessellate_lyon(&topology));
        let delta = (earcut_mesh.triangle_area_sum() - lyon_mesh.triangle_area_sum()).abs();
        assert!(delta < 1e-4, "area delta {delta}");
    }

    #[test]
    fn band_template_has_two_triangles_per_interval() {
        let mesh = BandMesh::new(5);
        assert_eq!(mesh.triangle_count(), 8);
        assert_eq!(mesh.indices.len(), 24);
    }

    #[test]
    fn band_area_matches_the_trapezoid_rule() {
        let x = [0.0, 1.0, 2.0, 3.0];
        let lower = [0.0, 0.0, 0.0, 0.0];
        let upper = [1.0, 2.0, 1.0, 0.0];
        let mesh = ok(band_from_samples(&x, &lower, &upper));
        let triangle = mesh.triangle_area_sum();
        let trapezoid = mesh.trapezoid_area();
        assert!((triangle - trapezoid).abs() < 1e-9);
        assert!((trapezoid - 3.5).abs() < 1e-9);
    }

    #[test]
    fn swapped_triangle_index_changes_the_area() {
        let topology = ok(normalise(&concave()));
        let mut scratch = Earcut::<f64>::new();
        let mut indices = Vec::new();
        let mesh = ok(tessellate_earcut(&topology, &mut scratch, &mut indices));
        let mut broken = mesh.clone();
        broken.indices[0] = broken.indices[1];
        assert!((broken.triangle_area_sum() - mesh.triangle_area_sum()).abs() > 1e-6);
    }

    #[test]
    fn dropped_triangle_changes_the_area() {
        let topology = ok(normalise(&concave()));
        let mut scratch = Earcut::<f64>::new();
        let mut indices = Vec::new();
        let mesh = ok(tessellate_earcut(&topology, &mut scratch, &mut indices));
        let mut broken = mesh.clone();
        broken.indices.truncate(broken.indices.len() - 3);
        assert!((broken.triangle_area_sum() - mesh.triangle_area_sum()).abs() > 1e-6);
    }

    #[test]
    fn mesh_clone_compares_equal() {
        let mesh = Mesh {
            points: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            indices: vec![0, 1, 2],
            tessellator: Tessellator::Earcut,
        };
        assert_eq!(mesh.clone(), mesh);
    }
}
