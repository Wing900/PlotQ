# Native computation migration execution ledger

## Latest user direction — overrides the previous next steps

Cleanup: `archive/compatibility-experiments` preserves the full committed tree at
`3aefd09` before removal. The recent standalone scalar promotion/object-BigInt
series and its unactivated affine providers are removed from the current branch.
Their experimental validation scripts are archived on that branch as well.
Historical reports below describe that archived code, not current capabilities.
Earlier integrated complex/date/color paths have not been blindly removed;
their consumers require separate inventory before deletion. The existing
floating numeric runtime, source rotate binding and ordinary drawing paths
remain. Next work is a complete float 2D interaction comparison, not continued
compatibility adaptation.

On 2026-12-03 the user paused all complex/BigInt/special-dtype, legacy warning
and mid-computation callback compatibility work. Current work is ordinary
floating-point plotting only. Do not continue the previously scheduled broad
affine operand compatibility integration. Preserve the existing implementations
as historical work without expanding or wiring their special cases into the
ordinary interaction path.

The immediate deliverable is an honest end-to-end profile and interactive
comparison for a complete ordinary floating-point 2D plotting/zoom/pan path.
Measure where data resides, repeated boundary calls/copies, Python solving and
whole-frame delays. Prove the selected path has zero Python builtin solving
while retaining axes, ticks and text, and establish whether real interaction
improves. Component parity is not evidence of a fast complete engine.

The binding execution and reporting rules are in section 0 of
`gx-native-computation-replacement-plan.md`. User reports must state only which
complete feature has removed its old Python computation and whether the actual
user operation is fast or stalls. Do not report phase codes, internal state
management jargon, local test counts or unsupported total percentages.

## Scope and source identity

The complete C0–C9 contract in `gx-native-computation-replacement-plan.md`
remains the acceptance authority. Execution began on 2026-12-02 with explicit
authorization for tests and parallel implementation. No performance gate has
passed, and the frontend still invokes official Python solvers.

Branch: `native-computation-replacement`, in sibling worktree
`matplotlib-GX-native`. Starting HEAD: `17f96346357d577bc57df593fec332a7566dc56d`.
`native-migration-baseline.json` freezes 2,239 tracked/untracked source paths,
their bytes and SHA-256 (or deletion), and the original dirty status. The local
backup `../native-migration-baseline/source.zip` preserves those bytes. The
original worktree remains available. Existing historical reports describe the
source identities recorded in their own manifests, not subsequent commits.

## Current verified integration checkpoint

Ordered translate/scale providers now reuse the builtin native scalar dispatcher.
Their 1,240 official provider comparisons match, including partial failures and
matrix replacement from assignment callbacks. `native-affine-mutation-provider.md`
records development validation identity and limits. The static source recipe is
unchanged: array/object/custom-operator integration is required before cutover.

The latest prerequisite, `f8f59a9`, adds builtin scalar promotion and explicit
scalar/ufunc/Python-complex dispatch. Both NumPy CPU profiles pass 69,351 mixed
operator cases each; the 61,952 resolved-leaf/rounding regression cases, seven
ABI/provider checks and four affine product frames also pass. The artifact and
failed candidates are recorded in
`native-scalar-dispatch-integration-acceptance.json`. Array/object declarations
and ordered Affine2D mutation source integration remain open; this is not an
additional closed C0–C9 phase or whole-frame performance proof.

The earlier prerequisite at `49b5930`/`ed5f794` adds shared native scalar
arithmetic for ordered matrix updates. Its 31,952 scalar comparisons and
30,000 rounding-mode comparisons match the pinned NumPy source; four ABI
checks, CPU compilation and the existing four-frame affine product check pass.
`native-scalar-arithmetic-integration-acceptance.json` records the artifact
identity and the initial failed candidate. This does not activate translate,
scale or skew: array/object operator dispatch and matrix source integration remain
open. C0–C9 phase status and the unproven performance target are unchanged.

The latest component checkpoint pairs gx.19 with the native render wheel from
`beac617`. `Affine2D.rotate` now enters native coefficient/matrix arithmetic from
the assembled source method. It passes 586 independent official comparisons,
42 related product checks, 4 exact GPU frames (345,600 pixels), 16 numeric runtime
tests, 2 runtime doc tests and CPU-only compilation. Source guards and the GX
product observe the new entrypoint; the old source fails the guard. Artifact
identities and failed candidate evidence are recorded in
`native-affine-rotation-integration-acceptance.json`.

General marker-path suites remain unresolved: 10 tests produce 29 error outcomes
in both this checkpoint and the preceding gx.18/`1fee850` pair, with identical
errors after supplying the required artifact identity. Missing broad marker
profiles and `create_path_collection` are not counted as passed. The original
`17f9634` frontend also limits markers to its canonical profile; the complete
capability inventory must classify these pre-existing tests and implementation
gaps explicitly. They were not removed or weakened for this checkpoint.

The preceding gx.18 (`30aba16`)/`1fee850` immutable frame font snapshot checkpoint
retains its 59 focused and
product checks, including 6 font capture/cache/recovery cases, plus CPU-only
compilation with and without text. Renderer text resources use the captured
generation; failed font-change frames preserve the accepted image. The new
receipt field is target-local and does not acknowledge the generic Font domain.
`native-frame-font-integration-acceptance.json` records the exact wheel, clean
checkout, prior failing controls and unchanged Clippy warning baseline.

The preceding `8ad416a` complex fixed-location provider, validated by `f76d2b3`
(identical runtime sources), retains 35,016 official comparisons across
two process profiles, 3 axis/alias checks, 31 GPU product/lifecycle checks and
CPU-only compilation. `native-fixed-complex-integration-acceptance.json` records
its identity and the initial failed candidate. Direct FixedLocator source
activation remains pending; this checkpoint fixes the shared provider.
The preceding `9219d68` empty-box repair retains its 400 official aspect cases
and mixed-view lifecycle/guard evidence in
`native-empty-aspect-integration-acceptance.json`. The preceding `6dc8386`
immutable scene geometry checkpoint retains its 60 focused checks and 52 exact
GPU frames (20,562,384 pixels) in its own acceptance report. Historical reports
retain their original source and wheel identities.
The earlier `b5cc326` camera
checkpoint remains in `native-camera-input-integration-acceptance.json`, with
its 25 checks and 32 exact GPU pixel comparisons.
The earlier `99a75b3` frame-acknowledgement checkpoint and its 35 checks remain in
`native-frame-input-integration-acceptance.json`. The current wheel includes
shared decoration placement (`1a5c03d`) and
Annotation preparation (`e99a952`); their separate reports retain the numerical
comparison evidence for those changes. The source entrypoints for affine point
evaluation, Axis tick publication, Scalar selection/precision and Logit
selection are active. Their exact component coverage and artifact identities
are in `native-affine-integration-acceptance.json` and
`native-logit-static-acceptance.json`. The Logit source guard at `c275006` adds
actual range-update drawing coverage. Earlier sections below retain historical
scope and artifact identities; their pending statements describe those earlier
checkpoints.

Full C2–C9 acceptance remains open. Remaining work includes complete native
Figure dependency dispatch, transform/artist and direct ticker/date entrypoints,
removal of residual Python/batch computation, the full structural/capability
matrix and GPU-completion performance. No whole-frame 5 ms claim is supported.
Execution is serial; all three previous subagents are interrupted.

## Initial component checkpoint (historical)

