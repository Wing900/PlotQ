param(
    [ValidateSet('integral', 'statistics', 'fields', 'log')]
    [string]$Example = 'integral'
)

$projectRoot = Split-Path -Parent $PSScriptRoot
$interpreter = Join-Path $projectRoot '.venv-baseline/Scripts/python.exe'
$artifact = Join-Path $projectRoot 'output/math-m5/release-v5/artifact'
if (-not (Test-Path -LiteralPath $interpreter) -or -not (Test-Path -LiteralPath $artifact)) {
    throw 'The verified interpreter/release artifact is missing; see reports/math-m5-merge.md.'
}
$previousPythonPath = $env:PYTHONPATH
$previousNoUserSite = $env:PYTHONNOUSERSITE
try {
    $env:PYTHONPATH = $artifact
    $env:PYTHONNOUSERSITE = '1'
    & $interpreter (Join-Path $projectRoot "examples/math_${Example}_window.py")
    if ($LASTEXITCODE -ne 0) { throw "PlotQ example exited with code $LASTEXITCODE" }
}
finally {
    $env:PYTHONPATH = $previousPythonPath
    $env:PYTHONNOUSERSITE = $previousNoUserSite
}
