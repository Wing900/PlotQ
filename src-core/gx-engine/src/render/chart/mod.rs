//! Chart-level render orchestration.
//!
//! This layer joins device-independent solver products to primitive requests.
//! It owns no GPU resource and performs no submission. Backends remain the
//! sole owners of encoders, targets and queue publication.

pub use crate::model::composition;

#[cfg(feature = "gpu")]
pub mod figure;

#[cfg(feature = "text")]
mod text;

#[cfg(feature = "text")]
pub use text::{ChartTextAdapter, ChartTextError, ChartTextStyle, ChartTextStyles};