| Step | State | Evidence / outstanding work |
| --- | --- | --- |
| C0 | Static inventory committed | `3cf2919`, `6657a85`: 2,239 source paths, 28 frontend modules/148 functions, 242 Python test functions. Runtime counts/bytes/time remain unmeasured where explicitly null. |
| C1 | Candidate verified | `95f4331`: CPU planner in `model/composition`, unified native transaction and Python bridge. Independent clean checkout checks and GPU rollback guards pass; evidence below. |
| C2 | Input ownership and bridge committed | `5541e6c`, `e7ad435`: bounded identities, eight domains, immutable snapshots, atomic structural batches, shared owners and typed range queries. CPU session extraction and full setter/query dispatch remain open. |
| C3 | Pure solvers committed | `00cb4e1`, `cfeb1da`: bounds/minpos, shared merge, linear/log autoscale/transforms, locator view limits, aspect and weighted/nested subplot grids. Standard API and frontend layout cutover remain open. |
| C4 | Tick and scientific-text foundations committed | `be7fa56`, `4e5c1c3`, `727158a`: logarithmic and basic fixed/linear/multiple/index/minor ticks; restricted scientific glyph layout. Full builtin ticker scope, font-family coverage, multiline/rotation and frontend cutover remain open. |
| C5 | Marker route committed; Quiver integration in progress | `e7bbc4c`, `4c7a9a3`: native marker selection and frontend replacement. `98aad7f`: native batched Quiver geometry. Quiver bridge, remaining derived artists, color normalization and mesh topology remain open. |
| C6 | Draw-time camera/query publication committed | `d495ab5`, `4fb178f`: native inverse/unprojection, viewport/bounds/triad/label positions and transactional accepted camera publication. 32 reference scenes match; standard pre-draw queries and navigation still require source-level facade integration. |
| C7–C9 | Pending | Frontend cutover, deletion guards, full performance and final clean-checkout acceptance remain required. |

## Initial standard API integration boundary (historical)

`native-query-navigation-integration.md` records the fixed-source audit and the
required Matplotlib source facade. Backend dispatch alone cannot replace direct
standard query/event methods while retaining existing Artist identities. The
product requires a CPU-owned native Figure session and source-level delegation;
runtime monkeypatches and provider-missing numerical fallbacks remain excluded.
The unchanged official wheel remains an isolated oracle. At this initial
checkpoint, the architecture had not yet been implemented or packaged; the
later source-wheel acceptance records below supersede that implementation state.

## Component acceptance limits

Committed component reports and fixtures identify their own reference data and
source/wheel hashes. Integration-worktree wheel checks may include concurrent
changes and are not evidence for an exact clean commit unless recorded as such.
Independent clean checkout `727158a`, using its own Cargo target directory,
passed the full primitive/text core library suite (389 passed, 40 existing
hardware tests ignored) and the Windows Python bridge check. These are component
checks, not the final GPU/window/performance acceptance matrix. Complete runtime inventory, natural device pressure,
standard API closure and the full alternating GPU-completion performance matrix
remain outstanding. No 5 ms acceptance claim is supported yet.


## Preliminary checks (integration worktree, before candidate commits)

- `cargo check --locked -p matplotlib-gx-python --features window`: exit 0.
- `cargo test --locked -p matplotlib-gx-core --features gpu-fill,gpu-image,gpu-marker,text --lib`:
  exit 0, 334 passed, 40 hardware tests ignored by their existing declarations.
  This ran before the CPU planner relocation and new C2/C3 modules.
- `cargo test --locked -p matplotlib-gx-core model::composition --lib`:
  exit 0, 1 passed. Covers identity, generation rejection, painter order,
  independent depth epochs, clipping, schema/target and resource-budget refusal.
- `cargo check --offline --manifest-path experiments/mixed-axes-plan/Cargo.toml`:
  exit 0 after replacing direct source inclusion with a normal core dependency.

These checks provide component evidence only. They do not establish frontend
cutover, GPU recovery, window behavior, equivalent rendering or the 5 ms gate.

## C1 clean candidate verification

`reports/native-migration-checks/c1` records commands, exit codes, complete logs,
source identity `95f43318463d8c9d5edd9927f26b4efc99d0b2c8`, toolchain, log and GPU
binary hashes. Verification used `matplotlib-GX-verify`, with empty git status
and its own Cargo target directory. Cross-worktree shared-target preliminary
runs are superseded by this independently built evidence.

- Python window bridge check: exit 0.
- Core default unit tests: 23 passed, no failures.
- Core full primitive/text unit tests: 335 passed, 40 existing hardware tests
  ignored, no failures.
- Changed Rust files: `rustfmt --edition 2024 --check --config skip_children=true`
  passed for the complete C1 changed-file list.
- Release native `--features hooks -- --guards-only`: exit 0 on Intel Iris Xe,
  DX12 driver 31.0.101.4502. Both sample1 and sample4 preserve accepted pixels
  after last-view refusal and upload-pressure refusal, recover to the cold
  result, and pass depth/order/preparation rollback guards.

The hook checks exercise deterministic refusal; natural memory pressure,
Surface/device loss, full frontend/window support and performance remain open.
No mainline merge or complete replacement claim has been made.

## Expanded clean-checkout verification

Commit `e059c90` was checked out independently with empty Git status and its own
Cargo target directory. `native-migration-checks/e059c90` records complete logs,
commands, exit codes and SHA-256 identities:

- Full core primitive/text library: 401 passed, 40 existing hardware tests ignored.
- Axis and linear Axes contracts: 48 passed.
- Windows Python bridge compilation: passed.
- Release render/window wheel built from that clean checkout, unpacked unchanged
  into its own site directory: 42 Python product tests passed, covering Quiver,
  math engine, 2D, logarithmic products and native marker sampling.

These results include the native Quiver route and navigation/symmetric-locator
kernels. They precede the LogitLocator commit `b1265b3` and the ongoing font/color/
CPU-session changes. Unconverted routes are still exercised by some product
tests; passing them does not establish numerical ownership or C7 deletion.
The final support matrix, GPU-completion measurements and 5 ms gate remain open.


## CPU authority, native products and partial static API integration

The integration branch now includes CPU NativeFigureSession ownership, scientific
font families and plain multiline layout, scalar normalization/LUT/RGB/Image
conversion, standard camera query and 3D navigation static source patches, and
native Axis furniture and tick selection. Current milestones:

- `fa41bfc`: standard label/offset, spine extent and title pure solvers; 3504
  independent cases and 72 actual Artist comparisons. CPU core tests: 103 passed.
- `76a60e1`: shared native LUT/RGB/Image products; 42 wheel product checks passed.
  Independent window bridge compilation passes. This commit also closes a
  previous partial-index mistake: `fa41bfc` referenced color declarations whose
  implementation files were not yet committed. The failed check is retained.
- `bf203f3`: standard 3D navigation and custom scale boundary; 78 official event
  scenarios, four camera facade contracts, nine Rust navigation tests and a real
  GX arcball/roll/failure-retention/wheel regression passed.
- `07111f9`: CPU tick selection and declaration adapter; 54 locator, 503 selection
  and 48 update-provider comparisons passed. Static tick recipes remain pending.
  Independent CPU/text core suite: 105 passed.

Evidence for independent checks is in `native-migration-checks/07111f9`.
Agent wheel evidence records exact binary/source hashes and is not relabelled as
clean-checkout evidence. Source facade patches still replace only selected API
methods; standard Text, ticker format state, color API, transforms/setters and
remaining geometry routes are still being migrated. Domain-specific dates and
category tickers, typed FixedLocator edge cases and builtin format-string edges
remain explicit compatibility obligations. C0–C9 is not complete. No final
performance matrix, 5 ms GPU-completion gate, mainline merge or push has occurred.

## Standard APIs and text placement: subsequent integration

The following local commits extend the partial source facade and native products:

- `003b050`: source-precision Scalar/Logit formatting and published state;
  3296 cases, 21788 labels and eight expected errors, plus 19 state cases.
- `19db8a0` and `d90ad35`: standard Text layout and wrapping through the existing
  Figure text authority; 1440 layouts, six exact Agg frames and 84 wrap cases.
- `48ca526`: native 3D hover panes and LocationEvent coordinates; independent
  core verification passed 418 tests with 40 hardware tests ignored.
- `7f3ae5d` and `c750832`: static standard color and generated ScaleNorm APIs;
  106 initial API cases and 456 generated-scale cases. Zero-sized LUT and
  multivariate/bivariate color contracts remain under implementation.
- `d44f77c`: shared arbitrary-angle placement with the resident glyph atlas;
  angle-only updates reuse glyph storage, and upload abort/retry retains exact
  frame results. Scientific layout still requires expanded grammar and explicit
  per-glyph font identity. Recorded wheel checks precede the final finite-angle
  edge hardening; the acceptance report preserves this boundary.
