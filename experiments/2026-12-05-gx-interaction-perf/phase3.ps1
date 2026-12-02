param([switch]$Run)
$ErrorActionPreference='Stop'
if (-not $Run) {throw 'Explicit -Run required; coordinate GPU ownership first'}
$root=Resolve-Path (Join-Path $PSScriptRoot '../..')
Set-Location $root
$python=Join-Path $root '.venv-baseline/Scripts/python.exe'
$driver='experiments/2026-12-05-gx-interaction-perf'
$wheels=@{
 A='output/interaction-perf-20261205-build/wheels/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl'
 B='output/interaction-perf-e5-candidate/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl'
 D='output/interaction-perf-diagnostic-wheels-v3/matplotlib_gx-0.1.0-cp312-cp312-win_amd64.whl'
}
for ($batch=0; $batch -lt 3; $batch++) {
    $order=@(@('A','B','D'),@('D','A','B'),@('B','D','A'))[$batch]
    foreach ($build in $order) {
        $name="interaction-perf-paired-$build$batch"
        $arguments=@("$driver/run.py",'--wheel',$wheels[$build],'--output',"output/$name",'--batches','1','--counts','0','100000','--actions','stable','control')
        if ($build -eq 'D') {$arguments+='--probe'}
        & $python @arguments *> "output/$name.log"
        if ($LASTEXITCODE -ne 0) {throw "$name failed: $LASTEXITCODE"}
        & $python "$driver/summarize.py" "output/$name"
        if ($LASTEXITCODE -ne 0) {throw "$name summary failed"}
        Write-Output "$name completed"
    }
}
