//! Audited CPython string storage boundary; buffers never outlive their owners.
#![allow(unsafe_code)]
use pyo3::{
    exceptions::{PyMemoryError, PyOverflowError, PyValueError},
    prelude::*,
    types::{PyString, PyStringMethods, string::PyStringData},
};

pub(crate) fn code_points(text: &Bound<'_, PyString>) -> PyResult<Vec<u32>> {
    let mut output = Vec::new();
    output
        .try_reserve_exact(text.code_point_len()?)
        .map_err(|_| PyMemoryError::new_err("cannot reserve Unicode transport"))?;
    // SAFETY: the Bound keeps this immutable string alive and this function
    // retains interpreter attachment. No Python callback or GIL release occurs
    // while the borrowed data is copied; the returned vector owns every unit.
    match unsafe { text.data()? } {
        PyStringData::Ucs1(data) => output.extend(data.iter().copied().map(u32::from)),
        PyStringData::Ucs2(data) => output.extend(data.iter().copied().map(u32::from)),
        PyStringData::Ucs4(data) => output.extend_from_slice(data),
    }
    Ok(output)
}

pub(crate) fn from_code_points<'py>(
    py: Python<'py>,
    text: &[u32],
) -> PyResult<Bound<'py, PyString>> {
    if text.iter().any(|&v| v > 0x10ffff) {
        return Err(PyValueError::new_err("Unicode code point exceeds U+10FFFF"));
    }
    let length = isize::try_from(text.len())
        .map_err(|_| PyOverflowError::new_err("Unicode transport length exceeds Py_ssize_t"))?;
    // SAFETY: text is a live initialized slice of native-endian u32, exactly
    // the 4BYTE_KIND representation. All units are valid Python code points;
    // surrogates are legal str storage. CPython copies exactly length units and
    // retains no pointer. A null result is converted to the active Python error.
    let value = unsafe {
        Bound::<PyAny>::from_owned_ptr_or_err(
            py,
            pyo3::ffi::PyUnicode_FromKindAndData(
                pyo3::ffi::PyUnicode_4BYTE_KIND as std::ffi::c_int,
                text.as_ptr().cast(),
                length,
            ),
        )?
    };
    Ok(value.cast_into::<PyString>()?)
}
