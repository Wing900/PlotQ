param(
    [ValidateSet('helix', 'surface')]
    [string]$Example = 'helix'
)

$projectRoot = Split-Path -Parent $PSScriptRoot
$interpreter = Join-Path $projectRoot '.venv-baseline/Scripts/python.exe'
$artifact = Join-Path $projectRoot 'output/math-m6/release-v7/artifact'
if (-not (Test-Path -LiteralPath $interpreter) -or -not (Test-Path -LiteralPath $artifact)) {
    throw 'The M6 interpreter/release artifact is missing; see reports/math-m6-merge.md.'
}
$previousPythonPath = $env:PYTHONPATH
$previousNoUserSite = $env:PYTHONNOUSERSITE
try {
    $env:PYTHONPATH = $artifact
    $env:PYTHONNOUSERSITE = '1'
    & $interpreter (Join-Path $projectRoot "examples/math_3d_${Example}_window.py")
    if ($LASTEXITCODE -ne 0) { throw "PlotQ 3D example exited with code $LASTEXITCODE" }
}
finally {
    $env:PYTHONPATH = $previousPythonPath
    $env:PYTHONNOUSERSITE = $previousNoUserSite
}
