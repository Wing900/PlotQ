$ErrorActionPreference = 'Stop'
$evidenceRoot = $PSScriptRoot
$repoRoot = (Resolve-Path -LiteralPath (Join-Path $evidenceRoot '..\..')).Path
$manifestPath = Join-Path $evidenceRoot 'Cargo.toml'
$audit = Get-Content -LiteralPath (Join-Path $evidenceRoot 'disk-audit.json') -Raw | ConvertFrom-Json
$allowedTemp = @([IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'Temp')), 'C:\Windows\Temp')
$gxRoots = @()
foreach ($row in $audit.rows) {
    $candidate = [IO.Path]::GetFullPath($row.path)
    if ((Split-Path -Leaf $candidate) -notlike 'gx-*') { continue }
    if ((Split-Path -Parent $candidate) -notin $allowedTemp) { throw "Unexpected PlotQ path: $candidate" }
    if (-not (Test-Path -LiteralPath $candidate)) { continue }
    $resolved = (Resolve-Path -LiteralPath $candidate).Path
    if ($resolved -ne $candidate) { throw "Resolved path mismatch: $candidate" }
    if ((Get-Item -LiteralPath $resolved -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Reparse root: $resolved" }
    $gxRoots += $resolved
}
$targets = @()
foreach ($gxRoot in $gxRoots) {
    $names = @(Get-ChildItem -LiteralPath $gxRoot -Force | Select-Object -ExpandProperty Name)
    $unexpected = @($names | Where-Object { $_ -notin @('debug','release','.rustc_info.json','CACHEDIR.TAG','tmp') })
    if ((Test-Path -LiteralPath (Join-Path $gxRoot '.rustc_info.json')) -and $unexpected.Count -eq 0) { $targets += $gxRoot }
    $child = Join-Path $gxRoot 'target'
    if ((Test-Path -LiteralPath (Join-Path $child '.rustc_info.json')) -and
        -not ((Get-Item -LiteralPath $child -Force).Attributes -band [IO.FileAttributes]::ReparsePoint)) { $targets += $child }
}
$cpaRoot = [IO.Path]::GetFullPath((Join-Path $env:LOCALAPPDATA 'Programs\CLIProxyAPI'))
$logRoots = @((Join-Path $cpaRoot 'logs'), (Join-Path $cpaRoot 'auths\logs'))
$cutoff = (Get-Date).AddHours(-24)
$logs = @()
foreach ($logRoot in $logRoots) {
    if (-not (Test-Path -LiteralPath $logRoot)) { continue }
    if ((Resolve-Path -LiteralPath $logRoot).Path -ne $logRoot) { throw "Resolved log mismatch: $logRoot" }
    if ((Get-Item -LiteralPath $logRoot -Force).Attributes -band [IO.FileAttributes]::ReparsePoint) { throw "Reparse logs: $logRoot" }
    $files = @(Get-ChildItem -LiteralPath $logRoot -File -Force | Where-Object { $_.Extension -eq '.log' })
    $preserve = @($files | Sort-Object LastWriteTime -Descending | Select-Object -First 2 -ExpandProperty FullName)
    $logs += @($files | Where-Object { $_.LastWriteTime -lt $cutoff -and $_.Name -ne 'main.log' -and $_.FullName -notin $preserve })
}
$before = (Get-PSDrive C).Free
$plan = [pscustomobject]@{Time=(Get-Date).ToString('o'); FreeBefore=$before; CargoTargets=$targets; OldLogFiles=@($logs | Select-Object FullName,Length)}
$plan | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath (Join-Path $evidenceRoot 'cleanup-plan.json') -Encoding utf8
$failures = @()
foreach ($target in $targets) {
    $fullTarget = [IO.Path]::GetFullPath($target)
    $owner = @($gxRoots | Where-Object { $fullTarget -eq $_ -or $fullTarget.StartsWith($_ + '\', [StringComparison]::OrdinalIgnoreCase) })
    if ($owner.Count -ne 1) { throw "Target outside approved PlotQ root: $fullTarget" }
    & cargo clean --manifest-path $manifestPath --target-dir $fullTarget
    if ($LASTEXITCODE -ne 0) { $failures += "cargo clean: $fullTarget" }
}
$artifactBytes = 0L
$artifactCount = 0
$extensions = @('.pdb','.rlib','.rmeta','.pyd','.whl','.dll','.obj','.o','.lib','.exe')
foreach ($gxRoot in $gxRoots) {
    $artifacts = @(Get-ChildItem -LiteralPath $gxRoot -File -Recurse -Force -ErrorAction SilentlyContinue | Where-Object { $_.Extension -in $extensions })
    foreach ($file in $artifacts) {
        $fullFile = [IO.Path]::GetFullPath($file.FullName)
        if (-not $fullFile.StartsWith($gxRoot + '\', [StringComparison]::OrdinalIgnoreCase)) { throw "File outside PlotQ root: $fullFile" }
        try {
            Remove-Item -LiteralPath $fullFile -Force -ErrorAction Stop
            $artifactBytes += $file.Length
            $artifactCount++
        } catch { $failures += "Artifact: $fullFile ($($_.Exception.Message))" }
    }
}
$logBytes = 0L
$logCount = 0
foreach ($file in $logs) {
    $fullFile = [IO.Path]::GetFullPath($file.FullName)
    if ((Split-Path -Parent $fullFile) -notin $logRoots) { throw "File outside approved log roots: $fullFile" }
    try {
        Remove-Item -LiteralPath $fullFile -Force -ErrorAction Stop
        $logBytes += $file.Length
        $logCount++
    } catch { $failures += "Log: $fullFile ($($_.Exception.Message))" }
}
$after = (Get-PSDrive C).Free
$result = [pscustomobject]@{FreeBefore=$before;FreeAfter=$after;FreedBytes=$after-$before;CargoTargets=$targets.Count;OtherArtifactsRemoved=$artifactCount;OtherArtifactBytes=$artifactBytes;LogsRemoved=$logCount;LogBytes=$logBytes;Failures=$failures}
$result | ConvertTo-Json -Depth 4 | Set-Content -LiteralPath (Join-Path $evidenceRoot 'cleanup-result.json') -Encoding utf8
$result | ConvertTo-Json -Depth 4
