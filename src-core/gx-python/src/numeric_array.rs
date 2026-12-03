//! Shared ndarray storage transport; real and complex entrypoints stay explicit.
#[path = "numeric_array/complex.rs"]
mod complex;
mod shapes;
pub(crate) use shapes::{broadcast_error, concatenate_ranks};
pub(crate) use complex::{ComplexScalar, visit_complex};
use matplotlib_gx_core::numeric::{Float16, Precision};
use numpy::{PyReadonlyArrayDyn, PyUntypedArray, PyUntypedArrayMethods};
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyBytes, PyBytesMethods},
};

/// A typed source value; promotion is an explicit consumer operation.
#[derive(Clone, Copy)]
pub(crate) enum Scalar {
    Half(Float16),
    Single(f32),
    Double(f64),
    Integer(i128),
}
impl Scalar {
    /// Promote storage while preserving NaN signaling/payload bits for diagnostics.
    /// Finite values use ordinary exact widening; no arithmetic touches a NaN.
    pub(crate) fn float_preserving_nan(self) -> f64 {
        self.arithmetic_float()
    }
    /// Legacy numeric consumers explicitly request promotion after transport.
    pub(crate) fn float(self) -> f64 {
        match self {
            Self::Half(v) => v.to_f64(),
            Self::Single(v) => f64::from(v),
            Self::Double(v) => v,
            Self::Integer(v) => v as f64,
        }
    }
    /// Exact widening retains signaling bits until the requested arithmetic op.
    pub(crate) fn arithmetic_float(self) -> f64 {
        use matplotlib_gx_core::numeric::float_storage;
        match self {
            Self::Half(v) => f64::from_bits(float_storage::widen_half(v.to_bits())),
            Self::Single(v) => f64::from_bits(float_storage::widen_single(v.to_bits())),
            Self::Double(v) => v,
            Self::Integer(v) => v as f64,
        }
    }
    pub(crate) fn integer(self) -> PyResult<i128> {
        match self {
            Self::Integer(v) => Ok(v),
            _ => Err(PyValueError::new_err(
                "floating ndarray cannot use integer arithmetic",
            )),
        }
    }
}
/// Storage metadata, independent of semantic array ownership or arithmetic.
pub(crate) struct Declaration {
    pub(crate) shape: Vec<usize>,
    pub(crate) kind: char,
    pub(crate) bytes: usize,
}
impl Declaration {
    pub(crate) fn precision(&self) -> Option<Precision> {
        match (self.kind, self.bytes) {
            ('f', 2) => Some(Precision::F16),
            ('f', 4) => Some(Precision::F32),
            ('f', 8) => Some(Precision::F64),
            _ => None,
        }
    }
}
/// Stream logical C-order entries from borrowed typed ndarray storage.
/// No Python arithmetic, per-element bridge calls, or floating conversion occurs.
pub(crate) fn visit(
    data: &Bound<'_, PyAny>,
    mut apply: impl FnMut(Scalar) -> PyResult<()>,
) -> PyResult<Declaration> {
    macro_rules! typed {
        ($ty:ty,$kind:expr,$convert:expr) => {
            if let Ok(array) = data.extract::<PyReadonlyArrayDyn<'_, $ty>>() {
                if !array.is_aligned() {
                    return visit_endian(data, apply);
                }
                let shape = array.shape().to_vec();
                for &entry in array.as_array().iter() {
                    apply(($convert)(entry))?;
                }
                return Ok(Declaration {
                    shape,
                    kind: $kind,
                    bytes: size_of::<$ty>(),
                });
            }
        };
    }
    typed!(Float16, 'f', Scalar::Half);
    typed!(f32, 'f', Scalar::Single);
    typed!(f64, 'f', Scalar::Double);
    typed!(i8, 'i', |v: i8| Scalar::Integer(i128::from(v)));
    typed!(u8, 'u', |v: u8| Scalar::Integer(i128::from(v)));
    typed!(i16, 'i', |v: i16| Scalar::Integer(i128::from(v)));
    typed!(u16, 'u', |v: u16| Scalar::Integer(i128::from(v)));
    typed!(i32, 'i', |v: i32| Scalar::Integer(i128::from(v)));
    typed!(u32, 'u', |v: u32| Scalar::Integer(i128::from(v)));
    typed!(i64, 'i', |v: i64| Scalar::Integer(i128::from(v)));
    typed!(u64, 'u', |v: u64| Scalar::Integer(i128::from(v)));
    typed!(bool, 'b', |v: bool| Scalar::Integer(i128::from(v)));
    visit_endian(data, apply)
}
fn visit_endian(
    data: &Bound<'_, PyAny>,
    mut apply: impl FnMut(Scalar) -> PyResult<()>,
) -> PyResult<Declaration> {
    let array = data.cast::<PyUntypedArray>()?;
    let dtype = array.dtype();
    let order: String = dtype.getattr("byteorder")?.extract()?;
    let kind: String = dtype.getattr("kind")?.extract()?;
    let width: usize = dtype.getattr("itemsize")?.extract()?;
    if !matches!(order.as_str(), ">" | "<" | "=")
        || !matches!(width, 1 | 2 | 4 | 8)
        || !matches!(kind.as_str(), "f" | "i" | "u")
        || (kind == "f" && width == 1)
    {
        return Err(PyValueError::new_err("unsupported real ndarray dtype"));
    }
    // The builtin serializer exposes storage only; custom tobytes overrides and
    // NumPy casts are not involved in endian transport.
    let bytes = serialized_storage(data)?;
    let storage = bytes.cast::<PyBytes>()?.as_bytes();
    if storage.len() / width != array.len() || storage.len() % width != 0 {
        return Err(PyValueError::new_err("invalid ndarray storage length"));
    }
    for chunk in storage.chunks_exact(width) {
        let scalar = storage_component(chunk, &order, &kind);
        apply(scalar)?;
    }
    Ok(Declaration {
        shape: array.shape().to_vec(),
        kind: if kind == "f" {
            'f'
        } else if kind == "i" {
            'i'
        } else {
            'u'
        },
        bytes: width,
    })
}

pub(crate) fn serialized_storage<'py>(data: &Bound<'py, PyAny>) -> PyResult<Bound<'py, PyAny>> {
    data.py()
        .import("numpy")?
        .getattr("ndarray")?
        .getattr("tobytes")?
        .call1((data,))
}

fn storage_component(chunk: &[u8], order: &str, kind: &str) -> Scalar {
    let width = chunk.len();
    let mut raw = [0_u8; 8];
    let bits = if order == ">" || (order == "=" && cfg!(target_endian = "big")) {
        raw[8 - width..].copy_from_slice(chunk);
        u64::from_be_bytes(raw)
    } else {
        raw[..width].copy_from_slice(chunk);
        u64::from_le_bytes(raw)
    };
    match kind {
        "i" => {
            let shift = 64 - width * 8;
            Scalar::Integer(i128::from(((bits as i64) << shift) >> shift))
        }
        "u" => Scalar::Integer(i128::from(bits)),
        _ => match width {
            2 => Scalar::Half(Float16::from_bits(bits as u16)),
            4 => Scalar::Single(f32::from_bits(bits as u32)),
            _ => Scalar::Double(f64::from_bits(bits)),
        },
    }
}
