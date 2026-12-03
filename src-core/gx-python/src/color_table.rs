//! CPU colormap initialization and explicit NumPy query boundary.
mod bivariate;
mod bivariate_stages;
mod affine;
mod difference;
mod builder;
mod composition;
mod lookup;
mod lut_stages;
mod lut_objects;
mod masked;
mod masked_stages;
mod numeric;
mod rgb;
use matplotlib_gx_core::color::{
    ColorLut, Precision,
    table::{self, Channel, Extremes},
};
use numpy::{IntoPyArray, PyArray1, PyArray2, PyReadonlyArray2, PyReadonlyArrayDyn};
use pyo3::{
    exceptions::PyValueError,
    prelude::*,
    types::{PyDict, PyList},
};
use std::sync::Arc;

fn error(value: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(value.to_string())
}

fn extremes(spec: &Bound<'_, PyDict>) -> PyResult<Extremes> {
    let read = |key: &str| -> PyResult<Option<[f64; 4]>> {
        spec.get_item(key)?
            .map(|value| value.extract())
            .transpose()
            .map(Option::flatten)
    };
    Ok(Extremes {
        bad: read("bad")?,
        under: read("under")?,
        over: read("over")?,
    })
}

fn rows(array: PyReadonlyArray2<'_, f64>) -> PyResult<Vec<[f64; 4]>> {
    let array = array.as_array();
    if array.ncols() != 4 {
        return Err(error("colormap requires four-channel rows"));
    }
    Ok(array
        .rows()
        .into_iter()
        .map(|row| [row[0], row[1], row[2], row[3]])
        .collect())
}

fn channel_declaration(channel: &Bound<'_, PyDict>) -> PyResult<Channel> {
    let samples: bool = channel
        .get_item("samples")?
        .ok_or_else(|| error("missing channel samples flag"))?
        .extract()?;
    let values = channel
        .get_item("values")?
        .ok_or_else(|| error("missing channel values"))?;
    if samples {
        let array = values.extract::<PyReadonlyArrayDyn<'_, f64>>()?;
        Ok(Channel::Samples(array.as_array().iter().copied().collect()))
    } else {
        let array = values.extract::<PyReadonlyArray2<'_, f64>>()?;
        let array = array.as_array();
        if array.ncols() != 3 {
            return Err(error("segment rows require x, y0 and y1"));
        }
        let precision = channel
            .get_item("precision")?
            .map(|v| v.extract::<String>())
            .transpose()?
            .unwrap_or_else(|| "f64".into());
        let precision = match precision.as_str() {
            "f16" => Precision::F16,
            "f32" => Precision::F32,
            "f64" => Precision::F64,
            _ => return Err(error("invalid segment precision")),
        };
        Ok(Channel::Segments {
            points: array
                .rows()
                .into_iter()
                .map(|row| [row[0], row[1], row[2]])
                .collect(),
            precision,
        })
    }
}

#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct ColorTable {
    pub(crate) lut: Arc<ColorLut>,
    query: Option<Py<PyArray2<f64>>>,
    byte_query: Option<Py<PyArray2<u8>>>,
}

impl ColorTable {
    fn new(lut: ColorLut) -> Self {
        Self {
            lut: Arc::new(lut),
            query: None,
            byte_query: None,
        }
    }
}

