//! Shared validated path commands and view-bounded Bezier flattening.
//! Device independent: no Fill, tessellator, Python or GPU dependency.
/// Validation, allocation or flattening-precision failure for owned path commands.
#[derive(Clone, Debug, PartialEq)]
pub enum PathGeometryError {
    /// Malformed codes, nonfinite controls or an invalid scale/error budget.
    Invalid(&'static str),
    /// A checked allocation could not be reserved.
    Limit(&'static str),
    /// Floating-point subdivision could no longer satisfy the requested bound.
    Precision {
        /// Requested display-space approximation error in pixels.
        error_px: f64,
    },
}
impl std::fmt::Display for PathGeometryError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "path geometry: {self:?}")
    }
}
impl std::error::Error for PathGeometryError {}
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
pub struct OwnedPathGeometry {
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
pub struct FlattenedPathGeometry {
    /// Connected subpaths in official painter order.
    pub rings: Vec<PathRing>,
}

impl OwnedPathGeometry {
    /// Copy and validate native Matplotlib codes. CLOSEPOLY's coordinate is ignored.
    pub fn new(vertices: &[Point], codes: Option<&[u8]>) -> Result<Self, PathGeometryError> {
        if codes.is_some_and(|c| c.len() != vertices.len()) {
            return Err(PathGeometryError::Invalid("path code length"));
        }
        let mut commands = Vec::new();
        commands
            .try_reserve(vertices.len())
            .map_err(|_| PathGeometryError::Limit("path command allocation"))?;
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
                _ => return Err(PathGeometryError::Invalid("unknown path code")),
            };
            if i + count > vertices.len()
                || (count > 1 && codes.is_none_or(|c| c[i..i + count].iter().any(|v| *v != code)))
            {
                return Err(PathGeometryError::Invalid("incomplete Bezier command"));
            }
            if code != 1 && !started {
                return Err(PathGeometryError::Invalid("path must begin with MOVETO"));
            }
            if code != 79
                && vertices[i..i + count]
                    .iter()
                    .flatten()
                    .any(|v| !v.is_finite())
            {
                return Err(PathGeometryError::Invalid("nonfinite path control"));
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
    pub fn flatten(
        &self,
        scale: Point,
        error_px: f64,
    ) -> Result<FlattenedPathGeometry, PathGeometryError> {
        if scale.iter().any(|v| !v.is_finite() || *v == 0.)
            || !error_px.is_finite()
            || error_px <= 0.
        {
            return Err(PathGeometryError::Invalid("path scale/error budget"));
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
                    let a = current.ok_or(PathGeometryError::Invalid("missing curve origin"))?;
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
                    let origin =
                        current.ok_or(PathGeometryError::Invalid("missing curve origin"))?;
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
        Ok(FlattenedPathGeometry { rings })
    }
}
fn push(points: &mut Vec<Point>, p: Point) -> Result<(), PathGeometryError> {
    if points.last() != Some(&p) {
        points
            .try_reserve(1)
            .map_err(|_| PathGeometryError::Limit("flattened path allocation"))?;
        points.push(p);
    }
    Ok(())
}
fn finish(
    rings: &mut Vec<PathRing>,
    points: &mut Vec<Point>,
    closed: bool,
) -> Result<(), PathGeometryError> {
    if !points.is_empty() {
        rings
            .try_reserve(1)
            .map_err(|_| PathGeometryError::Limit("path ring allocation"))?;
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
) -> Result<(), PathGeometryError> {
    let mut stack = vec![curve];
    while let Some(c) = stack.pop() {
        let flat = distance(c[1], c[0], c[3], scale).max(distance(c[2], c[0], c[3], scale));
        if !flat.is_finite() {
            return Err(PathGeometryError::Precision {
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
            return Err(PathGeometryError::Precision { error_px: flat });
        }
        stack
            .try_reserve(2)
            .map_err(|_| PathGeometryError::Limit("curve subdivision allocation"))?;
        stack.push(right);
        stack.push(left);
    }
    Ok(())
}
impl FlattenedPathGeometry {
    /// One native line payload with NaN separators; closed seams lie inside an edge.
    #[cfg(test)]
    pub fn outline_points(&self) -> Result<Vec<Point>, PathGeometryError> {
        Self::outline_rings(&self.rings)
    }
    #[cfg(any(feature = "gpu-fill", test))]
    pub(crate) fn outline_rings(rings: &[PathRing]) -> Result<Vec<Point>, PathGeometryError> {
        let mut output = Vec::new();
        for ring in rings {
            let mut p = ring.points.as_slice();
            if ring.closed && p.len() > 1 && p.first() == p.last() {
                p = &p[..p.len() - 1];
            }
            if p.is_empty() {
                continue;
            }
            output
                .try_reserve(p.len() + 3)
                .map_err(|_| PathGeometryError::Limit("outline allocation"))?;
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

#[cfg(feature = "gpu-fill")]
pub(crate) fn outline_points(rings: &[PathRing]) -> Result<Vec<Point>, PathGeometryError> {
    FlattenedPathGeometry::outline_rings(rings)
}

#[cfg(test)]
#[path = "path_geometry_tests.rs"]
mod tests;
