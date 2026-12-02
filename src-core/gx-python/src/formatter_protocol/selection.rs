//! Independent offset/order products, retained only across one source invocation.
use crate::protocol::{required, value};
use matplotlib_gx_core::solve::axis::{formatter_offset as offset, formatter_order as order};
use pyo3::{prelude::*, types::PyDict};

enum Product {
    Offset(offset::Candidate),
    Order(order::Visible),
    ObjectOrder(Vec<Py<PyAny>>, [f64; 2]),
}
#[pyclass(frozen, module = "matplotlib_gx._native")]
struct SelectionProduct {
    product: Product,
}

pub(super) fn query<'py>(d: &Bound<'py, PyDict>, stage: &str) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(d.py());
    out.set_item("diagnostics", Vec::<(String, u8, u8)>::new())?;
    match stage {
        "offset_candidate" | "offset_visible_candidate" => {
            let source = required(d, "locations")?;
            let mut object_sign = None;
            let locations: Vec<f64> = if super::objects::is_object(&source)? {
                let minimum = super::objects::reduce(&source, false)?;
                let maximum = super::objects::reduce(&source, true)?;
                match (minimum, maximum) {
                    (Some(minimum), Some(maximum)) => {
                        if minimum.eq(&maximum)? || (minimum.le(0)? && maximum.ge(0)?) {
                            vec![]
                        } else {
                            let first = minimum.extract()?;
                            let second = maximum.extract()?;
                            // math.copysign converts the original minimum again.
                            object_sign = Some(1_f64.copysign(minimum.extract()?));
                            vec![first, second]
                        }
                    }
                    _ => vec![],
                }
            } else {
                source.extract()?
            };
            let mut result = if stage == "offset_visible_candidate" {
                offset::candidate_visible(&locations)
            } else {
                offset::candidate(&locations, required(d, "view")?.extract()?)
            };
            if let (Some(sign), Some(offset::Candidate::Magnitude { sign: selected, .. })) =
                (object_sign, result.candidate.as_mut())
            {
                *selected = sign;
            }
            out.set_item(
                "diagnostics",
                result
                    .diagnostics
                    .iter()
                    .map(|e| (e.operation, e.flags.bits(), e.ignored_flags.bits()))
                    .collect::<Vec<_>>(),
            )?;
            if let Some(candidate) = result.candidate {
                out.set_item("zero", matches!(candidate, offset::Candidate::Zero))?;
                out.set_item(
                    "product",
                    Py::new(
                        d.py(),
                        SelectionProduct {
                            product: Product::Offset(candidate),
                        },
                    )?,
                )?;
            } else {
                out.set_item(
                    "error",
                    pyo3::exceptions::PyOverflowError::new_err(
                        "offset search exhausted floating precision",
                    )
                    .value(d.py()),
                )?;
            }
        }
        "offset_finish" => {
            let input = required(d, "product")?;
            let product: PyRef<'_, SelectionProduct> = input.extract()?;
            let Product::Offset(candidate) = product.product else {
                return Err(value("expected offset candidate"));
            };
            let result = offset::finish(candidate, required(d, "threshold")?.extract()?);
            out.set_item(
                "diagnostics",
                result
                    .diagnostics
                    .iter()
                    .map(|e| (e.operation, e.flags.bits(), e.ignored_flags.bits()))
                    .collect::<Vec<_>>(),
            )?;
            out.set_item("offset", result.value)?;
            out.set_item("numpy_scalar", result.numpy_scalar)?;
        }
        "order_visible" | "order_selected" => {
            let input = required(d, "locations")?;
            let kind: String = input.getattr("dtype")?.getattr("kind")?.extract()?;
            let view = required(d, "view")?.extract()?;
            if kind == "O" {
                let absolute = super::objects::absolute(&input)?;
                out.set_item("empty", absolute.is_empty())?;
                out.set_item(
                    "product",
                    Py::new(
                        d.py(),
                        SelectionProduct {
                            product: Product::ObjectOrder(absolute, view),
                        },
                    )?,
                )?;
                return Ok(out);
            }
            let visible = if kind == "i" || kind == "u" {
                let bits: u32 = input
                    .getattr("dtype")?
                    .getattr("itemsize")?
                    .extract::<u32>()?
                    * 8;
                let precision =
                    matplotlib_gx_core::solve::range::margin_integer::IntegerPrecision::new(
                        bits,
                        kind == "i",
                    )
                    .ok_or_else(|| value("invalid integer storage width"))?;
                if stage == "order_selected" {
                    order::selected_integer(&input.extract::<Vec<i128>>()?, view, precision)
                } else {
                    order::visible_integer(&input.extract::<Vec<i128>>()?, view, precision)
                }
            } else {
                if stage == "order_selected" {
                    order::selected(&input.extract::<Vec<f64>>()?, view)
                } else {
                    order::visible(&input.extract::<Vec<f64>>()?, view)
                }
            };
            out.set_item("empty", visible.maximum.is_none())?;
            out.set_item(
                "product",
                Py::new(
                    d.py(),
                    SelectionProduct {
                        product: Product::Order(visible),
                    },
                )?,
            )?;
        }
        "order_magnitude" => {
            let precision = match required(d, "view_dtype")?.extract::<String>()?.as_str() {
                "float16" => matplotlib_gx_core::numeric::Precision::F16,
                "float32" => matplotlib_gx_core::numeric::Precision::F32,
                _ => matplotlib_gx_core::numeric::Precision::F64,
            };
            let input = required(d, "product")?;
            let product: PyRef<'_, SelectionProduct> = input.extract()?;
            let has_offset = required(d, "offset")?.is_truthy()?;
            let visible = match &product.product {
                Product::Order(visible) => *visible,
                Product::ObjectOrder(absolute, view) => {
                    let maximum = if absolute.is_empty() {
                        None
                    } else if has_offset {
                        Some(0.0)
                    } else {
                        let maximum = super::objects::reduce_values(
                            absolute.iter().map(|v| Ok(v.bind(d.py()).clone())),
                            true,
                        )?
                        .ok_or_else(|| value("empty object reduction"))?;
                        Some(if maximum.eq(0)? {
                            0.0
                        } else {
                            maximum.extract()?
                        })
                    };
                    order::Visible {
                        maximum,
                        view: *view,
                    }
                }
                _ => return Err(value("expected visible location product")),
            };
            return super::output(
                d.py(),
                order::magnitude(
                    visible,
                    has_offset,
                    required(d, "numpy_view")?.extract()?,
                    precision,
                ),
                |out, exponent| out.set_item("order", exponent),
            );
        }
        _ => return Err(value("unknown scalar selection stage")),
    }
    Ok(out)
}
