# Read a cached-dense-prepare run record and print the prepare split.

param(
    [Parameter(Mandatory = $true)][string]$Path
)

$j = Get-Content $Path -Raw | ConvertFrom-Json
$p = $j.prepare_percentiles
$s = $j.split_percentiles
$sum = $s.validate.p50 + $s.reserve.p50 + $s.geometry.p50 + $s.instances.p50 +
       $s.legacy.p50 + $s.upload.p50 + $s.finish.p50
[pscustomobject]@{
    scene          = $j.scene
    arm            = $j.arm
    total_p50_ms   = [math]::Round($j.percentiles.p50 / 1e6, 3)
    total_p95_ms   = [math]::Round($j.percentiles.p95 / 1e6, 3)
    prepare_p50_ms = [math]::Round($p.p50 / 1e6, 3)
    prepare_p95_ms = [math]::Round($p.p95 / 1e6, 3)
    validate_ms    = [math]::Round($s.validate.p50 / 1e6, 3)
    reserve_ms     = [math]::Round($s.reserve.p50 / 1e6, 3)
    geometry_ms    = [math]::Round($s.geometry.p50 / 1e6, 3)
    instances_ms   = [math]::Round($s.instances.p50 / 1e6, 3)
    legacy_ms      = [math]::Round($s.legacy.p50 / 1e6, 3)
    upload_ms      = [math]::Round($s.upload.p50 / 1e6, 3)
    finish_ms      = [math]::Round($s.finish.p50 / 1e6, 3)
    split_sum_ms   = [math]::Round($sum / 1e6, 3)
    copies         = $j.counters.copies
    legacy_slots   = $j.counters.legacy_slots
    data_changed   = $j.counters.data_changed
    style_changed  = $j.counters.style_changed
} | Format-List
