//! Fill spike: CPU tessellation, resident mesh, GPU encode.
//!
//! The crate is a standalone workspace so it never touches the root
//! `Cargo.toml`/`Cargo.lock`. `candidate` holds the product-shaped modules
//! (request/error, topology, precision, resources, pipeline, encode);
//! `driver` owns the experiment device, the comparison harness and the
//! measurement loop.
//!
//! The candidate modules borrow a device, queue and encoder from the driver.
//! They create no surface, submit no queue and read back no pixel.

#![forbid(unsafe_code)]

pub mod candidate;
pub mod driver;
pub mod png;
