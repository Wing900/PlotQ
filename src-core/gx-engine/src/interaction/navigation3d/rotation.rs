use super::NavigationError;

/// Standard Matplotlib mouse rotation policy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RotationStyle {
    /// Elevation/azimuth deltas with roll compensation.
    Azel,
    /// Incremental unconstrained trackball rotation.
    Trackball,
    /// Shortest rotation between virtual-sphere points.
    Sphere,
    /// Arcball double-angle rotation, the fixed 3.11.2 default.
    Arcball,
}
/// Explicit runtime configuration; no global rcParams are read by the kernel.
#[derive(Clone, Copy, Debug)]
pub struct RotationPolicy {
    /// Requested standard rotation style.
    pub style: RotationStyle,
    /// Virtual trackball diameter, positive.
    pub size: f64,
    /// Nonnegative smoothing border in projected units.
    pub border: f64,
    /// Nonnegative angular snap step; only used with Control pressed.
    pub snap_degrees: f64,
}
impl Default for RotationPolicy {
    fn default() -> Self {
        Self {
            style: RotationStyle::Arcball,
            size: 0.667,
            border: 0.2,
            snap_degrees: 5.0,
        }
    }
}
/// One pointer transition using projected event coordinates.
#[derive(Clone, Copy, Debug)]
pub struct OrbitRequest {
    /// Current elevation, azimuth and roll in degrees.
    pub angles: [f64; 3],
    /// Previous projected pointer.
    pub previous: [f64; 2],
    /// New projected pointer.
    pub current: [f64; 2],
    /// Standard pseudo-width/height in projected coordinates.
    pub pseudo_size: [f64; 2],
    /// Explicit style and sensitivity declarations.
    pub policy: RotationPolicy,
    /// Whether the event key is exactly the standard Control modifier.
    pub control: bool,
}
/// New camera orientation and diagnostics for the Python warning boundary.
#[derive(Clone, Copy, Debug)]
pub struct RotationResult {
    /// Elevation, azimuth and roll in degrees.
    pub angles: [f64; 3],
    /// Sphere rotation used the standard ambiguous antiparallel convention.
    pub ambiguous: bool,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a.into_iter().zip(b).map(|(a, b)| a * b).sum()
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[(i + 1) % 3] * b[(i + 2) % 3] - a[(i + 2) % 3] * b[(i + 1) % 3])
}
fn norm(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}
#[derive(Clone, Copy)]
struct Quaternion {
    w: f64,
    v: [f64; 3],
}
impl Quaternion {
    fn from_angles(a: [f64; 3]) -> Self {
        let [e, a, r] = a.map(|angle| angle.to_radians() * 0.5);
        let (se, ce) = e.sin_cos();
        let (sa, ca) = a.sin_cos();
        let (sr, cr) = r.sin_cos();
        Self {
            w: ca * ce * cr + sa * se * sr,
            v: [
                ca * ce * sr - sa * se * cr,
                ca * se * cr + sa * ce * sr,
                ca * se * sr - sa * ce * cr,
            ],
        }
    }
    fn product(self, b: Self) -> Self {
        let c = cross(self.v, b.v);
        Self {
            w: self.w * b.w - dot(self.v, b.v),
            v: std::array::from_fn(|i| self.w * b.v[i] + self.v[i] * b.w + c[i]),
        }
    }
    fn angles(self) -> [f64; 3] {
        let w = self.w;
        let [x, y, z] = self.v;
        [
            ((2.0 * (w * y + z * x) / (w * w + x * x + y * y + z * z)).clamp(-1.0, 1.0)).asin(),
            (2.0 * (-w * z + x * y)).atan2(w * w + x * x - y * y - z * z),
            (2.0 * (w * x - y * z)).atan2(w * w - x * x - y * y + z * z),
        ]
        .map(f64::to_degrees)
    }
}
fn arcball(point: [f64; 2], policy: RotationPolicy) -> [f64; 3] {
    let s = policy.size / 2.0;
    let b = policy.border / s;
    let [x, y] = point.map(|v| v / s);
    let r2 = x * x + y * y;
    let r = r2.sqrt();
    let ra = 1.0 + b;
    let a = b * (1.0 + b / 2.0);
    let ri = 2.0 / (ra + 1.0 / ra);
    if r < ri {
        [(1.0 - r2).sqrt(), x, y]
    } else if r < ra {
        let dr = ra - r;
        let p = [a - ((a + dr) * (a - dr)).sqrt(), x, y];
        let n = norm(p);
        p.map(|v| v / n)
    } else {
        [0.0, x / r, y / r]
    }
}
fn shortest(a: [f64; 3], b: [f64; 3]) -> (Quaternion, bool) {
    let k = cross(a, b);
    let n = norm(k);
    let d = dot(a, b);
    if n == 0.0 {
        if d < 0.0 {
            let index = (0..3)
                .min_by(|&i, &j| (a[i] * a[i]).total_cmp(&(a[j] * a[j])))
                .unwrap_or(0);
            let mut basis = [0.0; 3];
            basis[index] = 1.0;
            let k = cross(a, basis);
            let n = norm(k);
            (
                Quaternion {
                    w: 0.0,
                    v: k.map(|v| v / n),
                },
                true,
            )
        } else {
            (
                Quaternion {
                    w: 1.0,
                    v: [0.0; 3],
                },
                false,
            )
        }
    } else {
        let angle = n.atan2(d) / 2.0;
        (
            Quaternion {
                w: angle.cos(),
                v: k.map(|v| v * angle.sin() / n),
            },
            false,
        )
    }
}
/// Resolve one rotation transition. Zero movement preserves angles and emits no
/// proposal, exactly like the standard rotation callback's early return.
pub fn orbit(r: OrbitRequest) -> Result<Option<RotationResult>, NavigationError> {
    if !r
        .angles
        .into_iter()
        .chain(r.previous)
        .chain(r.current)
        .chain(r.pseudo_size)
        .all(f64::is_finite)
        || r.pseudo_size.into_iter().any(|v| v == 0.0)
    {
        return Err(NavigationError::Parameter("orbit coordinates"));
    }
    if !r.policy.size.is_finite()
        || r.policy.size <= 0.0
        || !r.policy.border.is_finite()
        || r.policy.border < 0.0
        || !r.policy.snap_degrees.is_finite()
        || r.policy.snap_degrees < 0.0
    {
        return Err(NavigationError::Parameter("rotation policy"));
    }
    let [dx, dy] = std::array::from_fn(|i| r.current[i] - r.previous[i]);
    if dx == 0.0 && dy == 0.0 {
        return Ok(None);
    }
    let [w, h] = r.pseudo_size;
    let (mut angles, ambiguous) = if r.policy.style == RotationStyle::Azel {
        let (sr, cr) = r.angles[2].to_radians().sin_cos();
        (
            [
                r.angles[0] - (dy / h) * 180.0 * cr + (dx / w) * 180.0 * sr,
                r.angles[1] - (dy / h) * 180.0 * sr - (dx / w) * 180.0 * cr,
                r.angles[2],
            ],
            false,
        )
    } else {
        let (delta, ambiguous) = if r.policy.style == RotationStyle::Trackball {
            let k = [0.0, -dy / h, dx / w];
            let n = norm(k);
            let angle = n / r.policy.size;
            (
                Quaternion {
                    w: angle.cos(),
                    v: k.map(|v| v * angle.sin() / n),
                },
                false,
            )
        } else {
            let a = arcball([r.previous[0] / w, r.previous[1] / h], r.policy);
            let b = arcball([r.current[0] / w, r.current[1] / h], r.policy);
            if r.policy.style == RotationStyle::Sphere {
                shortest(a, b)
            } else {
                (
                    Quaternion { w: 0.0, v: b }.product(Quaternion {
                        w: 0.0,
                        v: a.map(|v| -v),
                    }),
                    false,
                )
            }
        };
        (
            delta.product(Quaternion::from_angles(r.angles)).angles(),
            ambiguous,
        )
    };
    if r.control && r.policy.snap_degrees > 0.0 {
        angles = angles
            .map(|angle| r.policy.snap_degrees * (angle / r.policy.snap_degrees).round_ties_even());
    }
    if !angles.into_iter().all(f64::is_finite) {
        return Err(NavigationError::Numeric);
    }
    Ok(Some(RotationResult { angles, ambiguous }))
}
