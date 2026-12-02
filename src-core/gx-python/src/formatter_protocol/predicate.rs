//! One-bound casts and comparisons publish before the next live-array read.
#[path = "gather.rs"]
mod gather;
use crate::protocol::{required, value};
use matplotlib_gx_core::{numeric::Precision, solve::axis::formatter_predicate as predicate};
use predicate::selection::{Mask, select};
use pyo3::{prelude::*, types::PyDict};

#[derive(Clone)]
enum Product {
    Bound(predicate::FloatBound),
    Mask(Mask),
}
#[pyclass(frozen, module = "matplotlib_gx._native")]
struct PredicateProduct {
    product: Product,
}
fn product(out: &Bound<'_, PyDict>, value: Product) -> PyResult<()> {
    out.set_item(
        "product",
        Py::new(out.py(), PredicateProduct { product: value })?,
    )
}

pub(super) fn query<'py>(d: &Bound<'py, PyDict>, stage: &str) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(d.py());
    out.set_item("diagnostics", Vec::<(String, u8, u8)>::new())?;
    match stage {
        "predicate_object" => {
            let locations = required(d, "locations")?;
            let shape = locations.getattr("shape")?.extract()?;
            product(
                &out,
                Product::Mask(
                    Mask::new(
                        super::objects::compare(
                            &locations,
                            &required(d, "bound")?,
                            required(d, "lower")?.extract()?,
                        )?,
                        shape,
                    )
                    .map_err(gather::error)?,
                ),
            )?;
        }
        "predicate_view" => {
            let view: [f64; 2] = required(d, "view")?.extract()?;
            out.set_item("indices", if view[1] < view[0] { [1, 0] } else { [0, 1] })?;
        }
        "predicate_cast" => {
            let precision = match required(d, "dtype")?.extract::<String>()?.as_str() {
                "float16" => Precision::F16,
                "float32" => Precision::F32,
                "float64" => Precision::F64,
                _ => return Err(value("expected floating comparison dtype")),
            };
            return super::output(
                d.py(),
                predicate::float_bound(
                    required(d, "bound")?.extract()?,
                    precision,
                    required(d, "weak")?.extract()?,
                ),
                |out, bound| product(out, Product::Bound(bound)),
            );
        }
        "predicate_compare" => {
            let input = required(d, "product")?;
            let input: PyRef<'_, PredicateProduct> = input.extract()?;
            let Product::Bound(bound) = input.product else {
                return Err(value("expected predicate bound"));
            };
            let mut locations = Vec::new();
            let declaration = crate::numeric_array::visit(&required(d, "locations")?, |entry| {
                locations.push(entry.arithmetic_float());
                Ok(())
            })?;
            product(
                &out,
                Product::Mask(
                    Mask::new(
                        predicate::compare_float(
                            &locations,
                            bound,
                            required(d, "lower")?.extract()?,
                        ),
                        declaration.shape,
                    )
                    .map_err(gather::error)?,
                ),
            )?;
        }
        "predicate_integer" => {
            let mut locations = Vec::new();
            let declaration = crate::numeric_array::visit(&required(d, "locations")?, |entry| {
                locations.push(entry.integer()?);
                Ok(())
            })?;
            let bound = required(d, "bound")?;
            let lower: bool = required(d, "lower")?.extract()?;
            let mask = match bound.extract::<i128>() {
                Ok(bound) => predicate::compare_integer(&locations, bound, lower),
                Err(error) if error.is_instance_of::<pyo3::exceptions::PyOverflowError>(d.py()) => {
                    // Source integer arrays are at most 64 bits. A Python integer
                    // outside i128 determines every comparison without wrapping.
                    let negative = bound.lt(0)?;
                    vec![if lower { negative } else { !negative }; locations.len()]
                }
                Err(error) => return Err(error),
            };
            product(
                &out,
                Product::Mask(Mask::new(mask, declaration.shape).map_err(gather::error)?),
            )?;
        }
        "predicate_select" => {
            let left = required(d, "left")?;
            let right = required(d, "right")?;
            let left: PyRef<'_, PredicateProduct> = left.extract()?;
            let right: PyRef<'_, PredicateProduct> = right.extract()?;
            let (Product::Mask(left), Product::Mask(right)) = (&left.product, &right.product)
            else {
                return Err(value("expected comparison masks"));
            };
            let locations = required(d, "locations")?;
            let shape: Vec<usize> = locations.getattr("shape")?.extract()?;
            let selection = select(left, right, &shape).map_err(gather::error)?;
            out.set_item("locations", gather::selected(&locations, selection)?)?;
        }
        _ => return Err(value("unknown predicate stage")),
    }
    Ok(out)
}
