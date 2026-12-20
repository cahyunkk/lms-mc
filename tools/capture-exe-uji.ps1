# Uji unifikasi EXE Windows: layar MASUK LMS (bukan mode demo) ->
# masuk akun yang sama dengan website -> dasbor ringkas -> masuk
# dunia -> selesaikan Misi Ide Usaha (spawn timur + F) -> bukti
# server menerima progres (koin/lencana) -> ganti avatar lewat API
# website -> EXE berikutnya memakai avatar yang sama.
#
# Pakai: powershell -ExecutionPolicy Bypass -File tools/capture-exe-uji.ps1 `
#          -Exe <EntrepreneurWorld.exe> -Kerja <dir exe> `
#          -ServerExe <lms-server.exe> -LmsRoot <dir server> `
#          -KeluarDir <dir screenshot>
param(
  [Parameter(Mandatory=$true)][string]$Exe,
  [Parameter(Mandatory=$true)][string]$Kerja,
  [Parameter(Mandatory=$true)][string]$ServerExe,
  [Parameter(Mandatory=$true)][string]$LmsRoot,
  [Parameter(Mandatory=$true)][string]$KeluarDir,
  [int]$Tunggu = 20
)

$ErrorActionPreference = 'Stop'
New-Item -ItemType Directory -Force $KeluarDir | Out-Null
$port = 3100 # default server EXE (tanpa mengetik alamat di layar masuk)
$baseUrl = "http://127.0.0.1:$port"
$email = 'siswa@mulaiusaha.id'
$sandi = 'siswa123'
$avatarBaru = 'merah-tidak-ada-tidak-ada'
$gagal = @()

Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms

$src = @"
using System;
using System.Runtime.InteropServices;
public class Win3 {
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr h, ref POINT p);
  [DllImport("user32.dll")] public static extern void keybd_event(byte vk, byte scan, uint flags, UIntPtr extra);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
}
"@
if (-not ("Win3" -as [type])) { Add-Type -TypeDefinition $src }

function Simpan-Jendela([IntPtr]$h, [string]$keluar) {
  $r = New-Object Win3+RECT
  [Win3]::GetWindowRect($h, [ref]$r) | Out-Null
  $w = $r.R - $r.L; $hh = $r.B - $r.T
  $bmp = New-Object System.Drawing.Bitmap($w, $hh)
  $g = [System.Drawing.Graphics]::FromImage($bmp)
  $hdc = $g.GetHdc()
  [Win3]::PrintWindow($h, $hdc, 2) | Out-Null
  $g.ReleaseHdc($hdc); $g.Dispose()
  $bmp.Save($keluar, [System.Drawing.Imaging.ImageFormat]::Png)
  $bmp.Dispose()
  "SHOT=$(Split-Path $keluar -Leaf) BYTES=$((Get-Item $keluar).Length) SIZE=${w}x${hh}"
}

