param([int]$ExperimentPid)
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class SpringWindow {
  [StructLayout(LayoutKind.Sequential)] public struct Rect { public int L,T,R,B; }
  [StructLayout(LayoutKind.Sequential)] public struct Point { public int X,Y; }
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out Rect r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint flags);
  [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
}
'@
[SpringWindow]::SetThreadDpiAwarenessContext([IntPtr]::new(-4)) | Out-Null
$experiment = Get-Process -Id $ExperimentPid
$handle = $experiment.MainWindowHandle
$rect = New-Object SpringWindow+Rect
[SpringWindow]::GetClientRect($handle, [ref]$rect) | Out-Null
$bitmap = New-Object System.Drawing.Bitmap($rect.R, $rect.B)
$graphics = [System.Drawing.Graphics]::FromImage($bitmap)
$dc = $graphics.GetHdc()
[SpringWindow]::PrintWindow($handle, $dc, 3) | Out-Null
$graphics.ReleaseHdc($dc)
$bitmap.Save((Join-Path $PSScriptRoot 'gx.png'))
$graphics.Dispose()
$bitmap.Dispose()
[pscustomobject]@{Width=$rect.R; Height=$rect.B} | ConvertTo-Json
