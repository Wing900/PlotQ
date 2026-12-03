//! Owned 3D input preparation, independent of rendering and host objects.
use crate::numeric::broadcast;

/// Recoverable geometry input failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Invalid shape or component count.
    Shape,
    /// A selected coordinate is nonfinite.
    NonFinite,
    /// XYZ component lengths differ.
    Length,
    /// A polygon has fewer than three vertices or noncontiguous valid padding.
    Perimeter,
    /// The invalid-vertex declaration cannot broadcast to the polygon shape.
    MaskShape,
    /// Vertex/index sizes exceed the supported representation.
    Capacity,
    /// Flattened vertex references exceed the unsigned 32-bit index range.
    IndexCapacity,
}
/// Classify a raw coordinate without quieting a signaling NaN.
pub fn finite_coordinate(value: f64) -> bool {
    value.to_bits() & 0x7fff_ffff_ffff_ffff < 0x7ff0_0000_0000_0000
}
/// Interleave validated column iterators into one owned allocation. Validation
/// and host callbacks finish before these synchronous borrowed iterators begin.
pub fn coordinates<X, Y, Z>(x: X, y: Y, z: Z) -> Result<Vec<[f64; 3]>, Error>
where
    X: ExactSizeIterator<Item = f64>,
    Y: ExactSizeIterator<Item = f64>,
    Z: ExactSizeIterator<Item = f64>,
{
    let count = x.len();
    if y.len() != count || z.len() != count {
        return Err(Error::Length);
    }
    let mut output = Vec::new();
    output
        .try_reserve_exact(count)
        .map_err(|_| Error::Capacity)?;
    output.extend(x.zip(y).zip(z).map(|((x, y), z)| [x, y, z]));
    Ok(output)
}
/// Prepared exact perimeter vertices and fan triangle indices.
pub struct Surface {
    /// Flattened polygon coordinates; invalid padding is zeroed.
    pub vertices: Vec<[f64; 3]>,
    /// Triangle indices into the flattened perimeter allocation.
    pub indices: Vec<u32>,
}
/// Prepare the exact perimeters already selected by plot_surface. No resampling
/// or projection occurs. Validate finite selected coordinates before perimeter
/// shape, preserving the source adapter's error priority.
pub fn surface(
    faces: Vec<[f64; 3]>,
    shape: [usize; 2],
    invalid: &[bool],
    mask_shape: &[usize],
) -> Result<Surface, Error> {
    let [rows, width] = shape;
    let total = rows.checked_mul(width).ok_or(Error::Capacity)?;
    if faces.len() != total
        || mask_shape.iter().try_fold(1usize, |a, b| a.checked_mul(*b)) != Some(invalid.len())
    {
        return Err(Error::Shape);
    }
    if broadcast::shape(mask_shape, &shape).as_deref() != Some(shape.as_slice()) {
        return Err(Error::MaskShape);
    }
    let masked = |i| invalid[broadcast::source_index(mask_shape, &shape, i)];
    if faces
        .iter()
        .enumerate()
        .any(|(i, p)| !masked(i) && p.iter().any(|&v| !finite_coordinate(v)))
    {
        return Err(Error::NonFinite);
    }
    let mut counts = Vec::new();
    counts
        .try_reserve_exact(rows)
        .map_err(|_| Error::Capacity)?;
    for row in 0..rows {
        let mut count = 0usize;
        let mut padding = false;
        for column in 0..width {
            if masked(row * width + column) {
                padding = true;
            } else {
                if padding {
                    return Err(Error::Perimeter);
                }
                count += 1;
            }
        }
        if count < 3 {
            return Err(Error::Perimeter);
        }
        counts.push(count);
    }
    if total > u32::MAX as usize {
        return Err(Error::IndexCapacity);
    }
    let mut vertices = faces;
    for (i, point) in vertices.iter_mut().enumerate() {
        if masked(i) {
            *point = [0.; 3];
        }
    }
    let triangle_indices = counts
        .iter()
        .try_fold(0usize, |n, count| {
            n.checked_add((count - 2).checked_mul(3)?)
        })
        .ok_or(Error::Capacity)?;
    let mut indices = Vec::new();
    indices
        .try_reserve_exact(triangle_indices)
        .map_err(|_| Error::Capacity)?;
    for (row, count) in counts.into_iter().enumerate() {
        let first = (row * width) as u32;
        for step in 1..count - 1 {
            indices.extend_from_slice(&[first, first + step as u32, first + step as u32 + 1]);
        }
    }
    Ok(Surface { vertices, indices })
}
/// Source numeric array equality; signed zeros compare equal.
pub fn same_points(left: &[[f64; 3]], right: &[[f64; 3]]) -> bool {
    left == right
}

#[cfg(test)]
mod tests {
    use super::*;
    #[allow(clippy::type_complexity)]
    struct SurfaceCase {
        faces: &'static [[f64; 3]],
        shape: [usize; 2],
        invalid: &'static [bool],
        mask_shape: &'static [usize],
        expected: Result<(&'static [[f64; 3]], &'static [u32]), Error>,
    }
    #[test]
    fn independent_python_perimeters_match_bits_indices_and_error_priority() {
        const REFERENCES: &[SurfaceCase] = include!("scene3d_reference.rs");
        for (index, case) in REFERENCES.iter().enumerate() {
            let actual = surface(
                case.faces.to_vec(),
                case.shape,
                case.invalid,
                case.mask_shape,
            );
            match (&case.expected, actual) {
                (Ok((vertices, indices)), Ok(actual)) => {
                    assert_eq!(actual.indices, *indices, "case {index}");
                    assert_eq!(
                        actual
                            .vertices
                            .iter()
                            .map(|p| p.map(f64::to_bits))
                            .collect::<Vec<_>>(),
                        vertices
                            .iter()
                            .map(|p| p.map(f64::to_bits))
                            .collect::<Vec<_>>(),
                        "case {index}"
                    );
                }
                (Err(expected), Err(actual)) => assert_eq!(*expected, actual, "case {index}"),
                (expected, actual) => panic!(
                    "case {index}: expected success {} but got success {}",
                    expected.is_ok(),
                    actual.is_ok()
                ),
            }
        }
    }
    #[test]
    fn invalid_coordinate_declarations_and_numeric_reuse_rules() {
        assert!(!finite_coordinate(f64::NAN));
        assert!(matches!(
            coordinates([1.].into_iter(), [1.].into_iter(), [].into_iter()),
            Err(Error::Length)
        ));
        assert!(same_points(&[[0., -0., 0.]], &[[-0., 0., -0.]]));
        assert!(!same_points(&[[f64::NAN, 0., 0.]], &[[f64::NAN, 0., 0.]]));
        assert!(matches!(
            surface(vec![], [usize::MAX, 2], &[], &[0]),
            Err(Error::Capacity)
        ));
    }
}
