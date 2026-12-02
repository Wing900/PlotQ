//! Shape-only C-order broadcasting, independent of array storage and arithmetic.

/// Resolve two trailing-axis shapes, including zero-size dimensions.
pub fn shape(left: &[usize], right: &[usize]) -> Option<Vec<usize>> {
    let mut shape = Vec::with_capacity(left.len().max(right.len()));
    let mut a = left.iter().rev().copied();
    let mut b = right.iter().rev().copied();
    for _ in 0..left.len().max(right.len()) {
        let a = a.next().unwrap_or(1);
        let b = b.next().unwrap_or(1);
        shape.push(if a == b || b == 1 {
            a
        } else if a == 1 {
            b
        } else {
            return None;
        });
    }
    shape.reverse();
    Some(shape)
}
/// Map a valid output flat index to an input flat index for previously resolved shapes.
/// Callers do not request indices from zero-size result arrays.
pub fn source_index(input: &[usize], output: &[usize], mut index: usize) -> usize {
    let mut source = 0;
    let mut stride = 1;
    let mut input = input.iter().rev();
    for dimension in output.iter().rev() {
        let coordinate = index % dimension;
        index /= dimension;
        if let Some(&size) = input.next() {
            if size != 1 {
                source += coordinate * stride;
            }
            stride *= size;
        }
    }
    source
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn trailing_axes_and_zero_extent() {
        assert_eq!(shape(&[2, 1], &[1, 3]), Some(vec![2, 3]));
        assert_eq!(shape(&[2, 0], &[1]), Some(vec![2, 0]));
        assert_eq!(shape(&[0], &[2]), None);
        assert_eq!(shape(&[], &[3]), Some(vec![3]));
        assert_eq!(
            (0..6)
                .map(|i| source_index(&[2, 1], &[2, 3], i))
                .collect::<Vec<_>>(),
            [0, 0, 0, 1, 1, 1]
        );
        assert_eq!(
            (0..6)
                .map(|i| source_index(&[1, 3], &[2, 3], i))
                .collect::<Vec<_>>(),
            [0, 1, 2, 0, 1, 2]
        );
    }
}