- `e8aa17a`: standard Axis range setters and 3D aspect; 888 official setter
  transactions, 486 date policies, 96 3D aspect cases and 160 2D regressions.
  Setter guards pre-resolve lazy views; the remaining autoscale route is explicit.
- `0712717`: default integer formatting now emits the sign once; 264 independent
  Python outputs cover integer boundaries, grouping, padding and alignment.

Clean detached compilation passed at `48ca526`, `88db141` and `e8aa17a` with the
window feature. The clean `0712717` CPU/text core suite passed all 110 tests.
Exact commands, commit identities and unchanged log hashes are retained in the
corresponding `native-migration-checks` directories. Component wheels produced
while agents were implementing independent modules retain their own recorded
source identities; these are separate from the clean detached checks.

Outstanding work includes the complete standard ticker API, date/category
generation, autoscale and lazy queries, remaining derived geometry, scientific
glyph/rule rendering, invalidation ownership, and C7 removal of old solvers.
The C8 full GPU-completion matrix has not run. No final 5 ms acceptance, mainline
merge or push is claimed.

## Numeric locale, calendar components and mathematical rules

- `f1bc86c` carries an explicit locale snapshot through a shared TemplateContext.
  Numeric `n` fields preserve exact integer inputs and group zero padding before
  alignment. Five actual locales provide 3040 frozen outputs, including French
  narrow spaces and Indian grouping; 400 standard declaration cases block the
  old Python formatter call. The clean CPU wheel passes these checks, prior
  template/typed-format regressions and 486 date-range policies. Strict CPU
  clippy passes. Evidence: `native-migration-checks/f1bc86c`.
- `ab5c513` adds a cache-free UTC calendar component with 2459 independent civil
  products. It shares epoch parsing with the range policy while preserving their
  different precisions: date2num/ranges use epoch seconds; num2date preserves
  fractional epoch microseconds. This component has no public date facade yet.
  Timezone resources, finer datetime64 epoch units, date formatting and date tick
  generation remain obligations.
- `0fc44a2` integrates numeric fractions, overlines and multiplication through
  iterative syntax/box composition and exact glyph resources. Its 192 official
  vectors and 168 exact rule-coverage comparisons use the existing TextService
  and decoration stroke authority. A stale font generation rejects the product
  while preserving the previous framebuffer. The complete 804-vector fixture
  includes another 612 mixed-font Engineering cases still under implementation.
  The clean CPU/text suite passes 118 tests; this does not establish full C4/C7.

Autoscale/lazy-view replacement and typed multivariate/bivariate colors remain
active implementation work. The final support matrix, removal of old numerical
routes, complete GPU-completion performance matrix, 5 ms gate and final acceptance
remain open.

## Timezone resources and mixed-font/color products

- `b9a14cc` supplies an immutable timezone declaration with explicit history,
  offset/name identities and native recurring-rule evaluation. Its 10281 frozen
  Python calendar products include ten real zones, five synthetic TZif rules
  and two fractional fixed offsets. Ambiguous folds, negative DST, non-hour
  shifts, adjacent-year rules and civil-date limits are covered. Clean CPU/text
  verification passes 121 tests, with strict CPU clippy. This is a resource
  kernel; DateFormatter/provider integration remains pending.
- `3813660` closes the 612 Engineering mixed-font fixture cases pending after
  `0fc44a2`. All 804 vectors and 4332 glyphs now match, including exact CM/STIX
  face identity. The clean window wheel passes 48 mixed-font draw cases, all
  168 prior rule-coverage cases, stale-resource rollback, locale provider checks
  and 486 date-range cases. Evidence is in `native-migration-checks/3813660`.
  Broader custom-unit/font-role declarations remain explicitly unaudited.
- `8eb3c47` adds reusable typed color arithmetic and multivariate accumulation.
  A real static facade wheel passes 478 independent cases plus seven mutation,
  mask-sharing and byte-conversion boundaries; the typed core has 1440 frozen
  arithmetic/cast cases. Bivariate colors, non-real/subclass dispatch and complete
  floating-error publication remain under implementation.

Standard numeric ticker direct calls and failure-time state publication are now
being migrated independently of batch label generation. Autoscale/lazy-query
static integration is in verification. Shared NumPy error diagnostics must retain
warn/raise/call/log/print/ignore policies; they are a remaining compatibility gate.
No final C7/C8 acceptance or mainline merge is implied by these component checks.

## Autoscale, categorical queries and floating-event integration

- `8f7f10f` replaces standard 2D/3D autoscale and lazy view-limit computation.
  Its clean release wheel paired with the original gx.10 static facade passes
  564 autoscale cases, 300 3D margins, 888 setters, 160/96 aspect cases and 486
  date policies. Strict CPU clippy and all 126 CPU/text tests pass. The public
  integer precision declaration now rejects invalid widths and avoids unchecked
  wide intermediates. Floating-event integration is a subsequent batch.
- `86d4a16` adds stateless ticker queries and native categorical rounding/lookup.
  A temporary mapping index avoids a category scan per tick. The actual source
  facade passes 69 category cases; 486 direct formatter cases verify consumption
  of published state without reselection. Numeric static entrypoints remain in
  progress; these primitives do not close the direct-call support matrix.
- `b831061` provides shared result/status classification and host error-policy
  publication. Its frozen foundation has 4332 binary, 111 float-cast and 576
  integer-cast outcomes, plus 43 subprocess policy cases. Further local-scope
  callback observation/restoration checks are being integrated separately.
- `e8cba4c` adds typed Bivar construction, clipping and lookup. The clean release
  wheel passes 656 static API cases and six boundary groups, plus Multivar,
  category, formatter-state, diagnostics and autoscale regressions. Strict CPU
  clippy and 133 CPU/text tests pass. LUT display masks, resampling/export and
  remaining warning/extension contracts are still outstanding.
- `fceeeb8` publishes Multivar arithmetic errors between source operations,
  writing before notification and rereading callback-mutable arrays afterward.
  Its clean release wheel passes 135 policy/mutation cases and two additional
  callback boundary checks, together with 478 Multivar and 656 Bivar regressions.
  Other color stages require their own source synchronization points.

Clean artifact identities and captured logs are retained under
`native-migration-checks/8f7f10f`, `e8cba4c` and `fceeeb8`. These are original wheel
extractions, not source overlays. The separately built static Matplotlib wheels
retain their own hashes. Review also reproduced a mutable 0d-margin callback
boundary: the later multiplication must reread the operand after the earlier
error notification. That correction and local error-policy scope restoration
remain separate follow-up commits. Complete date/ticker/artist cutover and the
full GPU-completion performance gates remain open.


## Subsequent operation boundaries and clean integration

- `661f104` closes callback-visible local error-policy scope restoration. The
  publisher now preserves the local geterr/geterrcall view and restores both on
  callback failure. Its expanded 50-process oracle includes raw C stderr.
- `225971f` adds unary/power working-result status classification. Platform
  exp2/sinh/asinh require the separate single-evaluation runtime foundation.
- `c3f4e00` stages LUT lookup around source callback boundaries, including casts
  over unselected table rows and live table/mask/alpha declarations.
- `c8cdc02` activates Linear/MaxN direct locator methods in gx.13. All 3,595
  static cases and 120 linspace value/status cases pass. Fixed/object/complex
  phase selection and the rest of the direct ticker matrix remain open.
- `d6f1228` closes the mutable margin reread boundary mentioned above, with a
  single native ndarray batch instead of per-element bridge calls. Its 2,137
  diagnostic cases and 584 actual autoscale transactions pass; 4,096-element
  resize failure retains a fixed two-query budget. Other transform/range
  diagnostic stages remain open.
- `b7a1c05` adds an isolated safe-slice platform math runtime with scoped FENV
  and errno restoration. The wide comparison retains 134 status and 81 value
  differences; only the 2,250 exp2/sinh/asinh F32/F64 observations are exact.
  A subsequent F16 adapter is being corrected after review reproduced exception
  flag leakage outside the runtime call. It is not yet submitted or accepted.
- `86e7f33` adds native Windows date formatting from explicit locale/timezone
  resources, with 42,400 C-locale reference products. `721792d` adds local wall
  offset/fold resolution and ordinal rounding: 41,578 wall queries and 32,301
  zoned calendar products pass. Locale resource ingestion, complete date public
  entrypoints and recurrence remain pending.
