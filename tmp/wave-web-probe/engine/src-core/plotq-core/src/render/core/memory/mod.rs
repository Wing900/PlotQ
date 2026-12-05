//! Frame-scoped GPU memory: the shared buffer arena and the upload collector.
//!
//! `arena` owns one points buffer, one run-id buffer and one shared uniform
//! buffer whose 256-byte slots a dynamic offset selects. `upload` collects one
//! frame's `write_buffer` calls, stages them once and encodes one
//! `copy_buffer_to_buffer` per write into the frame's own command buffer.
//!
//! Both are core facilities: primitives consume them through a
//! [`FrameToken`](upload::FrameToken), and neither module knows which
//! primitive or backend opened the frame. The arena reports its own
//! [`ArenaError`](arena::ArenaError); primitive error types wrap it.

pub mod arena;
pub mod upload;
