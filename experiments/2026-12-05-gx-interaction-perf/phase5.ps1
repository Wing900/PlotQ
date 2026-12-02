param([switch]$Run)
$ErrorActionPreference='Stop'
if (-not $Run) {throw 'Explicit -Run required; coordinate GPU ownership first'}
$root=(Resolve-Path (Join-Path $PSScriptRoot '../..')).Path
Set-Location $root
$python=Join-Path $root '.venv-baseline/Scripts/python.exe'
$buildPython=Join-Path $root '.venv-gx-build/Scripts/python.exe'
$driver='experiments/2026-12-05-gx-interaction-perf'
$source=Join-Path $root 'output/interaction-perf-diagnostic-source-v5'
$env:CARGO_INCREMENTAL='0'
$env:CARGO_TARGET_DIR=Join-Path $root 'output/build/cargo'
function Check([string]$Name) {
    if ($LASTEXITCODE -ne 0) {throw "$Name failed: $LASTEXITCODE"}
    Write-Output "$Name completed"
}
& $python "$driver/prepare_diagnostic.py" --baseline output/interaction-perf-e1-original --output $source *> output/interaction-perf-prepare-v5.log
Check 'prepare-v5'
Push-Location $source
try {
    & $buildPython -m maturin build --release --features window,perf-diagnostics --locked --offline --interpreter $python --out ../interaction-perf-diagnostic-wheels-v5 *> ../interaction-perf-diagnostic-build-v5.log
    Check 'diagnostic-build-v5'
} finally {Pop-Location}
& $python -m zipfile -e output/interaction-perf-diagnostic-wheels-v5/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl output/interaction-perf-diagnostic-artifact-v5
Check 'diagnostic-unpack-v5'
& $python "$driver/queue.py" --artifact output/interaction-perf-diagnostic-artifact-v5 --output output/interaction-perf-queue-v5 *> output/interaction-perf-queue-v5.log
Check 'queue-v5'
for ($batch=0; $batch -lt 3; $batch++) {
    foreach ($n in @(0,100000)) {
        foreach ($mode in @('static','position','text')) {
            $order=if ($batch%2 -eq 0) {@('A','B')} else {@('B','A')}
            foreach ($build in $order) {
                $artifact=if ($build -eq 'A') {'output/interaction-perf-e1-original/artifact'} else {'output/interaction-perf-e5-candidate/artifact'}
                $name="interaction-perf-e5-isolated-$build$batch-$n-$mode"
                & $python "$driver/e5.py" --artifact $artifact --output "output/$name" --batch $batch --counts $n --modes $mode *> "output/$name.log"
                Check $name
            }
        }
    }
}
