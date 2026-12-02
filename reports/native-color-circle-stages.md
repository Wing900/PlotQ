# Circular color clipping source stages

The standard bivariate circular clip now runs shared native masked operation stages. Its source sequence is retained: coordinate subtraction, power, radius addition, boolean selection, square root, reflected multiplication, and each coordinate's subtraction/division/addition/assignment. The former per-point circle arithmetic was removed; the core convenience entry now executes the same staged kernels synchronously.

The owner distinguishes plain scalar/array results, MaskedArray values, and the canonical masked constant. It preserves scalar power dispatch, invalid-result masking, masked divide's restoration multiply/add and swallowed restoration exceptions, and MaskedArray assignment's local overflow/invalid suppression. Assignment writes selected data before publication and applies the captured mask operation afterwards, preserving callback-visible state. Unselected raw storage is untouched, including signaling NaN bits. Hard masks combined with masked boolean indices follow the upstream source behavior.

General C-order shape broadcasting is a shared numeric module. Division safety uses the shared `numeric::mask::division_domain`; raw storage decoding and floating diagnostics use the existing shared modules. Endian and unaligned writes use structural `copyto(where=...)` at the transport boundary; they do not invoke the former numerical solver.

## Evidence

- 580 independent official Matplotlib 3.11.2 / NumPy 2.5.4 cases, checked against both the provider and actual static `_clip` entry.
- F16/F32/F64; 0D/1D/2D; circle/circleignore; finite extremes, infinities, SNaN; soft/hard masks; ignore/warn/raise/call; callback data/mask mutation; empty, strided, endian, mixed precision, broadcast and shape-error cases.
- Exact data bits, mask values, nomask identity, errors, warning text, callback flags, local policy, and callback-visible input state are compared.
- 36 additional unaligned-write cases passed through provider and static entries: F16/F32/F64 circular clipping, unselected scalar SNaN raw bits, and the earlier Normalize mutable write path. Unaligned arrays never form a Rust typed view.
- Static guards poison `numpy.sqrt` and `numpy.power`; the standard entry passes.
- Existing 192 Bivar diagnostics cases, six Bivar boundary guards, all eleven core color oracle aggregates, and the shared broadcast test passed. CPU strict Clippy passed.

The fixed fixture, accepted binary, and unchanged static-source wheel identities are recorded in the adjacent manifest. Other color work remains: LUT initialization/gamma source stages, broader alpha diagnostics, query/resampling/export and general custom subclass/operator boundaries. Dynamic metadata replacement and additional read-only error wording remain part of the ongoing source-boundary audit; the fixture coverage above is the validated scope.
