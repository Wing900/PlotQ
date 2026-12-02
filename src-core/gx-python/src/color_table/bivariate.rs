//! Explicit bivariate ndarray declarations over shared typed CPU kernels.
use super::numeric;
use matplotlib_gx_core::color::{
    bivariate::{
        coordinates::{self, Coordinate, Shape},
        lookup::{self, Mapped},
        table,
    },
    composition,
    typed::{Buffer, Scalar, Storage},
};
use pyo3::{
    exceptions::{PyIndexError, PyNotImplementedError, PyValueError},
    prelude::*,
};

pub(super) fn error(py: Python<'_>, error: lookup::Error) -> PyErr {
    match error {
        lookup::Error::Typed(e) => numeric::error(py, e),
        lookup::Error::Index { axis, index, size } => PyIndexError::new_err(format!(
            "index {index} is out of bounds for axis {axis} with size {size}"
        )),
    }
}
pub(super) fn coordinate<'py>(
    py: Python<'py>,
    data: &Bound<'py, PyAny>,
    mask: &Bound<'py, PyAny>,
) -> PyResult<Coordinate> {
    let data = numeric::read_preserving_nan(data)?;
    let mask = numeric::read(&numeric::broadcast(
        py,
        &numeric::array(py, mask)?,
        &data.shape,
    )?)?
    .values
    .into_iter()
    .map(|v| v.integer() != 0)
    .collect();
    Ok(Coordinate { data, mask })
}
pub(super) fn compatible(py: Python<'_>, first: &Coordinate, second: &Coordinate) -> PyResult<()> {
    if first.data.shape != second.data.shape {
        py.import("numpy")?
            .getattr("broadcast_shapes")?
            .call1((first.data.shape.clone(), second.data.shape.clone()))?;
        return Err(PyIndexError::new_err(
            "boolean index did not match indexed coordinate shape",
        ));
    }
    Ok(())
}
fn mask_query<'py>(py: Python<'py>, value: &Coordinate) -> PyResult<Bound<'py, PyAny>> {
    numeric::query(
        py,
        &Buffer {
            storage: Storage::Bool,
            shape: value.data.shape.clone(),
            values: value
                .mask
                .iter()
                .map(|v| Scalar::Integer(i128::from(*v)))
                .collect(),
        },
    )
}

pub(super) fn image<'py>(
    py: Python<'py>,
    value: &Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let source = numeric::read(value)?;
    let output = table::from_image(&source).map_err(|e| numeric::error(py, e))?;
    let result = numeric::query(py, &output)?;
    if source.storage != Storage::Unsigned(8)
        && !value
            .getattr("dtype")?
            .getattr("isnative")?
            .extract::<bool>()?
    {
        result.call_method1("astype", (value.getattr("dtype")?,))
    } else {
        Ok(result)
    }
}
pub(super) fn segmented<'py>(
    py: Python<'py>,
    patch: &Bound<'py, PyAny>,
    count: usize,
) -> PyResult<Bound<'py, PyAny>> {
    let patch = numeric::read(patch)?;
    numeric::query(
        py,
        &table::segmented(&patch, count).map_err(|e| numeric::error(py, e))?,
    )
}

pub(super) fn clip<'py>(
    py: Python<'py>,
    first: &Bound<'py, PyAny>,
    second: &Bound<'py, PyAny>,
    shape: &str,
    bins: [usize; 2],
) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
    let x = first.getattr("data")?;
    let y = second.getattr("data")?;
    let mut a = coordinate(py, &x, &first.getattr("mask")?)?;
    let mut b = coordinate(py, &y, &second.getattr("mask")?)?;
    let shape = match shape {
        "square" => Shape::Square,
        "ignore" => Shape::Ignore,
        "circle" => Shape::Circle,
        "circleignore" => Shape::CircleIgnore,
        _ => return Err(PyValueError::new_err("invalid bivariate shape")),
    };
    if matches!(shape, Shape::Circle | Shape::CircleIgnore)
        && (!matches!(a.data.storage, Storage::Float(_))
            || !matches!(b.data.storage, Storage::Float(_)))
    {
        return Err(PyNotImplementedError::new_err(
            "Circular bivariate colormaps are only implemented for use with with floats",
        ));
    }
    if matches!(shape, Shape::Circle | Shape::CircleIgnore) {
        compatible(py, &a, &b)?;
    }
    let outcome = coordinates::clip(&mut a, &mut b, shape, bins);
    numeric::write(py, &x, &a.data)?;
    numeric::write(py, &y, &b.data)?;
    outcome.map_err(|e| numeric::error(py, e))?;
    Ok((mask_query(py, &a)?, mask_query(py, &b)?))
}

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct BivariateMapping {
    mapped: Mapped,
}

pub(super) fn map<'py>(
    py: Python<'py>,
    lut: &Bound<'py, PyAny>,
    coordinates: &Bound<'py, PyAny>,
    bad: [f64; 4],
    outside: [f64; 4],
) -> PyResult<BivariateMapping> {
    let first = coordinates.get_item(0)?;
    let second = coordinates.get_item(1)?;
    let first_data = first.getattr("data")?;
    let second_data = second.getattr("data")?;
    let first = coordinate(py, &first_data, &first.getattr("mask")?)?;
    let second = coordinate(py, &second_data, &second.getattr("mask")?)?;
    compatible(py, &first, &second)?;
    let mapped = lookup::map(&numeric::read(lut)?, &first, &second, bad, outside)
        .map_err(|e| error(py, e))?;
    Ok(BivariateMapping { mapped })
}
#[pymethods]
impl BivariateMapping {
    fn bytes(&mut self, py: Python<'_>) -> PyResult<()> {
        self.mapped.colors =
            composition::bytes(&self.mapped.colors).map_err(|e| numeric::error(py, e))?;
        Ok(())
    }
    fn opacity(
        &mut self,
        py: Python<'_>,
        alpha: &Bound<'_, PyAny>,
        bytes: bool,
        bad: [f64; 4],
    ) -> PyResult<()> {
        self.mapped
            .opacity(&numeric::read(alpha)?, bytes, bad == [0.; 4])
            .map_err(|e| numeric::error(py, e))
    }
    fn query<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyAny>> {
        numeric::query(py, &self.mapped.colors)
    }
}
