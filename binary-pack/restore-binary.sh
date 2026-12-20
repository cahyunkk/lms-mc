#!/usr/bin/env bash
# Pulihkan aset PNG esensial dari binary-pack/*.b64.part* ke path asal.
set -euo pipefail
cd "$(dirname "$0")/.."
tmp="$(mktemp)"
trap 'rm -f "$tmp"' EXIT
cat binary-pack/binary-pack.tar.gz.b64.part* | base64 -d > "$tmp"
expected="$(awk '{print $1}' binary-pack/SHA256SUMS.txt)"
actual="$(sha256sum "$tmp" | awk '{print $1}')"
if [ "$expected" != "$actual" ]; then
  echo "SHA-256 tidak cocok: $actual != $expected" >&2
  exit 1
fi
tar -xzf "$tmp"
echo "Binary pack terpulihkan dan checksum cocok ($actual)."
