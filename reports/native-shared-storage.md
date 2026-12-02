# Shared typed numeric storage

The existing typed Buffer/Scalar/Storage authority now lives under numeric::typed. The legacy color::typed module reexports it. Checked ndarray read/query/write/broadcast transport and weak Python scalar conversion now live in the private numeric_storage bridge; the color bridge reexports those functions and its scalar-difference adapter delegates weak conversion there. Arithmetic and Python-visible signatures are unchanged.

This lets scales reuse source dtype, cast and selected-write semantics without depending on colormap implementation. The shared low-level ndarray visitor remains the only raw storage reader. No new cache or data owner is introduced.

The independently checked base snapshot is 470908b. CPU no-default strict Clippy and all three typed arithmetic/cast/assignment oracle groups pass on that isolated snapshot. Integration stages that exact snapshot plus the two module exports. Concurrent unaccepted LUT read/query enhancements remain in the working tree and are excluded from this structural commit. The following acceptance wave must verify the integrated commit independently.
