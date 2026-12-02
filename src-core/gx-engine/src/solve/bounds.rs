//! Directed bounds from transformed corners, preserving source comparison order.

/// Reduce four transformed corners per axis, filling masked coordinates with zero.
/// The original endpoint order determines the returned direction. Comparisons
/// retain a leading NaN exactly as the standard ordered min/max reduction does.
pub fn transformed_corners(
    original: [[f64; 2]; 2],
    transformed: [[f64; 4]; 2],
    masked: [[bool; 4]; 2],
) -> [[f64; 2]; 2] {
    std::array::from_fn(|axis| {
        let values = std::array::from_fn::<_, 4, _>(|i| {
            if masked[axis][i] {
                0.
            } else {
                transformed[axis][i]
            }
        });
        let mut low = values[0];
        let mut high = values[0];
        for value in values.into_iter().skip(1) {
            if value < low {
                low = value;
            }
            if value > high {
                high = value;
            }
        }
        if original[axis][0] > original[axis][1] {
            [high, low]
        } else {
            [low, high]
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn directed_masked_and_ordered_nan_corners() {
        assert_eq!(
            transformed_corners(
                [[3., 1.], [1., 3.]],
                [[2., -1., 4., 3.], [9., 8., 7., 6.]],
                [[false; 4]; 2]
            ),
            [[4., -1.], [6., 9.]]
        );
        assert_eq!(
            transformed_corners(
                [[0., 1.]; 2],
                [[8., 2., 3., 4.]; 2],
                [[true, false, false, false]; 2]
            ),
            [[0., 4.]; 2]
        );
        let output = transformed_corners(
            [[0., 1.]; 2],
            [[f64::NAN, 2., 3., 4.], [2., f64::NAN, 3., 4.]],
            [[false; 4]; 2],
        );
        assert!(output[0].into_iter().all(f64::is_nan));
        assert_eq!(output[1], [2., 4.]);
    }
}
