# Uji unifikasi EXE Windows (bertahap — tiap tahap = step workflow
# terpisah supaya tahap yang menggantung langsung kelihatan):
#   login  : server LMS + EXE -> layar MASUK (bukan mode demo) -> akun
#            yang sama dengan website -> dasbor.
#   misi   : Enter dunia -> selesaikan Misi Ide Usaha (Q/W/F) -> save.
#   server : bukti server mencatat misi + koin >= 25 -> ganti avatar
#            lewat API website.
#   avatar : EXE ulang -> avatar server ikut tertanam (avatar0=2).
#
# Pakai: powershell -ExecutionPolicy Bypass -File tools/capture-exe-uji.ps1 `
#          -Tahap login|misli|server|avatar -Exe <exe> -Kerja <dir> `
#          -ServerExe <lms-server.exe> -LmsRoot <dir> -KeluarDir <dir>
param(
  [Parameter(Mandatory=$true)]
  [ValidateSet('login','misi','server','avatar')]
  [string]$Tahap,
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
$StatePath = Join-Path $KeluarDir 'harness-state.json'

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
  [DllImport("user32.dll")] public static extern IntPtr PostMessage(IntPtr h, uint msg, IntPtr wParam, IntPtr lParam);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
}
"@
if (-not ("Win3" -as [type])) { Add-Type -TypeDefinition $src }

function Baca-State {
  if (Test-Path $StatePath) { Get-Content $StatePath -Raw | ConvertFrom-Json } else { [pscustomobject]@{} }
}
function Simpan-State($obj) {
  $obj | ConvertTo-Json -Depth 6 | Set-Content -Path $StatePath -Encoding UTF8
}
function Tambah-Gagal([string]$pesan) {
  $st = Baca-State
  $daftar = @(@($st.gagal) | Where-Object { $_ }) + @($pesan)
  $st | Add-Member -NotePropertyName gagal -NotePropertyValue $daftar -Force
  Simpan-State $st
}

function Simpan-Jendela([IntPtr]$h, [string]$keluar) {
  # PrintWindow mengirim WM_PRINT ke thread jendela — bila frame game
  # lambat (llvmpipe) panggilan ini bisa menggantung; jalankan di job
  # berbatas waktu supaya harness tidak pernah hang.
  # Path harus ABSOLUT: working-directory job Start-Job = Documents,
  # bukan workspace — path relatif ditulis ke lokasi yang salah.
  $keluar = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($keluar)
  $job = Start-Job -ScriptBlock {
    param($hwndRaw, $path)
    $hwnd = [IntPtr]$hwndRaw
    Add-Type -AssemblyName System.Drawing
    $src = @"
using System;
using System.Runtime.InteropServices;
public class WinShot {
  [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr hdc, uint flags);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L, T, R, B; }
}
"@
    if (-not ("WinShot" -as [type])) { Add-Type -TypeDefinition $src }
    $r = New-Object WinShot+RECT
    [WinShot]::GetWindowRect($hwnd, [ref]$r) | Out-Null
    $w = $r.R - $r.L; $hh = $r.B - $r.T
    if ($w -le 0 -or $hh -le 0) { return "SHOT_GAGAL ukuran ${w}x${hh}" }
    $bmp = New-Object System.Drawing.Bitmap($w, $hh)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $hdc = $g.GetHdc()
    [WinShot]::PrintWindow($hwnd, $hdc, 2) | Out-Null
    $g.ReleaseHdc($hdc); $g.Dispose()
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $bmp.Dispose()
    "SHOT=$(Split-Path $path -Leaf) BYTES=$((Get-Item $path).Length) SIZE=${w}x${hh}"
  } -ArgumentList $h.ToInt64(), $keluar
  if (Wait-Job -Job $job -Timeout 20) {
    Receive-Job $job | ForEach-Object { Write-Host $_ }
    Remove-Job $job -Force
  } else {
    Write-Host "::warning::shot timeout 20s (jendela lambat/tidak merespons): $(Split-Path $keluar -Leaf)"
    Stop-Job $job -ErrorAction SilentlyContinue
    Remove-Job $job -Force
  }
}