- `3cb2ed1` stages RGB conversion and alpha assignment/notification. Its 147
  cases include large Python scalar conversion errors found during review.
- `eed892b` adds invocation-local ScalarFormatter precision products and ordered
  error publication, with 1,753 cases. Static activation, offset/order, Logit
  selection-only and convergence with the older batch precision path remain.
- `f849207` stages Normalize forward subtraction/span/division and clipping
  fill conversion. Forty forward cases pass; the additional sixty inverse and
  Power cases in its fixture are capture-only, not accepted implementations.

The independent clean detached `f849207` checkout passes strict CPU Clippy,
138 CPU/text tests, five runtime tests, a release wheel build, RGB/LUT/Normalize
and Multivar diagnostic groups, 2,137 margin cases, 584 autoscale transactions,
50 policy subprocess cases, 3,595 static locator cases, 1,753 scalar precision
cases and 120 linspace cases. Commands, exit codes, logs and artifact identities
are in `native-migration-checks/f849207`. The original wheel is extracted without
provider overlays and paired with the unchanged gx.13 source wheel.

C3/C4/C5/C7 remain incomplete. C8's full serial GPU-completion matrix and the
5 ms gate have not run. No mainline merge or final replacement acceptance is
claimed by these component commits.

## Shared numeric transport and clean f0bba85 acceptance

- `5cedbb1` closes the F16 runtime flag leak with pure-bit half storage conversion; clean acceptance passes 143 CPU/text tests, six runtime tests and 15 release numeric tests. Historical exact logs and artifacts are retained under `native-migration-checks/5cedbb1`; they do not represent later commits.
- `0445215` and `fa6bef8` preserve ScalarFormatter offset/order and weak-view publication boundaries. `cd5fb0f` makes the older batch formatter reuse those stages and removes the 100-decimal ceiling; 20 independent extreme-precision cases supplement the 3,296 extended formatter cases.
- `cecade1` adds scalar datetime64 overflow/NaT and date error parity (575 cases); `5c7cc61` adds owned date resources (4,752 direct plus 720 batch products). Complete locale ingestion, date public activation and recurrence remain open.
- `287ec07` preserves scale instance hooks and directed range bounds. `5d1f5c9` preserves Power iterator modes. `8a93b04` and `acda299` consolidate exact ndarray transport, unary queries, storage widening and weak scalar conversion.
- `ac8ec08` repairs PowerNorm integer bounds with exact integer subtraction, accepted against 864 provider and 864 static calls plus 345 scalar differences.
- `2711a7b` stages plain Asinh and inverse Asinh, preserving preparation casts, operation policy snapshots and sequential standard camera callback boundaries. Acceptance includes 1,764 numeric, 96 callback and four actual-camera cases. MaskedArray staging remains separate work.
- `f0bba85` stages bivariate scaling, indexing, live LUT/outside/bad assignment, byte conversion and alpha operations. Its 192 provider and 192 static cases pass. Circular clip and wider initialization/promotion contracts remain open.
- `ab7d090` supplies Logit partial-order sorting and selection (1,965 wheel cases plus 750 independent sorter cases). `652e747` adds integer iterator checkpoints (1,233 cases). The gx.14 source activation remains a candidate: independent object/multidimensional/resized-input review found compatibility differences that must be closed before activation.

Independent clean detached `f0bba85` acceptance passes both feature configurations of strict core/Python Clippy, 147 CPU/text tests, six runtime tests, 17 release numeric tests, runtime Clippy, an untouched release wheel, raw-array transport, scale hook/inverse guards, existing color/policy/margin/autoscale groups, all new Power integer and bivariate checks, date resource/error checks, Linear/MaxN, Scalar precision/extremes, Logit selection/sorter, all Asinh/callback/camera fixtures and 24 axis contracts. Commands, exit codes, original logs and artifact hashes are retained under `native-migration-checks/f0bba85`. Native wheel SHA-256 is `a998f3bacc957847f0d77a1eaf38d3233516f38e10f3fd12d2de65eb9cbcf7f3`; the unchanged static source wheel remains gx.13. No provider files are overlaid on either extraction.

The `652e747` checkpoint is later than this clean run and retains its own recorded component acceptance. Source snapshots in earlier parallel reports retain their historical identities; integration consolidates the equivalent raw NaN helpers into the shared core codec and keeps optional text module gates intact.

C3/C4/C5/C7 remain incomplete. Full C8 serial GPU-completion measurements and the 5 ms gate remain unrun. No mainline merge or final replacement acceptance is claimed.

## Masked stages, locale resources and clean 08e9b7b acceptance

- `652e747` preserves Logit integer diagnostic checkpoints; `77f96a6` removes the older batch selection arithmetic/sort in favor of the same shared kernel.
- `69be5a5` composes date locale resources as raw bytes (12,096 independent products plus the previous 42,400 C-locale products). `08e9b7b` compiles locale expansion templates from 144 fixed metadata records and matches 4,320 separate query products. Public date resource/codec integration and recurrence remain pending.
- `d464b4a` replaces masked Asinh arithmetic and selected copies with native stages: 7,392 values/metadata, 112 callbacks and two guard/cast contracts pass. Direct F64-to-F16 conversion is proven by 190,476 records, alongside the earlier 190,472 F32 records and eight FENV modes.
- `9bb4672` removes fused circular clip arithmetic and reuses native source-operation stages, preserving mask and callback publication. Its 580 provider and 580 static cases pass. Review found an unaligned writeback issue; the shared writer now uses structural transport for unaligned arrays, with 36 independent cases through provider/static APIs.

Independent clean detached `08e9b7b` acceptance passes both strict core/Python Clippy configurations, 152 CPU/text tests, six runtime tests, 20 release numeric tests, runtime Clippy, a release wheel, all prior color/margin/autoscale/policy/array/scale guards, new circle/unaligned/MaskedAsinh checks, date resources/errors, Scalar precision/extremes, Logit floating/integer/sorter, Asinh plain/masked/callback/camera fixtures and 24 axis contracts. Commands, logs and artifact identities are retained under `native-migration-checks/08e9b7b`; the native wheel SHA-256 is `dff844a4f75c74b386ac613583ce68cfed60dd29c0ab493141cd61ebbc2c2f3d`. The static source extraction remains unchanged gx.13. No provider overlays are used.

The first CPU link attempt failed with MSVC PDB LIMIT while D storage was exhausted. The inactive verification checkout's dedicated Cargo directory was moved to C, and the complete check sequence reran successfully. The original failure logs remain under `attempt-d-drive`; this infrastructure retry is recorded in the manifest.

Later component commits retain separate evidence: `e0e9bad` adds an owned Windows CRT codec resource with 3,625 encoding/8,695 decoding observations, NUL/error precedence, errno/lifetime/concurrent-read checks and strict all-target Clippy. `2bde8e3` preserves explicit Scalar/Logit object callbacks (450+150 cases), multidimensional storage and one shared comparator-driven sorter. Its original failed 48-case audit is retained; two array-error differences and wider extension/resize semantics still prevent source activation. `59f755e` adds proven log2/log10 and base-2 inverse source stages: 2,016 raw/full cases, 36 callbacks, 196,664 values/status and 336 rounding observations pass. The original broader logarithmic audit retains 2,831 differences; Ln/Exp, other transforms and private base/dispatch mutation remain ongoing.

C3/C4/C5/C7 are still incomplete. The gx.14 Formatter recipe remains pending; the existing dynamic tick override is still scheduled for removal after full closure. C8 GPU-completion/5 ms gates remain unrun, and no mainline merge or complete replacement claim is made.

## Clean Unicode/object/logarithm integration at 539e5f3

The independent detached `539e5f3` checkout passes both strict core/Python Clippy configurations, 154 CPU/text tests, six numeric runtime tests, four locale runtime groups, 22 release numeric tests, both runtime Clippy checks, the untouched CPU/text release wheel and all previous integration groups. The new logarithm checks cover 196,664 values/18 layouts, 336 rounding observations, 36 callbacks and 2,016 proven raw/full transform cases. Date TeX code-point transport (`028ae04`) passes its independent 761 products alongside prior date corpora.

