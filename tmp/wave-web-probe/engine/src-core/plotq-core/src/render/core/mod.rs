//! Leaf modules shared by the render routes.
//!
//! Modules here define contracts other render modules depend on while
//! depending on none of them, so route modules never need each other's
//! internals to name a shared type. `target` holds the final-target colour
//! contract, clear encoding, export boundary and text blend convention;
//! `memory` holds the shared storage arena and the frame upload collector;
//! `diagnostics` holds the process-wide resource counters and the explicit
//! completion-wait helpers.

pub mod diagnostics;
pub mod memory;
pub mod target;
pub(crate) mod validation;