# miniquad membaca SCAN CODE dari HIWORD(lParam) (peta GLFW), bukan VK
# di wParam — tanpa scan code, translate_keycode(0) -> KeyCode::Unknown.
$global:ScanVks = @{
  0x41=0x1E; 0x42=0x30; 0x43=0x2E; 0x44=0x20; 0x45=0x12; 0x46=0x21; 0x47=0x22; 0x48=0x23
  0x49=0x17; 0x4A=0x24; 0x4B=0x25; 0x4C=0x26; 0x4D=0x32; 0x4E=0x31; 0x4F=0x18; 0x50=0x19
  0x51=0x10; 0x52=0x13; 0x53=0x1F; 0x54=0x14; 0x55=0x16; 0x56=0x2F; 0x57=0x11; 0x58=0x2D
  0x59=0x15; 0x5A=0x2C
  0x30=0x0B; 0x31=0x02; 0x32=0x03; 0x33=0x04; 0x34=0x05; 0x35=0x06; 0x36=0x07; 0x37=0x08
  0x38=0x09; 0x39=0x0A
  0x09=0x0F; 0x0D=0x1C; 0x10=0x2A; 0x1B=0x01; 0x20=0x39
  0xBD=0x0C; 0xBE=0x34; 0xBF=0x35; 0xBA=0x27; 0xBB=0x0D; 0xC0=0x29
  0xDB=0x1A; 0xDC=0x2B; 0xDD=0x1B; 0xDE=0x28; 0xBC=0x33
}
function Lparam-Key([int]$vk) {
  $scan = 0
  if ($global:ScanVks.ContainsKey($vk)) { $scan = $global:ScanVks[$vk] }
  [IntPtr](($scan -shl 16) -bor 1)
}

function Tekan-Tombol([IntPtr]$h, [int]$vk) {
  # WM_KEYDOWN=0x0100, WM_KEYUP=0x0101; lParam = scan code | repeat 1.
  $lp = Lparam-Key $vk
  [Win3]::PostMessage($h, 0x0100, [IntPtr]$vk, $lp) | Out-Null
  Start-Sleep -Milliseconds 45
  [Win3]::PostMessage($h, 0x0101, [IntPtr]$vk, $lp) | Out-Null
  Start-Sleep -Milliseconds 45
}

function Tahan-Tombol([IntPtr]$h, [int]$vk, [int]$ms) {
  $lp = Lparam-Key $vk
  [Win3]::PostMessage($h, 0x0100, [IntPtr]$vk, $lp) | Out-Null
  Start-Sleep -Milliseconds $ms
  [Win3]::PostMessage($h, 0x0101, [IntPtr]$vk, $lp) | Out-Null
  Start-Sleep -Milliseconds 120
}

# Peta karakter -> daftar VK (shift ditekan bila huruf besar/simbol atas).
function Vks-DariTeks([string]$teks) {
  $hasil = @()
  foreach ($c in $teks.ToCharArray()) {
    # VK huruf selalu 0x41..0x5A. Hitung angka dulu dalam variabel
    # scalar (hindari jebakan precedence cast/koma pada ekspresi inline).
    $s = [string]$c
    $n = [int][char]$s
    if ($s -cmatch '^[A-Z]$') {
      $hasil += ,@($n, $true)
    } elseif ($s -cmatch '^[a-z]$') {
      $vk = $n - 32
      $hasil += ,@($vk, $false)
    } elseif ($s -cmatch '^[0-9]$') {
      $hasil += ,@($n, $false)
    } elseif ($s -eq '@') { $hasil += ,@(0x32, $true) }   # shift+2
    elseif ($s -eq '.') { $hasil += ,@(0xBE, $false) }
    elseif ($s -eq '-') { $hasil += ,@(0xBD, $false) }
    elseif ($s -eq '_') { $hasil += ,@(0xBD, $true) }     # shift+minus
    elseif ($s -eq '/') { $hasil += ,@(0xBF, $false) }
    elseif ($s -eq ':') { $hasil += ,@(0xBA, $true) }     # shift+semicolon
  }
  ,($hasil)
}

