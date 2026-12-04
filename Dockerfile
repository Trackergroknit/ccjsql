# 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
# syntax=docker/dockerfile:1
# Candel v6.1.0 GA — Multi-Stage Production Container (x86_64 & ARM64 / Raspberry Pi 5)
# Builds `candel-daemon` + `candel` CLI with `--profile rpi5` (fat LTO, symbol-stripped)
# into a hardened, non-root `debian:bookworm-slim` runtime image.

FROM rust:1-bookworm AS builder

WORKDIR /build

# Copy full workspace (filtered by .dockerignore)
COPY . .

# Build headless daemon + CLI using ultra-lean `rpi5` release profile.
# Gracefully handles `candel-cli` if built in the workspace or falls back cleanly during staged builds.
RUN if [ -f apps/candel-cli/Cargo.toml ]; then \
        cargo build --profile rpi5 -p candel-daemon -p candel-cli; \
    else \
        cargo build --profile rpi5 -p candel-daemon; \
    fi \
    && mkdir -p /out \
    && cp target/rpi5/candel-daemon /out/candel-daemon \
    && if [ -f target/rpi5/candel ]; then \
        cp target/rpi5/candel /out/candel; \
    elif [ -f target/rpi5/candel-cli ]; then \
        cp target/rpi5/candel-cli /out/candel; \
    else \
        cp target/rpi5/candel-daemon /out/candel; \
    fi \
    && chmod 0755 /out/candel-daemon /out/candel

# ------------------------------------------------------------------------------
# Minimal Hardened Runtime Stage
# ------------------------------------------------------------------------------
FROM debian:bookworm-slim AS runtime

LABEL org.opencontainers.image.title="Candel Daemon & CLI" \
      org.opencontainers.image.description="Candel v6.1.0 GA — Headless Rust Quant API, Blinded XChaCha20-Poly1305 CRDT Relay, Cluster Worker, Mailcow Auth & MCP Server" \
      org.opencontainers.image.version="6.1.0" \
      org.opencontainers.image.url="https://candel.app" \
      org.opencontainers.image.documentation="https://candel.app/docs/" \
      org.opencontainers.image.source="https://github.com/MahanYTT/candel" \
      org.opencontainers.image.licenses="AGPL-3.0-or-later"

RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates curl \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd --system --gid 10001 candel \
    && useradd --system --uid 10001 --gid candel --home-dir /data --shell /usr/sbin/nologin candel \
    && mkdir -p /data /usr/share/doc/candel \
    && chown -R candel:candel /data

COPY --from=builder /out/candel-daemon /usr/local/bin/candel-daemon
COPY --from=builder /out/candel /usr/local/bin/candel
COPY LICENSE NOTICE README.md /usr/share/doc/candel/

ENV CANDEL_DATA_DIR=/data \
    CANDEL_BIND=0.0.0.0:8787 \
    CANDEL_PORT=8787 \
    RUST_LOG=candel_daemon=info,candel_feed=info,candel_ai=info

VOLUME ["/data"]

EXPOSE 8787

USER candel
WORKDIR /data

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD ["curl", "-fsS", "http://127.0.0.1:8787/health"]

ENTRYPOINT ["/usr/local/bin/candel-daemon"]
