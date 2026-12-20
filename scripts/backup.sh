#!/usr/bin/env bash
# Cadangan LMS: snapshot SQLite konsisten (online backup, aman saat
# server jalan/WAL) + berkas unggahan materi + checksum SHA-256.
#
# Variabel (bawaan layout systemd; sesuaikan untuk Docker):
#   LMS_DB=/var/lib/lms/lms.db
#   LMS_DATA_DIR=/var/lib/lms          (berkas di $LMS_DATA_DIR/berkas)
#   LMS_BACKUP_DIR=/var/backups/lms
#   LMS_BACKUP_RETENTION_DAYS=14       (0 = simpan semua)
set -euo pipefail
umask 077

LMS_DB="${LMS_DB:-/var/lib/lms/lms.db}"
LMS_DATA_DIR="${LMS_DATA_DIR:-/var/lib/lms}"
LMS_BACKUP_DIR="${LMS_BACKUP_DIR:-/var/backups/lms}"
RETENSI="${LMS_BACKUP_RETENTION_DAYS:-14}"

command -v sqlite3 >/dev/null || { echo "sqlite3 tidak ditemukan" >&2; exit 1; }
[ -f "$LMS_DB" ] || { echo "database tidak ditemukan: $LMS_DB" >&2; exit 1; }

mkdir -p "$LMS_BACKUP_DIR"
chmod 700 "$LMS_BACKUP_DIR" 2>/dev/null || true

STAMP="$(date +%Y%m%d-%H%M%S)"
TUJUAN="$LMS_BACKUP_DIR/lms-backup-$STAMP"
SEMENTARA="$(mktemp -d "$LMS_BACKUP_DIR/.sementara-$STAMP-XXXXXX")"
trap 'rm -rf "$SEMENTARA"' EXIT

# Snapshot konsisten; path di-escape untuk literal SQL.
DB_ESCAPED="${SEMENTARA//\'/\'\'}"
sqlite3 "$LMS_DB" ".backup '$DB_ESCAPED/lms.db'"
# Verifikasi snapshot sebelum dinyatakan berhasil.
HASIL="$(sqlite3 "$SEMENTARA/lms.db" 'PRAGMA integrity_check;')"
[ "$HASIL" = "ok" ] || { echo "integrity_check gagal: $HASIL" >&2; exit 1; }

if [ -d "$LMS_DATA_DIR/berkas" ]; then
    tar -czf "$SEMENTARA/berkas.tar.gz" -C "$LMS_DATA_DIR" berkas
else
    echo "peringatan: $LMS_DATA_DIR/berkas tidak ada; arsip berkas kosong" >&2
    tar -czf "$SEMENTARA/berkas.tar.gz" --files-from /dev/null
fi

{
    echo "# Cadangan LMS Mulai Usaha Samarinda"
    echo "# dibuat: $(date -Is)"
    echo "# sumber_db: $LMS_DB"
    echo "# sumber_berkas: $LMS_DATA_DIR/berkas"
} > "$SEMENTARA/manifest.txt"
(cd "$SEMENTARA" && sha256sum lms.db berkas.tar.gz > SHA256SUMS)

mv "$SEMENTARA" "$TUJUAN"
trap - EXIT
chmod 700 "$TUJUAN"

if [ "$RETENSI" -gt 0 ] 2>/dev/null; then
    find "$LMS_BACKUP_DIR" -maxdepth 1 -type d -name 'lms-backup-*' \
        -mtime "+$RETENSI" -exec rm -rf {} +
fi

echo "cadangan selesai: $TUJUAN"
