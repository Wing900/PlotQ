//! Shape-aware boolean conjunction and native gather indices.
use crate::numeric::broadcast;

/// Source comparison product; dimensions are captured at that operation.
#[derive(Clone)]
pub struct Mask {
    values: Vec<bool>,
    shape: Vec<usize>,
}
/// Checked source selection failure, before any gather publication.
#[derive(Debug)]
pub enum Error {
    /// Product size overflow or inconsistent declaration.
    Declaration,
    /// The requested gather index buffer could not be allocated.
    Allocation,
    /// Source masks cannot broadcast.
    Broadcast(Vec<usize>, Vec<usize>),
    /// Boolean mask consumes more dimensions than the live source contains.
    TooMany {
        /// Number of live source dimensions.
        source: usize,
        /// Number of boolean index dimensions.
        mask: usize,
    },
    /// A nonempty boolean dimension differs from its source dimension.
    Dimension {
        /// First incompatible dimension.
        axis: usize,
        /// Live source extent.
        source: usize,
        /// Boolean product extent.
        mask: usize,
    },
}
fn count(shape: &[usize]) -> Result<usize, Error> {
    shape
        .iter()
        .try_fold(1_usize, |n, &v| n.checked_mul(v).ok_or(Error::Declaration))
}
impl Mask {
    /// Preserve source shape and validate the comparison product's length.
    pub fn new(values: Vec<bool>, shape: Vec<usize>) -> Result<Self, Error> {
        if count(&shape)? != values.len() {
            return Err(Error::Declaration);
        }
        Ok(Self { values, shape })
    }
}
/// Complete logical C-order selection and its result dimensions.
pub struct Selection {
    /// Flat source element indices, including unmasked trailing dimensions.
    pub indices: Vec<usize>,
    /// Output shape of the boolean gather.
    pub shape: Vec<usize>,
}
/// Resolve mask broadcasting before validating the live source's index shape.
pub fn select(left: &Mask, right: &Mask, source: &[usize]) -> Result<Selection, Error> {
    let shape = broadcast::shape(&left.shape, &right.shape)
        .ok_or_else(|| Error::Broadcast(left.shape.clone(), right.shape.clone()))?;
    if shape.len() > source.len() {
        return Err(Error::TooMany {
            source: source.len(),
            mask: shape.len(),
        });
    }
    for (axis, (&mask, &source)) in shape.iter().zip(source).enumerate() {
        if mask != 0 && mask != source {
            return Err(Error::Dimension { axis, source, mask });
        }
    }
    let trailing = count(&source[shape.len()..])?;
    let mut indices = Vec::new();
    let mut selected = 0_usize;
    for index in 0..count(&shape)? {
        if left.values[broadcast::source_index(&left.shape, &shape, index)]
            && right.values[broadcast::source_index(&right.shape, &shape, index)]
        {
            selected = selected.checked_add(1).ok_or(Error::Declaration)?;
            let start = index.checked_mul(trailing).ok_or(Error::Declaration)?;
            let end = start.checked_add(trailing).ok_or(Error::Declaration)?;
            indices
                .try_reserve(trailing)
                .map_err(|_| Error::Allocation)?;
            indices.extend(start..end);
        }
    }
    let mut result_shape = vec![selected];
    result_shape.extend_from_slice(&source[shape.len()..]);
    Ok(Selection {
        indices,
        shape: result_shape,
    })
}
