param([string] $OutputPath)
$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$files = foreach ($folder in @('src-core/plotq', 'playground')) {
    Get-ChildItem -LiteralPath (Join-Path $root $folder) -Recurse -File -Filter '*.rs' |
        Where-Object { $_.FullName -notmatch '\\target\\' } |
        ForEach-Object {
            [pscustomobject]@{
                path = [IO.Path]::GetRelativePath($root, $_.FullName)
                lines = [IO.File]::ReadAllLines($_.FullName).Length
            }
        }
}
# Frozen cross-directory adapter baselines; count regardless of enabled features.
# 45 pre-primitive adapters + 44 primitive adapters, recorded in plotq-app.md.
$legacyAdapters = 89
# Shared FrameReadback base 40 + readback profiling 74 net physical lines.
$readbackAdapter = 114
$total = [int](($files | Measure-Object -Property lines -Sum).Sum + $legacyAdapters + $readbackAdapter)
$result = [pscustomobject]@{
    files = @($files)
    legacy_cross_directory_adapters = $legacyAdapters
    readback_adapter = $readbackAdapter
    total = $total
    limit = 7000
    remaining = 7000 - $total
}
if ($OutputPath) {
    $result | ConvertTo-Json -Depth 5 | Set-Content -LiteralPath $OutputPath -Encoding utf8
}
$result | Select-Object total, limit, remaining | Format-Table -AutoSize
if ($total -gt 7000) { throw "PlotQ glue exceeds 7000 physical Rust lines: $total" }
