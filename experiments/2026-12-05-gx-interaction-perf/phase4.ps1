param([switch]$Run)
$ErrorActionPreference='Stop'
if (-not $Run) {throw 'Explicit -Run required; coordinate GPU ownership first'}
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
Set-Location $root
$python=Join-Path $root '.venv-baseline/Scripts/python.exe'
$buildPython=Join-Path $root '.venv-gx-build/Scripts/python.exe'
$driver='experiments/2026-12-05-gx-interaction-perf'
$source=Join-Path $root 'output/interaction-perf-diagnostic-source-v4'
$env:CARGO_INCREMENTAL='0'
$env:CARGO_TARGET_DIR=Join-Path $root 'output/build/cargo'
function Check([string]$Name) {
    if ($LASTEXITCODE -ne 0) {throw "$Name failed: $LASTEXITCODE"}
    Write-Output "$Name completed"
}
& $python "$driver/prepare_diagnostic.py" --baseline output/interaction-perf-e1-original --output $source *> output/interaction-perf-prepare-v4.log
Check 'prepare-v4'
Push-Location $source
try {
    & $buildPython -m maturin build --release --features window,perf-diagnostics --locked --offline --interpreter $python --out ../interaction-perf-diagnostic-wheels-v4 *> ../interaction-perf-diagnostic-build-v4.log
    Check 'diagnostic-build-v4'
} finally {Pop-Location}
& $python "$driver/run.py" --wheel output/interaction-perf-diagnostic-wheels-v3/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl --output output/interaction-perf-paired-D2-retry --probe --batches 1 --counts 0 100000 --actions stable control *> output/interaction-perf-paired-D2-retry.log
Check 'D2-retry'
& $python "$driver/summarize.py" output/interaction-perf-paired-D2-retry
Check 'D2-retry-summary'
& $python "$driver/run.py" --wheel output/interaction-perf-20261205-build/wheels/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl --output output/interaction-perf-paired-A2 --batches 1 --counts 0 100000 --actions stable control *> output/interaction-perf-paired-A2.log
Check 'A2'
& $python "$driver/summarize.py" output/interaction-perf-paired-A2
Check 'A2-summary'
# Unpack the diagnostic wheel by reusing the checked candidate packager;
# it changes only the Python layout variable for the candidate counterpart.
& $python "$driver/candidate.py" --wheel output/interaction-perf-diagnostic-wheels-v4/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl --output output/interaction-perf-e5-diagnostic-candidate *> output/interaction-perf-diagnostic-package.log
Check 'diagnostic-candidate'
& $python -m zipfile -e output/interaction-perf-diagnostic-wheels-v4/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl output/interaction-perf-diagnostic-artifact-v4
Check 'diagnostic-unpack-v4'
& $python "$driver/queue.py" --artifact output/interaction-perf-diagnostic-artifact-v4 --output output/interaction-perf-queue-v4 *> output/interaction-perf-queue-v4.log
Check 'queue-v4'
for ($batch=0; $batch -lt 3; $batch++) {
    foreach ($build in @('A','B')) {
        $artifact=if ($build -eq 'A') {'output/interaction-perf-diagnostic-artifact-v4'} else {'output/interaction-perf-e5-diagnostic-candidate/artifact'}
        $name="interaction-perf-e5-diagnostic-$build$batch"
        & $python "$driver/e5.py" --artifact $artifact --output "output/$name" --batch $batch --probe --cpu-clock --gc-probe *> "output/$name.log"
        Check $name
    }
}
& $python "$driver/prepare_native_probes.py" --source $source *> output/interaction-perf-native-prepare.log
Check 'native-prepare'
Push-Location $source
try {
    cargo test -p matplotlib-gx-core --release --features gpu-text --locked --offline --example native3d_window -- --test-threads=1 *> ../interaction-perf-c10-protocol.log
    Check 'c10-protocol'
    cargo run -p matplotlib-gx-core --release --locked --offline --example c10_interaction_probe *> ../interaction-perf-c10-warm.log
    Check 'c10-warm'
    for ($batch=0; $batch -lt 3; $batch++) {
        cargo run -p matplotlib-gx-core --release --locked --offline --example c10_interaction_probe -- --cold-overlap *> "../interaction-perf-c10-cold-$batch.log"
        Check "c10-cold-$batch"
    }
    cargo run -p matplotlib-gx-core --release --features gpu-text --locked --offline --example c10_drag_probe *> ../interaction-perf-c10-drag.log
    Check 'c10-drag'
} finally {Pop-Location}