function Tahan-Tombol([int]$vk, [int]$ms) {
  [Win3]::keybd_event([byte]$vk, 0, 0, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds $ms
  [Win3]::keybd_event([byte]$vk, 0, 2, [UIntPtr]::Zero)
  Start-Sleep -Milliseconds 120
}

function Ketik-Lambat([string]$teks) {
  foreach ($c in $teks.ToCharArray()) {
    [System.Windows.Forms.SendKeys]::SendWait([string]$c)
    Start-Sleep -Milliseconds 40
  }
}

function Baca-Simpanan([string]$Kerja) {
  $f = Join-Path $Kerja 'entrepreneur-world-save.txt'
  if (Test-Path $f) { Get-Content $f -ErrorAction SilentlyContinue } else { @() }
}

# ---- 1) server LMS lokal (akun demo ter-seed) ----
$env:PORT = "$port"
$env:LMS_SEED_DEMO = '1'
$srv = Start-Process -FilePath $ServerExe -WorkingDirectory $LmsRoot -PassThru
$sehat = $false
for ($i = 0; $i -lt 60; $i++) {
  try {
    $r = Invoke-WebRequest -Uri "$baseUrl/healthz" -UseBasicParsing -TimeoutSec 2
    if ($r.StatusCode -eq 200) { $sehat = $true; break }
  } catch { Start-Sleep -Milliseconds 500 }
}
if (-not $sehat) { Write-Host "::error::server LMS tidak sehat"; exit 10 }

# ---- 2) EXE: layar MASUK LMS ----
$env:EW_MISI = 'ide-usaha' # deep-link: spawn dekat NPC misi timur
$exeOut = Join-Path $KeluarDir 'exe-stdout.log'
$exeErr = Join-Path $KeluarDir 'exe-stderr.log'
$p = Start-Process -FilePath $Exe -WorkingDirectory $Kerja -PassThru `
  -RedirectStandardOutput $exeOut -RedirectStandardError $exeErr
Start-Sleep -Seconds $Tunggu
$p.Refresh()
if ($p.HasExited) {
  $err = (Get-Content $exeErr -Raw -ErrorAction SilentlyContinue)
  $out = (Get-Content $exeOut -Raw -ErrorAction SilentlyContinue)
  Write-Host "::error::EXE_EXITED=$($p.ExitCode) stderr=$err stdout=$out"
  exit 2
}
$h = $p.MainWindowHandle
if ($h -eq [IntPtr]::Zero) { "NO_WINDOW"; exit 3 }
[Win3]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 1500
Simpan-Jendela $h (Join-Path $KeluarDir 'exe-01-masuk-lms.png')

# Layar masuk: fokus awal = kata sandi; Tab -> server -> Tab -> email.
# (Default server sudah 127.0.0.1:3100, tidak disentuh.)
[System.Windows.Forms.SendKeys]::SendWait('{TAB}')
Start-Sleep -Milliseconds 200
[System.Windows.Forms.SendKeys]::SendWait('{TAB}')
Start-Sleep -Milliseconds 300
Ketik-Lambat $email
Start-Sleep -Milliseconds 300
[System.Windows.Forms.SendKeys]::SendWait('{TAB}') # kembali ke sandi
Start-Sleep -Milliseconds 300
Ketik-Lambat $sandi
Start-Sleep -Milliseconds 400
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep -Seconds 6 # login + dasbor (thread jaringan)
Simpan-Jendela $h (Join-Path $KeluarDir 'exe-02-dasbor.png')

# ---- 3) [MASUK DUNIA] lewat Enter di layar dasbor ----
[System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
Start-Sleep -Seconds 8 # init dunia voxel
Simpan-Jendela $h (Join-Path $KeluarDir 'exe-03-dunia.png')

# ---- 4) Misi Ide Usaha: putar timur (Q ~90 derajat), maju, F ----
# Spawn ?misi=ide-usaha di (4,0,5); NPC di (7,0,5) — 3 m timur.
$misiselesai = $false
for ($coba = 0; $coba -lt 4 -and -not $misiselesai; $coba++) {
  Tahan-Tombol 0x51 900   # Q: -1.9 rad/s * 0.9 s ~ 97 derajat
  Start-Sleep -Milliseconds 800
  Tahan-Tombol 0x57 800   # W maju ~3 m
  Tahan-Tombol 0x46 120   # F interaksi
  Start-Sleep -Milliseconds 800
  $misiselesai = (Baca-Simpanan $Kerja) -contains 'misi0=1'
}
Simpan-Jendela $h (Join-Path $KeluarDir 'exe-04-misi-selesai.png')
if (-not $misiselesai) { $gagal += 'misi ide-usaha tidak tercatat di save (misi0=1)' }

# ---- 5) Bukti SERVER menerima progres EXE (satu akun, satu DB) ----
try {
  $masuk = Invoke-RestMethod -Method Post -Uri "$baseUrl/api/masuk" `
    -ContentType 'application/json' `
    -Body (@{email=$email; kata_sandi=$sandi} | ConvertTo-Json) -TimeoutSec 10
  $token = $masuk.token
  $dasbor = Invoke-RestMethod -Method Get -Uri "$baseUrl/api/dasbor" `
    -Headers @{ Authorization = "Bearer $token" } -TimeoutSec 10
  $misiSrv = @($dasbor.misi_selesai)
  $koinSrv = [int]$dasbor.ekonomi.koin
  "SERVER_MISI=$($misiSrv -join ',') SERVER_KOIN=$koinSrv SERVER_BADGE=$(@($dasbor.badges).Count)"
  if ($misiSrv -notcontains 'ide-usaha') { $gagal += 'server belum mencatat ide-usaha' }
  if ($koinSrv -lt 25) { $gagal += "koin server <$koinSrv setelah misi (harus >=25)" }
} catch {
  $gagal += "dasbor server gagal: $_"
  $token = $null
}

