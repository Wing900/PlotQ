# Layout revalidation card

User authorized further experiments and integration after validation. Existing
sealed evidence stays unchanged. No product changes before the gate passes.

Baseline: existing M6 release-v7 wheel; candidate: same wheel/native, only the
previous default-linear per-draw axis-layout candidate. This checks the current
integration base, not a claim that M6 fixed earlier busy or timing variation.
First pass: fixed 36 independent processes: three batches, N=0/100k, static/
position/text, A/B then B/A then A/B. Each original e5.py run keeps 20 warmups,
240 hot frames, same seed, 960x720, 100 DPI, MSAA4. Failures are retained and
subsequent *different predefined cases* run to establish incidence; failed
cases are never retried within the pass. No sleeps/waits added inside draw.

Performance gate remains >10% paired P95 improvement exceeding batch noise,
no reproducible >5% regression, no unexplained new failure. This pass cannot
by itself explain earlier multi-scene variation or prove it fixed. If a busy
occurs, do focused diagnostic attribution before any integration. Correctness,
window and old-fast-path checks follow only if performance supports promotion.
No GPU timestamp/present/scanout claims. No product or GPU tests in parallel.
