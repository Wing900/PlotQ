//! Structural masked-array restoration after a numerical source operation.
pub mod stages;
use super::typed::{Buffer, TypedError};

/// Restore masked underlying values after callbacks, using the current left input.
pub fn restore(values: &mut Buffer, source: &Buffer, mask: &[bool]) -> Result<(), TypedError> {
    if mask.len() != values.values.len()
        || (source.values.len() != 1 && source.values.len() != values.values.len())
    {
        return Err(TypedError::Shape);
    }
    for (index, (value, masked)) in values.values.iter_mut().zip(mask).enumerate() {
        if *masked {
            *value = values
                .storage
                .cast(source.values[if source.values.len() == 1 { 0 } else { index }]);
        }
    }
    Ok(())
}
