//! Resumable fixed selection; warnings can mutate the next source declaration.
use crate::{
    numeric_array,
    protocol::{required, value},
};
use matplotlib_gx_core::{
    numeric::Precision,
    solve::axis::{ComplexAbsoluteMode, fixed_complex_minimum},
};
use pyo3::{
    prelude::*,
    types::{PyDict, PySlice},
};

#[derive(Clone, Copy)]
enum Phase {
    Candidate,
    Best(f64),
    Compare(f64, f64),
}

#[pyclass(unsendable)]
struct Selection {
    locator: Py<PyAny>,
    best: Py<PyAny>,
    candidate: Option<Py<PyAny>>,
    next: usize,
    step: usize,
    fused: bool,
    phase: Phase,
}

fn slice<'py>(
    source: &Bound<'py, PyAny>,
    phase: usize,
    step: usize,
) -> PyResult<Bound<'py, PyAny>> {
    let phase = isize::try_from(phase).map_err(value)?;
    let step = isize::try_from(step).map_err(value)?;
    source.get_item(PySlice::new(source.py(), phase, isize::MAX, step))
}

fn minimum(source: &Bound<'_, PyAny>, fused: bool) -> PyResult<(f64, u8)> {
    let dtype = source.getattr("dtype")?;
    let bytes: usize = dtype.getattr("itemsize")?.extract()?;
    let scalar_dtype = dtype.getattr("char")?.extract::<String>()? == "G";
    let native: bool = dtype.getattr("isnative")?.extract()?;
    let aligned: bool = source.getattr("flags")?.getattr("aligned")?.extract()?;
    let strides: Vec<isize> = source.getattr("strides")?.extract()?;
    let mut locations = Vec::new();
    locations.try_reserve_exact(source.len()?).map_err(|_| {
        pyo3::exceptions::PyMemoryError::new_err("cannot allocate fixed-location declaration")
    })?;
    let declaration = numeric_array::visit_complex(source, |entry| {
        locations.push([
            entry.real.arithmetic_float(),
            entry.imaginary.arithmetic_float(),
        ]);
        Ok(())
    })?;
    if declaration.shape.len() != 1 {
        return Err(value("fixed locations must be one-dimensional"));
    }
    let precision = if bytes == 8 {
        Precision::F32
    } else {
        Precision::F64
    };
    // NumPy buffers nonnative/unaligned storage before entering the arithmetic
    // loop. Its X86_V3 gather stride check uses unsigned sizeof division,
    // rejecting negative binary32 strides; the binary64 load has no limit.
    let scalar = scalar_dtype
        || (fused
            && bytes == 8
            && native
            && aligned
            && strides
                .first()
                .is_some_and(|&s| s < 0 || s as u128 / 4 > (i32::MAX as u128 / 8)));
    let mode = if scalar {
        ComplexAbsoluteMode::Scalar
    } else {
        ComplexAbsoluteMode::Simd { fused }
    };
    let (minimum, flags) = fixed_complex_minimum(&locations, precision, mode).map_err(value)?;
    Ok((
        minimum.ok_or_else(|| {
            value("zero-size array to reduction operation minimum which has no identity")
        })?,
        flags,
    ))
}

pub(super) fn query<'py>(d: &Bound<'py, PyDict>) -> PyResult<Bound<'py, PyDict>> {
    let py = d.py();
    let checkpoint = required(d, "continuation")?;
    let owned;
    let checkpoint = if checkpoint.is_none() {
        let locator = required(d, "locator")?;
        let source = locator.getattr("locs")?;
        let bins: usize = locator.getattr("nbins")?.extract()?;
        if bins == 0 {
            return Err(value("fixed locator bins must be positive"));
        }
        let step = source.len()?.div_ceil(bins).max(1);
        let best = slice(&source, 0, step)?.unbind();
        owned = Py::new(
            py,
            Selection {
                locator: locator.unbind(),
                best,
                candidate: None,
                next: 1,
                step,
                fused: required(d, "fused")?.extract()?,
                phase: Phase::Candidate,
            },
        )?;
        owned.bind(py).as_any()
    } else {
        &checkpoint
    };
    let mut selection: PyRefMut<'_, Selection> = checkpoint.extract()?;
    let out = PyDict::new(py);
    loop {
        let flags = match selection.phase {
            Phase::Candidate => {
                if selection.next == selection.step {
                    out.set_item("locations", selection.best.bind(py))?;
                    out.set_item("diagnostics", Vec::<(&str, u8, u8)>::new())?;
                    return Ok(out);
                }
                let candidate = slice(
                    &selection.locator.bind(py).getattr("locs")?,
                    selection.next,
                    selection.step,
                )?;
                let (minimum, flags) = minimum(&candidate, selection.fused)?;
                selection.candidate = Some(candidate.unbind());
                selection.phase = Phase::Best(minimum);
                flags
            }
            Phase::Best(candidate) => {
                let (best, flags) = minimum(selection.best.bind(py), selection.fused)?;
                selection.phase = Phase::Compare(candidate, best);
                flags
            }
            Phase::Compare(candidate, best) => {
                let values = selection
                    .candidate
                    .take()
                    .ok_or_else(|| value("missing fixed candidate"))?;
                if candidate < best {
                    selection.best = values;
                }
                selection.next += 1;
                selection.phase = Phase::Candidate;
                0
            }
        };
        if flags != 0 {
            out.set_item("diagnostics", vec![("absolute", flags, 0_u8)])?;
            out.set_item("continuation", checkpoint)?;
            return Ok(out);
        }
    }
}
