# Shared numeric ndarray transport

numeric_array owns the existing real-ndarray reader extracted from the margin bridge. It streams native aligned storage directly and uses the builtin ndarray byte serializer plus native endian decoding for byte-swapped or unaligned arrays. No NumPy cast, custom tobytes callback, per-element Python crossing, persistent array cache, or unsafe code is added. Half/single/double variants retain source storage bits; consumers request promotion explicitly.

The existing margin implementation now adapts the shared visitor and keeps its arithmetic unchanged. numeric_unary uses the same visitor and the proven Exp2/Sinh/Asinh runtime adapter, producing an owned array and one source event. It does not route through f64 Sample storage. Original dimensions, empty shapes, logical element order, dtype and signaling-NaN payloads survive this query boundary.

Five raw transport groups pass: all half patterns across contiguous/reversed/transposed/endian/empty layouts; F32/F64 finite/nonfinite/signaling payloads and scalar layouts; unaligned storage; builtin serializer guard; unsupported operation/dtype errors. All 2,137 independent margin cases still pass. CPU strict Clippy passes.

This foundation excludes the unfinished Asinh binary/cast choreography. The index manifest records exact independent staging snapshots for shared files; the worktree continues the next stage. The evidence wheel contains additive later-stage symbols, while these tests use only this foundation API. Parent clean-checkout verification supplies final commit-identity proof. This is transport plus a pure unary query, not a claim that all standard transforms already publish native unary events.
