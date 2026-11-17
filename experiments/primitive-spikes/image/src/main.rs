//! Image spike experiment driver.
//!
//! Owns the test device/queue/encoder, the GPU lock, the Agg reference
//! generation boundary and the benchmark harness. The candidate primitive
//! only borrows what it needs; nothing in `candidate/` creates a device,
//! submits or waits.

mod candidate;
mod comparator;
mod driver;
mod gpu_lock;
mod reference;

fn main() {
    driver::run();
}