function Ketik-KeJendela([IntPtr]$h, [string]$teks) {
  $pasangan = Vks-DariTeks $teks
  foreach ($p in $pasangan) {
    $vk = $p[0]; $shift = $p[1]
    $lp = Lparam-Key $vk
    # Shift harus sudah diprosse frame SEBELUM key-down tiba (karakter
    # besar/'@' dibaca dari is_key_down saat frame jalan). Frame llvmpipe
    # bisa >100 ms — jeda shift dibuat lebar.
    if ($shift) {
      $lps = Lparam-Key 0x10
      [Win3]::PostMessage($h, 0x0100, [IntPtr]0x10, $lps) | Out-Null
      Start-Sleep -Milliseconds 300
    }
    [Win3]::PostMessage($h, 0x0100, [IntPtr]$vk, $lp) | Out-Null
    Start-Sleep -Milliseconds 80
    [Win3]::PostMessage($h, 0x0101, [IntPtr]$vk, $lp) | Out-Null
    Start-Sleep -Milliseconds 60
    if ($shift) {
      [Win3]::PostMessage($h, 0x0101, [IntPtr]0x10, $lps) | Out-Null
      Start-Sleep -Milliseconds 250
    } else {
      Start-Sleep -Milliseconds 30
    }
  }
}

function Baca-Simpanan([string]$Kerja) {
  $f = Join-Path $Kerja 'entrepreneur-world-save.txt'
  if (Test-Path $f) { Get-Content $f -ErrorAction SilentlyContinue } else { @() }
}

# Cari hwnd EXE hidup (maks 30 dtk) — dipakai antar tahap.
function Cari-Jendela([int]$pidExe, [int]$batas = 30) {
  $sampai = (Get-Date).AddSeconds($batas)
  while ((Get-Date) -lt $sampai) {
    try {
      $proc = Get-Process -Id $pidExe -ErrorAction Stop
      $proc.Refresh()
      if ($proc.MainWindowHandle -ne [IntPtr]::Zero) { return $proc.MainWindowHandle }
      if ($proc.HasExited) { return [IntPtr]::Zero }
    } catch { return [IntPtr]::Zero }
    Start-Sleep -Seconds 1
  }
  [IntPtr]::Zero
}

function Akhiri([int]$kode) {
  $st = Baca-State
  $gagal = @(@($st.gagal) | Where-Object { $_ })
  $outAkhir = Get-Content (Join-Path $KeluarDir 'exe-stdout.log') -Raw -ErrorAction SilentlyContinue
  if ($outAkhir) { $outAkhir -split "`n" | Where-Object { $_ -match '\[LMS\]' } | ForEach-Object { Write-Host "DIAG-akhir $_" } }
  if ($gagal.Count -gt 0) {
    $gagal | ForEach-Object { Write-Host "::error::$_" }
    Write-Host "EXE_UJI_GAGAL: $($gagal -join ' | ')"
    exit 1
  }
  if ($kode -ne 0) { exit $kode }
  Write-Host 'EXE_UJI_LULUS: login LMS, misi tersimpan di server, avatar sinkron'
  exit 0
}

Write-Host "::notice title=TAHAP::mulai tahap $Tahap"

