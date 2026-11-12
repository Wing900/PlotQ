//! Compile driver for the draw-order plus rectangle-clip composition spec.
//!
//! This package includes the product `src-core/gx-engine/src/draw/mod.rs` by
//! path, so the spec compiles against the real module declarations instead of a
//! stand-in. It exists because the workspace `[[test]]` entry for
//! `tests/unit/c04_order_clip.rs` is owner wiring: the spec must stay
//! compile-checkable without editing `src-core/gx-engine/Cargo.toml`.
//!
//! Lints mirror the workspace tables so `clippy -D warnings` here means the
//! same thing as in the product crate.

#[path = "../../../src-core/gx-engine/src/draw/mod.rs"]
pub mod draw;