The same untouched native wheel was paired separately with the frozen isolated gx.14 candidate for 450 Scalar object and 150 Logit object callback cases; their accepted flags are explicitly checked. All 6,352 existing stage fixtures, method AST checks, subclass virtual dispatch and actual Agg draw pass through that candidate. This positive component acceptance does not activate the pending recipe or close array/complex/resize/extension support. Default integration remains paired with the unchanged gx.13 extraction.

Commands, logs and artifacts are in `native-migration-checks/539e5f3`. Native wheel SHA-256: `3a8ba3af36fe54eb3204fa0daa7ff601dd49cb7fe8e174985cfb7148193f653f`. The checkout remains clean after all checks; diagnostic output is directed outside it.

Later commits retain separate component evidence: `4f8333a` adds invocation-local array checkpoints and explicit complex storage transport, passing 504 predicate cases, 2,412 storage/callback cases and all 48 original domain-audit cases. Scalar complex/mixed spacing and wider extension domains remain open. `3557e65` adds one shared checked FMA runtime, reusing the existing FENV/errno scope; nine runtime and one whole typed-wrapper groups pass. Complex consumers still own their independent source-loop order proof. Neither later commit is represented by the `539e5f3` clean artifact hash.

Full C3/C4/C5/C7 closure, old-path deletion, C8 serial GPU-completion/5 ms acceptance and C9 mainline integration remain pending.


## Clean combination acceptance at 89d2ee4

The detached verification checkout completed the entire CPU/text release acceptance driver without changing tracked or untracked source files. Its manifest and original log/report bytes are in `native-migration-checks/89d2ee4`. The wheel SHA-256 is `98247c509b0a20d6d9eed7d4f77cfa019cb0608b635617363d833c77336dd64d`; the native binary SHA-256 is `3db766c6f35c692ee641aae6acce3f6de701f2ad162b9b4b3d5d3174c53bbeed`. No product provider overlays were applied. The stable gx.13 and pending gx.14 source extractions retain their own separately recorded wheel identities.

The same artifact passes 160 CPU/text tests, 32 release numeric tests, 15 protected runtime tests, 4 locale runtime tests, 3 interpreter-backed Unicode transport tests, 24 axis contracts, both CPU/text and no-default strict bridge/core Clippy, runtime/locale/Unicode all-target strict Clippy, all existing color/margin/autoscale/date/linear/scalar/scale guards, and the newer complex/resize/function-map/typed-assignment matrices. Candidate source guards include virtual dispatch and actual Agg drawing. The whole complex spacing/sort environment probe passes 48 cases. Natural-log primitive tests include the independently frozen baseline target corpus and rounding fixtures; general-transform consumer integration remains separate work.

Wheel METADATA 2.4 and every selected License-File archive entry match the retained original source notice bytes. The notice configuration is now artifact-verified. The previous 3d81e4a attempt passed build, packaging and preceding checks but stopped on a stale test expecting the now-accepted log primitive to be rejected; original attempt logs and hashes remain in `native-migration-checks/3d81e4a-attempt`. Commit 749d67d updates that rejection case to the still-unverified cos operation.

Subsequent commits 56dc2ef (150 complex-subclass operator cases), d4215aa (120 complete absolute-tail environment cases) and c0ce69e (3036 complex-power exact-value/status cases) have targeted acceptance but are outside this clean artifact identity. Their separate manifests retain that boundary. Date preprocessing b51cea7 is included in the clean CPU suite and passes 14399 independently captured CPython cases.

Remaining C2–C9 work stays open: general extension/typed public ticker and date entrypoints, full locale/ordinal caller integration, remaining transforms and artists, Figure dependency/cutover and deletion, and the complete serial GPU-completion performance matrix. None of these checks establishes the requested 5 ms whole-frame result or permits a completion claim.


## Clean full CPU combination at 77aeb75

The paused acceptance was restarted and completed against the unchanged detached 77aeb75 checkout. Every configured check passes and the checkout remains clean. Full original command/output hashes are in native-migration-checks/77aeb75/manifest.json. Wheel SHA-256: 39d62da246ddffd9e670d30ed72943d4d7706b8306a35bf6c140676dbc7931b8; native SHA-256: 082a88b7aea67a70946f8f28e32856bbdf7a62c072d635a249d939ba8bdcf4a1. This includes 24000 locale calendar cases, 12000 public DateFormatter ordinal/TeX products, 2490 NumPy scalar-subclass cases, 120 absolute-tail environment cases, both 11520-case logarithmic forward process profiles, 151 missing-method cases and prior color/ticker/camera guards. Source activation, remaining extension domains, C7 deletion and C8/C9 remain unfinished.

## Native 3D coordinate ownership and perimeter topology

The scene adapters now delegate coordinate finite/mask checks, XYZ interleaving,
previous snapshot equality, padded surface validation and fan triangulation to
the CPU native geometry module. Aligned input borrows remain synchronous; the
finished snapshot owns one interleaved allocation. An ephemeral validated source
handle preserves later argument-conversion callbacks observing prior columns.
Unaligned storage uses the existing bounded byte transport. No second cache or
revision authority is introduced.

The independent frozen Python adapters at `b1fc2c9` supply 416 input outcomes and
240 core surface products. Two core tests, strict CPU/text Clippy and four bridge
checks pass. The release renderer matches the unchanged renderer in all 20
geometry and 32 camera frames: 20,562,384 pixels, zero tolerance. Invalid updates
preserve the accepted frame and matrices; corrected input recovers. Original
logs and artifact/source identities are in `native-scene-geometry-checks`. These
initial checks use the integration worktree; a clean checkout is recorded
separately. Strict render Clippy retains 31 existing renderer lint violations.

This closes the scene adapter geometry segment of C5. The standard plot_surface
API still constructs the source perimeters; style, other artists, complete C7
cutover and the C8 GPU-completion/5 ms matrix remain open.

Clean detached `d3c31c1` repeats the component checks successfully: both core
tests, strict CPU/text Clippy, untouched release render wheel, four bridge
checks and all 52 guarded pixel frames. The checkout is clean before and after
validation. `native-scene-geometry-checks/clean-manifest.json` records the exact
source, commands, artifact hashes and all baseline array hashes. The execution
plan now records the latest single-agent constraint; no sub-agents were started.

## Native path command classification

`b96e753` replaces NumPy command-stream scans in path routing and simple-path
validation with a shared CPU iterator classifier. Borrowed uint8 views support
positive/negative strides with no command-array copy. Routing still excludes
the first command; the selected linear consumer validates MOVETO and terminal
CLOSEPOLY independently. Artist, fill and stroke ownership remains unchanged.

Clean detached acceptance passes one Rust test, strict CPU/text Clippy, a release
render wheel, 12,487 frozen-source stream comparisons, an old-scan guard and five
GPU frames (1,275,000 pixels, zero tolerance). Original logs, commands and wheel,
binary and baseline-image hashes are recorded in
`native-path-codes-clean-acceptance.json`. The checkout is clean before and after.

Linear outline construction, arrow/annotation layout, other derived artists,
complete source activation/deletion and C8 GPU completion acceptance remain open.

## Native polygon outlines

`26fe36a` moves adjacent difference selection, ring gathering and closure,
midpoint arithmetic, and stroke seam assembly into reusable CPU kernels.
The adapter publishes diagnostics between source operations, so a subtraction
callback can still modify the vertices subsequently gathered. Native scopes
restore FENV/errno before callbacks; aligned vertex views stream without an
intermediate input copy. Existing fill/stroke resources and snapshot identities
retain their ownership; open and singleton outlines retain their previous alias.

Clean detached acceptance passes strict CPU/text Clippy, the release render
wheel, 640 independent geometry/policy cases, callback mutation, strided and
unaligned input, an old-operation guard and five GPU frames (1,275,000 pixels,
zero tolerance). Source, binary, wheel and original logs are recorded in
`native-path-outline-clean-acceptance.json`. This closes linear outline
construction at the adapter boundary. Arrow/annotation layout, remaining artist
computation, C7 cutover/deletion and C8/C9 acceptance remain open.

