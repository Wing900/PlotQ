//! Operation-sized RGB/RGBA conversion over copied numerical declarations.
use super::{RgbColors, RgbEncoding};
use crate::color::{
    ColorError, Precision, Sample,
    typed::{Buffer, Scalar, Storage, TypedError},
};
use crate::numeric::diagnostics::{self, BinaryOperation, ErrorFlags, OperationEvent};
fn event(operation: &'static str, flags: ErrorFlags, ignored_flags: ErrorFlags) -> OperationEvent {
    OperationEvent {
        operation,
        flags,
        ignored_flags,
    }
}

/// Native state between explicit image-color source operations.
pub struct RgbStages {
    /// Current straight-alpha values and masks.
    pub colors: RgbColors,
    channels: usize,
    encoding: RgbEncoding,
    masked_array: bool,
    copied_nan: bool,
    shape: Vec<usize>,
    multiply_snapshot: Option<RgbColors>,
}
impl RgbStages {
    /// Copy input channels before alpha-assignment callbacks, retaining their masks.
    pub fn new(
        samples: &[Sample],
        channels: usize,
        encoding: RgbEncoding,
        masked_array: bool,
        shape: Vec<usize>,
    ) -> Result<Self, ColorError> {
        if !matches!(channels, 3 | 4) || !samples.len().is_multiple_of(channels) {
            return Err(ColorError::RgbShape);
        }
        let count = samples.len() / channels;
        if shape.iter().try_fold(1usize, |a, b| a.checked_mul(*b)) != Some(count) {
            return Err(ColorError::RgbShape);
        }
        let precision = match encoding {
            RgbEncoding::Bytes if channels == 4 && masked_array => Precision::F64,
            RgbEncoding::Bytes => Precision::F32,
            RgbEncoding::Float(p) => p,
        };
        let mut values = Vec::new();
        let mut masks = Vec::new();
        values
            .try_reserve_exact(count)
            .map_err(|_| ColorError::Capacity)?;
        masks
            .try_reserve_exact(count)
            .map_err(|_| ColorError::Capacity)?;
        for pixel in samples.chunks_exact(channels) {
            let mut value = [0.; 4];
            let mut mask = [false; 4];
            for c in 0..channels {
                value[c] = pixel[c].value;
                if channels == 4 {
                    mask[c] = pixel[c].masked;
                }
            }
            values.push(value);
            masks.push(mask);
        }
        Ok(Self {
            colors: RgbColors {
                values,
                masks,
                precision,
            },
            channels,
            encoding,
            masked_array,
            copied_nan: false,
            shape,
            multiply_snapshot: None,
        })
    }
    /// Assign an already declared alpha array using ndarray assignment broadcasting.
    pub fn assign_alpha(&mut self, alpha: &Buffer) -> Result<OperationEvent, TypedError> {
        if self.channels != 3 {
            return Ok(event("cast", ErrorFlags::NONE, ErrorFlags::NONE));
        }
        let mut source_shape = alpha.shape.as_slice();
        while source_shape.len() > self.shape.len() && source_shape.first() == Some(&1) {
            source_shape = &source_shape[1..];
        }
        if source_shape.len() > self.shape.len() {
            return Err(TypedError::Shape);
        }
        let offset = self.shape.len() - source_shape.len();
        for (i, &dim) in source_shape.iter().enumerate() {
            if dim != 1 && dim != self.shape[offset + i] {
                return Err(TypedError::Shape);
            }
        }
        let storage = match self.encoding {
            RgbEncoding::Bytes => Storage::Unsigned(8),
            RgbEncoding::Float(p) => Storage::Float(p),
        };
        let mut flags = ErrorFlags::NONE;
        if alpha.shape.is_empty()
            && let Some(&value) = alpha.values.first()
        {
            flags = flags.union(storage.cast_flags(value));
        }
        for (i, pixel) in self.colors.values.iter_mut().enumerate() {
            let (mut remaining, mut source_index, mut stride) = (i, 0usize, 1usize);
            for axis in (0..self.shape.len()).rev() {
                let index = remaining % self.shape[axis];
                remaining /= self.shape[axis];
                if axis >= offset {
                    let dim = source_shape[axis - offset];
                    if dim != 1 {
                        source_index += index * stride;
                    }
                    stride *= dim;
                }
            }
            let value = *alpha.values.get(source_index).ok_or(TypedError::Shape)?;
            flags = flags.union(storage.cast_flags(value));
            pixel[3] = storage.cast(value).float();
        }
        Ok(event("cast", flags, ErrorFlags::NONE))
    }
    /// Read current original channels for NaNs after alpha-assignment notifications.
    pub fn clear_nan(&mut self, current: &[Sample]) -> Result<(), ColorError> {
        if current.len() != self.colors.values.len() * self.channels {
            return Err(ColorError::RgbShape);
        }
        if matches!(self.encoding, RgbEncoding::Float(_)) {
            for ((pixel, mask), source) in self
                .colors
                .values
                .iter_mut()
                .zip(&mut self.colors.masks)
                .zip(current.chunks_exact(self.channels))
            {
                if source.iter().any(|v| !v.masked && v.value.is_nan()) {
                    pixel.fill(0.);
                    mask.fill(false);
                    self.copied_nan = true;
                }
            }
        }
        Ok(())
    }
    /// Apply source floating range validation before conversion operations.
    pub fn validate(&self, norm: bool) -> Result<(), ColorError> {
        if !norm || !matches!(self.encoding, RgbEncoding::Float(_)) {
            return Ok(());
        }
        if self.colors.values.is_empty() {
            return Err(ColorError::RgbShape);
        }
        let (mut nan, mut outside) = (false, false);
        for (pixel, mask) in self.colors.values.iter().zip(&self.colors.masks) {
            for c in 0..4 {
                if !mask[c] {
                    nan |= pixel[c].is_nan();
                    outside |= pixel[c] < 0. || pixel[c] > 1.;
                }
            }
        }
        if outside && !nan {
            Err(ColorError::RgbRange)
        } else {
            Ok(())
        }
    }
    /// Multiply all channel data before the separately scheduled masked restoration.
    pub fn multiply_bytes(&mut self) -> OperationEvent {
        if self.masked_array && self.channels == 4 {
            self.multiply_snapshot = Some(self.colors.clone());
        }
        let working = if self.channels == 4 && self.masked_array {
            Precision::F64
        } else {
            self.colors.precision
        };
        let mut flags = ErrorFlags::NONE;
        for pixel in &mut self.colors.values {
            for value in pixel {
                let result = diagnostics::binary(BinaryOperation::Multiply, working, *value, 255.);
                flags = flags.union(result.flags);
                *value = result.value;
            }
        }
        let ignored = if self.channels == 4 && self.masked_array {
            ErrorFlags::DIVIDE.union(ErrorFlags::INVALID)
        } else {
            ErrorFlags::NONE
        };
        event("multiply", flags, ignored)
    }
    /// A masked multiply reads the original array again after its notification.
    pub fn restore_live(&self) -> bool {
        self.channels == 4 && self.masked_array && !self.copied_nan
    }
    /// Finish the masked operation after the callback has returned.
    pub fn restore_multiply(&mut self, current: Option<&[Sample]>) -> Result<(), ColorError> {
        let Some(previous) = self.multiply_snapshot.take() else {
            return Ok(());
        };
        if let Some(current) = current {
            if current.len() != self.colors.values.len() * 4 {
                return Err(ColorError::RgbShape);
            }
            for ((pixel, mask), source) in self
                .colors
                .values
                .iter_mut()
                .zip(&mut self.colors.masks)
                .zip(current.as_chunks::<4>().0)
            {
                for c in 0..4 {
                    mask[c] = source[c].masked;
                    if mask[c] {
                        pixel[c] = source[c].value;
                    }
                }
            }
        } else {
            for (((pixel, mask), before), before_mask) in self
                .colors
                .values
                .iter_mut()
                .zip(&mut self.colors.masks)
                .zip(previous.values)
                .zip(previous.masks)
            {
                *mask = before_mask;
                for c in 0..4 {
                    if mask[c] {
                        pixel[c] = before[c];
                    }
                }
            }
        }
        Ok(())
    }
    /// Cast every channel, including masked data, to the public byte encoding.
    pub fn cast_bytes(&mut self) -> OperationEvent {
        let mut flags = ErrorFlags::NONE;
        for pixel in &mut self.colors.values {
            for value in pixel {
                let scalar = Scalar::Float(*value);
                flags = flags.union(Storage::Unsigned(8).cast_flags(scalar));
                *value = Storage::Unsigned(8).cast(scalar).float();
            }
        }
        event("cast", flags, ErrorFlags::NONE)
    }
    /// Normalize byte input after its exact binary32 cast.
    pub fn normalize_bytes(&mut self) -> OperationEvent {
        let working = self.colors.precision;
        let mut flags = ErrorFlags::NONE;
        for (pixel, mask) in self.colors.values.iter_mut().zip(&self.colors.masks) {
            for (value, &masked) in pixel.iter_mut().zip(mask) {
                let result = diagnostics::binary(BinaryOperation::Divide, working, *value, 255.);
                flags = flags.union(result.flags);
                if !masked {
                    *value = result.value;
                }
            }
        }
        let ignored = if self.channels == 4 && self.masked_array {
            ErrorFlags::DIVIDE.union(ErrorFlags::INVALID)
        } else {
            ErrorFlags::NONE
        };
        event("divide", flags, ignored)
    }
    /// Apply a newly read source mask after all conversion notifications.
    pub fn source_masks(&mut self, mask: &[bool]) -> Result<(), ColorError> {
        if mask.len() != self.colors.values.len() * self.channels {
            return Err(ColorError::RgbShape);
        }
        for ((pixel, output_mask), source) in self
            .colors
            .values
            .iter_mut()
            .zip(&mut self.colors.masks)
            .zip(mask.chunks_exact(self.channels))
        {
            if source.iter().any(|v| *v) {
                pixel[3] = 0.;
                output_mask[3] = false;
            }
        }
        Ok(())
    }
    /// Whether standard Colorizer returns the original input ndarray object.
    pub fn shares_input(&self, bytes: bool) -> bool {
        self.channels == 4
            && (matches!(self.encoding, RgbEncoding::Bytes) == bytes)
            && !self.copied_nan
    }
}
