//! Complex storage transport; callers explicitly retain both components.
use super::*;
use numpy::{Complex32, Complex64};

#[derive(Clone, Copy)]
pub(crate) struct ComplexScalar {
    pub(crate) real: Scalar,
    pub(crate) imaginary: Scalar,
}

pub(crate) fn visit_complex(
    data: &Bound<'_, PyAny>,
    mut apply: impl FnMut(ComplexScalar) -> PyResult<()>,
) -> PyResult<Declaration> {
    macro_rules! typed {
        ($ty:ty,$variant:ident) => {
            if let Ok(array) = data.extract::<PyReadonlyArrayDyn<'_, $ty>>() {
                if array.is_aligned() {
                    let shape = array.shape().to_vec();
                    for entry in array.as_array() {
                        apply(ComplexScalar {
                            real: Scalar::$variant(entry.re),
                            imaginary: Scalar::$variant(entry.im),
                        })?;
                    }
                    return Ok(Declaration {
                        shape,
                        kind: 'c',
                        bytes: size_of::<$ty>(),
                    });
                }
            }
        };
    }
    typed!(Complex32, Single);
    typed!(Complex64, Double);
    let array = data.cast::<PyUntypedArray>()?;
    let dtype = array.dtype();
    let order: String = dtype.getattr("byteorder")?.extract()?;
    let kind: String = dtype.getattr("kind")?.extract()?;
    let width: usize = dtype.getattr("itemsize")?.extract()?;
    if kind != "c" || !matches!(width, 8 | 16) || !matches!(order.as_str(), "<" | ">" | "=") {
        return Err(PyValueError::new_err("unsupported complex ndarray dtype"));
    }
    let bytes = serialized_storage(data)?;
    let storage = bytes.cast::<PyBytes>()?.as_bytes();
    if storage.len() / width != array.len() || storage.len() % width != 0 {
        return Err(PyValueError::new_err("invalid ndarray storage length"));
    }
    for chunk in storage.chunks_exact(width) {
        apply(ComplexScalar {
            real: storage_component(&chunk[..width / 2], &order, "f"),
            imaginary: storage_component(&chunk[width / 2..], &order, "f"),
        })?;
    }
    Ok(Declaration {
        shape: array.shape().to_vec(),
        kind: 'c',
        bytes: width,
    })
}