try {
switch ($Tahap) {

# =========================== TAHAP login ===========================
'login' {
  # Pra-set pengaturan render termurah SEBELUM EXE hidup (merge-save
  # menjaga kunci ini): radius DEKAT (30 vs 50) + kualitas RENDAH.
  Set-Content -Path (Join-Path $Kerja 'entrepreneur-world-save.txt') `
    -Value @('atur_jarak=0', 'atur_kualitas=0') -Encoding ASCII

  # ---- server LMS lokal (akun demo ter-seed) ----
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
  Write-Host "::notice title=TAHAP::server sehat"

  # ---- EXE: layar MASUK LMS ----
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
  if ($h -eq [IntPtr]::Zero) { Write-Host "::error::NO_WINDOW"; exit 3 }
  Write-Host "::notice title=TAHAP::EXE hidup, jendela siap"
  [Win3]::SetForegroundWindow($h) | Out-Null
  Start-Sleep -Milliseconds 1500
  Simpan-Jendela $h (Join-Path $KeluarDir 'exe-01-masuk-lms.png')
  Write-Host "::notice title=TAHAP::shot01 selesai"

  # Layar masuk: fokus awal = kata sandi; Tab -> server -> Tab -> email.
  # Input lewat PostMessage langsung ke hwnd — tanpa butuh foreground.
  Tekan-Tombol $h 0x09   # TAB -> server
  Start-Sleep -Milliseconds 250
  Tekan-Tombol $h 0x09   # TAB -> email
  Start-Sleep -Milliseconds 350
  Ketik-KeJendela $h $email
  Start-Sleep -Milliseconds 300
  Tekan-Tombol $h 0x09   # TAB -> kata sandi
  Start-Sleep -Milliseconds 350
  Ketik-KeJendela $h $sandi
  Start-Sleep -Milliseconds 400
  Tekan-Tombol $h 0x0D   # ENTER -> MASUK
  Start-Sleep -Seconds 6 # login + dasbor (thread jaringan)
  Write-Host "::notice title=TAHAP::input login terkirim"
  Simpan-Jendela $h (Join-Path $KeluarDir 'exe-02-dasbor.png')
  Write-Host "::notice title=TAHAP::shot02 selesai"
  # Angkat penanda [LMS] dari log EXE ke anotasi (login sukses/gagal).
  Get-Content $exeOut -ErrorAction SilentlyContinue |
    Where-Object { $_ -match '\[LMS\]' } |
    ForEach-Object { Write-Host "::notice title=EXE-LOG::$_" }
  $p.Refresh()
  $sesiPath = Join-Path $Kerja 'entrepreneur-world-sesi.txt'
  Write-Host "DIAG sesi=$(Test-Path $sesiPath) responding=$($p.Responding) exited=$($p.HasExited)"

  Simpan-State ([pscustomobject]@{
    srvPid = $srv.Id; exePid = $p.Id; gagal = @()
  })
  Write-Host "::notice title=TAHAP::login selesai (sesi=$(Test-Path $sesiPath))"
  exit 0
}

# =========================== TAHAP misi ============================
'misi' {
  $st = Baca-State
  $pidExe = [int]$st.exePid
  $h = Cari-Jendela $pidExe 30
  if ($h -eq [IntPtr]::Zero) { Write-Host "::error::jendela EXE tidak ditemukan"; exit 3 }
  Get-Content (Join-Path $KeluarDir 'exe-stdout.log') -ErrorAction SilentlyContinue |
    Where-Object { $_ -match '\[LMS\]' } |
    ForEach-Object { Write-Host "::notice title=EXE-LOG::$_" }

  # [MASUK DUNIA] lewat Enter di layar dasbor.
  Tekan-Tombol $h 0x0D
  Start-Sleep -Seconds 8 # init dunia voxel
  Simpan-Jendela $h (Join-Path $KeluarDir 'exe-03-dunia.png')
  Get-Content (Join-Path $KeluarDir 'exe-stdout.log') -ErrorAction SilentlyContinue |
    Where-Object { $_ -match '\[LMS\]' } |
    ForEach-Object { Write-Host "::notice title=EXE-DUNIA::$_" }

  # Misi Ide Usaha: putar timur (Q ~90 derajat), maju (W), F interaksi.
  # Spawn ?misi=ide-usaha di (4,0,5); NPC di (7,0,5) — 3 m timur.
  $misiselesai = $false
  for ($coba = 0; $coba -lt 4 -and -not $misiselesai; $coba++) {
    Tahan-Tombol $h 0x51 900   # Q: -1.9 rad/s * 0.9 s ~ 97 derajat
    Start-Sleep -Milliseconds 800
    Tahan-Tombol $h 0x57 800   # W maju ~3 m
    Tahan-Tombol $h 0x46 120   # F interaksi
    Start-Sleep -Milliseconds 800
    $misiselesai = (Baca-Simpanan $Kerja) -contains 'misi0=1'
  }
  Simpan-Jendela $h (Join-Path $KeluarDir 'exe-04-misi-selesai.png')
  Write-Host "::notice title=SAVE::$( (Baca-Simpanan $Kerja) -join ' ; ' )"
  Get-Content (Join-Path $KeluarDir 'exe-stdout.log') -Tail 30 -ErrorAction SilentlyContinue |
    Where-Object { $_ -match '\[LMS\]' } |
    ForEach-Object { Write-Host "::notice title=EXE-MISI::$_" }
  if (-not $misiselesai) { Tambah-Gagal 'misi ide-usaha tidak tercatat di save (misi0=1)' }
  $st = Baca-State
  $st | Add-Member -NotePropertyName misiselesai -NotePropertyValue $misiselesai -Force
  Simpan-State $st
  Write-Host "::notice title=TAHAP::misi selesai=$misiselesai"
  if (-not $misiselesai) { exit 1 }
  exit 0
}

# =========================== TAHAP server ==========================
'server' {
  $st = Baca-State
  $token = $null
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
    if ($misiSrv -notcontains 'ide-usaha') { Tambah-Gagal 'server belum mencatat ide-usaha' }
    if ($koinSrv -lt 25) { Tambah-Gagal "koin server <$koinSrv setelah misi (harus >=25)" }
  } catch {
    Tambah-Gagal "dasbor server gagal: $_"
  }

  # Ganti avatar lewat API website (satu akun, satu DB).
  if ($token) {
    try {
      $av = Invoke-RestMethod -Method Post -Uri "$baseUrl/api/avatar" `
        -ContentType 'application/json' `
        -Headers @{ Authorization = "Bearer $token"; 'X-EW-Event' = '1' } `
        -Body (@{avatar=$avatarBaru} | ConvertTo-Json) -TimeoutSec 10
      "AVATAR_SERVER=$($av.avatar)"
      if ($av.avatar -ne $avatarBaru) { Tambah-Gagal 'avatar server tidak berubah' }
    } catch { Tambah-Gagal "ganti avatar gagal: $_" }
  }

  # Tutup EXE1 (fase berikut = EXE ulang dengan avatar server).
  if ($st.exePid) { Stop-Process -Id ([int]$st.exePid) -Force -ErrorAction SilentlyContinue }
  Start-Sleep -Seconds 2
  Write-Host "::notice title=TAHAP::server selesai"
  exit 0
}

