param([Parameter(Mandatory = $true)][string]$Path)
$j = Get-Content $Path -Raw | ConvertFrom-Json
$s = $j.split_percentiles
"geometry p50 ms: $([math]::Round($s.geometry.p50 / 1e6, 3))"
"  per-line call p50 ms: $([math]::Round($s.geometry_scan.p50 / 1e6, 3))"
"    prepare cache p50 ms: $([math]::Round($s.geometry_prepare.p50 / 1e6, 3))"
"    resource bookkeeping p50 ms: $([math]::Round(($s.geometry_scan.p50 - $s.geometry_prepare.p50) / 1e6, 3))"
"  plan and packing p50 ms: $([math]::Round(($s.geometry.p50 - $s.geometry_scan.p50) / 1e6, 3))"
"prepare p50 ms: $([math]::Round($j.prepare_percentiles.p50 / 1e6, 3))"
