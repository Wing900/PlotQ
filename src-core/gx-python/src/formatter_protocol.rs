//! Ephemeral formatter phase products; no Figure/session state or cache.
#[path = "formatter_protocol/complex_extension.rs"]
mod complex_extension;
#[path = "formatter_protocol/logit.rs"]
mod logit;
#[path = "formatter_protocol/logit_array.rs"]
mod logit_array;
#[path = "formatter_protocol/logit_checkpoint.rs"]
mod logit_checkpoint;
#[path = "formatter_protocol/logit_complex_scalar.rs"]
mod logit_complex_scalar;
#[path = "formatter_protocol/object_format.rs"]
mod object_format;
#[path = "formatter_protocol/object_logit.rs"]
mod object_logit;
#[path = "formatter_protocol/objects.rs"]
mod objects;
#[path = "formatter_protocol/predicate.rs"]
mod predicate;
#[path = "formatter_protocol/selection.rs"]
mod selection;
use crate::protocol::{required, value};
use matplotlib_gx_core::{
    numeric::Precision,
    solve::axis::formatter_stages::{
        self as stages, Difference, Normalized, ScalarCast, Stage, StageError,
    },
};
use pyo3::{
    exceptions::{PyOverflowError, PyTypeError, PyValueError},
    prelude::*,
    types::PyDict,
};

#[derive(Clone)]
enum Product {
    ScalarCast(ScalarCast),
    Difference(Difference),
    Normalized(Normalized),
}

#[pyclass(frozen, module = "matplotlib_gx._native")]
struct FormatterStageProduct {
    product: Product,
}

fn error(error: StageError) -> PyErr {
    match error {
        StageError::MathDomain => PyValueError::new_err("math domain error"),
        StageError::NanInteger => PyValueError::new_err("cannot convert float NaN to integer"),
        StageError::InfiniteInteger => {
            PyOverflowError::new_err("cannot convert float infinity to integer")
        }
        StageError::PowerOverflow => PyOverflowError::new_err((34, "Result too large")),
        StageError::EmptyMaximum => PyValueError::new_err(
            "zero-size array to reduction operation maximum which has no identity",
        ),
        StageError::IntegerStorage => PyValueError::new_err("invalid integer storage"),
        StageError::Environment(error) => {
            pyo3::exceptions::PyRuntimeError::new_err(error.to_string())
        }
    }
}
fn output<'py, T>(
    py: Python<'py>,
    stage: Stage<T>,
    write: impl FnOnce(&Bound<'py, PyDict>, T) -> PyResult<()>,
) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    out.set_item(
        "diagnostics",
        stage
            .diagnostics
            .iter()
            .map(|e| (e.operation, e.flags.bits(), e.ignored_flags.bits()))
            .collect::<Vec<_>>(),
    )?;
    match stage.result {
        Ok(product) => write(&out, product)?,
        Err(terminal) => out.set_item("error", error(terminal).value(py))?,
    }
    Ok(out)
}
fn write_product(out: &Bound<'_, PyDict>, product: Product) -> PyResult<()> {
    out.set_item(
        "product",
        Py::new(out.py(), FormatterStageProduct { product })?,
    )
}

