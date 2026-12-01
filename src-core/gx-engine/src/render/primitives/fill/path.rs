//! Retained official coded paths: adaptive curves and nonzero-winding rings.
use super::{FillError, FillMesh};
type Point = [f64; 2];

#[derive(Clone, Debug)]
enum Command {
    Move(Point),
    Line(Point),
    Quad(Point, Point),
    Cubic(Point, Point, Point),
    Close,
}

/// Owned, validated Matplotlib path commands; no Python or device dependency.
#[derive(Clone, Debug)]
pub struct OwnedPath {
    commands: Vec<Command>,
}
/// One connected flattened subpath in source coordinates.
#[derive(Clone, Debug)]
pub struct PathRing {
    /// Flattened source-space coordinates.
    pub points: Vec<Point>,
    /// Whether the official subpath ended with CLOSEPOLY.
    pub closed: bool,
}
/// View-bounded flattened geometry, reusable for fill and stroke.
#[derive(Clone, Debug)]
pub struct FlattenedPath {
    /// Connected subpaths in official painter order.
    pub rings: Vec<PathRing>,
}

impl OwnedPath {
    /// Copy and validate native Matplotlib codes. CLOSEPOLY's coordinate is ignored.
    pub fn new(vertices: &[Point], codes: Option<&[u8]>) -> Result<Self, FillError> {
        if codes.is_some_and(|c| c.len() != vertices.len()) {
            return Err(FillError::Invalid("path code length"));
        }
        let mut commands = Vec::new();
        commands
            .try_reserve(vertices.len())
            .map_err(|_| FillError::Limit("path command allocation"))?;
        let mut i = 0;
        let mut started = false;
        while i < vertices.len() {
            let code = codes.map_or(if i == 0 { 1 } else { 2 }, |c| c[i]);
            if code == 0 {
                break;
            }
            let count = match code {
                1 | 2 | 79 => 1,
                3 => 2,
                4 => 3,
                _ => return Err(FillError::Invalid("unknown path code")),
            };
            if i + count > vertices.len()
                || (count > 1 && codes.is_none_or(|c| c[i..i + count].iter().any(|v| *v != code)))
            {
                return Err(FillError::Invalid("incomplete Bezier command"));
            }
            if code != 1 && !started {
                return Err(FillError::Invalid("path must begin with MOVETO"));
            }
            if code != 79
                && vertices[i..i + count]
                    .iter()
                    .flatten()
                    .any(|v| !v.is_finite())
            {
                return Err(FillError::Invalid("nonfinite path control"));
            }
            commands.push(match code {
                1 => {
                    started = true;
                    Command::Move(vertices[i])
                }
                2 => Command::Line(vertices[i]),
                3 => Command::Quad(vertices[i], vertices[i + 1]),
                4 => Command::Cubic(vertices[i], vertices[i + 1], vertices[i + 2]),
                _ => Command::Close,
            });
            i += count;
        }
        Ok(Self { commands })
    }

