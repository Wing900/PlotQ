# C07 MultiAxes / Shared Linear Line Profile

**Status: MULTIAXES_LINEAR_PROFILE_MATRIX_PASS. Overall C07 remains open.**

## Delivered scope

Standard Matplotlib objects, no new public API:2x2 subplots with independent/all/row/column sharing; initial shared autoscale, committed Setter+relim/autoscale_view updates, reverse limits, default outer tick-label policy, GridSpec ratios/spanning Axes, subplot_mosaic, twin x/y axes, equal-aspect box adjustment, explicit axes locators, overlapping axes order, clipped off-canvas viewports, target resize/DPI, removal/re-add and multiple independent Figures. These are specific tested profile contracts, not every combination of every layout or Artist.

No Rust/ABI/pipeline change was needed. Most multiAxes capability was already implemented; this checkpoint adds product evidence and corrects a demonstrated Python layout error.

## Actual defect and correction

`frontend/semantics.py` called `figure._get_draw_artists(renderer)`, which already invokes locators/aspect. During per-Axes traversal it then called `ax.apply_aspect()` without that locator. In a6x4-inch80DPI fixture the target locator box plus equal aspect should yield `(264,88,144,144)` display pixels; the prior product instead yielded `(112,32,256,256)`, reverting toward the original position.

Official Matplotlib3.11.2 `figure.py::_get_draw_artists` and `_base.py::Axes.draw` show two locator-aware passes; the latter follows `_unstale_viewLim`. The bridge now mirrors the latter pass with `locator=ax.get_axes_locator(); ax.apply_aspect(locator(ax,renderer) if locator else None)`. A separate official Agg test pins the expected active box; the GPU test checks both this box and actual line ink. No independently invented aspect solver or image calibration.

Visible nested child/inset Axes already failed as generic unsupported Axes children. They now fail explicitly during support preflight with `nested child/inset Axes` diagnostic. Hidden nested Axes remain ignored. This is an error-boundary improvement, not implementation of inset support.

## TDD and fixture audit

Raw runs: `output/c07-multiaxes/`; archived selected logs `reports/c07-data/multiaxes-*`.

- First prior-wheel run:9 tests,9 failure records. Seven were an incorrect fixture premise that an **unshared** axis must be joined to itself; official Grouper returns false for a nonmember, while `get_siblings(ax)` still contains ax. The test now checks joined only for distinct axes and checks self limits separately. This is not counted as7 product defects.
- Verified prior-wheel run after fixture correction: **7 PASS /2 FAIL**; sixteen sharing combinations all PASS. Real layout failure plus nested diagnostic mismatch remain. The latter was already safely refused, not silently rendered.
- Additional initial union/mosaic/equal-aspect/offcanvas tests characterize supported behavior; no artificial red claim for them.
- Final product run: **36 PASS /0 skipped**, including **12 new multiAxes tests**, against extracted real wheel. The matrix is16 subcases in one unittest (`False,all,row,col` squared); boolean True alias is exercised separately via mosaic. Sample points are asymmetric `(0.25,0.25)`, not just the center invariant under symmetric reversal.
- Existing35 binding tests PASS on the same wheel.
- Separate official-reference suite: **23 PASS** (20 existing plus3 new locator/unshared identity/autoscale-union facts). Agg is imported only in this independent catalog; product tests assert it is absent.
- Native Figure12 and resident selection3 PASS after the semantic correction. Bridge render all-targets `--no-deps -D warnings` PASS. No core production modifications; no claim that the existing33 core strict lint diagnostics disappeared.
- Checker requires each new method name and at least36 tests, rejects skips, validates wheel identity and compares baseline package inventories (unchanged). No installation/download or baseline mutation.

## Product matrix details