pub(crate) fn query<'py>(d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let stage: String = required(d, "stage")?.extract()?;
    if stage.starts_with("object_") {
        return object_format::query(d, &stage);
    }
    if stage == "logit_ideal" {
        return logit_checkpoint::query(d);
    }
    if stage.starts_with("logit_") {
        return logit::query(d, &stage);
    }
    if stage.starts_with("predicate_") {
        return predicate::query(d, &stage);
    }
    if stage.starts_with("offset_") || stage.starts_with("order_") {
        return selection::query(d, &stage);
    }
    match stage.as_str() {
        "cast_offset" => {
            let dtype: String = required(d, "dtype")?.extract()?;
            let precision = match dtype.as_str() {
                "float16" => Precision::F16,
                "float32" => Precision::F32,
                "float64" => Precision::F64,
                _ => return Err(value("invalid floating scalar cast dtype")),
            };
            output(
                d.py(),
                stages::cast_offset(required(d, "offset")?.extract()?, precision),
                |out, scalar| write_product(out, Product::ScalarCast(scalar)),
            )
        }
        "subtract_cast" => {
            let input = required(d, "product")?;
            let product: PyRef<'_, FormatterStageProduct> = input.extract()?;
            let Product::ScalarCast(scalar) = product.product else {
                return Err(value("expected scalar cast product"));
            };
            let mut locations = Vec::new();
            crate::numeric_array::visit(&required(d, "locations")?, |entry| {
                locations.push(entry.arithmetic_float());
                Ok(())
            })?;
            output(
                d.py(),
                stages::subtract_cast(&locations, scalar),
                |out, difference| write_product(out, Product::Difference(difference)),
            )
        }
        "subtract" => {
            let dtype: String = required(d, "dtype")?.extract()?;
            if dtype == "bool" {
                return Err(PyTypeError::new_err(
                    "numpy boolean subtract, the `-` operator, is not supported, use the bitwise_xor, the `^` operator, or the logical_xor function instead.",
                ));
            }
            if let Some(bits) = dtype
                .strip_prefix("uint")
                .or_else(|| dtype.strip_prefix("int"))
            {
                let bits: u32 = bits.parse().map_err(|_| value("invalid integer dtype"))?;
                if !matches!(bits, 8 | 16 | 32 | 64) {
                    return Err(value("invalid integer dtype"));
                }
                let signed = dtype.starts_with("int");
                let raw_offset = required(d, "offset")?;
                let bounds_error = || {
                    PyOverflowError::new_err(format!(
                        "Python integer {} out of bounds for {dtype}",
                        raw_offset
                    ))
                };
                let weak: bool = required(d, "weak_offset")?.extract()?;
                let conversion_error = || {
                    PyOverflowError::new_err(if bits == 64 {
                        "int too big to convert"
                    } else {
                        "Python int too large to convert to C long"
                    })
                };
                let offset: i128 = raw_offset.extract().map_err(|_| conversion_error())?;
                if weak {
                    let intermediate_bits = if bits == 64 {
                        64
                    } else {
                        std::os::raw::c_long::BITS
                    };
                    let intermediate_signed = signed || bits < 32 || offset < 0;
                    if !stages::integer_fits(offset, intermediate_bits, intermediate_signed) {
                        return Err(conversion_error());
                    }
                }
                if weak && !stages::integer_fits(offset, bits, signed) {
                    return Err(bounds_error());
                }
                let source = required(d, "locations")?;
                let input_kind: String = source.getattr("dtype")?.getattr("kind")?.extract()?;
                let locations: Vec<i128> = if input_kind == "b" {
                    source
                        .try_iter()?
                        .map(|v| Ok(i128::from(v?.is_truthy()?)))
                        .collect::<PyResult<_>>()?
                } else {
                    source.extract()?
                };
                return output(
                    d.py(),
                    stages::subtract_integers(&locations, offset, bits, signed),
                    |out, v| write_product(out, Product::Difference(v)),
                );
            }
            let locations: Vec<f64> = required(d, "locations")?.extract()?;
            let offset: f64 = required(d, "offset")?.extract()?;
            let precision = match dtype.as_str() {
                "float16" => Precision::F16,
                "float32" => Precision::F32,
                "float64" => Precision::F64,
                _ => {
                    return Err(value("unsupported scalar stage dtype"));
                }
            };
            output(
                d.py(),
                stages::subtract(&locations, offset, precision),
                |out, v| write_product(out, Product::Difference(v)),
            )
        }
        "normalize" => {
            let input = required(d, "product")?;
            let product: PyRef<'_, FormatterStageProduct> = input.extract()?;
            let Product::Difference(difference) = &product.product else {
                return Err(value("expected subtraction product"));
            };
            output(
                d.py(),
                stages::normalize(difference, required(d, "order")?.extract()?),
                |out, v| write_product(out, Product::Normalized(v)),
            )
        }
        "precision" => {
            let input = required(d, "product")?;
            let product: PyRef<'_, FormatterStageProduct> = input.extract()?;
            let Product::Normalized(normalized) = &product.product else {
                return Err(value("expected normalized product"));
            };
            output(
                d.py(),
                stages::precision(normalized, required(d, "trim")?.extract()?),
                |out, digits| {
                    out.set_item("plain", format!("%1.{digits}f"))?;
                    out.set_item("math", format!("$\\mathdefault{{%1.{digits}f}}$"))
                },
            )
        }
        _ => Err(value("unknown scalar format stage")),
    }
}
