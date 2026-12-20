#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")"
# Profil release teroptimasi ukuran untuk wasm (Milestone 4).
# Catatan: [profile.release] di crates/game/Cargo.toml akan diabaikan
# Cargo karena game adalah member workspace (profil hanya dihormati di
# root workspace), jadi optimasi diberikan lewat --config di sini:
# opt-level "s" (ukuran, tetap teroptimasi), LTO penuh, strip simbol,
# satu codegen-unit, panic=abort (wasm memang tidak unwind).
cargo build -p entrepreneur-world --target wasm32-unknown-unknown --release \
  --config 'profile.release.opt-level="s"' \
  --config 'profile.release.lto=true' \
  --config 'profile.release.strip=true' \
  --config 'profile.release.codegen-units=1' \
  --config 'profile.release.panic="abort"'
cp target/wasm32-unknown-unknown/release/entrepreneur-world.wasm static/game/game.wasm
# Jangan salin tekstur Minecraft ke output: asset bawaan orisinal,
# tekstur Minecraft hanya dibaca runtime dari milik pengguna.
rm -f static/game/minecraft-assets-siap.zip
# Glue JS game bersumber di crates/game/index.html; static/game/ adalah
# hasil build, jangan edit manual di sana.
cp crates/game/index.html static/game/index.html
BUNDLE=$(find "$HOME/.cargo/registry/src" -path '*macroquad-*/js/mq_js_bundle.js' | sort | tail -1)
cp "$BUNDLE" static/game/mq_js_bundle.js
# Perbaiki assignment implisit di plugin quad_net pada bundle macroquad.
sed -i 's/register_plugin=function/window.register_plugin=function/' static/game/mq_js_bundle.js
echo "game.wasm ($(wc -c < static/game/game.wasm) byte) + index.html + mq_js_bundle.js tersalin ke static/game/"
