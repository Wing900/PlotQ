$dirs = @(
  'e6-e63b-r0', 'e6-e63b-r1', 'e6-e63b-r2',
  'e6-e63b-r3', 'e6-e63b-r4', 'e6-e63b-r5'
)
$rows = @()
foreach ($dir in $dirs) {
  $path = "../../output/2026-11-14/$dir/runs/cached-n5000-transparent-dense.c0.r$($dir.Substring($dir.Length - 1)).json"
  if (-not (Test-Path $path)) { continue }
  $j = Get-Content $path -Raw | ConvertFrom-Json
  $s = $j.split_percentiles
  $rows += [pscustomobject]@{
    dir        = $dir
    prepare    = [math]::Round($j.prepare_percentiles.p50 / 1e6, 3)
    total      = [math]::Round($j.percentiles.p50 / 1e6, 3)
    validate   = [math]::Round($s.validate.p50 / 1e6, 3)
    reserve    = [math]::Round($s.reserve.p50 / 1e6, 3)
    geometry   = [math]::Round($s.geometry.p50 / 1e6, 3)
    g_prepare  = [math]::Round($s.geometry_prepare.p50 / 1e6, 3)
    instances  = [math]::Round($s.instances.p50 / 1e6, 3)
    legacy     = [math]::Round($s.legacy.p50 / 1e6, 3)
    upload     = [math]::Round($s.upload.p50 / 1e6, 3)
  }
}
$rows | Format-Table -AutoSize
$median = {
  param($values)
  $sorted = $values | Sort-Object
  $mid = [int][math]::Floor($sorted.Count / 2)
  if ($sorted.Count % 2 -eq 0) {
    [math]::Round(($sorted[$mid - 1] + $sorted[$mid]) / 2, 3)
  } else {
    $sorted[$mid]
  }
}
"median prepare: $(& $median $rows.prepare)"
"median total:   $(& $median $rows.total)"
"median validate:$(& $median $rows.validate)"
"median reserve: $(& $median $rows.reserve)"
"median geometry:$(& $median $rows.geometry)"
"median g_prep:  $(& $median $rows.g_prepare)"
"median instances:$(& $median $rows.instances)"
"median legacy:  $(& $median $rows.legacy)"
"median upload:  $(& $median $rows.upload)"
