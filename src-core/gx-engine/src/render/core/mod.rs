//! Leaf modules shared by the render routes (experimental).
//!
//! Modules here define contracts other render modules depend on while
//! depending on none of them, so route modules never need each other's
//! internals to name a shared type.

pub mod target;
