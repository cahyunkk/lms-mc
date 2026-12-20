# Pulihkan aset PNG esensial dari binary-pack/*.b64.part* ke path asal.
$ErrorActionPreference = "Stop"
Set-Location (Join-Path $PSScriptRoot "..")
$b64 = (Get-ChildItem "binary-pack/binary-pack.tar.gz.b64.part*" |
        Sort-Object Name | ForEach-Object { Get-Content $_.FullName -Raw }) -join ""
$bytes = [Convert]::FromBase64String(($b64 -replace "\s", ""))
$tmp = Join-Path $env:TEMP "ew-binary-pack.tar.gz"
[IO.File]::WriteAllBytes($tmp, $bytes)
$expected = ((Get-Content "binary-pack/SHA256SUMS.txt" -Raw) -split "\s+")[0]
$actual = (Get-FileHash $tmp -Algorithm SHA256).Hash.ToLower()
if ($actual -ne $expected) { throw "SHA-256 tidak cocok: $actual != $expected" }
tar -xzf $tmp
Write-Host "Binary pack terpulihkan dan checksum cocok ($actual)."