# ---- 6) Ganti avatar lewat API website -> restart EXE -> ikut ----
if ($token) {
  try {
    $av = Invoke-RestMethod -Method Post -Uri "$baseUrl/api/avatar" `
      -ContentType 'application/json' `
      -Headers @{ Authorization = "Bearer $token"; 'X-EW-Event' = '1' } `
      -Body (@{avatar=$avatarBaru} | ConvertTo-Json) -TimeoutSec 10
    "AVATAR_SERVER=$($av.avatar)"
    if ($av.avatar -ne $avatarBaru) { $gagal += 'avatar server tidak berubah' }
  } catch { $gagal += "ganti avatar gagal: $_" }
}

# Tutup EXE, jalankan ulang: seed_awal memuat avatar server -> save.
Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 2
$p2 = Start-Process -FilePath $Exe -WorkingDirectory $Kerja -PassThru `
  -RedirectStandardOutput (Join-Path $KeluarDir 'exe2-stdout.log') `
  -RedirectStandardError (Join-Path $KeluarDir 'exe2-stderr.log')
Start-Sleep -Seconds $Tunggu
$p2.Refresh()
if ($p2.HasExited) {
  $e2 = (Get-Content (Join-Path $KeluarDir 'exe2-stderr.log') -Raw -ErrorAction SilentlyContinue)
  $gagal += "EXE kedua keluar=$($p2.ExitCode) stderr=$e2"
}
else {
  $h2 = $p2.MainWindowHandle
  if ($h2 -ne [IntPtr]::Zero) {
    [Win3]::SetForegroundWindow($h2) | Out-Null
    Start-Sleep -Milliseconds 1500
    Simpan-Jendela $h2 (Join-Path $KeluarDir 'exe-05-ulang-avatar.png')
    # Sesi masih hidup -> layar dasbor; Enter -> dunia (avatar tertanam).
    [System.Windows.Forms.SendKeys]::SendWait('{ENTER}')
    Start-Sleep -Seconds 8
    Simpan-Jendela $h2 (Join-Path $KeluarDir 'exe-06-dunia-avatar.png')
    Stop-Process -Id $p2.Id -Force -ErrorAction SilentlyContinue
  }
}
$save2 = Baca-Simpanan $Kerja
if (($save2 -notcontains 'avatar0=2')) {
  $gagal += "avatar0=2 tidak ada di save ulang (dapat: $((($save2 | Where-Object { $_ -like 'avatar*' }) -join ' ')))"
}

# ---- 7) bereskan ----
Stop-Process -Id $srv.Id -Force -ErrorAction SilentlyContinue

if ($gagal.Count -gt 0) {
  $gagal | ForEach-Object { Write-Host "::error::$_" }
  Write-Host "EXE_UJI_GAGAL: $($gagal -join ' | ')"
  exit 1
}
Write-Host 'EXE_UJI_LULUS: login LMS, misi tersimpan di server, avatar sinkron'
exit 0
