# E0/E1 frozen card

Independent two-Artist scatter, seed 20261205, fixed visible linear axes/title,
white background, 960×720 physical offscreen pixels, 100 DPI, GX 4×MSAA.
N=0/1000/10000/100000; uniform and fixed vector RGBA/sizes separate groups.
Actions: stable explicit draw, control-only offsets, background-only offsets,
background-only color, idle without draw. No autoscale or per-frame readback.
Three independent batches, alternating forward/reverse action ordering;
20 warmup + 240 retained samples per action. Cold draw reported separately.
First/middle/last snapshots run separately from timing.

## Frozen decision gates (before sampling)

No visual or public API change permitted. Candidate requires paired P95
improvement >10% and larger than between-batch variation. Old fast paths must
not regress >5% reproducibly. All slow samples retained; no outlier trimming.
Frame budgets do not apply to asynchronous offscreen submit timings.
No product merge is authorized by experiment acceptance alone.
CPU/GPU queue completion, GPU timestamp and scanout are separate endpoints;
missing measurements are explicit, never inferred from draw duration.

## Commands (PowerShell, repository root)

```powershell
$env:CARGO_INCREMENTAL='0'
.venv-gx-build/Scripts/python.exe -m maturin build --release --features window --locked --offline --interpreter .venv-baseline/Scripts/python.exe --out output/interaction-perf-20261205-build/wheels
.venv-baseline/Scripts/python.exe experiments/2026-12-05-gx-interaction-perf/run.py --wheel output/interaction-perf-20261205-build/wheels/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl --output output/interaction-perf-e1-original
.venv-baseline/Scripts/python.exe experiments/2026-12-05-gx-interaction-perf/summarize.py output/interaction-perf-e1-original
```

Every output directory is exclusive-create. Diagnostic probes are opt-in and
their timing is compared separately with lightweight baseline. Source changes
and candidate builds remain isolated from previously sealed M5 artifacts.

## Follow-up card, frozen before execution

E5 initial A/B preserved all six multi-scene process batches. Large-background
frontend latency varies strongly across batches; candidate promotion is held.
An additional diagnostic runs each N/label-mode/batch in a fresh process,
alternating old/candidate order. It changes only process isolation; pixels,
trajectory, DPI/MSAA, 20 warmups and 240 samples remain identical. These results
are a separately labeled condition and never replace or erase the original
multi-scene measurements. No device synchronization is added to either build.

Queue completion is a separate diagnostic policy using the existing bounded
wait_last_draw after each draw. It never changes normal draw or formal async
timing. GPU timestamps for the full Figure and physical scanout remain unmeasured.
v4's legacy retained counter actually counts pinned glyph keys; v5 exposes both
glyph keys and the actual atlas in-flight submission list length. Keep the v4
raw files and apply the documented counter erratum when reading them.

## Delivered result and replay map

The experiment report is complete; candidate promotion is BLOCKED. Initial E5
and diagnostic E5 each contain all three batches. The extra isolated-process
follow-up stopped after seven successes and one warmup FrameBusy; 28 planned
processes were not started. Do not rerun failures until green or overwrite data.

Historical command orchestration (read scripts before replay; each uses fixed
exclusive output names and requires an unused run namespace for a new run):

```powershell
# E5 A/B, candidate packaging, pixel oracle, real OS window:
& experiments/2026-12-05-gx-interaction-perf/phase2.ps1 -Run
# A/B/D probe perturbation and old paths; original D2 failed:
& experiments/2026-12-05-gx-interaction-perf/phase3.ps1 -Run
# Separate D2 retry, text diagnostics, queue v4, isolated C10:
& experiments/2026-12-05-gx-interaction-perf/phase4.ps1 -Run
# Corrected queue v5 and isolated E5; stopped at candidate warmup failure:
& experiments/2026-12-05-gx-interaction-perf/phase5.ps1 -Run
# Read-only evidence checks; output must be a NEW directory:
.venv-baseline/Scripts/python.exe experiments/2026-12-05-gx-interaction-perf/assemble.py --output output/interaction-perf-audit-new
```

These are historical stage commands, not an instruction to restart a stopped
candidate. GPU sampling and release builds were serialized with M6. Stage 2/4
exited 0, stage 3/5 exited 1. Failure logs and partial data remain authoritative.
Individual run manifests and the phase scripts retain precise commands, probe
switches and build identities. prepare_diagnostic.py reconstructs the initial
source; its current implementation produces v5, so replaying old phase names
with current helpers does not recreate earlier probe versions. Use the archived
patches/source-manifests/wheels for historical comparisons.

See reports/interactive-performance-perf-experiment.md and
reports/interactive-performance-perf-blocker.md. Final results.json contains all
P50/P95/P99 groups; manifest.json hashes evidence and driver sources. seal.py
verifies these hashes and report links without launching GPU or product tests.
The actual baseline is the original run manifest, not the concurrently changing
shared worktree. No product merge, publish, or shared-source rollback occurred.
