# Linear and MaxN static direct entries

The source facade replaces LinearLocator.tick_values, MaxNLocator.tick_values and MaxNLocator._raw_ticks. AutoLocator inherits those entries. FixedLocator remains a pending recipe while complex/object dtype phase selection is audited. Other locator and formatter direct entries remain unfinished; this is an incremental C4/C7 cutover.

Native interval preparation uses the existing nonsingular kernel before finite-range validation. Linear preserves preset object identity, zero-count list output, negative-count ValueError and ndarray outputs. MaxN preserves dispatch through self._raw_ticks, prune slices, raise_if_exceeds, and the source 3D raw-step adjustment (multiply by 23, then divide by 24). The declaration adds legacy_3d to the same existing MaxN kernel used by batch queries.

Shared numeric/linspace.rs is an ephemeral sampling product with ordered OperationEvents. It preserves IEEE NaN/Inf outputs and the scalar-divide/array-multiply subnormal path. The provider publishes through existing numeric_diagnostics before returning locations; no independent error-policy authority or cache is introduced. The compensated internal range solver keeps its earlier contract; the public raw-tick entry separately preserves source intermediate-overflow errors.

Validation used unchanged wheel extractions: Matplotlib 3.11.2+gx.13, built from the pinned source archive and static recipes, plus the current CPU GX wheel. 3,595 frozen official cases pass, including 2D/3D, bins/minimum/prune/integer/symmetric policies, data/round_numbers, NaN/Inf recovery, extreme finite endpoints, negative counts, preset identity and user raw-tick override with slice aliasing. Extreme cases exercise warn/raise/call/ignore publication. The shared linspace product separately passes 120 exact value/diagnostics cases, including subnormal steps and nonfinite arithmetic. Static source guards verify all three methods import facade_locator. No runtime product patch is used.

Reproduce with baseline Python:

- `tools/linear_ticker_oracle.py capture --fixture tests/fixtures/linear-ticker-direct.json`
- `tools/linear_ticker_oracle.py check --fixture tests/fixtures/linear-ticker-direct.json --site <GX-wheel-site> --static-site <gx.13-wheel-site> --report reports/native-linear-ticker-direct.json`
- `tools/linspace_oracle.py capture --fixture tests/fixtures/linspace-direct.json`
- `tools/linspace_oracle.py check --fixture tests/fixtures/linspace-direct.json --site <GX-wheel-site> --report reports/native-linspace-direct.json`

Native binary SHA-256: d42c87bcf41aea2e60cdc8c6bb9acd0fb20f7b01f5e26f92482993485ee5dfbf. Source-wheel SHA-256: 8cb99b6019ccc5719fb075aec606b738ccb184277998d8b6736e7475602a34a4. Source/provider bytes and fixture identities are recorded by the build manifest and acceptance reports. Other parallel agent changes in the wheel are not covered by these targeted claims.

Remaining: standard formatter stage/state failures and direct formatting operations; other locator protocols and diagnostics; Fixed complex/object callback domain; activating remaining tick facade recipes; removing the old log_layout_frame monkeypatch only after that complete cutover. Additional arbitrary mutations of private locator arrays and extreme NumPy error modes outside the matrix are not claimed exhaustively verified.

Tick-space callback correction: fixed bins never invoke axis.get_tick_space; auto bins call it once. The provider reads mutable step/minimum/integer/3D policy after that callback while retaining the branch selected before it. Six additional independent trace cases verify a throwing fixed-bin callback remains untouched, auto exception identity, exact call count and mutations to nbins/steps/minimum/integer/3D state. All 3,595 static cases and 120 linspace cases passed on the updated unmodified GX wheel. This correction changes Python provider ordering only.
