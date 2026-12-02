//! Typed bivariate lookup-table construction.
use crate::color::{
    Precision,
    typed::{Buffer, Scalar, Storage, TypedError},
};

fn allocate(count: usize) -> Result<Vec<Scalar>, TypedError> {
    let mut values = Vec::new();
    values
        .try_reserve_exact(count)
        .map_err(|_| TypedError::Capacity)?;
    Ok(values)
}

/// Copy an RGB(A) declaration, converting only uint8 to normalized binary32.
pub fn from_image(source: &Buffer) -> Result<Buffer, TypedError> {
    if source.shape.len() != 3 || !matches!(source.shape[2], 3 | 4) {
        return Err(TypedError::Shape);
    }
    let pixels = source.shape[0]
        .checked_mul(source.shape[1])
        .ok_or(TypedError::Capacity)?;
    let channels = source.shape[2];
    if pixels.checked_mul(channels) != Some(source.values.len()) {
        return Err(TypedError::Shape);
    }
    let mut values = allocate(pixels.checked_mul(4).ok_or(TypedError::Capacity)?)?;
    let bytes = source.storage == Storage::Unsigned(8);
    let storage = if bytes {
        Storage::Float(Precision::F32)
    } else {
        source.storage
    };
    for pixel in source.values.chunks_exact(channels) {
        values.extend(pixel.iter().map(|&v| {
            if bytes {
                Scalar::Float(Precision::F32.round(v.float() / 255.))
            } else {
                v
            }
        }));
        if channels == 3 {
            values.push(storage.cast(Scalar::Integer(1)));
        }
    }
    Ok(Buffer {
        storage,
        shape: vec![source.shape[0], source.shape[1], 4],
        values,
    })
}

fn coordinate(index: usize, count: usize, stop: usize) -> f64 {
    if count < 2 {
        0.
    } else if index + 1 == count {
        stop as f64
    } else {
        index as f64 * (stop as f64 / (count - 1) as f64)
    }
}

/// Bilinear interpolation with the same ordered four-corner arithmetic stages.
pub fn segmented(patch: &Buffer, count: usize) -> Result<Buffer, TypedError> {
    if patch.shape.len() != 3 || patch.shape[2] != 3 {
        return Err(TypedError::Shape);
    }
    let (rows, cols) = (patch.shape[0], patch.shape[1]);
    if rows.checked_mul(cols).and_then(|n| n.checked_mul(3)) != Some(patch.values.len())
        || (count != 0 && (rows == 0 || cols == 0))
    {
        return Err(TypedError::Shape);
    }
    let mut values = allocate(
        count
            .checked_mul(count)
            .and_then(|n| n.checked_mul(4))
            .ok_or(TypedError::Capacity)?,
    )?;
    for row in 0..count {
        let r = coordinate(row, count, rows - 1);
        let left = r as usize;
        let right = (left + 1).min(rows - 1);
        let rf = r - left as f64;
        for col in 0..count {
            let c = coordinate(col, count, cols - 1);
            let top = c as usize;
            let bottom = (top + 1).min(cols - 1);
            let cf = c - top as f64;
            for channel in 0..3 {
                let at = |r: usize, c: usize| patch.values[(r * cols + c) * 3 + channel].float();
                let value = at(left, top) * (1. - rf) * (1. - cf)
                    + at(right, top) * rf * (1. - cf)
                    + at(left, bottom) * (1. - rf) * cf
                    + at(right, bottom) * rf * cf;
                values.push(Scalar::Float(value));
            }
            values.push(Scalar::Float(1.));
        }
    }
    Ok(Buffer {
        storage: Storage::Float(Precision::F64),
        shape: vec![count, count, 4],
        values,
    })
}
