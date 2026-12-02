//! Rust-owned image payloads; no GPU is initialized by this session.
use matplotlib_gx_core::render::primitives::image::{
    ImageData, ImageHandle, ImageScene, ImageStyle, InterpMode, LutSpec, Origin,
};
use numpy::{
    IntoPyArray, PyReadonlyArray2, PyReadonlyArray3, PyUntypedArray, PyUntypedArrayMethods,
};
use pyo3::{
    exceptions::{PyKeyError, PyMemoryError, PyRuntimeError, PyTypeError, PyValueError},
    prelude::*,
    types::PyDict,
};
use std::{collections::HashMap, sync::Arc};
pyo3::create_exception!(matplotlib_gx._native, ImageProfileError, PyValueError);

fn err(e: impl std::fmt::Display) -> PyErr {
    PyValueError::new_err(e.to_string())
}
fn overflow() -> PyErr {
    err("image accounting overflow")
}
fn required<'py>(d: &Bound<'py, PyDict>, key: &str) -> PyResult<Bound<'py, PyAny>> {
    d.get_item(key)?
        .ok_or_else(|| err(format!("missing image {key}")))
}
#[derive(Clone, Copy)]
struct Entry {
    handle: ImageHandle,
    revision: u64,
    bytes: usize,
}
#[pyclass(module = "matplotlib_gx._native")]
pub(crate) struct ImageSession {
    pub(crate) scene: ImageScene,
    pub(crate) owner: Arc<()>,
    entries: HashMap<u64, Entry>,
    next_id: u64,
    closed: bool,
    max_images: Option<usize>,
    max_bytes: Option<usize>,
    live_bytes: usize,
    accepted_data_bytes: u64,
}
#[pymethods]
impl ImageSession {
    #[new]
    #[pyo3(signature=(max_images=None,max_bytes=None))]
    fn new(max_images: Option<usize>, max_bytes: Option<usize>) -> Self {
        Self {
            scene: ImageScene::new(),
            owner: Arc::new(()),
            entries: HashMap::new(),
            next_id: 1,
            closed: false,
            max_images,
            max_bytes,
            live_bytes: 0,
            accepted_data_bytes: 0,
        }
    }
    fn create_image(
        &mut self,
        data: &Bound<'_, PyAny>,
        config: &Bound<'_, PyDict>,
    ) -> PyResult<u64> {
        self.require_open()?;
        if self.max_images.is_some_and(|n| self.entries.len() >= n) {
            return Err(err("image count budget exceeded"));
        }
        let next = self.next_id.checked_add(1).ok_or_else(overflow)?;
        let style = parse_style(config)?;
        let (dims, payload, accepted) = copy_data(data, |bytes| self.check_budget(0, bytes))?;
        let bytes = storage_bytes(dims)?;
        let total = self
            .accepted_data_bytes
            .checked_add(accepted)
            .ok_or_else(overflow)?;
        self.entries
            .try_reserve(1)
            .map_err(|_| PyMemoryError::new_err("image map allocation failed"))?;
        let handle = self.scene.insert(dims, payload, style).map_err(err)?;
        let id = self.next_id;
        self.entries.insert(
            id,
            Entry {
                handle,
                revision: 0,
                bytes,
            },
        );
        self.next_id = next;
        self.live_bytes = self.live_bytes.checked_add(bytes).ok_or_else(overflow)?;
        self.accepted_data_bytes = total;
        Ok(id)
    }
    fn set_data<'py>(
        &mut self,
        py: Python<'py>,
        image_id: u64,
        expected_revision: u64,
        data: &Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let entry = self.checked(image_id, expected_revision)?;
        let revision = entry.revision.checked_add(1).ok_or_else(overflow)?;
        let (dims, payload, accepted) =
            copy_data(data, |bytes| self.check_budget(entry.bytes, bytes))?;
        let bytes = storage_bytes(dims)?;
        let total = self
            .accepted_data_bytes
            .checked_add(accepted)
            .ok_or_else(overflow)?;
        self.scene
            .set_data(entry.handle, dims, payload)
            .map_err(err)?;
        self.entries.insert(
            image_id,
            Entry {
                revision,
                bytes,
                ..entry
            },
        );
        self.live_bytes = self.live_bytes - entry.bytes + bytes;
        self.accepted_data_bytes = total;
        self.info(py, image_id)
    }
    fn set_style<'py>(
        &mut self,
        py: Python<'py>,
        image_id: u64,
        expected_revision: u64,
        config: &Bound<'py, PyDict>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let entry = self.checked(image_id, expected_revision)?;
        let style = parse_style(config)?;
        if self.scene.style(entry.handle).map_err(err)? != &style {
            let revision = entry.revision.checked_add(1).ok_or_else(overflow)?;
            self.scene.set_style(entry.handle, style).map_err(err)?;
            self.entries.insert(image_id, Entry { revision, ..entry });
        }
        self.info(py, image_id)
    }
    fn info<'py>(&self, py: Python<'py>, image_id: u64) -> PyResult<Bound<'py, PyDict>> {
        let entry = self.entry(image_id)?;
        let result = PyDict::new(py);
        result.set_item("id", image_id)?;
        result.set_item("revision", entry.revision)?;
        result.set_item("dims", self.scene.dims(entry.handle).map_err(err)?)?;
        result.set_item(
            "data_revision",
            self.scene.data_revision(entry.handle).map_err(err)?,
        )?;
        result.set_item("storage_bytes", entry.bytes)?;
        Ok(result)
    }
    fn snapshot<'py>(&self, py: Python<'py>, image_id: u64) -> PyResult<Bound<'py, PyAny>> {
        let entry = self.entry(image_id)?;
        let (rows, cols) = self.scene.dims(entry.handle).map_err(err)?;
        match self.scene.data(entry.handle).map_err(err)? {
            ImageData::Scalar(v) => Ok(numpy::ndarray::Array2::from_shape_vec(
                (rows as usize, cols as usize),
                v.clone(),
            )
            .map_err(err)?
            .into_pyarray(py)
            .into_any()),
            ImageData::Rgba8(v) => Ok(numpy::ndarray::Array3::from_shape_vec(
                (rows as usize, cols as usize, 4),
                v.clone(),
            )
            .map_err(err)?
            .into_pyarray(py)
            .into_any()),
        }
    }
    fn remove_image(&mut self, image_id: u64) -> PyResult<bool> {
        self.require_open()?;
        let Some(entry) = self.entries.get(&image_id).copied() else {
            return Ok(false);
        };
        self.scene.remove(entry.handle).map_err(err)?;
        self.entries.remove(&image_id);
        self.live_bytes -= entry.bytes;
        Ok(true)
    }
    fn close(&mut self) {
        if !self.closed {
            self.closed = true;
            self.entries.clear();
            self.scene = ImageScene::new();
            self.live_bytes = 0;
        }
    }
    fn stats<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let d = PyDict::new(py);
        d.set_item("closed", self.closed)?;
        d.set_item("live_images", self.entries.len())?;
        d.set_item("live_bytes", self.live_bytes)?;
        d.set_item("accepted_data_bytes", self.accepted_data_bytes)?;
        Ok(d)
    }
}
impl ImageSession {
    pub(crate) fn require_open(&self) -> PyResult<()> {
        if self.closed {
            Err(PyRuntimeError::new_err("image session closed"))
        } else {
            Ok(())
        }
    }
    pub(crate) fn handle(&self, id: u64) -> PyResult<ImageHandle> {
        Ok(self.entry(id)?.handle)
    }
    fn entry(&self, id: u64) -> PyResult<Entry> {
        self.require_open()?;
        self.entries
            .get(&id)
            .copied()
            .ok_or_else(|| PyKeyError::new_err(id))
    }
    fn checked(&self, id: u64, revision: u64) -> PyResult<Entry> {
        let e = self.entry(id)?;
        if e.revision != revision {
            return Err(err("image revision conflict"));
        }
        Ok(e)
    }
    fn check_budget(&self, old: usize, new: usize) -> PyResult<()> {
        let live = self
            .live_bytes
            .checked_sub(old)
            .and_then(|v| v.checked_add(new))
            .ok_or_else(overflow)?;
        if self.max_bytes.is_some_and(|max| live > max) {
            return Err(err("image byte budget exceeded"));
        }
        Ok(())
    }
}
fn storage_bytes(dims: (u32, u32)) -> PyResult<usize> {
    (dims.0 as usize)
        .checked_mul(dims.1 as usize)
        .and_then(|n| n.checked_mul(4))
        .ok_or_else(overflow)
}
fn copy_data(
    data: &Bound<'_, PyAny>,
    budget: impl FnOnce(usize) -> PyResult<()>,
) -> PyResult<((u32, u32), ImageData, u64)> {
    let declared_rgb;
    let data = if let Ok(declaration) = data.cast::<PyDict>() {
        let mask = required(declaration, "mask")?;
        if let Some(raw) = declaration.get_item("scalar")? {
            let array = raw.cast::<PyUntypedArray>()?;
            let shape = array.shape();
            if shape.len() != 2 {
                return Err(err("scalar image requires two dimensions"));
            }
            let dims = (
                u32::try_from(shape[0]).map_err(err)?,
                u32::try_from(shape[1]).map_err(err)?,
            );
            let bytes = storage_bytes(dims)?;
            if bytes == 0 {
                return Err(err("empty image"));
            }
            budget(bytes)?;
            let values = crate::color_mapping::image_scalars(&raw, &mask)
                .map_err(|error| ImageProfileError::new_err(error.to_string()))?;
            return Ok((dims, ImageData::Scalar(values), bytes as u64));
        }
        if crate::color_mapping::has_mask(&mask)? {
            return Err(ImageProfileError::new_err(
                "GX RGB/RGBA image profile excludes masked channels",
            ));
        }
        declared_rgb = required(declaration, "rgb")?;
        &declared_rgb
    } else {
        data
    };
    if data.hasattr("mask")? {
        return Err(PyTypeError::new_err(
            "private image ABI requires an unmasked ndarray",
        ));
    }
    if let Ok(array) = data.extract::<PyReadonlyArray2<'_, f32>>() {
        let shape = array.shape();
        let dims = (
            u32::try_from(shape[0]).map_err(err)?,
            u32::try_from(shape[1]).map_err(err)?,
        );
        let bytes = storage_bytes(dims)?;
        if bytes == 0 {
            return Err(err("empty image"));
        }
        budget(bytes)?;
        let mut out = Vec::new();
        out.try_reserve_exact(bytes / 4)
            .map_err(|_| PyMemoryError::new_err("image allocation failed"))?;
        for &v in array.as_array().iter() {
            if v.is_infinite() {
                return Err(err("image scalar must be finite or a NaN mask sentinel"));
            }
            out.push(v);
        }
        return Ok((
            dims,
            ImageData::Scalar(out),
            u64::try_from(bytes).map_err(err)?,
        ));
    }
    if let Ok(array) = data.extract::<PyReadonlyArray3<'_, u8>>() {
        let shape = array.shape();
        let channels = shape[2];
        if channels != 3 && channels != 4 {
            return Err(err("image requires RGB/RGBA"));
        }
        let dims = (
            u32::try_from(shape[0]).map_err(err)?,
            u32::try_from(shape[1]).map_err(err)?,
        );
        let bytes = storage_bytes(dims)?;
        if bytes == 0 {
            return Err(err("empty image"));
        }
        budget(bytes)?;
        let mut out = Vec::new();
        out.try_reserve_exact(bytes)
            .map_err(|_| PyMemoryError::new_err("image allocation failed"))?;
        let a = array.as_array();
        for row in a.outer_iter() {
            for pixel in row.outer_iter() {
                let alpha = if channels == 4 { pixel[3] } else { 255 };
                for c in 0..3 {
                    out.push(premultiply(pixel[c], alpha));
                }
                out.push(alpha);
            }
        }
        let accepted = (bytes / 4).checked_mul(channels).ok_or_else(overflow)?;
        return Ok((
            dims,
            ImageData::Rgba8(out),
            u64::try_from(accepted).map_err(err)?,
        ));
    }
    Err(PyTypeError::new_err(
        "image requires native-endian float32(H,W) or uint8(H,W,3/4) ndarray",
    ))
}
fn premultiply(v: u8, a: u8) -> u8 {
    ((u16::from(v) * u16::from(a) + 127) / 255) as u8
}
fn parse_style(config: &Bound<'_, PyDict>) -> PyResult<ImageStyle> {
    let origin: String = required(config, "origin")?.extract()?;
    let origin = match origin.as_str() {
        "upper" => Origin::Upper,
        "lower" => Origin::Lower,
        _ => return Err(err("invalid image origin")),
    };
    let (vmin, vmax, clip): (f64, f64, bool) = required(config, "norm")?.extract()?;
    if !vmin.is_finite()
        || !vmax.is_finite()
        || vmin > vmax
        || !(vmin as f32).is_finite()
        || !(vmax as f32).is_finite()
        || (vmax > vmin
            && (!(vmax - vmin).is_finite()
                || !((vmax - vmin) as f32).is_finite()
                || !(1. / (vmax - vmin) as f32).is_finite()
                || (vmax - vmin) as f32 == 0.))
    {
        return Err(err(
            "image norm must have ordered finite f32-representable bounds/range",
        ));
    }
    let object = required(config, "lut")?;
    let rows: Vec<[u8; 4]> = if let Ok(array) = object.extract::<PyReadonlyArray2<'_, f64>>() {
        let array = array.as_array();
        if array.ncols() != 4 {
            return Err(err("image LUT requires four channels"));
        }
        let shared = matplotlib_gx_core::color::ColorLut::new(
            array
                .rows()
                .into_iter()
                .map(|r| [r[0], r[1], r[2], r[3]])
                .collect(),
        )
        .map_err(err)?;
        shared
            .rows()
            .iter()
            .map(|r| r.map(|v| (v * 255.) as u8))
            .collect()
    } else {
        let array = object.extract::<PyReadonlyArray2<'_, u8>>()?;
        let array = array.as_array();
        if array.ncols() != 4 {
            return Err(err("image LUT requires four channels"));
        }
        array
            .rows()
            .into_iter()
            .map(|r| [r[0], r[1], r[2], r[3]])
            .collect()
    };
    if !(5..=4099).contains(&rows.len()) {
        return Err(err("image LUT requires (N+3,4), N=2..4096"));
    }
    let mut bytes = Vec::with_capacity(rows.len() * 4);
    for row in &rows {
        for &channel in &row[..3] {
            bytes.push(premultiply(channel, row[3]));
        }
        bytes.push(row[3]);
    }
    let lut = LutSpec::from_packed((rows.len() - 3) as u32, bytes)
        .ok_or_else(|| err("invalid image LUT"))?;
    Ok(ImageStyle {
        vmin,
        vmax,
        clip,
        interp: InterpMode::Nearest,
        origin,
        lut,
    })
}
