#!/usr/bin/env bash
# Pulihkan cadangan LMS (hasil scripts/backup.sh).
# PERINGATAN: menimpa database + berkas unggahan saat ini.
# Salinan keselamatan keadaan saat ini dibuat lebih dulu di
# $LMS_BACKUP_DIR/pre-restore-<stamp>/.
#
# Pakai: scripts/restore.sh /var/backups/lms/lms-backup-YYYYMMDD-HHMMSS
# Konfirmasi interaktif wajib (ketik RESTORE), kecuali
# LMS_RESTORE_YES=1. Layanan systemd "lms" harus berhenti dulu,
# kecuali LMS_RESTORE_ALLOW_RUNNING=1 (tidak disarankan).
set -euo pipefail
umask 077

LMS_DB="${LMS_DB:-/var/lib/lms/lms.db}"
LMS_DATA_DIR="${LMS_DATA_DIR:-/var/lib/lms}"
LMS_BACKUP_DIR="${LMS_BACKUP_DIR:-/var/backups/lms}"
SUMBER="${1:-}"

[ -n "$SUMBER" ] || { echo "pakai: $0 <direktori-cadangan>" >&2; exit 1; }
[ -f "$SUMBER/lms.db" ] || { echo "lms.db tidak ada di $SUMBER" >&2; exit 1; }
[ -f "$SUMBER/berkas.tar.gz" ] || { echo "berkas.tar.gz tidak ada di $SUMBER" >&2; exit 1; }
command -v sqlite3 >/dev/null || { echo "sqlite3 tidak ditemukan" >&2; exit 1; }

# Verifikasi checksum + integritas SEBELUM menyentuh data aktif.
if [ -f "$SUMBER/SHA256SUMS" ]; then
    (cd "$SUMBER" && sha256sum -c SHA256SUMS)
fi
HASIL="$(sqlite3 "$SUMBER/lms.db" 'PRAGMA integrity_check;')"
[ "$HASIL" = "ok" ] || { echo "integrity_check cadangan gagal: $HASIL" >&2; exit 1; }

if command -v systemctl >/dev/null && systemctl is-active --quiet lms 2>/dev/null \
    && [ "${LMS_RESTORE_ALLOW_RUNNING:-0}" != "1" ]; then
    echo "layanan lms masih berjalan; hentikan dulu: sudo systemctl stop lms" >&2
    exit 1
fi

if [ "${LMS_RESTORE_YES:-0}" != "1" ]; then
    echo "Ini akan MENIMPA:"
    echo "  database : $LMS_DB"
    echo "  berkas   : $LMS_DATA_DIR/berkas"
    echo "dengan cadangan: $SUMBER"
    printf 'Ketik RESTORE untuk melanjutkan: '
    read -r JAWABAN
    [ "$JAWABAN" = "RESTORE" ] || { echo "dibatalkan" >&2; exit 1; }
fi

STAMP="$(date +%Y%m%d-%H%M%S)"
SELAMAT="$LMS_BACKUP_DIR/pre-restore-$STAMP"
mkdir -p "$SELAMAT" "$(dirname "$LMS_DB")" "$LMS_DATA_DIR"
chmod 700 "$SELAMAT" 2>/dev/null || true

# Salinan keselamatan keadaan saat ini.
if [ -f "$LMS_DB" ]; then
    DB_ESCAPED="${SELAMAT//\'/\'\'}"
    sqlite3 "$LMS_DB" ".backup '$DB_ESCAPED/lms.db'" || cp -a "$LMS_DB" "$SELAMAT/lms.db"
fi
if [ -d "$LMS_DATA_DIR/berkas" ]; then
    mv "$LMS_DATA_DIR/berkas" "$SELAMAT/berkas"
fi

# Pasang database (lewat berkas sementara + rename atomik), buang
# WAL/SHM lama agar tidak menimpa snapshot yang dipulihkan.
cp -a "$SUMBER/lms.db" "$LMS_DB.restore-tmp"
chmod 600 "$LMS_DB.restore-tmp"
mv "$LMS_DB.restore-tmp" "$LMS_DB"
rm -f "$LMS_DB-wal" "$LMS_DB-shm"

# Pasang berkas unggahan.
EKSTRAK="$(mktemp -d)"
trap 'rm -rf "$EKSTRAK"' EXIT
tar -xzf "$SUMBER/berkas.tar.gz" -C "$EKSTRAK"
if [ -d "$EKSTRAK/berkas" ]; then
    mv "$EKSTRAK/berkas" "$LMS_DATA_DIR/berkas"
else
    mkdir -p "$LMS_DATA_DIR/berkas"
fi

HASIL="$(sqlite3 "$LMS_DB" 'PRAGMA integrity_check;')"
[ "$HASIL" = "ok" ] || { echo "integrity_check hasil restore gagal: $HASIL" >&2; exit 1; }

echo "restore selesai dari: $SUMBER"
echo "salinan keselamatan sebelumnya: $SELAMAT"
echo "langkah berikut: sudo systemctl start lms && curl -fsS http://127.0.0.1:3100/readyz"