# =========================== TAHAP avatar ==========================
'avatar' {
  # EXE kedua: seed_awal memuat avatar server -> save (avatar0=2).
  $exe2Out = Join-Path $KeluarDir 'exe2-stdout.log'
  $exe2Err = Join-Path $KeluarDir 'exe2-stderr.log'
  $p2 = Start-Process -FilePath $Exe -WorkingDirectory $Kerja -PassThru `
    -RedirectStandardOutput $exe2Out -RedirectStandardError $exe2Err
  Start-Sleep -Seconds $Tunggu
  $p2.Refresh()
  if ($p2.HasExited) {
    $e2 = (Get-Content $exe2Err -Raw -ErrorAction SilentlyContinue)
    Tambah-Gagal "EXE kedua keluar=$($p2.ExitCode) stderr=$e2"
  } else {
    $h2 = $p2.MainWindowHandle
    if ($h2 -ne [IntPtr]::Zero) {
      [Win3]::SetForegroundWindow($h2) | Out-Null
      Start-Sleep -Milliseconds 1500
      Simpan-Jendela $h2 (Join-Path $KeluarDir 'exe-05-ulang-avatar.png')
      # Sesi masih hidup -> layar dasbor; Enter -> dunia (avatar tertanam).
      Tekan-Tombol $h2 0x0D
      Start-Sleep -Seconds 8
      Simpan-Jendela $h2 (Join-Path $KeluarDir 'exe-06-dunia-avatar.png')
      Stop-Process -Id $p2.Id -Force -ErrorAction SilentlyContinue
    }
  }
  $save2 = Baca-Simpanan $Kerja
  if ($save2 -notcontains 'avatar0=2') {
    Tambah-Gagal "avatar0=2 tidak ada di save ulang (dapat: $((($save2 | Where-Object { $_ -like 'avatar*' }) -join ' ')))"
  }

  # Bereskan server.
  $st = Baca-State
  if ($st.srvPid) { Stop-Process -Id ([int]$st.srvPid) -Force -ErrorAction SilentlyContinue }
  Write-Host "::notice title=TAHAP::avatar selesai"
  Akhiri 0
}
}

} catch {
  Write-Host "::error::TAHAP_GAGAL tahap=$Tahap pesan=$_ posisi=$($_.InvocationInfo.PositionMessage -replace "`n", ' | ')"
  foreach ($f in 'exe-stdout.log', 'exe-stderr.log', 'exe2-stdout.log', 'exe2-stderr.log') {
    $jp = Join-Path $KeluarDir $f
    if (Test-Path $jp) {
      Get-Content $jp -Tail 25 -ErrorAction SilentlyContinue |
        ForEach-Object { Write-Host "::error::LOG[$f] $_" }
    }
  }
  exit 1
}
