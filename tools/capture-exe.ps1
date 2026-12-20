# Tangkap jendela EXE yang benar-benar berjalan (Win32 PrintWindow),
# lalu simpan PNG. Dipakai harness uji rilis v0.13.0.
# Pakai: powershell -ExecutionPolicy Bypass -File tools/capture-exe.ps1
#        -Exe <exe> -Kerja <dir> -Keluar <png> [-Tunggu 15]
param(
  [Parameter(Mandatory=$true)][string]$Exe,
  [Parameter(Mandatory=$true)][string]$Kerja,
  [Parameter(Mandatory=$true)][string]$Keluar,
  [int]$Tunggu = 15
)

Add-Type -AssemblyName System.Drawing

$src = @"
using System;
using System.Runtime.InteropServices;
public class Win {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
}
"@
if (-not ("Win" -as [type])) { Add-Type -TypeDefinition $src }

$p = Start-Process -FilePath $Exe -WorkingDirectory $Kerja -PassThru
Start-Sleep -Seconds $Tunggu
$p.Refresh()
if ($p.HasExited) { "EXE_EXITED=$($p.ExitCode)"; exit 2 }

$h = $p.MainWindowHandle
if ($h -eq [IntPtr]::Zero) { "NO_WINDOW"; Stop-Process -Id $p.Id -Force; exit 3 }

[Win]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 1200

$r = New-Object Win+RECT
[Win]::GetWindowRect($h, [ref]$r) | Out-Null
$w = $r.R - $r.L
$hh = $r.B - $r.T
"WINDOW_TITLE=$($p.MainWindowTitle)"
"WINDOW_SIZE=${w}x${hh}"

$bmp = New-Object System.Drawing.Bitmap($w, $hh)
$g = [System.Drawing.Graphics]::FromImage($bmp)
$hdc = $g.GetHdc()
# flags 2 = PW_RENDERFULLCONTENT (perlu untuk jendela akselerasi GPU)
$ok = [Win]::PrintWindow($h, $hdc, 2)
$g.ReleaseHdc($hdc)
$g.Dispose()
"PRINTWINDOW_OK=$ok"

$bmp.Save($Keluar, [System.Drawing.Imaging.ImageFormat]::Png)
$bmp.Dispose()

$info = Get-Item $Keluar
"PNG_BYTES=$($info.Length)"

Stop-Process -Id $p.Id -Force
Start-Sleep -Milliseconds 500
Start-Process -FilePath "cmd.exe" -ArgumentList "/c exit" -WindowStyle Hidden | Out-Null
"EXE_TEST_SELESAI"
