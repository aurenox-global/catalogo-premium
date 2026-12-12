Add-Type @"
using System;
using System.Runtime.InteropServices;
public class U {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, uint dx, uint dy, uint d, IntPtr e);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
}
"@
Add-Type -AssemblyName System.Drawing
$p = Get-Process Catalogo -ErrorAction SilentlyContinue | Sort-Object StartTime -Descending | Select-Object -First 1
if (-not $p) { Write-Output "no corre"; exit 1 }
$h = $p.MainWindowHandle
[U]::ShowWindow($h, 9) | Out-Null
[U]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 700
$r = New-Object U+RECT
[U]::GetWindowRect($h, [ref]$r) | Out-Null
$relX = 447; $relY = 181
[U]::SetCursorPos($r.L + $relX, $r.T + $relY) | Out-Null
Start-Sleep -Milliseconds 300
[U]::mouse_event(0x0002, 0, 0, 0, [IntPtr]::Zero)
Start-Sleep -Milliseconds 80
[U]::mouse_event(0x0004, 0, 0, 0, [IntPtr]::Zero)
Start-Sleep -Milliseconds 2500
$w = New-Object -ComObject WScript.Shell
$w.SendKeys('{ESC}')
Start-Sleep -Milliseconds 1500
$r2 = New-Object U+RECT
[U]::GetWindowRect($h, [ref]$r2) | Out-Null
$w2 = $r2.R - $r2.L; $h2 = $r2.B - $r2.T
$bmp = New-Object System.Drawing.Bitmap $w2, $h2
$g = [System.Drawing.Graphics]::FromImage($bmp)
$hdc = $g.GetHdc()
[U]::PrintWindow($h, $hdc, 2) | Out-Null
$g.ReleaseHdc($hdc)
$bmp.Save("C:\Users\zota\Documents\STUDIO\Catalogo_Rust\capturas\nueva4.png")
Write-Output "hecho"
