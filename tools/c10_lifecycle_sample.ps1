param(
    [string]$Executable = 'output/build/cargo/release/examples/c10_drag_probe.exe',
    [string]$OutputDir = 'output/c10-interaction'
)
$ErrorActionPreference = 'Stop'
$exe = (Resolve-Path $Executable).Path
$out = (New-Item -Force -ItemType Directory $OutputDir).FullName
$class = 'Win32_PerfFormattedData_GPUPerformanceCounters_GPUProcessMemory'
$haveGpuClass = $false
try { Get-CimClass -ClassName $class | Out-Null; $haveGpuClass = $true }
catch { $gpuStatus = $_.Exception.Message }
$p = Start-Process -FilePath $exe -ArgumentList '--lifecycle' -RedirectStandardOutput "$out/lifecycle.csv" -RedirectStandardError "$out/lifecycle-errors.log" -PassThru
$clock = [Diagnostics.Stopwatch]::StartNew()
$samples = [Collections.Generic.List[object]]::new()
try {
    if ($haveGpuClass) {
        try {
            $gpu = Get-CimInstance -ClassName $class -Filter "Name LIKE 'pid_$($p.Id)_%'" | Select-Object Name,DedicatedUsage,SharedUsage
            if ($gpu) {
                $gpu | Export-Csv "$out/lifecycle-gpu.csv" -NoTypeInformation
                $gpuStatus = 'PID instance observed in one query'
            } else { $gpuStatus = 'Class available; no matching PID instance observed' }
        } catch { $gpuStatus = $_.Exception.Message }
    }
    while ($clock.Elapsed.TotalSeconds -lt 60) {
        $p.Refresh()
        if ($p.HasExited) { break }
        $samples.Add([pscustomobject]@{ elapsed_ms = $clock.ElapsedMilliseconds; private_bytes = $p.PrivateMemorySize64; working_bytes = $p.WorkingSet64 })
        Start-Sleep -Milliseconds 40
    }
    if (!$p.HasExited) { throw 'Lifecycle probe exceeded sampling watchdog' }
    $p.WaitForExit()
    if ($p.ExitCode -ne 0) { throw "Lifecycle probe failed: $($p.ExitCode); see lifecycle-errors.log" }
} finally {
    if (!$p.HasExited) { $p.Kill(); $p.WaitForExit() }
    $samples | Export-Csv "$out/lifecycle-process.csv" -NoTypeInformation
    $gpuStatus | Set-Content "$out/lifecycle-gpu-status.log"
}
