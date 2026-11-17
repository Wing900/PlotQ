//! Marker spike: batched marker instancing with fragment SDF coverage.
//!
//! The crate is a standalone workspace so it never joins the product
//! workspace. `candidate` holds the product-shaped modules
//! (request/error, shape, precision, streams, resources, pipeline, encode);
//! `driver` owns the experiment device, the scene set, the Agg reference and
//! the comparison harness.
//!
//! The candidate modules borrow a device, queue and encoder from the driver.
//! They create no surface, submit no queue and read back no pixel.

#![forbid(unsafe_code)]
#![allow(clippy::too_many_arguments)]

pub mod candidate;
pub mod driver;
pub mod png;
