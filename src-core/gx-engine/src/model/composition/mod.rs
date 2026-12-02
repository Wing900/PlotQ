//! Device-independent Figure composition. No GPU state or publication occurs here.
mod plan;
mod types;

pub use plan::compile;
pub use types::*;

#[cfg(test)]
mod tests;
