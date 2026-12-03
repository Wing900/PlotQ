//! Logit selection products with source publication points and no label rendering.
use crate::protocol::{required, value};
use matplotlib_gx_core::{
    numeric::Precision,
    solve::axis::{
        logit_numeric as numeric,
        logit_selection::{self as selection, Key},
    },
};
use pyo3::{
    exceptions::{PyAttributeError, PyIndexError},
    prelude::*,
    types::PyDict,
};

enum Product {
    Keys(Vec<Key>),
    ComplexKeys(Vec<matplotlib_gx_core::solve::axis::logit_complex::Key>),
    ObjectKeys(Vec<super::object_logit::Key>),
    Sorted(Vec<usize>),
}
#[pyclass(frozen, module = "matplotlib_gx._native")]
struct LogitProduct {
    product: Product,
}
fn write(out: &Bound<'_, PyDict>, product: Product) -> PyResult<()> {
    out.set_item("product", Py::new(out.py(), LogitProduct { product })?)
}
fn precision(input: &Bound<'_, PyAny>) -> PyResult<(Precision, bool)> {
    let dtype = match input.getattr("dtype") {
        Ok(dtype) => dtype,
        Err(error) if error.is_instance_of::<PyAttributeError>(input.py()) => {
            return Ok((Precision::F64, false));
        }
        Err(error) => return Err(error),
    };
    let name: String = dtype.getattr("name")?.extract()?;
    Ok((
        match name.as_str() {
            "float16" => Precision::F16,
            "float32" => Precision::F32,
            _ => Precision::F64,
        },
        true,
    ))
}

pub(super) fn query<'py>(d: &Bound<'py, PyDict>, stage: &str) -> PyResult<Bound<'py, PyDict>> {
    match stage {
        "logit_spacing" => {
            let source = required(d, "locations")?;
            if source
                .getattr("dtype")?
                .getattr("kind")?
                .extract::<String>()?
                == "c"
            {
                let mut values = Vec::new();
                let declaration = crate::numeric_array::visit_complex(&source, |entry| {
                    values.push(matplotlib_gx_core::numeric::complex::Value {
                        real: entry.real.arithmetic_float(),
                        imaginary: entry.imaginary.arithmetic_float(),
                    });
                    Ok(())
                })?;
                let precision = if declaration.bytes == 8 {
                    Precision::F32
                } else {
                    Precision::F64
                };
                let result =
                    matplotlib_gx_core::solve::axis::logit_complex::spacing(&values, precision)
                        .map_err(|e| pyo3::exceptions::PyRuntimeError::new_err(e.to_string()))?;
                let out = PyDict::new(d.py());
                out.set_item(
                    "diagnostics",
                    result
                        .diagnostics
                        .iter()
                        .map(|e| (e.operation, e.flags.bits(), e.ignored_flags.bits()))
                        .collect::<Vec<_>>(),
                )?;
                write(&out, Product::ComplexKeys(result.keys))?;
                return Ok(out);
            }
            if super::objects::is_object(&source)? {
                let keys = super::object_logit::spacing(&source)?;
                let out = PyDict::new(d.py());
                out.set_item("diagnostics", Vec::<(String, u8, u8)>::new())?;
                write(&out, Product::ObjectKeys(keys))?;
                return Ok(out);
            }
            let (precision, _) = precision(&source)?;
            let mut locations = Vec::new();
            crate::numeric_array::visit(&source, |value| {
                locations.push(value.float_preserving_nan());
                Ok(())
            })?;
            super::output(
                d.py(),
                numeric::spacing(&locations, precision),
                |out, keys| write(out, Product::Keys(keys)),
            )
        }
        "logit_sort" => {
            let source = required(d, "product")?;
            let source: PyRef<'_, LogitProduct> = source.extract()?;
            if let Product::ComplexKeys(keys) = &source.product {
                let result = matplotlib_gx_core::solve::axis::logit_complex::sorted(
                    keys,
                    required(d, "count")?.extract()?,
                )
                .map_err(|error| match error {
                    matplotlib_gx_core::solve::axis::logit_complex::SortError::Index => {
                        PyIndexError::new_err(format!(
                            "index {} is out of bounds for axis 0 with size {}",
                            keys.len(),
                            keys.len()
                        ))
                    }
                    matplotlib_gx_core::solve::axis::logit_complex::SortError::Environment(
                        error,
                    ) => pyo3::exceptions::PyRuntimeError::new_err(format!(
                        "numeric environment: {error:?}"
                    )),
                })?;
                let out = PyDict::new(d.py());
                out.set_item(
                    "diagnostics",
                    result
                        .diagnostics
                        .iter()
                        .map(|e| (e.operation, e.flags.bits(), e.ignored_flags.bits()))
                        .collect::<Vec<_>>(),
                )?;
                write(&out, Product::Sorted(result.indices))?;
                return Ok(out);
            }
            if let Product::ObjectKeys(keys) = &source.product {
                let indices =
                    super::object_logit::sort(keys, required(d, "count")?.extract()?, d.py())?;
                let out = PyDict::new(d.py());
                out.set_item("diagnostics", Vec::<(String, u8, u8)>::new())?;
                write(&out, Product::Sorted(indices))?;
                return Ok(out);
            }
            let Product::Keys(keys) = &source.product else {
                return Err(value("expected Logit spacing keys"));
            };
            let sorted =
                selection::select(keys, required(d, "count")?.extract()?, 0).map_err(|_| {
                    PyIndexError::new_err(format!(
                        "index {} is out of bounds for axis 0 with size {}",
                        keys.len(),
                        keys.len()
                    ))
                })?;
            let out = PyDict::new(d.py());
            out.set_item("diagnostics", Vec::<(String, u8, u8)>::new())?;
            write(&out, Product::Sorted(sorted))?;
            Ok(out)
        }
        "logit_tail" => {
            let source = required(d, "product")?;
            let source: PyRef<'_, LogitProduct> = source.extract()?;
            let Product::Sorted(indices) = &source.product else {
                return Err(value("expected sorted Logit indices"));
            };
            let number: i128 = required(d, "number")?.extract()?;
            let start = if number >= 0 {
                (indices.len() as i128 - number).max(0) as usize
            } else {
                number.unsigned_abs().min(indices.len() as u128) as usize
            };
            let start = if number == 0 { 0 } else { start };
            let out = PyDict::new(d.py());
            out.set_item("diagnostics", Vec::<(String, u8, u8)>::new())?;
            out.set_item("indices", indices[start..].to_vec())?;
            Ok(out)
        }
        _ => Err(value("unknown Logit selection stage")),
    }
}
