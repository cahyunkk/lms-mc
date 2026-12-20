# Tangkap beberapa checkpoint dari EXE yang berjalan: spawn, menu,
# lalu kembali ke game. Mengirim tombol ke jendela milik proses ini
# sendiri (bukan window pengguna lain).
# Pakai: powershell -ExecutionPolicy Bypass -File tools/capture-exe-flow.ps1
#        -Exe <exe> -Kerja <dir> -KeluarDir <dir>
param(
  [Parameter(Mandatory=$true)][string]$Exe,
  [Parameter(Mandatory=$true)][string]$Kerja,
  [Parameter(Mandatory=$true)][string]$KeluarDir,
  [int]$Tunggu = 18
)

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

$src = @"
using System;
using System.Runtime.InteropServices;
public class Win2 {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] public static extern void mouse_event(uint f, int dx, int dy, uint d, int e);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
}
"@
if (-not ("Win2" -as [type])) { Add-Type -TypeDefinition $src }

function Simpan-Jendela([IntPtr]$h, [string]$keluar) {
  $r = New-Object Win2+RECT
  [Win2]::GetWindowRect($h, [ref]$r) | Out-Null
  $w = $r.R - $r.L; $hh = $r.B - $r.T
  $bmp = New-Object System.Drawing.Bitmap($w, $hh)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $hdc = $g.GetHdc()
  [Win2]::PrintWindow($h, $hdc, 2) | Out-Null
  $g.ReleaseHdc($hdc); $g.Dispose()
  $bmp.Save($keluar, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  "SHOT=$(Split-Path $keluar -Leaf) BYTES=$((Get-Item $keluar).Length) SIZE=${w}x${hh}"
}

function Klik-Tengah([IntPtr]$h) {
  $c = New-Object Win2+RECT
  [Win2]::GetClientRect($h, [ref]$c) | Out-Null
  $p = New-Object Win2+POINT
  $p.X = [int](($c.R - $c.L) / 2); $p.Y = [int](($c.B - $c.T) / 2)
  [Win2]::ClientToScreen($h, [ref]$p) | Out-Null
  [Win2]::SetCursorPos($p.X, $p.Y) | Out-Null
  Start-Sleep -Milliseconds 300
  [Win2]::mouse_event(0x0002, 0, 0, 0, 0)
  Start-Sleep -Milliseconds 120
  [Win2]::mouse_event(0x0004, 0, 0, 0, 0)
  Start-Sleep -Milliseconds 400
}

$p = Start-Process -FilePath $Exe -WorkingDirectory $Kerja -PassThru
Start-Sleep -Seconds $Tunggu
$p.Refresh()
if ($p.HasExited) { "EXE_EXITED=$($p.ExitCode)"; exit 2 }
$h = $p.MainWindowHandle
if ($h -eq [IntPtr]::Zero) { "NO_WINDOW"; exit 3 }

[Win2]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 1500
Klik-Tengah $h
Start-Sleep -Milliseconds 800

Simpan-Jendela $h (Join-Path $KeluarDir 'exe-01-spawn.png')

# Escape -> menu, screenshot, Escape lagi -> kembali ke game.
[System.Windows.Forms.SendKeys]::SendWait('{ESC}')
Start-Sleep -Milliseconds 1500
Simpan-Jendela $h (Join-Path $KeluarDir 'exe-02-menu.png')
[System.Windows.Forms.SendKeys]::SendWait('{ESC}')
Start-Sleep -Milliseconds 1500

# Jalan maju sedikit supaya terlihat pergerakan, lalu screenshot.
[System.Windows.Forms.SendKeys]::SendWait('w')
Start-Sleep -Milliseconds 1200
[System.Windows.Forms.SendKeys]::SendWait('{ESC}')
Start-Sleep -Milliseconds 1200
Simpan-Jendela $h (Join-Path $KeluarDir 'exe-03-setelah-jalan.png')

Stop-Process -Id $p.Id -Force
"EXE_FLOW_SELESAI"
