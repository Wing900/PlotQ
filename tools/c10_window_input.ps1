param(
    [string]$Executable='output/build/cargo/release/examples/native3d_window.exe',
    [string]$OutputDir='output/c10-interaction/os-input',
    [ValidateRange(2,1000000)][int]$PointCount=3,
    [ValidateRange(20,2000)][int]$MovePauseMs=35
)
$ErrorActionPreference='Stop'
Add-Type -Path (Join-Path $PSScriptRoot 'c10_window_input.cs')
$out=(New-Item -Force -ItemType Directory $OutputDir).FullName
$tracePath=Join-Path $out 'events.csv'
$exe=(Resolve-Path $Executable).Path
$oldFocus=[C10Input]::GetForegroundWindow()
$oldPointer=[C10Input]::Cursor()
$oldDpi=[C10Input]::SetThreadDpiAwarenessContext([IntPtr](-4))
$checks=[Collections.Generic.List[object]]::new()
$held=$false
$helper=[IntPtr]::Zero
$p=$null
$hwnd=[IntPtr]::Zero
function Rows {
    if (Test-Path $tracePath) { @(Import-Csv $tracePath | Where-Object { $_.phase -and $_.seq }) }
}
function Last-Seq { $r=@(Rows); if ($r.Count) {[int]$r[-1].seq} else {0} }
function Wait-Row([scriptblock]$Condition,[int]$After=0,[int]$Timeout=5000) {
    $timer=[Diagnostics.Stopwatch]::StartNew()
    while ($timer.ElapsedMilliseconds -lt $Timeout) {
        $r=@(Rows | Where-Object { [int]$_.seq -gt $After } | Where-Object $Condition)
        if ($r.Count) {return $r[-1]}
        $p.Refresh(); if ($p.HasExited) {throw 'Test process exited while awaiting trace'}
        Start-Sleep -Milliseconds 20
    }
    throw "Timed out awaiting trace after seq $After"
}
function Guard([bool]$Foreground=$true) { [C10Input]::Guard($hwnd,[uint32]$p.Id,$Foreground) }
function Activate {
    Guard $false
    [C10Input]::Activate($hwnd,[uint32]$p.Id)
    Start-Sleep -Milliseconds 200
    Guard
}
function Mark([string]$Name,$Row) {
    $checks.Add([pscustomobject]@{case=$Name;seq=$Row.seq;kind=$Row.kind;phase=$Row.phase;status=$Row.status;passed=$true})
}
function Number([string]$s) { [double]::Parse($s,[cultureinfo]::InvariantCulture) }
function Move-First {
    Guard
    $view=@(Rows | Where-Object { $_.point_x -ne '' -and [int]$_.width -gt 0 })[-1]
    $origin=[C10Input]::Origin($hwnd)
    $x=$origin.X+[int][math]::Round((Number $view.point_x))
    $y=$origin.Y+[int][math]::Round((Number $view.point_y))
    if (![C10Input]::SetCursorPos($x,$y)) {throw 'SetCursorPos failed'}
    Start-Sleep -Milliseconds 90
    return [pscustomobject]@{X=$x;Y=$y}
}
function Begin-Drag {
    $position=Move-First
    $after=Last-Seq
    Guard
    [C10Input]::Button($true); $script:held=$true
    $row=Wait-Row { $_.record -eq 'event' -and $_.kind -eq 'press' -and $_.phase -eq 'Dragging' } $after
    if ([C10Input]::Capture($hwnd) -ne $hwnd) {throw 'winit window did not hold Win32 mouse capture'}
    return [pscustomobject]@{X=$position.X;Y=$position.Y;Row=$row}
}
function Release-Drag {
    Guard
    $after=Last-Seq
    [C10Input]::Button($false); $script:held=$false
    Wait-Row { $_.record -eq 'event' -and $_.kind -eq 'release' -and $_.phase -eq 'Pending' } $after
}
function Key([int]$Code) { Guard; [C10Input]::Key([ushort]$Code); Start-Sleep -Milliseconds 60 }
try {
    $p=Start-Process -FilePath $exe -ArgumentList "--picking-points $PointCount --picker tiles32 --trace-input `"$tracePath`"" -RedirectStandardOutput "$out/window.log" -RedirectStandardError "$out/errors.log" -PassThru
    $ready=Wait-Row { $_.kind -eq 'ready' } 0 15000
    $p.Refresh(); $hwnd=$p.MainWindowHandle
    if ($hwnd -eq [IntPtr]::Zero) {throw 'No test HWND'}
    Activate
    $bounds=[C10Input]::Bounds($hwnd)
    $dpi=[C10Input]::GetDpiForWindow($hwnd)
    $monitors=@([C10Input]::Monitors())
    Mark 'ready' $ready

    # Latency: actual winit move events through Win32, paced to produce separate frames.
    $drag=Begin-Drag
    $measureStart=Last-Seq
    for ($i=1;$i -le 160;$i++) {
        Guard
        [C10Input]::SetCursorPos($drag.X+($i%17),$drag.Y+($i%3)-1) | Out-Null
        Start-Sleep -Milliseconds $MovePauseMs
    }
    Start-Sleep -Milliseconds 150
    $measureEnd=Last-Seq
    $release=Release-Drag
    $accepted=Wait-Row { $_.record -eq 'frame' -and $_.phase -eq 'Idle' -and $_.status -eq 'Accepted' } ([int]$release.seq)
    Mark 'paced drag accepted' $accepted
    $latency=@(Rows | Where-Object { $_.record -eq 'frame' -and $_.kind -eq 'move' -and $_.phase -eq 'Dragging' -and [int]$_.seq -gt $measureStart -and [int]$_.seq -le $measureEnd })
    if ($latency.Count -lt 132) {throw "Only $($latency.Count) paced drag frames, need 132"}
    $measured=@($latency | Select-Object -Skip 12 -First 120)
    $measured | Export-Csv "$out/latency.csv" -NoTypeInformation
    $values=@($measured | ForEach-Object {Number $_.latency_ms} | Sort-Object)

    # Release outside client uses owner Reject so later test points stay visible.
    Key 0x44
    $drag=Begin-Drag
    $origin=[C10Input]::Origin($hwnd); $client=[C10Input]::Client($hwnd)
    [C10Input]::SetCursorPos($origin.X+$client.Right+24,$origin.Y+100) | Out-Null
    Start-Sleep -Milliseconds 90
    $outside=[C10Input]::Cursor()
    if ($outside.X -le $origin.X+$client.Right) {throw 'Pointer did not leave client'}
    $release=Release-Drag
    $rejected=Wait-Row { $_.record -eq 'frame' -and $_.phase -eq 'Idle' -and $_.status -eq 'Rejected' } ([int]$release.seq)
    Mark 'outside release captured and rejected' $rejected
    Key 0x41

    # Real focus transfer to a helper created by this harness.
    $drag=Begin-Drag
    $after=Last-Seq
    $helper=[C10Input]::FocusHelper()
    [C10Input]::SetForegroundWindow($helper) | Out-Null
    $focus=Wait-Row { $_.kind -eq 'focus_off' -and $_.phase -eq 'Idle' } $after
    [C10Input]::Button($false); $held=$false
    Mark 'focus loss cancels capture' $focus
    Activate
    [C10Input]::DestroyWindow($helper) | Out-Null; $helper=[IntPtr]::Zero

    $drag=Begin-Drag
    $after=Last-Seq
    [C10Input]::SetWindowPos($hwnd,[IntPtr]::Zero,0,0,$bounds.Right-$bounds.Left+40,$bounds.Bottom-$bounds.Top+20,0x16) | Out-Null
    $resized=Wait-Row { $_.kind -eq 'resize' -and $_.phase -eq 'Idle' } $after
    [C10Input]::Button($false); $held=$false
    Mark 'resize cancels capture' $resized

    $drag=Begin-Drag
    $after=Last-Seq
    [C10Input]::ShowWindow($hwnd,6) | Out-Null
    $minimized=Wait-Row { $_.phase -eq 'Idle' -and ($_.kind -eq 'focus_off' -or $_.kind -eq 'occluded' -or ($_.kind -eq 'resize' -and [int]$_.width -eq 0)) } $after
    [C10Input]::Button($false); $held=$false
    Mark 'minimize cancels capture' $minimized
    Activate
    Wait-Row { $_.record -eq 'frame' -and [int]$_.width -gt 0 -and $_.phase -eq 'Idle' } ([int]$minimized.seq) | Out-Null

    # Pending wheel cannot change camera, Esc cancels, old result cannot clear a new drag.
    $drag=Begin-Drag
    $release=Release-Drag
    $after=Last-Seq
    Guard; [C10Input]::Wheel(120)
    $wheel=Wait-Row { $_.kind -eq 'wheel' -and $_.phase -eq 'Pending' } $after
    if ($wheel.point_x -ne $release.point_x -or $wheel.point_y -ne $release.point_y) {throw 'Pending wheel changed camera'}
    Mark 'pending wheel locked' $wheel
    $after=Last-Seq; Key 0x1B
    $cancelled=Wait-Row { $_.kind -eq 'key' -and $_.phase -eq 'Idle' -and $_.status -eq 'Cancelled' } $after
    Mark 'Esc cancels pending' $cancelled
    $drag=Begin-Drag
    Start-Sleep -Milliseconds 750
    $after=Last-Seq
    Guard; [C10Input]::SetCursorPos($drag.X+3,$drag.Y-2) | Out-Null
    $still=Wait-Row { $_.kind -eq 'move' -and $_.phase -eq 'Dragging' } $after
    if ($still.request -ne $drag.Row.request) {throw 'Late owner result changed new capture'}
    if (!(Select-String "$out/window.log" -Pattern 'ignored late/unknown owner reply' -Quiet)) {throw 'No actual late owner reply observed'}
    Mark 'late reply preserves new drag' $still
    $release=Release-Drag
    Wait-Row { $_.record -eq 'frame' -and $_.phase -eq 'Idle' -and $_.status -eq 'Accepted' } ([int]$release.seq) | Out-Null

    # Verify actual idle wheel and overlap-cycle events.
    $after=Last-Seq; Guard; [C10Input]::Wheel(120)
    $wheel=Wait-Row { $_.kind -eq 'wheel' -and $_.phase -eq 'Idle' } $after
    Mark 'idle wheel received' $wheel
    Move-First | Out-Null
    Key 0x4F
    Move-First | Out-Null
    $before=@(Rows)[-1].selected
    $after=Last-Seq; Key 0x09
    $cycled=Wait-Row { $_.kind -eq 'key' -and $_.selected -ne '' -and $_.selected -ne $before } $after
    Mark 'overlap Tab cycles stable ID' $cycled

    # Multi-DPI hardware traversal is conditional on actually available monitors.
    $different=@($monitors | Where-Object { $_.DpiX -ne 0 -and $_.DpiX -ne $dpi })
    $dpiCoverage='Current monitor only; no distinct-DPI monitor available. Numeric scale 1/1.5/2 is a Rust adapter test.'
    if ($different.Count) {
        $drag=Begin-Drag; $after=Last-Seq; $dest=$different[0]
        [C10Input]::SetWindowPos($hwnd,[IntPtr]::Zero,$dest.Left+30,$dest.Top+30,0,0,0x15) | Out-Null
        $scaled=Wait-Row { $_.kind -eq 'dpi' -and $_.phase -eq 'Idle' } $after
        [C10Input]::Button($false); $held=$false
        Mark 'actual cross-monitor DPI cancels capture' $scaled
        $dpiCoverage='Actual cross-monitor DPI event received and cancelled capture.'
        Activate
    }
    $drag=Begin-Drag
    $after=Last-Seq
    Guard; [C10Input]::PostMessage($hwnd,0x10,[IntPtr]::Zero,[IntPtr]::Zero) | Out-Null
    if (!$p.WaitForExit(10000)) {throw 'WM_CLOSE did not exit test process'}
    $closed=@(Rows | Where-Object { [int]$_.seq -gt $after -and $_.kind -eq 'close' -and $_.phase -eq 'Idle' })
    if (!$closed.Count) {throw 'Close did not trace capture cancellation'}
    Mark 'close cancels capture and exits' $closed[-1]
    [C10Input]::Button($false); $held=$false
    if ($p.ExitCode -ne 0) {throw "Window failed with $($p.ExitCode)"}
    [pscustomobject]@{
        pid=$p.Id; dpi=$dpi; scale=$ready.scale; monitors=$monitors; dpi_coverage=$dpiCoverage;
        injection='SetCursorPos + SendInput buttons/keys/wheel; WM_CLOSE and window management';
        latency_endpoint='latest received winit move to submitted frame, tracing enabled';
        points=$PointCount; picker='tiles32'; move_pause_ms=$MovePauseMs;
        available_drag_frames=$latency.Count; warmups=12; measured=120;
        p50_ms=$values[59]; p95_ms=$values[113]; max_ms=$values[-1]; checks=$checks
    } | ConvertTo-Json -Depth 6 | Set-Content "$out/summary.json" -Encoding utf8
    $checks | Export-Csv "$out/checks.csv" -NoTypeInformation
    "OS checks=$($checks.Count); DPI=$dpi; drag P50=$($values[59]) ms P95=$($values[113]) ms; $dpiCoverage"
} finally {
    if ($held) {[C10Input]::Button($false)}
    if ($helper -ne [IntPtr]::Zero) {[C10Input]::DestroyWindow($helper) | Out-Null}
    if ($p) {
        $p.Refresh()
        if (!$p.HasExited) {
            if ($hwnd -ne [IntPtr]::Zero) {[C10Input]::PostMessage($hwnd,0x10,[IntPtr]::Zero,[IntPtr]::Zero) | Out-Null}
            if (!$p.WaitForExit(3000)) {$p.Kill();$p.WaitForExit()}
        }
    }
    [C10Input]::SetCursorPos($oldPointer.X,$oldPointer.Y) | Out-Null
    if ([C10Input]::IsWindow($oldFocus)) {[C10Input]::SetForegroundWindow($oldFocus) | Out-Null}
    if ($oldDpi -ne [IntPtr]::Zero) {[C10Input]::SetThreadDpiAwarenessContext($oldDpi) | Out-Null}
    $checks | Export-Csv "$out/checks.csv" -NoTypeInformation
}