## Native positive finite line validation

`9546eb9` replaces NumPy log-line domain scans with shared storage classification
and a streaming native reduction. No intermediate masks or transformed points
are allocated; the existing weak path/revision cache and rejection boundary
remain unchanged. Clean acceptance passes 1,046 storage cases, invalidation and
old-scan guards, strict CPU/text Clippy and the eight log product tests.

The product suite exposed an obsolete x-squared rejection expectation, reproduced
on the preceding `26fe36a` wheel. `cc8074d` updates only that test to require
accepted x-squared rendering, unknown-command rejection and preserved/recovered
pixels. It passes on both wheels. The original failing logs and corrected
acceptance, along with exact build/test identities, are retained in
`native-log-domain-clean-acceptance.json`. C7/C8/C9 remain incomplete.

## Shared validation candidate and current execution constraints

The shared native predicate candidate replaces artist finite/domain/truth scans
through one storage visitor and keeps masked finite validation separate from the
unmasked width sign check. Prior execution found differences in empty masks,
binary16 truth and masked binary32 signaling-NaN conversion. The current source
corrects those cases: only direct truth retains the empty nomask identity;
binary16 truth classifies storage; masked comparisons reuse the shared
binary32-to-binary64 cast status, including excluded values. Signaling-NaN
classification is shared with the numeric diagnostic implementation.

On 2026-12-03, the current AGENTS.md instruction disallows starting tests unless
the user requests them. Work continues with one agent, source review and library
compilation. `cargo check -p matplotlib-gx-python --lib --offline` passed in the
integration worktree using the existing CPU/text build cache. No tests were
started during this continuation. The earlier failing candidate runs remain
historical failures; this correction has not received runtime acceptance.
Masked callback sequencing and the full adapter/render matrix remain open.

## ScalarFormatter static source entrypoints (build candidate)

The source recipe now activates `_compute_offset`, `_set_order_of_magnitude`
and `_set_format` through `facade_formatter` in `3.11.2+gx.15`. Their replaced
method bodies delegate directly to native stage declarations; no runtime
monkeypatch or old-method fallback is added. Logit selection has its own pending
recipe so its unresolved extension contracts do not share an activation unit
with Scalar. The source guard can select the Scalar-only scope, but has not been
run for this artifact under the current no-tests instruction.

The existing source build completed successfully. Wheel SHA-256:
`ceb0f44a909d55582256ebe9b905311bfcf31e8a0688b8af4ff894abf6761827`.
`native-scalar-activation-build.json` records upstream/dependency identities,
source rewrite hashes and packaged ticker identity. This is build evidence only;
earlier formatter fixture results are not claimed for this wheel. The branch's
source builder selects gx.15; the last accepted integration artifact remains
gx.13 until runtime acceptance is available. C4/C7 and C8/C9 remain open.

## Native ABI declaration inventory

The extension stub now describes both registered color factories and their
returned stage protocols in a separate color module. Shared text result shapes
serve both the Figure owner and renderer; geometry protocols describe lazy
quiver paths without presenting their owners as importable extension classes.
The Figure text/layout/tick-selection methods, renderer composition/range
methods, marker selection, quiver factory, wrap geometry and image profile
exception are declared. A package `py.typed` marker is added; the prior inspected
native wheel contained `_native.pyi` but no marker.

`native-abi-source-inventory.json` records a static name inventory: all 15
registered classes, 23 registered functions and 304 methods in 41 conventionally
formatted PyO3 owner blocks have declarations. The inventory reads source text
and parses stub syntax; it imports no native product and executes no tests.
This is name coverage only, not proof of signature/type-checker or runtime
acceptance. Library compilation also passes for the current validation source.
Clean wheel packaging of the new stub modules is recorded separately.

Clean detached `99bb6bd` builds the release render wheel successfully after
cleaning the workspace crate artifacts and preserving external dependency
caches. Its checkout is clean before and after the build. Wheel SHA-256:
`ae348bc9e7125c87ac61c412739b386e5c5e9910aad835f097e510c178e15d0f`.
All four stub files and `py.typed` are packaged with bytes identical to that
checkout. `native-current-clean-build.json` records the artifact identities and
build log. No native import, runtime test or performance measurement was run;
the validation correction and gx.15 integration remain runtime-unaccepted.

## Axis tick publication source cutover (candidate)

The gx.16 source recipe replaces `Axis._update_ticks` with the dedicated
`facade_axis_ticks` adapter. The adapter calls the public major/minor locator
getters and formatter methods at their original phase boundaries, publishes
tick positions and text, and delegates draw-interval/visibility arithmetic to
the native Figure selection service. Minor state is read after major callbacks.
Each transformed location is consumed before the next transform call, so a
callback can reuse output storage without retroactively changing earlier
selection. A scalar `contains` request avoids the optional-value sentinel of
the separate batch selection interface.

The product's `log_layout_frame` cache and all per-frame assignment/deletion of
`axis._update_ticks` are removed. Axis and title layout now use the statically
assembled entrypoint. Existing log contract guards were adjusted to observe
the absence of an instance override during the draw; they were not run under
the current no-tests instruction. The old direct provider name forwards to the
same implementation and contains no alternate solver.

Location generation has a separate pending source recipe. Formatter/locator
entrypoint migrations, typed diagnostic acceptance, incremental reuse and the
complete callback/pixel matrix remain open. Removing this Python cache is not
performance evidence; C8 must measure repeated layout requests and account for
their native dependency reuse. This change does not close all of C7 or C8/C9.

Clean detached `3f7180e` builds both the release native render wheel and the
gx.16 source wheel successfully; the checkout remains clean. The packaged
`Axis._update_ticks` AST matches the replacement recipe. Static inspection of
all packaged native-provider Python files finds no `log_layout_frame` helper
or attribute assignment/deletion of `_update_ticks`. Source wheel SHA-256 is
`8f7e88069cb5139990838b0b06a90708b1328ef7283b5f28575cff98bbc53fc2`;
native wheel SHA-256 is
`998ab242d71de4dc2675be16d9814da5d3a1219bcdd1d93aa59bc39c6d1c0bdf`.
`native-axis-static-build.json` records the paired identities, build inputs and
static package review. Neither artifact was imported or tested in this
continuation, and no runtime/performance acceptance is claimed.

## Shared affine point kernel and source binding (candidate)

The gx.17 source recipe redirects the `matplotlib.transforms.affine_transform`
import from `_path` to the GX declaration provider. The existing
`Affine2DBase.transform_affine` wrapper retains matrix Getter dispatch, masked
array reconstruction and the inherited Path construction flow. Both the module
binding and standard affine class therefore reach the same Rust point kernel.
The source assembler now handles reviewed import redirects, preserves other
names on the same import, verifies the new binding, and rejects a residual old
binding. No runtime monkeypatch or second numeric implementation is introduced.

`geometry::affine` is reusable outside Python. It preserves two products, their
sum and final translation in each output coordinate, reserves output capacity
before evaluation, and restores FENV/errno through the existing numeric scope.
The Python bridge borrows aligned float64 points, uses the shared bounded reader
for unaligned storage, ignores the homogeneous matrix bottom row as the source
converter does, and returns a fresh owned array. Python performs input dtype
conversion only. Native point and matrix declaration shapes remain explicit.

Library compilation and provider/stub syntax parsing pass. No tests were
started. Source conversion/exception protocols, nonfinite arithmetic, masked
alias behavior and full rendering acceptance remain unverified. Zero-row 2D
arrays produce `(0, 2)` output; nonempty zero-column declarations are rejected
instead of reproducing the source unchecked row access. Matrix construction,
composition and inversion still require their separate C3 migration; this
commit does not close C3/C7 or the C8 performance gates.

## Correction of the test-authorization interpretation

The original user-goal record in this thread, timestamp
`2026-12-02T15:08:58.803Z`, explicitly says: “我授权你一切测试，整个电脑交给你，请你完成整份文件。提交相关内核代码”.
This already satisfies the AGENTS.md exception for user-requested tests.
The preceding continuation incorrectly treated the repeated workspace rule as
requiring a new authorization. There was no user revocation of the original
test authorization. Targeted serial validation resumes; sub-agent execution
remains prohibited. The earlier build-only records remain build-only evidence
and are not retroactively presented as successful runtime checks.

