# Explicit object-operation floating status

ObjectOperation is a thread-bound token for the source object-loop lifecycle. Begin clears the four reported IEEE error flags for a nonempty loop. Successful finish reads the current status without clearing it. Empty loops leave flags untouched. Dropping after a callback error or unwind performs neither an outer diagnostic read nor environment restoration. Host callback changes to rounding, error policy and errno remain observable. Every C call returns before Rust invokes a Python callback.

The pure scoped_kernel contract remains independent: pure numerical kernels restore their caller environment and never invoke user callbacks. The two public APIs have separate purposes and share only the existing private status-bit definition. ObjectOperation is neither Send nor Sync; two compile-fail documentation checks enforce that constraint.

All sixteen runtime tests pass with test-hooks, including nested/empty/unwind status cases. CPU core/Python strict Clippy passes. An independent official 240-case callback/status/policy fixture and the actual object-LUT consumer also pass; the consumer and its bridge test are committed separately after this foundation.
