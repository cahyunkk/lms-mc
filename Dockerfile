# syntax=docker/dockerfile:1
# LMS Mulai Usaha Samarinda x Entrepreneur World (Rust)
# Build:  docker build -t lms-entrepreneur-world:<versi> .
# Jalankan di belakang reverse proxy HTTPS (lihat deploy/DEPLOY.md).
# Disarankan .dockerignore berisi: target/ *.db data/ uji-visual*/

# ---------- tahap build: game WASM + server ----------
FROM rust:1-bookworm AS build
WORKDIR /app
RUN rustup target add wasm32-unknown-unknown

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
# static/app.css di-include server saat kompilasi; index.html game
# disalin apa adanya ke artefak.
COPY static/app.css ./static/app.css
COPY static/game/index.html ./static/game/index.html

# Game Entrepreneur World -> WebAssembly.
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/app/target \
    cargo build -p entrepreneur-world --target wasm32-unknown-unknown --release \
    && mkdir -p /out/static/game \
    && cp target/wasm32-unknown-unknown/release/entrepreneur-world.wasm \
          /out/static/game/game.wasm \
    && BUNDLE=$(find /usr/local/cargo/registry/src -path '*macroquad-*/js/mq_js_bundle.js' | sort | tail -1) \
    && cp "$BUNDLE" /out/static/game/mq_js_bundle.js \
    && sed -i 's/register_plugin=function/window.register_plugin=function/' \
          /out/static/game/mq_js_bundle.js \
    && cp static/game/index.html /out/static/game/index.html

# Server LMS (satu binary; SQLite terbundel).
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/app/target \
    cargo build -p lms-server --release \
    && cp target/release/lms-server /out/lms-server

# ---------- tahap runtime ramping, non-root ----------
FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 lms \
    && useradd --system --uid 10001 --gid lms --home-dir /app --shell /usr/sbin/nologin lms \
    && mkdir -p /app/static/game /data/berkas \
    && chown -R lms:lms /app /data

COPY --from=build /out/lms-server /app/lms-server
COPY --from=build /out/static/game /app/static/game

# Produksi secara bawaan: cookie Secure + HSTS, seed demo mati.
# Admin awal WAJIB diatur saat run: LMS_ADMIN_EMAIL/LMS_ADMIN_PASSWORD
# (lihat .env.example; jangan bakar rahasia ke image).
ENV LMS_ENV=production \
    LMS_BIND=0.0.0.0 \
    PORT=3100 \
    LMS_ROOT=/app \
    LMS_DB=/data/lms.db \
    LMS_DATA_DIR=/data
VOLUME ["/data"]
EXPOSE 3100
USER lms
HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:3100/healthz || exit 1
ENTRYPOINT ["/app/lms-server"]