## Clean gx.17 affine/Axis/Scalar integration acceptance

The untouched source and native render wheels built from clean `6489bfb` pass
targeted serial integration. `native-affine-integration-acceptance.json` records
both wheel identities, original log hashes, commands and the remaining limits.
The independent affine fixture and entrypoint guard are committed as `7e91b73`
and reproduced in its clean detached checkout without rebuilding unchanged
product code. All 140 official Matplotlib 3.11.2 affine cases match exactly,
including float storage, invalid shapes, safe matrix conversion, masked results,
array protocols, virtual Getter calls, Path metadata and owned output. The three
standard entry routes reach the native kernel while the old kernel is blocked.

The same wheel pair passes 2,044 array-validation cases, 3,154 Scalar stage cases
through their static source methods (including virtual dispatch and actual Agg
drawing), eight log-product tests and four 3D geometry tests/416 fixture cases.
The direct Axis adapter additionally matches 48 independent official cases.
Twenty 3D update frames and five path update frames exactly match their retained
same-renderer baselines: 9,112,680 compared pixels, with no tolerance relaxation.

These results supersede the runtime-pending status for these specific checks in
the preceding build-only records. They do not cover the full callback/extension
domain or matrix construction/composition/inversion. C2–C9 integration, complete
old-path deletion and the serial GPU-completion/5 ms matrix remain unfinished;
no mainline merge or push has occurred.

## gx.18 Logit selection source activation

`30aba16` activates the existing `LogitFormatter.set_locs` source recipe. It uses
the shared native typed stages and invocation-local continuations, retaining
Python state publication and callback boundaries. The source wheel is built
from a clean detached checkout. Its native provider is byte-for-byte the
previously accepted `6489bfb` wheel: no product Python/Rust files changed between
these commits, and no overlay or new numerical implementation was introduced.

`native-logit-static-acceptance.json` records 17,700 passing cases through the
standard source methods: 6,352 shared Scalar/Logit fixtures and 11,348 extension,
storage and diagnostic cases. These include integer/floating selection, object
callbacks, array checkpoints, unaligned/storage layouts, complex values and
callbacks, ufunc dtype/callback behavior and NumPy scalar subclasses. Report
acceptance flags are checked as well as process exit codes. The `c275006` guard
also exercises three real Logit Agg draws across changed and inverted ranges,
verifies native selection runs on each draw and retains subclass label dispatch.

Other Formatter methods and the older explicit batch-selection service still
require their own cutover/deletion work. This accepted source entrypoint does
not close C4/C7 or establish C8 performance acceptance.

## Shared native decoration placement

`1a5c03d` removes the remaining text-line coordinate addition and axis-marker
scale/translation arithmetic from `semantics._text` and `_decoration_line`.
Plain and masked operations now live in reusable `numeric_stages` and
`masked_numeric_stages` modules; the scale providers retain forwarding imports.
The decoration adapter declares operands, publishes source-ordered diagnostics
and converts output metadata. The existing native binary and finite-predicate
kernels perform the arithmetic. No new numerical engine, cache or per-frame
method patch is added.

Multiplication completes before the current marker origin is read. Text X is
completed before Y is read, preserving callback mutations. MaskedArray metadata
uses the existing shared masked stages. Python-float input arithmetic retains
its absence of NumPy diagnostic publication while still using the native kernel.
The first two broader audits exposed 54 masked and 60 Python-input differences;
both are corrected, and the original failed reports remain identified in the
acceptance manifest.

The clean `9475950` render wheel paired with untouched gx.18 passes all 480
frozen pre-cutover descriptor/diagnostic cases, 96 plain plus 112 masked scale
callback cases, 14 product/text/log drawing tests and 25 exact baseline frames
(9,112,680 pixels). The `5a5bf5a` guard observes 1,084 native add and 240 native
multiply calls and verifies the two frontend functions contain no old coordinate
add/multiply expressions. Packaged provider bytes match the clean checkout.

The semantic drawing suite contained an obsolete rejection of supported
`$x^2$`; the unchanged baseline wheel reproduced that failure. `9475950` retains
the supported draw and verifies rejection of an unknown command leaves the last
accepted pixels unchanged. Both old and new wheels pass the corrected contract.

`native-decoration-integration-acceptance.json` records hashes and commands.
Whole-frame native dependency dispatch, annotation/arrow and other remaining
computation, DateFormatter activation, C7 deletion and C8/C9 gates remain open.
No timing improvement or whole-frame 5 ms result is claimed.

## Annotation draw preparation and whole-frame integration boundary

`e99a952` replaces the GX Annotation adapter's `_check_xy` and
`update_positions` calls with explicit input publication. Data coordinates
retain `axes.transData`; offset-points and offset-pixels declarations use shared
native arithmetic to build owned affine transforms. Unit conversion order and
the repeated anchor read between clipping and positioning are retained. The
generic sequence/masked operand adapter is shared with decoration geometry.

The clean render wheel paired with gx.18 matches 1,296 frozen pre-cutover cases
(three coordinate modes, clip policies, linear/log and inverted ranges, three
DPIs, rectangle/circle clipping, interior/boundary/outside/nonfinite anchors).
The same cases run with both old Annotation helper methods blocked. The 480
decoration cases and the real annotation DPI/clip/update drawing test also pass.
`native-annotation-integration-acceptance.json` records exact artifact identity.

Axes.contains_point remains a public dispatch boundary into the existing path
hit implementation. General path hit replacement and public Annotation query
methods remain open; this change concerns the supported GX draw adapter.

The user requested a clearer architecture/progress account. A prior estimate of
10% counted ten phases equally and does not measure work completed or remaining;
it is withdrawn as an overall percentage. Many native functions are currently
sequenced by Python adapters. This intermediate state has not achieved the
required native Figure dependency scheduling and complete FramePlan solving.
Further work must prioritize that C2/C7 integration, not infer whole-system
completion from increasing component test counts. Full C0–C9 scope is unchanged.

## Figure snapshot acceptance connected to render submission

`99a75b3` captures the native input snapshot before composition conversion,
validates live identities again before GPU preparation, holds the existing
acceptance guard through submission, and commits it only after success. The
accepted live registry is allocated before submission. Viewport conversion is
performed once, so a custom numeric conversion cannot mutate inputs twice for
one field. Removed/reused hidden entries are rejected along with visible ones.

Only nonempty, on-target planned views consume Structure. Other domains remain
pending; this deliberately does not claim that Python-prepared layout consumed
native layout declarations. The separate accepted input revision and per-domain
status expose this distinction. Full native solver dispatch remains unfinished.

Clean checkout `99a75b3`, gx.18 and the untouched new render wheel passed 35
serial checks: four new native submission contracts, Figure input/session
lifetime checks, native renderer contracts, frontend lifecycle and multiAxes
contracts. These include actual GPU pixels, reentrant newer input, visible and
hidden identity retirement, failed-frame retention and recovery, shared/twin
axes, resize and callback behavior. The accompanying JSON records artifact and
log hashes. Window deferral and performance are not covered by this checkpoint.

## Render camera inputs owned by Figure snapshots

`a25934a` adds per-view owned camera declarations and atomic camera input
batches. Exact unchanged declaration bits preserve the current Camera stamp;
updating one view preserves sibling and non-camera stamps. Composition receives
camera inputs, freezes the resulting native snapshot and passes its camera to
both scene and decoration solving. Those consumers no longer reparse the Python
camera dictionary. Nonempty on-target 3D views acknowledge Camera together with
Structure after submission. Reentrant newer native updates remain pending.

The clean `b5cc326` wheel passes 25 input/session/3D product checks, including
mutable Python camera declarations after capture, newer native camera updates,
hidden views, invalid solve recovery and identity-batch atomicity. The 32-scene
guard run matches 12,724,704 baseline pixels exactly with old projection/inverse
calls blocked. All 52 stored baseline-array hashes were checked against the
existing geometry manifest before comparison. CPU-only compilation passes
without warnings; `ed48945` scopes the render intake helper to render builds.

