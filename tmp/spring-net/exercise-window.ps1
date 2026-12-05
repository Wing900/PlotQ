param([int]$ExperimentPid)
# Send only to our own demo HWND. Never move the user's global cursor or type into another app.
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class SpringInput {
  [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h, uint msg, IntPtr w, IntPtr l);
  [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr h);
}
'@
$handle = (Get-Process -Id $ExperimentPid).MainWindowHandle
if ($handle -eq [IntPtr]::Zero) { throw 'Demo window missing' }
function Send-DemoKey([int]$key, [int]$scan) {
    [SpringInput]::PostMessage($handle, 0x100, [IntPtr]::new($key), [IntPtr]::new(($scan -shl 16) -bor 1)) | Out-Null
    Start-Sleep -Milliseconds 100
    [SpringInput]::PostMessage($handle, 0x101, [IntPtr]::new($key), [IntPtr]::new(0xC0000001L -bor ($scan -shl 16))) | Out-Null
    Start-Sleep -Milliseconds 100
}
Send-DemoKey 0x52 0x13
& (Join-Path $PSScriptRoot 'capture-window.ps1') -ExperimentPid $ExperimentPid
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'gx.png') -Destination (Join-Path $PSScriptRoot 'gx-reset.png')
Send-DemoKey 0x20 0x39
Start-Sleep -Milliseconds 1000
Send-DemoKey 0x20 0x39
& (Join-Path $PSScriptRoot 'capture-window.ps1') -ExperimentPid $ExperimentPid
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'gx.png') -Destination (Join-Path $PSScriptRoot 'gx-resumed.png')
