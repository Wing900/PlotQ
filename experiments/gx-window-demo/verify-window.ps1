# Historical window capture script. It expects the GPU line demo window and animation.
# It is not an acceptance gate; image correctness still requires explicit review.
param(
    [string]$Exe = (Join-Path $PSScriptRoot '..\..\output\build\cargo\debug\gx-window-demo.exe'),
    [string]$OutDir = (Join-Path $PSScriptRoot '..\..\tmp\gx-window-demo-verify')
)

$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing

Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public static class GxWindowProbe
{
    [StructLayout(LayoutKind.Sequential)]
    public struct RECT { public int Left, Top, Right, Bottom; }

    [StructLayout(LayoutKind.Sequential)]
    public struct POINT { public int X, Y; }

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern IntPtr FindWindow(string className, string windowName);

    [DllImport("user32.dll")]
    public static extern bool GetClientRect(IntPtr hwnd, out RECT rect);

    [DllImport("user32.dll")]
    public static extern bool ClientToScreen(IntPtr hwnd, ref POINT point);

    [DllImport("user32.dll")]
    public static extern bool SetWindowPos(IntPtr hwnd, IntPtr after, int x, int y, int cx, int cy, uint flags);

    [DllImport("user32.dll")]
    public static extern bool ShowWindow(IntPtr hwnd, int command);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern bool IsIconic(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr hwnd);

    [DllImport("user32.dll")]
    public static extern bool SetProcessDPIAware();

    public static void MakeTopmost(IntPtr hwnd)
    {
        SetWindowPos(hwnd, new IntPtr(-1), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0040);
    }

    public static void PlaceTopmost(IntPtr hwnd, int x, int y, int width, int height)
    {
        SetWindowPos(hwnd, new IntPtr(-1), x, y, width, height, 0x0040);
    }

    public static void ClearTopmost(IntPtr hwnd)
    {
        SetWindowPos(hwnd, new IntPtr(-2), 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010);
    }

    public static Rectangle ClientRectangle(IntPtr hwnd)
    {
        RECT rect;
        if (!GetClientRect(hwnd, out rect)) throw new InvalidOperationException("GetClientRect failed");
        POINT origin = new POINT { X = 0, Y = 0 };
        if (!ClientToScreen(hwnd, ref origin)) throw new InvalidOperationException("ClientToScreen failed");
        return new Rectangle(origin.X, origin.Y, rect.Right - rect.Left, rect.Bottom - rect.Top);
    }

    public static Bitmap Capture(Rectangle area)
    {
        Bitmap bitmap = new Bitmap(area.Width, area.Height, PixelFormat.Format32bppArgb);
        using (Graphics graphics = Graphics.FromImage(bitmap))
        {
            graphics.CopyFromScreen(area.Location, Point.Empty, area.Size, CopyPixelOperation.SourceCopy);
        }
        return bitmap;
    }

    public class Stats
    {
        public int Width;
        public int Height;
        public int Dark;
        public int NonWhite;
        public int MinX = -1;
        public int MinY = -1;
        public int MaxX = -1;
        public int MaxY = -1;
    }

    public static Stats Analyze(Bitmap bitmap)
    {
        const int margin = 8;
        Stats stats = new Stats { Width = bitmap.Width, Height = bitmap.Height };
        BitmapData data = bitmap.LockBits(
            new Rectangle(0, 0, bitmap.Width, bitmap.Height),
            ImageLockMode.ReadOnly,
            PixelFormat.Format32bppArgb);
        try
        {
            int byteCount = data.Stride * bitmap.Height;
            byte[] pixels = new byte[byteCount];
            Marshal.Copy(data.Scan0, pixels, 0, byteCount);
            for (int y = margin; y < bitmap.Height - margin; y++)
            {
                int row = y * data.Stride;
                for (int x = margin; x < bitmap.Width - margin; x++)
                {
                    int offset = row + x * 4;
                    byte b = pixels[offset + 0];
                    byte g = pixels[offset + 1];
                    byte r = pixels[offset + 2];
                    int luminance = (r * 299 + g * 587 + b * 114) / 1000;
                    if (luminance < 245) stats.NonWhite++;
                    if (luminance < 128)
                    {
                        stats.Dark++;
                        if (stats.MinX < 0 || x < stats.MinX) stats.MinX = x;
                        if (stats.MaxX < x) stats.MaxX = x;
                        if (stats.MinY < 0 || y < stats.MinY) stats.MinY = y;
                        if (stats.MaxY < y) stats.MaxY = y;
                    }
                }
            }
        }
        finally
        {
            bitmap.UnlockBits(data);
        }
        return stats;
    }

    public static int ChangedPixels(Bitmap left, Bitmap right)
    {
        if (left.Width != right.Width || left.Height != right.Height)
            throw new InvalidOperationException("bitmap sizes differ");
        BitmapData a = left.LockBits(new Rectangle(0, 0, left.Width, left.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        BitmapData b = right.LockBits(new Rectangle(0, 0, right.Width, right.Height), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
        int changed = 0;
        try
        {
            int countA = a.Stride * left.Height;
            int countB = b.Stride * right.Height;
            byte[] pixelsA = new byte[countA];
            byte[] pixelsB = new byte[countB];
            Marshal.Copy(a.Scan0, pixelsA, 0, countA);
            Marshal.Copy(b.Scan0, pixelsB, 0, countB);
            for (int y = 0; y < left.Height; y++)
            {
                int rowA = y * a.Stride;
                int rowB = y * b.Stride;
                for (int x = 0; x < left.Width; x++)
                {
                    int offsetA = rowA + x * 4;
                    int offsetB = rowB + x * 4;
                    int delta = Math.Abs(pixelsA[offsetA + 0] - pixelsB[offsetB + 0])
                              + Math.Abs(pixelsA[offsetA + 1] - pixelsB[offsetB + 1])
                              + Math.Abs(pixelsA[offsetA + 2] - pixelsB[offsetB + 2]);
                    if (delta > 12) changed++;
                }
            }
        }
        finally
        {
            left.UnlockBits(a);
            right.UnlockBits(b);
        }
        return changed;
    }
}
'@

[void][GxWindowProbe]::SetProcessDPIAware()
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null
$stdout = Join-Path $OutDir 'stdout.log'
$stderr = Join-Path $OutDir 'stderr.log'
Remove-Item -Force -ErrorAction SilentlyContinue $stdout, $stderr

$process = Start-Process -FilePath $Exe -PassThru -RedirectStandardOutput $stdout -RedirectStandardError $stderr
try {
    $hwnd = [IntPtr]::Zero
    for ($attempt = 0; $attempt -lt 100 -and $hwnd -eq [IntPtr]::Zero; $attempt++) {
        Start-Sleep -Milliseconds 100
        $process.Refresh()
        if ($process.MainWindowTitle -eq 'PlotQ Surface Demo - GPU line') {
            $hwnd = $process.MainWindowHandle
        }
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw 'demo window was not found' }

    [void][GxWindowProbe]::ShowWindow($hwnd, 5)
    [GxWindowProbe]::PlaceTopmost($hwnd, 40, 40, 1000, 700)
    [void][GxWindowProbe]::SetForegroundWindow($hwnd)
    Start-Sleep -Milliseconds 900

    $initialArea = [GxWindowProbe]::ClientRectangle($hwnd)
    $initial = [GxWindowProbe]::Capture($initialArea)
    $initial.Save((Join-Path $OutDir 'initial.png'), [System.Drawing.Imaging.ImageFormat]::Png)
    $initialStats = [GxWindowProbe]::Analyze($initial)

    Start-Sleep -Milliseconds 1100
    $animated = [GxWindowProbe]::Capture($initialArea)
    $animated.Save((Join-Path $OutDir 'animated.png'), [System.Drawing.Imaging.ImageFormat]::Png)
    $animatedStats = [GxWindowProbe]::Analyze($animated)
    $changed = [GxWindowProbe]::ChangedPixels($initial, $animated)

    [GxWindowProbe]::PlaceTopmost($hwnd, 40, 40, 760, 540)
    Start-Sleep -Milliseconds 900
    $resizedArea = [GxWindowProbe]::ClientRectangle($hwnd)
    $resized = [GxWindowProbe]::Capture($resizedArea)
    $resized.Save((Join-Path $OutDir 'resized.png'), [System.Drawing.Imaging.ImageFormat]::Png)
    $resizedStats = [GxWindowProbe]::Analyze($resized)

    [void][GxWindowProbe]::ShowWindow($hwnd, 6)
    Start-Sleep -Milliseconds 1200
    $minimized = [GxWindowProbe]::IsIconic($hwnd)
    [void][GxWindowProbe]::ShowWindow($hwnd, 9)
    [GxWindowProbe]::MakeTopmost($hwnd)
    Start-Sleep -Milliseconds 1000
    $restored = -not [GxWindowProbe]::IsIconic($hwnd)
    $restoredArea = [GxWindowProbe]::ClientRectangle($hwnd)
    $restoredBitmap = [GxWindowProbe]::Capture($restoredArea)
    $restoredBitmap.Save((Join-Path $OutDir 'restored.png'), [System.Drawing.Imaging.ImageFormat]::Png)
    $restoredStats = [GxWindowProbe]::Analyze($restoredBitmap)

    [pscustomobject]@{
        window = "0x{0:X}" -f $hwnd.ToInt64()
        initial_client = "$($initialStats.Width)x$($initialStats.Height)"
        initial_dark = $initialStats.Dark
        initial_bbox = "$($initialStats.MinX),$($initialStats.MinY) - $($initialStats.MaxX),$($initialStats.MaxY)"
        changed_pixels = $changed
        resized_client = "$($resizedStats.Width)x$($resizedStats.Height)"
        resized_dark = $resizedStats.Dark
        resized_bbox = "$($resizedStats.MinX),$($resizedStats.MinY) - $($resizedStats.MaxX),$($resizedStats.MaxY)"
        minimized_observed = $minimized
        restored_observed = $restored
        restored_client = "$($restoredStats.Width)x$($restoredStats.Height)"
        restored_dark = $restoredStats.Dark
    } | Format-List | Out-String | Write-Host

    [GxWindowProbe]::ClearTopmost($hwnd)
    [void]$process.CloseMainWindow()
    if (-not $process.WaitForExit(3000)) { Stop-Process -Id $process.Id -Force }
}
finally {
    if (-not $process.HasExited) { Stop-Process -Id $process.Id -Force }
    Write-Host '--- stdout ---'
    if (Test-Path $stdout) { Get-Content $stdout }
    Write-Host '--- stderr ---'
    if (Test-Path $stderr) { Get-Content $stderr }
}
