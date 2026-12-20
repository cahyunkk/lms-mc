# Binary pack — aset PNG esensial

Snapshot GitHub yang dipakai untuk upload awal repo ini hanya menerima
file teks UTF-8. Aset biner esensial (145 file PNG: atlas/tiles/skin/UI
orisinal di `crates/game/assets-original/**` dan ikon Android di
`app-android/res/**`) karena itu disimpan sebagai arsip
`binary-pack.tar.gz` yang di-encode base64 dan dipecah menjadi
`binary-pack.tar.gz.b64.part001` … `part009`.

- SHA-256 arsip: lihat `SHA256SUMS.txt` dan `manifest.json`.
- Daftar file + ukuran + SHA-256 per file: `FILES.txt`.
- Isi arsip memakai path asal persis, jadi setelah diekstrak dari root
  repo semua PNG kembali ke tempatnya.

## Pulihkan (wajib sebelum build)

Linux/macOS/Git Bash:

```bash
bash binary-pack/restore-binary.sh
```

Windows PowerShell:

```powershell
powershell -ExecutionPolicy Bypass -File binary-pack\restore-binary.ps1
```

Manual:

```bash
cat binary-pack/binary-pack.tar.gz.b64.part* | base64 -d > /tmp/binary-pack.tar.gz
sha256sum /tmp/binary-pack.tar.gz   # cocokkan dengan binary-pack/SHA256SUMS.txt
tar -xzf /tmp/binary-pack.tar.gz    # dari root repo
```

Setelah PNG terpulihkan, folder `binary-pack/` boleh tetap ada di repo
(sebagai cadangan) atau dihapus di commit berikutnya bila repo sudah
dikelola dengan git biasa yang menerima binary. Jangan edit file
`.b64.part*` manual.
