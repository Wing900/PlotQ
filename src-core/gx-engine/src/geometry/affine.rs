//! Device-independent two-dimensional affine point evaluation.
use matplotlib_gx_numeric_runtime::{RuntimeError, scoped_kernel};
use std::collections::TryReserveError;

/// Matrix rotation arithmetic, independent of host storage and callbacks.
pub mod rotation;

/// The two active rows of a homogeneous affine matrix, in row-major order.
#[derive(Clone, Copy, Debug)]
pub struct Affine2 {
    /// X coefficients and translation: `[a, c, e]`.
    pub x: [f64; 3],
    /// Y coefficients and translation: `[b, d, f]`.
    pub y: [f64; 3],
}
impl Affine2 {
    /// Identity declaration; evaluation still follows the ordinary arithmetic.
    pub const IDENTITY: Self = Self {
        x: [1., 0., 0.],
        y: [0., 1., 0.],
    };

    /// Preserve source multiply/add order; do not contract into an FMA.
    pub fn point(self, [x, y]: [f64; 2]) -> [f64; 2] {
        [
            (self.x[0] * x + self.x[1] * y) + self.x[2],
            (self.y[0] * x + self.y[1] * y) + self.y[2],
        ]
    }
}

/// A failed allocation or unavailable floating environment scope.
#[derive(Debug)]
pub enum Error {
    /// Output capacity could not be reserved.
    Allocation(TryReserveError),
    /// The numeric runtime could not protect the caller's environment.
    Runtime(RuntimeError),
}

/// Transform borrowed points into a fresh owned output without an input copy.
/// No Python callbacks run while input storage is borrowed by this kernel.
pub fn points(
    affine: Affine2,
    points: impl ExactSizeIterator<Item = [f64; 2]>,
) -> Result<Vec<[f64; 2]>, Error> {
    let mut result = Vec::new();
    result
        .try_reserve_exact(points.len())
        .map_err(Error::Allocation)?;
    scoped_kernel::run(|| {
        result.extend(points.map(|point| affine.point(point)));
        result
    })
    .map(|(result, _status)| result)
    .map_err(Error::Runtime)
}
