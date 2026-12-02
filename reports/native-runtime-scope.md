# One native floating-environment scope

The private scope.h header now owns status bits and the common FENV/errno lifecycle for existing unary, binary and ternary kernels. math.c includes the same definitions; operation behavior is unchanged. The checked Rust ABI response mapper is visible within its crate for future explicit complex kernels. The build watches header changes.

All nine numeric runtime tests pass after extraction. Strict runtime Clippy also passes with --all-targets --features test-hooks. FMA assertions now use explicit panic propagation consistently under that all-target lint check. No complex or Ln source mode is activated here.

Commands: cargo test -p matplotlib-gx-numeric-runtime --features test-hooks --locked --offline; cargo clippy -p matplotlib-gx-numeric-runtime --all-targets --features test-hooks --locked --offline -- -D warnings.
