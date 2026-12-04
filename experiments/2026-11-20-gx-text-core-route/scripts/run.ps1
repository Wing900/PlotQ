# Run the PlotQ text core route experiment.
#
# The experiment is a separate workspace whose only product dependency is a
# path dependency on `src-core/plotq-core`, so nothing here can change the
# product. Every suite writes under `output/<date>/gx-text-core-route/<run-id>/`
# and refuses to reuse a directory that already holds a `protected-before.json`
# from a different source fingerprint.
#
# Examples:
#   .\scripts\run.ps1 all                 # every suite, in the fixed order
#   .\scripts\run.ps1 restore             # the change-and-restore pixel check
#   .\scripts\run.ps1 all -RunId repeat-01
#   .\scripts\run.ps1 audit               # only the independent audit
[CmdletBinding()]
param(
    [Parameter(Position = 0)]
    [ValidateSet('all', 'oracle', 'clip', 'indirect', 'capacity', 'updates',
        'lifecycle', 'stream', 'restore', 'diagnose', 'baseline', 'audit')]
    [string]$Suite = 'all',

    # The run id is the directory name the task document fixes:
    # output/<date>/gx-text-core-route/<run-id>/
    [string]$RunId = (Get-Date -Format 'yyyyMMdd-HHmmss'),

    [string]$Date = (Get-Date -Format 'yyyy-MM-dd'),

    [switch]$Offline
)

$ErrorActionPreference = 'Stop'

# $PSScriptRoot is <repo>/experiments/<crate>/scripts, so the crate is one level
# up and the repo root is three.
$crateDir = Split-Path -Parent $PSScriptRoot
$repoRoot = Split-Path -Parent (Split-Path -Parent $crateDir)
$outDir = Join-Path $repoRoot "output/$Date/gx-text-core-route/$RunId"

if (-not (Test-Path $crateDir)) {
    throw "experiment crate not found at $crateDir"
}

Write-Host "repo    : $repoRoot"
Write-Host "crate   : $crateDir"
Write-Host "suite   : $Suite"
Write-Host "out     : $outDir"

# The protected-files manifest is written by the runner itself, so this script
# does not touch product sources; it only verifies afterwards that they did not
# move.
$boundaryBefore = & git -C $repoRoot diff --stat -- src-core tests Cargo.toml Cargo.lock

if ($Suite -eq 'audit') {
    python (Join-Path $PSScriptRoot 'audit.py') $outDir
    exit $LASTEXITCODE
}

$cargoArgs = @(
    'run', '--release'
)
if ($Offline) {
    $cargoArgs += '--offline'
}
$cargoArgs += @(
    '--manifest-path', (Join-Path $crateDir 'Cargo.toml'),
    '--', 'run', '--suite', $Suite, '--out', $outDir
)

Push-Location $repoRoot
try {
    & cargo @cargoArgs
    $runExit = $LASTEXITCODE
} finally {
    Pop-Location
}

$boundaryAfter = & git -C $repoRoot diff --stat -- src-core tests Cargo.toml Cargo.lock
if ($boundaryBefore -ne $boundaryAfter) {
    Write-Host ''
    Write-Host 'WRITE BOUNDARY MOVED' -ForegroundColor Red
    Write-Host "before: $boundaryBefore"
    Write-Host "after : $boundaryAfter"
    Write-Host 'The experiment must not change product sources. Investigate before trusting the run.'
    exit 3
}

Write-Host ''
Write-Host "boundary unchanged: $($boundaryAfter | Select-Object -Last 1)"

if (Test-Path (Join-Path $outDir 'runs')) {
    Write-Host ''
    Write-Host 'independent audit'
    python (Join-Path $PSScriptRoot 'audit.py') $outDir
    $auditExit = $LASTEXITCODE
} else {
    $auditExit = 0
}

if ($runExit -ne 0) { exit $runExit }
exit $auditExit
