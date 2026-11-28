//! Private Python bridge for owned GX line snapshots.
//!
//! This CPU boundary does not yet implement a Matplotlib drawing backend.

use pyo3::prelude::*;

mod bindings;
#[doc(hidden)]
pub mod store;

/// Initialize dependencies before rust-numpy can enter its lazy C-API path.
#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.py().import("numpy")?;
    module.add_class::<bindings::LineSession>()?;
    Ok(())
}
