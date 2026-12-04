param([string] $EvidenceDirectory)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class GxWindowAcceptance {
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindow(string cls, string title);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    public static IntPtr Find(int expectedPid) {
        IntPtr hwnd = FindWindow(null, "PlotQ primitives");
        uint pid;
        GetWindowThreadProcessId(hwnd, out pid);
        return pid == expectedPid ? hwnd : IntPtr.Zero;
    }
    [StructLayout(LayoutKind.Sequential)] public struct Rect { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr hwnd, out Rect rect);
    [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr hwnd, int command);
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd, IntPtr dc, uint flags);
    [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wp, IntPtr lp);
}
'@
[GxWindowAcceptance]::SetThreadDpiAwarenessContext([IntPtr](-4)) | Out-Null
$root = (Resolve-Path -LiteralPath (Join-Path $PSScriptRoot '..')).Path
$evidence = if ($EvidenceDirectory) { $EvidenceDirectory } else { Join-Path $root 'output/primitives-acceptance' }
New-Item -ItemType Directory -Force -Path $evidence | Out-Null
$binary = Join-Path $root 'output/build/cargo/debug/examples/primitives.exe'
$process = Start-Process -FilePath $binary -WorkingDirectory $root -WindowStyle Hidden -PassThru -RedirectStandardOutput (Join-Path $evidence 'window.stdout.log') -RedirectStandardError (Join-Path $evidence 'window.stderr.log')
try {
    $deadline = [DateTime]::UtcNow.AddSeconds(20)
    do {
        Start-Sleep -Milliseconds 100
        $process.Refresh()
        $hwnd = [GxWindowAcceptance]::Find($process.Id)
        if ($process.HasExited) { throw "Demo exited: $($process.ExitCode)" }
    } while ($hwnd -eq [IntPtr]::Zero -and [DateTime]::UtcNow -lt $deadline)
    if ($hwnd -eq [IntPtr]::Zero) { throw 'No native window appeared' }
    [GxWindowAcceptance]::ShowWindow($hwnd, 9) | Out-Null
    function Capture([string] $name) {
        $rect = New-Object GxWindowAcceptance+Rect
        if (-not [GxWindowAcceptance]::GetClientRect($hwnd, [ref]$rect)) { throw 'Client rectangle unavailable' }
        $bitmap = New-Object Drawing.Bitmap($rect.Right, $rect.Bottom)
        $graphics = [Drawing.Graphics]::FromImage($bitmap)
        try {
            $dc = $graphics.GetHdc()
            try {
                if (-not [GxWindowAcceptance]::PrintWindow($hwnd, $dc, 3)) { throw 'Window capture failed' }
            } finally { $graphics.ReleaseHdc($dc) }
            $bitmap.Save((Join-Path $evidence "$name.png"), [Drawing.Imaging.ImageFormat]::Png)
        } finally { $graphics.Dispose(); $bitmap.Dispose() }
    }
    function Key([int] $virtualKey, [long] $scan) {
        [GxWindowAcceptance]::PostMessage($hwnd, 0x100, [IntPtr]$virtualKey, [IntPtr]($scan * 65536 + 1)) | Out-Null
        Start-Sleep -Milliseconds 180
        [GxWindowAcceptance]::PostMessage($hwnd, 0x101, [IntPtr]$virtualKey, [IntPtr]($scan * 65536 + 3221225473)) | Out-Null
        Start-Sleep -Milliseconds 250
    }
    Start-Sleep -Milliseconds 1500
    Capture 'initial'
    Start-Sleep -Milliseconds 450
    Capture 'animated'
    Key 68 32
    Capture 'hidden-mesh'
    Key 67 46
    Capture 'cleared'
    $process.Refresh()
    if ($process.HasExited) { throw 'Demo exited during interactions' }
    $process.CloseMainWindow() | Out-Null
    if (-not $process.WaitForExit(5000)) { throw 'Window did not exit after close request' }
    "exit_code=$($process.ExitCode)" | Set-Content -LiteralPath (Join-Path $evidence 'window-result.txt')
    if ($process.ExitCode -ne 0) { throw "Demo failed: $($process.ExitCode)" }
} finally {
    if (-not $process.HasExited) { Stop-Process -Id $process.Id }
}