    /// Flatten with a convex-hull distance bound in physical display pixels.
    pub fn flatten(&self, scale: Point, error_px: f64) -> Result<FlattenedPath, FillError> {
        if scale.iter().any(|v| !v.is_finite() || *v == 0.)
            || !error_px.is_finite()
            || error_px <= 0.
        {
            return Err(FillError::Invalid("path scale/error budget"));
        }
        let mut rings = Vec::new();
        let mut points = Vec::new();
        let mut current = None;
        for command in &self.commands {
            match *command {
                Command::Move(p) => {
                    finish(&mut rings, &mut points, false)?;
                    points.push(p);
                    current = Some(p);
                }
                Command::Line(p) => {
                    if points.is_empty()
                        && let Some(q) = current
                    {
                        points.push(q);
                    }
                    push(&mut points, p)?;
                    current = Some(p);
                }
                Command::Quad(q, p) => {
                    let a = current.ok_or(FillError::Invalid("missing curve origin"))?;
                    if points.is_empty() {
                        points.push(a);
                    }
                    bezier(
                        [
                            a,
                            [a[0] / 3. + q[0] * (2. / 3.), a[1] / 3. + q[1] * (2. / 3.)],
                            [p[0] / 3. + q[0] * (2. / 3.), p[1] / 3. + q[1] * (2. / 3.)],
                            p,
                        ],
                        scale,
                        error_px,
                        &mut points,
                    )?;
                    current = Some(p);
                }
                Command::Cubic(a, b, p) => {
                    let origin = current.ok_or(FillError::Invalid("missing curve origin"))?;
                    if points.is_empty() {
                        points.push(origin);
                    }
                    bezier([origin, a, b, p], scale, error_px, &mut points)?;
                    current = Some(p);
                }
                Command::Close => {
                    current = points.first().copied().or(current);
                    finish(&mut rings, &mut points, true)?;
                }
            }
        }
        finish(&mut rings, &mut points, false)?;
        Ok(FlattenedPath { rings })
    }
}
fn push(points: &mut Vec<Point>, p: Point) -> Result<(), FillError> {
    if points.last() != Some(&p) {
        points
            .try_reserve(1)
            .map_err(|_| FillError::Limit("flattened path allocation"))?;
        points.push(p);
    }
    Ok(())
}
fn finish(
    rings: &mut Vec<PathRing>,
    points: &mut Vec<Point>,
    closed: bool,
) -> Result<(), FillError> {
    if !points.is_empty() {
        rings
            .try_reserve(1)
            .map_err(|_| FillError::Limit("path ring allocation"))?;
        rings.push(PathRing {
            points: std::mem::take(points),
            closed,
        });
    }
    Ok(())
}
fn mid(a: Point, b: Point) -> Point {
    [a[0] * 0.5 + b[0] * 0.5, a[1] * 0.5 + b[1] * 0.5]
}
fn distance(p: Point, a: Point, b: Point, scale: Point) -> f64 {
    let d = [(b[0] - a[0]) * scale[0], (b[1] - a[1]) * scale[1]];
    let q = [(p[0] - a[0]) * scale[0], (p[1] - a[1]) * scale[1]];
    let length = d[0].hypot(d[1]);
    if length == 0. {
        return q[0].hypot(q[1]);
    }
    let unit = [d[0] / length, d[1] / length];
    let t = (q[0] * unit[0] + q[1] * unit[1]).clamp(0., length);
    (q[0] - t * unit[0]).hypot(q[1] - t * unit[1])
}
fn bezier(
    curve: [Point; 4],
    scale: Point,
    error: f64,
    output: &mut Vec<Point>,
) -> Result<(), FillError> {
    let mut stack = vec![curve];
    while let Some(c) = stack.pop() {
        let flat = distance(c[1], c[0], c[3], scale).max(distance(c[2], c[0], c[3], scale));
        if !flat.is_finite() {
            return Err(FillError::Precision {
                error_px: f64::INFINITY,
            });
        }
        if flat <= error {
            push(output, c[3])?;
            continue;
        }
        let a = mid(c[0], c[1]);
        let b = mid(c[1], c[2]);
        let d = mid(c[2], c[3]);
        let e = mid(a, b);
        let f = mid(b, d);
        let g = mid(e, f);
        let left = [c[0], a, e, g];
        let right = [g, f, d, c[3]];
        if left == c || right == c {
            return Err(FillError::Precision { error_px: flat });
        }
        stack
            .try_reserve(2)
            .map_err(|_| FillError::Limit("curve subdivision allocation"))?;
        stack.push(right);
        stack.push(left);
    }
    Ok(())
}
impl FlattenedPath {
    /// Triangulate all noncrossing subpaths using the nonzero winding rule.
    pub fn fill_mesh(&self) -> Result<FillMesh, FillError> {
        FillMesh::compound(
            &self
                .rings
                .iter()
                .map(|r| r.points.clone())
                .collect::<Vec<_>>(),
        )
    }
    /// One native line payload with NaN separators; closed seams lie inside an edge.
    pub fn outline_points(&self) -> Result<Vec<Point>, FillError> {
        let mut output = Vec::new();
        for ring in &self.rings {
            let mut p = ring.points.as_slice();
            if ring.closed && p.len() > 1 && p.first() == p.last() {
                p = &p[..p.len() - 1];
            }
            if p.is_empty() {
                continue;
            }
            output
                .try_reserve(p.len() + 3)
                .map_err(|_| FillError::Limit("outline allocation"))?;
            if !output.is_empty() {
                output.push([f64::NAN; 2]);
            }
            if ring.closed && p.len() > 1 {
                let seam = mid(p[0], p[1]);
                output.push(seam);
                output.extend_from_slice(&p[1..]);
                output.push(p[0]);
                output.push(seam);
            } else {
                output.extend_from_slice(p);
            }
        }
        Ok(output)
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
