# Algorithm sources

Simple-ring triangulation uses `georust/earcut` crate **0.4.12**, pinned in the
workspace lockfile, licensed **MIT OR Apache-2.0**. It is a dependency, not
vendored source. Upstream: https://github.com/georust/earcut .

Role A supplied the Fill Spike investigation and independent Agg fixtures in Git revision ce9bd32 under
`experiments/primitive-spikes/fill/`. Product code does not import that standalone
experiment or its per-Artist GPU resource owner.

Band indices follow the two-triangle strip template documented in the research
context. Validation rejects crossings and never relies on depth deduplication
to repair polygon topology. Exact adjacent duplicate removal replaces the
Spike's display-pixel tolerance on data coordinates.

GPU projection uses the existing f64 `LinearTransform` contract, with f64 anchor
subtraction, f32 local positions and a physical-pixel error guard. The final
target contract is imported from `render/core/target`.