| Contract | Evidence |
|---|---|
|16 sharex/sharey combinations | Group membership, propagated reversed limits, default outer label visibility, four independent viewport colors at official transData points; stable redraw does not accept more coordinate bytes or replace line IDs |
|Initial shared autoscale | Distinct data per sibling; X union only by column and Y union only by row; exact margins/limits plus colored line ink |
|Update+relim | B changes x extent0..1→0..4; official shared X becomes -0.2..4.2, only B's32-byte coordinate payload accepted; A retains identity |
|Axes deletion/re-add | Removed sibling's adapter gone and live_lines1; new sibling shares current limits and yields a distinct identity, live_lines2 |
|GridSpec/resize/DPI | Three spanning/ratio Axes,80/120DPI shape, all curve pixels confined to viewport union and one submission per Figure |
|Overlapping Axes | Axes zorder dominates child zorder, including a lower-Axes child zorder100 vs upper-Axes child zorder0; reversing Axes order changes crossing pixel |
|twinx/twiny | Shared limits, distinct orthogonal units, hidden twin patch, both original and twin line ink |
|Mosaic | Three labeled/spanning Axes with True sharing aliases and independent official transforms |
|Equal aspect/offcanvas | Shared fixed2:1 data aspect matches active box ratio; negative-left Axes clip its overlong stroke at128px right edge |
|Locator | Official active box exact; actual rendered line in that box |
|Atomic frame refusal | One sibling marker unsupported: no extra successful frame and previous RGBA unchanged; correction draws updated color |
|Nested Axes | Visible nested Axes refused early and pixels preserved; hidden nested Axes ignored |
|Independent Figures | Resize/invert/close A does not submit/replace B pixels; B remains updateable |

Color thresholds intentionally allow MSAA edge coverage and avoid claiming exact Agg image equivalence. These are deterministic contract fixtures, not performance tests, extreme GPU backlog tests or a universal layout proof.

## Real example / artifact

`examples/c07_multiaxes.py` uses only public pyplot/Artist setters for plotting, plus the backend's explicit detached RGBA readback. Four400-point curves; shared X by column, Y by row. Second frame changes one data payload, reverses the left column, changes the lower row's Y limits and changes the last curve's color. It asserts only6400 additional accepted coordinate bytes (not total GPU traffic), group isolation and no Agg import.

`output/c07-multiaxes/example/{first,updated}.png` are1080x720, actual Intel Iris Xe/DX12,4x MSAA GPU resolve. Two frames/two explicit readbacks, latest receipt1 submission/1 command buffer;115763 changed channel bytes. closed=True. Updated image was inspected; the before/after `index.html` was opened in Edge. Browser viewing remains detached output, not a GUI backend.

Wheel SHA256 `00255c38d80e90579cb1f2cf18bb656c8e1e5bc4b9452c9fa8032133c26f034e`.
Native SHA256 `c0a903eb5895a29cde403d994690662cc6fea8062eaf7054d9cca3e87c592f47` (unchanged from cleanup; only Python package content changed).

Evidence records precommit HEAD `5a0bce4` plus dirty source honestly. Source is committed after final tests; original raw evidence is not rewritten to pretend a clean-source run.

## Reproduce

```bash
CARGO_NET_OFFLINE=true .venv-gx-build/Scripts/maturin.exe build --release --locked --features render --interpreter .venv-baseline/Scripts/python.exe --out output/c07-multiaxes/wheels
PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe -m tools.c07_drawing_check --wheel output/c07-multiaxes/wheels/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl --output output/c07-multiaxes/my-fresh-check
PYTHONPATH=output/c07-multiaxes/my-fresh-check/artifact PYTHONNOUSERSITE=1 .venv-baseline/Scripts/python.exe examples/c07_multiaxes.py --output output/c07-multiaxes/my-fresh-example
```

Fresh output directories required. No new package install. Self-review only; no independent reviewer or subagent interface was available.

## Limits / next subsystem

Still exact solid marker-free opaque Line2D on rectilinear linear axes, plain supported text/rectangular clips, Matplotlib3.11.2 pinned private layout hooks. This gate does not claim all shared-aspect/datalim combinations, callback side-effect locators, arbitrary transforms, nested/subfigures, constrained/tight layout engines, units/log/polar, image/collection/patch/legend/annotation, export/GUI/3D/interaction or Agg parity. Native in-flight refusal/device loss/OOM, historical OR01/marker/fill and33 core lint messages remain separately tracked; one-submit recovery may still use2 buffers.

The next bounded work is other2D Artist integration design and capability-to-default mapping, using existing native primitives rather than reimplementing them. C09/C10 declarations stay closed. No additional2D/3D/GUI feature is claimed here.
