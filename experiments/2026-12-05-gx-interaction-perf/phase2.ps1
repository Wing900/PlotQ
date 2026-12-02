param([switch]$Run)
$ErrorActionPreference='Stop'
if (-not $Run) {throw 'Explicit -Run required; coordinate GPU ownership before starting'}
$root=Resolve-Path (Join-Path $PSScriptRoot '../..')
Set-Location $root
$python=Join-Path $root '.venv-baseline/Scripts/python.exe'
$driver='experiments/2026-12-05-gx-interaction-perf'
$original='output/interaction-perf-e1-original/artifact'
$candidate='output/interaction-perf-e5-candidate/artifact'
function Invoke-Experiment([string]$Name,[string[]]$Arguments) {
    & $python @Arguments *> "output/$Name.log"
    if ($LASTEXITCODE -ne 0) {throw "$Name failed: exit $LASTEXITCODE"}
    Write-Output "$Name completed"
}
Invoke-Experiment 'interaction-perf-e5-A0' @("$driver/e5.py",'--artifact',$original,'--output','output/interaction-perf-e5-A0','--batch','0')
Invoke-Experiment 'interaction-perf-candidate-package' @("$driver/candidate.py",'--wheel','output/interaction-perf-20261205-build/wheels/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl','--output','output/interaction-perf-e5-candidate')
foreach ($pair in @(@('B','0'),@('B','1'),@('A','1'),@('A','2'),@('B','2'))) {
    $build=$pair[0]; $batch=$pair[1]
    $artifact=if ($build -eq 'A') {$original} else {$candidate}
    $name="interaction-perf-e5-$build$batch"
    Invoke-Experiment $name @("$driver/e5.py",'--artifact',$artifact,'--output',"output/$name",'--batch',$batch)
}
Invoke-Experiment 'interaction-perf-oracle-A' @("$driver/oracle.py",'--artifact',$original,'--output','output/interaction-perf-oracle-A')
Invoke-Experiment 'interaction-perf-oracle-B' @("$driver/oracle.py",'--artifact',$candidate,'--output','output/interaction-perf-oracle-B')
Invoke-Experiment 'interaction-perf-window-A' @("$driver/window.py",'--artifact',$original,'--output','output/interaction-perf-window-A')
Invoke-Experiment 'interaction-perf-window-B' @("$driver/window.py",'--artifact',$candidate,'--output','output/interaction-perf-window-B','--counts','100000','--styles','uniform')