#[pymethods]
impl ColorTable {
    #[staticmethod]
    fn lut_values<'py>(value: &Bound<'py, PyAny>) -> PyResult<Bound<'py,PyAny>> { lut_objects::declaration(value) }
    #[staticmethod]
    fn lut_objects(value: &Bound<'_,PyAny>) -> PyResult<lut_objects::ObjectLut> {lut_objects::convert(value)}
    #[staticmethod]
    fn lut_positions(py: Python<'_>, count: usize) -> PyResult<lut_stages::LutArray> { lut_stages::positions(py, count) }
    #[staticmethod]
    fn masked_values(py: Python<'_>, value: &Bound<'_, PyAny>) -> PyResult<masked_stages::MaskedStage> {
        masked_stages::values(py, value)
    }
    #[staticmethod]
    fn masked_scalar(value: f64) -> masked_stages::MaskedStage {
        masked_stages::scalar(value)
    }

    #[staticmethod]
    fn inverse_difference<'py>(
        py: Python<'py>,
        high: &Bound<'py, PyAny>,
        low: &Bound<'py, PyAny>,
    ) -> PyResult<masked::ScalarResult<'py>> {
        masked::difference(py, high, low)
    }
    #[staticmethod]
    fn inverse_multiply(
        data: &Bound<'_, PyAny>,
        rhs: &Bound<'_, PyAny>,
    ) -> PyResult<masked::MaskedAffine> {
        masked::multiply(data, rhs)
    }
    #[staticmethod]
    fn affine_values(value: &Bound<'_, PyAny>) -> PyResult<affine::AffineArray> {
        affine::prepare(value)
    }
    #[staticmethod]
    fn rgb_alpha(value: &Bound<'_, PyAny>, mode: &str) -> PyResult<rgb::RgbAlpha> {
        rgb::alpha(value, mode)
    }
    #[staticmethod]
    fn rgb_prepare<'py>(
        py: Python<'py>,
        data: &Bound<'py, PyAny>,
        mask: &Bound<'py, PyAny>,
        masked_array: bool,
        nomask: bool,
    ) -> PyResult<rgb::RgbPipeline> {
        rgb::prepare(py, data, mask, masked_array, nomask)
    }

    #[staticmethod]
    fn coordinates(value: &Bound<'_, PyAny>) -> PyResult<lookup::LookupCoordinates> {
        lookup::coordinates(value)
    }
    #[staticmethod]
    fn values(value: &Bound<'_, PyAny>) -> PyResult<lookup::ColorValues> {
        lookup::values(value)
    }

    #[staticmethod]
    fn bivariate_image<'py>(
        py: Python<'py>,
        value: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        bivariate::image(py, value)
    }
    #[staticmethod]
    fn bivariate_segmented<'py>(
        py: Python<'py>,
        value: &Bound<'py, PyAny>,
        count: usize,
    ) -> PyResult<Bound<'py, PyAny>> {
        bivariate::segmented(py, value, count)
    }
    #[staticmethod]
    fn bivariate_clip<'py>(
        py: Python<'py>,
        first: &Bound<'py, PyAny>,
        second: &Bound<'py, PyAny>,
        shape: &str,
        bins: [usize; 2],
    ) -> PyResult<(Bound<'py, PyAny>, Bound<'py, PyAny>)> {
        bivariate::clip(py, first, second, shape, bins)
    }
    #[staticmethod]
    fn bivariate_axis(value: &Bound<'_, PyAny>) -> bivariate_stages::BivariateAxis {
        bivariate_stages::axis(value)
    }
    #[staticmethod]
    fn bivariate_indices(
        py: Python<'_>,
        first: &Bound<'_, PyAny>,
        second: &Bound<'_, PyAny>,
        bins: [usize; 2],
    ) -> PyResult<bivariate_stages::BivariateIndices> {
        bivariate_stages::indices(py, first, second, bins)
    }
    #[staticmethod]
    fn bivariate_map<'py>(
        py: Python<'py>,
        lut: &Bound<'py, PyAny>,
        values: &Bound<'py, PyAny>,
        bad: [f64; 4],
        outside: [f64; 4],
    ) -> PyResult<bivariate::BivariateMapping> {
        bivariate::map(py, lut, values, bad, outside)
    }

    #[staticmethod]
    fn composition(
        rgba: &Bound<'_, PyAny>,
        bad: &Bound<'_, PyAny>,
    ) -> composition::ColorComposition {
        composition::ColorComposition::new(rgba, bad)
    }

    #[staticmethod]
    fn update_extremes(
        mut array: numpy::PyReadwriteArray2<'_, f64>,
        sentinels: &Bound<'_, PyDict>,
    ) -> PyResult<()> {
        let mut array = array.as_array_mut();
        if array.ncols() != 4 || array.nrows() < 3 {
            return Err(error("colormap requires RGBA rows and sentinels"));
        }
        let count = array.nrows() - 3;
        let mut rows: Vec<[f64; 4]> = array
            .rows()
            .into_iter()
            .map(|r| [r[0], r[1], r[2], r[3]])
            .collect();
        table::update_extremes(&mut rows, extremes(sentinels)?).map_err(error)?;
        for i in count..count + 3 {
            for j in 0..4 {
                array[[i, j]] = rows[i][j];
            }
        }
        Ok(())
    }

    #[staticmethod]
    #[pyo3(signature = (count, colors, sentinels=None))]
    fn listed(
        count: usize,
        colors: PyReadonlyArray2<'_, f64>,
        sentinels: Option<&Bound<'_, PyDict>>,
    ) -> PyResult<Self> {
        Ok(Self::new(
            table::listed_declaration(count, &rows(colors)?, sentinels.map(extremes).transpose()?)
                .map_err(error)?,
        ))
    }

    #[staticmethod]
    fn segmented_builder(count: isize, gamma: f64) -> PyResult<builder::ColorTableBuilder> {
        builder::ColorTableBuilder::new(count, gamma)
    }

    #[staticmethod]
    fn segmented(
        count: usize,
        gamma: f64,
        channels: &Bound<'_, PyList>,
        sentinels: &Bound<'_, PyDict>,
    ) -> PyResult<Self> {
        let channels: Vec<Channel> = channels
            .iter()
            .map(|channel| channel_declaration(channel.cast::<PyDict>()?))
            .collect::<PyResult<_>>()?;
        let channels: [Channel; 4] = channels
            .try_into()
            .map_err(|_| error("colormap requires four channels"))?;
        Ok(Self::new(
            table::segmented(count, gamma, &channels, extremes(sentinels)?).map_err(error)?,
        ))
    }

    #[staticmethod]
    fn positions(py: Python<'_>, count: usize, gamma: f64) -> PyResult<Bound<'_, PyArray1<f64>>> {
        Ok(table::sample_positions(count, gamma)
            .map_err(error)?
            .into_pyarray(py))
    }

    #[staticmethod]
    fn from_rows(array: PyReadonlyArray2<'_, f64>) -> PyResult<Self> {
        Ok(Self::new(ColorLut::new(rows(array)?).map_err(error)?))
    }

    fn query_rgba<'py>(&mut self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<f64>>> {
        if self.query.is_none() {
            let rows: Vec<Vec<f64>> = self.lut.rows().iter().map(|row| row.to_vec()).collect();
            self.query = Some(PyArray2::from_vec2(py, &rows)?.unbind());
        }
        Ok(self
            .query
            .as_ref()
            .ok_or_else(|| error("missing LUT query"))?
            .bind(py)
            .clone())
    }

    fn query_bytes<'py>(&mut self, py: Python<'py>) -> PyResult<Bound<'py, PyArray2<u8>>> {
        if self.byte_query.is_none() {
            let rows: Vec<Vec<u8>> = self
                .lut
                .rows()
                .iter()
                .map(|row| {
                    row.iter()
                        .map(|v| matplotlib_gx_core::color::typed::byte_cast(v * 255.))
                        .collect()
                })
                .collect();
            self.byte_query = Some(PyArray2::from_vec2(py, &rows)?.unbind());
        }
        Ok(self
            .byte_query
            .as_ref()
            .ok_or_else(|| error("missing LUT byte query"))?
            .bind(py)
            .clone())
    }
}