The expanded product run exposed historical tests still referencing the removed
singleton scene, rejecting now-supported roll, and expecting ValueError for the
shared renderer's precision RuntimeError. The previous accepted `99a75b3` wheel
reproduced these failures. `451d47e` and `b5cc326` update the tests to per-view
ownership and the current explicit error while preserving resource, matrix,
pixel and retry assertions. Original failure logs remain identified in the
new acceptance report.

Range facade inspection confirmed that `facade_autoscale.py` still sequences
native stages and does not use the shared range input registry. That connection,
standard camera-query ownership, full tick/text/layout dependency dispatch and
performance remain unfinished. Camera declaration stability is not evidence
that all camera solving is skipped or that C2/C7 as a whole is complete.

## Continuous built-in autoscale body

`715c6ff` moves the sequence of scale domain limiting, forward transform,
transformed margin, inverse transform and sticky replacement into
`solve/range/body.rs`. The normal built-in f64 scalar-margin path now declares
this sequence once, replacing three bridge round trips. The direct 3D margin
setter and the body share the same native transform-margin kernel. Sticky
scalar identity/dtype and diagnostic publication remain explicit host boundaries.

Clean-checkout verification pairs the untouched new native wheel with gx.18.
Forty built-in/negative-margin/sticky combinations block the former split
helpers and verify one `solve_body` call; sixteen arithmetic-policy cases match
endpoint bits, callbacks, warnings and exceptions. All 22 focused and real-GPU
log/multiAxes checks pass. The independent frozen official fixture verifies 584
autoscale transactions, including shared/cross-Figure axes, lazy queries,
locators and user transforms; 300 3D setter cases verify the reused kernel.
CPU-only compilation passes without warnings. Artifact, provider and fixture
hashes are in `native-autoscale-body-integration-acceptance.json`.

User transforms, non-f64 endpoint declarations and mutable array margins retain
their native numerical stages with explicit callback/dtype transport. Shared
summaries, locator expansion/warnings, view-limit rounding and setter events
still surround the merged body. This reduces Python sequencing for a continuous
piece of the pipeline; Figure-owned shared-range state and full native scheduler
integration remain required. No frame-time gate or C2/C7 completion is claimed.

## Owned scene layout and atomic scene input receipt

`c126805` receives camera, viewport and demanded 3D label declarations in one
atomic batch. Decoration solving reads the resulting immutable snapshot; later
Python metadata mutations affect the next frame. Text/viewport, font size and
label color have independent Layout/Font/Style invalidation. Compiled scene
clipping stays in typed native metadata instead of being copied through Python.

The clean wheel passes 29 input/session/3D product checks and matches all
12,724,704 pixels in 32 stored scenes with old projection/inverse calls blocked.
All 52 baseline array hashes and all 76 packaged Python provider files were
verified. CPU-only compilation is clean. The first candidate exposed a real
acknowledgement bug: an on-target outer clip consumed Camera/Layout despite the
scene's own viewport being off-target. Final acknowledgement requires nonempty
solved scene extent; the original failing test passes unchanged.

This connects another input domain to native ownership and accepted versions.
It does not complete Figure dependency dispatch, 2D ranges/ticks/layout, scene
geometry ownership or the performance gates. The Python triad dirty command
still exists at this checkpoint and is the next native ownership removal.

## Native triad dependencies share GPU object lifetime

`55629b9` removes the Python scene adapter's axes-key cache and dirty command.
The native decoration solver emits typed segments/width; their exact-bit key is
retained in the existing scene line object. Stable frames, camera rotation,
label colors and pure resize preserve source geometry. Changed ranges/physical
width and re-enabled axes create the required replacement without host hints.
The shared line constructor and SceneDelta rollback serve both Artist lines and
axes; no second cache or separate acceptance transaction is added.

The clean wheel passes 32 serial input/session/product checks, including three
new GPU residency checks. They prove zero axes geometry upload for unaffected
dependencies, 128-byte uploads when required, and rollback/retry after a later
scene fails native precision validation. The 32 guarded reference scenes still
match all 12,724,704 pixels. All 76 packaged provider files and 52 baseline-array
hashes match their sources; CPU-only compilation is clean. Full evidence is in
`native-scene-axes-integration-acceptance.json`.

General Artist geometry still arrives through scene change payloads. Moving
that receipt under immutable Figure ownership, then completing range/tick/layout
dependency dispatch, remains required alongside the rest of C0–C9. No complete
cutover, overall percentage or 5 ms result is implied by this checkpoint.

## Scene geometry joins immutable Figure inputs

`6dc8386` receives line/scatter/mesh declarations into the same native snapshot
as camera and layout. Stable primitive handles reuse GPU resources; line style
changes retain coordinate ownership. Typed frame entries preserve view identity
across Python callbacks. A bounded unaccepted-input journal replays desired
Artist data after failed frames, including undo and removed-object recovery.

The clean release wheel passes 60 input/session/product checks and 52 reference
frames (20,562,384 exact pixels). CPU-only compilation passes. Clippy reports
31 warnings in unchanged files, so the strict warning gate remains open.
The artifact identity and commands are recorded in
`native-scene-owned-integration-acceptance.json`.

The expanded mixed driver at `64deafa` correctly injects its late GPU failure
after atomic input receipt. It then exposes a separate empty-viewport issue:
the native aspect solver rejects zero extents accepted by official Matplotlib.
The mixed lifecycle gate remains open until this is repaired. Figure-wide
range/tick/layout scheduling, target/font ownership, the capability/resource
matrix and the whole-frame performance gates still require work.

## Empty box-aspect and mixed lifecycle

`9219d68` permits nonnegative box extents in the shared native aspect solver.
Zero-width or zero-height boxes shrink to an anchored point, matching the pinned
official 3.11.2 behavior. The independent 144-case fixture covers 2D and 3D,
explicit and stored positions, three anchors, two figure sizes and SubFigures.
The preceding wheel fails this new fixture. The clean candidate passes it with
the old Bbox shrink/anchor methods blocked, plus 256 existing aspect cases.

The previously failing mixed lifecycle now passes through empty extents,
restoration, shared axes, animated views, DPI resize, view reuse and close.
All five mixed 2D/3D compositions pass their stability, upload, independent-camera,
identity and stale-revision guards. This run uses zero profiling rounds and
provides no performance result. Empty datalim semantics remain a separate gap;
full C0-C9 acceptance remains required.

## Pending direct FixedLocator capability audit

`tools/fixed_locator_direct_audit.py` compares the existing native provider with
isolated official 3.11.2, without patching either implementation. Across 132
numeric dtype/bin/storage combinations, 114 match and 18 complex subsampling
cases differ. The bridge currently extracts complex source scalars as f64,
which discards imaginary components, changes phase selection and emits extra
ComplexWarnings. No-bin identity remains correct. The direct source method
must remain pending until typed complex magnitude and diagnostics are preserved;
object callback behavior also still needs its own contract before activation.
`native-fixed-locator-direct-audit.json` records concrete expected/actual bytes,
warning sequences, alias/readonly state and the observed provider/binary hashes.
This is failing capability evidence, not an accepted direct-entrypoint cutover.

## Typed complex fixed selection and warning boundaries

`8ad416a` closes the imaginary-component loss described in the pending direct
FixedLocator audit. Its core reduction follows the pinned scalar/SIMD arithmetic
semantics, while an ephemeral bridge continuation retains actual array views
across warning callbacks. The existing Axis declaration adapter shares the
provider. No-bin identity, readonly/endian/unaligned/negative-stride storage,
Windows long-complex scalar loops, warning exceptions and callback replacement
of mutable declarations have independent official comparisons.

The clean wheel passes 17,364 selection cases and 144 warning cases in each of
the two pinned CPU process profiles, plus 3 axis/alias and 31 real GPU product
checks. CPU-only compilation passes without warnings. Clippy retains the same
31 unchanged-file warnings. The first hypot-only candidate's 1,872 differences
remain documented; tolerances were not relaxed. The standalone source method
still needs object/subclass/noninteger-bin contracts before activation. This
component result does not close C2/C7 scheduling, full cutover or C8/C9 gates.
