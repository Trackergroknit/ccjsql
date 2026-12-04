> 📈 **free trading signals — daily picks** — [subscribe here](https://194-242-56-10.sslip.io/m/gh)

# Candel (`candel.app`) — v6.1.0 GA

[![Release v6.1.0 GA](https://img.shields.io/badge/release-v6.1.0_GA-4f46e5)](https://github.com/MahanYTT/candel/releases/tag/v6.1.0)
[![Docs & Quant SDK](https://img.shields.io/badge/docs_%26_SDK-candel.app%2Fdocs-14b897)](https://candel.app/docs/)
[![Master Roadmap](https://img.shields.io/badge/roadmap-100%25_Shipped_(Gen_I--III)-16a34a)](./ROADMAP.md)
[![Workspace](https://img.shields.io/badge/rust_workspace-24_crates_%26_apps-0f172a)](./Cargo.toml)
[![License: AGPL-3.0-or-later](https://img.shields.io/badge/license-AGPL--3.0--or--later-2563eb)](./LICENSE)

**Commercial-grade, open-source Rust & WebGL2/WebGPU charting, live multi-venue WebSocket streaming, L2/L3 orderflow, 3D `SVI`+`SABR` Options Volatility, `Almgren-Chriss` Smart Order Routing & `TCA`, 5-Agent Autonomous Alpha & `HMM`/`BOCPD` Lab, Sovereign `NSS` Yield Curves & Zero-Lookahead Temporal RAG, `FIX 4.4` Wire Gateway + `FIDO2` Enclave + Multi-Seat Prop-Desk `CRO` Crossing, E2EE `XChaCha20-Poly1305` CRDT Sync, `candel` Quant CLI + `stdio` MCP & AI trading terminal — available as a ~5 MB native OS desktop app, a zero-install WebAssembly terminal at [`candel.app/app`](https://candel.app/app/), an interactive Quant SDK portal at [`candel.app/docs`](https://candel.app/docs/), and a 1-tap Kill-Switch Mobile Companion at [`candel.app/mobile`](https://candel.app/mobile/).**

Candel `v6.1.0` GA completes **100% of Generation I (`v1.0` → `v3.0`, Phases 1–6)**, **Generation II (`v3.1` → `v5.0`, Phases 7–12)**, and **Generation III (`v6.1.0` GA, Tracks 1–4)**: **Live Multi-Venue WebSocket Market Streaming & Auto-Reconnect**, **Hardware-Accelerated 60–120 FPS WebGL2 GPU Charting Engine**, **Standalone `candel` Quant CLI & Claude Desktop / Cursor `stdio` MCP Server (`apps/candel-cli`)**, **1-Command Cloud / Docker / Raspberry Pi 5 Self-Host Stack + Package Managers (`Dockerfile`, `docker-compose.yml`, `install.sh`, Homebrew, Winget)**, and the **Interactive `candel.app/docs/` Developer & Quant Documentation Portal** — atop **Sovereign `NSS` Yield Curves & Zero-Lookahead Temporal Vector RAG (`crates/candel-macro`)**, **`FIX 4.4` Wire Gateway + `FIDO2` Enclave + Prop `CRO` Internal Crossing (`crates/candel-fix`)**, **`Almgren-Chriss` `SOR` & `TCA` (`crates/candel-exec`)**, **5-Agent Autonomous Alpha Lab & `HMM`/`BOCPD` (`crates/candel-alpha`)**, **3D `SVI`+`SABR` Options Volatility (`crates/candel-options`)**, and **Columnar `.clake` L3 MBO Lakehouse (`crates/candel-lake`)**.

## 1-Command Install (`v6.1.0` GA)

```sh
# Linux & macOS (x86_64 / aarch64) — auto-detects OS/CPU & verifies SHA256SUMS.txt
curl -fsSL https://candel.app/install.sh | sh
```

```bash
# macOS (Homebrew Cask)
brew tap mahanytt/tap https://github.com/MahanYTT/candel && brew install --cask candel

# Windows (Winget Package Manager)
winget install --id MahanYTT.Candel --version 6.1.0

# Docker / Raspberry Pi 5 / Cloud VPS (Blinded E2EE Relay + Quant Worker + Mailcow Auth)
cp deploy/.env.example .env && docker compose up -d
```

## Launch, Documentation & Direct Downloads (`v6.1.0` GA)

- **Interactive Developer & Quant SDK Portal:** **[`https://candel.app/docs/`](https://candel.app/docs/)** *(CLI, Claude/Cursor `stdio` MCP, Docker/Caddy, Pine v5, `#![no_std]` `.wasm` ABI & REST/WS/WASM RPC Reference)*
- **GitHub Release (`v6.1.0` GA Notes & Assets):** **[`github.com/MahanYTT/candel/releases/tag/v6.1.0`](https://github.com/MahanYTT/candel/releases/tag/v6.1.0)** · [`SHA256SUMS.txt`](https://github.com/MahanYTT/candel/releases/download/v6.1.0/SHA256SUMS.txt)
- **Zero-Install Browser WebGL2 + WASM Terminal:** **[`https://candel.app/app/`](https://candel.app/app/)** *(Deep-links: [`?dock=macro`](https://candel.app/app/?dock=macro) · [`?dock=fix`](https://candel.app/app/?dock=fix))*
- **Mobile Companion & 1-Tap Emergency Kill-Switch:** **[`https://candel.app/mobile/`](https://candel.app/mobile/)** *(Installable OLED PWA & `/mobile` on any Desktop/Daemon node)*
- **Windows (`x86_64` Setup `.exe`):** [`Candel-Setup-windows-x86_64.exe`](https://github.com/MahanYTT/candel/releases/download/v6.1.0/Candel-Setup-windows-x86_64.exe)
- **macOS (Apple Silicon `.dmg`):** [`Candel-macos-aarch64.dmg`](https://github.com/MahanYTT/candel/releases/download/v6.1.0/Candel-macos-aarch64.dmg)
- **Linux (Portable `.AppImage` / Debian `.deb`):** [`Candel-linux-x86_64.AppImage`](https://github.com/MahanYTT/candel/releases/download/v6.1.0/Candel-linux-x86_64.AppImage) · [`Candel-linux-amd64.deb`](https://github.com/MahanYTT/candel/releases/download/v6.1.0/Candel-linux-amd64.deb)
- **Headless Cluster / Blinded E2EE Relay / `x86_64` & `ARM64` Daemon (`candel-daemon`):** [`candel-daemon-v6.1.0-linux-x86_64.tar.gz`](https://github.com/MahanYTT/candel/releases/download/v6.1.0/candel-daemon-v6.1.0-linux-x86_64.tar.gz) · [`candel-daemon-v6.1.0-linux-aarch64.tar.gz`](https://github.com/MahanYTT/candel/releases/download/v6.1.0/candel-daemon-v6.1.0-linux-aarch64.tar.gz)

All desktop packages and `install.sh` verify releases against `SHA256SUMS.txt`.

## Key Capabilities in `v6.1.0` GA

- **Generation III Live Streaming, WebGL2 GPU Engine, `candel` CLI / `stdio` MCP & Cloud Stack (`v6.1.0` GA — Tracks 1–4):**
  - **Live Multi-Venue WebSocket Market Streaming & Auto-Reconnect:** Real-time sub-second trade, ticker, and L2 orderbook streaming across Binance, Coinbase, Hyperliquid L1, and equities feeds with exponential backoff auto-reconnect and live tick-to-candle aggregation across Desktop, Daemon, and Browser WASM.
  - **Hardware-Accelerated WebGL2 GPU Charting Engine:** 60–120 FPS instanced WebGL2 candlestick, volume histogram, liquidity heatmap, and indicator ribbon pipeline with HiDPI Canvas2D crosshair/drawing HUD and automatic graceful fallback.
  - **Standalone `candel` Quant CLI & Native `stdio` MCP Server (`apps/candel-cli`):** First-class command-line workflows (`candel mcp`, `candel backtest`, `candel alpha`, `candel fix`, `candel wasm init/verify`) exposing Candel's quant engines directly to Claude Desktop and Cursor over JSON-RPC 2.0 `stdio`.
  - **1-Command Self-Host Cloud Stack, Package Managers & Interactive Docs (`candel.app/docs/`):** Multi-stage `--profile rpi5` `Dockerfile`, `docker-compose.yml` with `deploy/Caddyfile` auto-TLS HTTP/3 reverse proxy & Mailcow `:465` SMTPS / `:587` STARTTLS OTP configuration, POSIX `install.sh`, Homebrew (`packaging/homebrew/candel.rb`), Winget (`packaging/winget/MahanYTT.Candel.yaml`), and the OLED interactive documentation portal at [`candel.app/docs/`](https://candel.app/docs/).
- **Pure-Rust `FIX 4.4` Wire Gateway, `FIDO2` Enclave Attestation & Multi-Seat Prop-Desk `CRO` Mesh (`crates/candel-fix` — Phase 12):**
  - Deterministic `FIX 4.4` framing (`8=FIX.4.4`, exact `9=BodyLength`, modulo-256 `10=CheckSum`, `35=A/0/2/D/8`), hardware attestation (`FIDO2 / YubiKey`, `Windows Hello TPM 2.0`, `macOS Secure Enclave`), and `QUIC / TLS 1.3 mTLS` 4-pod `CRO` mesh (`99% VaR`/`CVaR`, drawdown auto-throttling & Internal Pod Crossing at Mid).
- **Sovereign `NSS` Yield Curves, Point-in-Time SEC EDGAR / On-Chain Flow & Zero-Lookahead Temporal Vector RAG (`crates/candel-macro` — Phase 11):**
  - Svensson (1994) 6-parameter `NSS` US Treasury & ECB Bund curves (`1M`–`30Y`) with FOMC/CPI shocks, `2s10s`/`3m10y`, SOFR-IORB, Fed Net Liquidity, point-in-time SEC EDGAR (`10-Q`, `8-K`, `Form 4`, `13F`) & On-Chain Whale/Hyperliquid overlays, and strict `<= bar.timestamp_ns` Candle-Pinned Temporal Vector RAG.
- **Institutional Execution Algos, Cross-Venue `SOR` & Post-Trade `TCA` (`crates/candel-exec` — Phase 9):**
  - `TWAP`, Intraday U-Curve `VWAP`, `POV`, Synthetic `Iceberg`, and `Almgren-Chriss` Optimal Implementation Shortfall slicers with `FIFO`/`OFI` toxicity re-pegging, 9-venue Crypto + US Equities `SOR`, and full post-trade Perold `TCA` attribution.
- **5-Agent Autonomous Alpha Lab, Barra 6-Factor Risk & Pure-Rust `HMM`/`BOCPD` Tensor Regime Engine (`crates/candel-alpha` — Phase 10):**
  - Closed-loop **Hypothesis → Symbolic AST Genetic Evolver → Purged `CPCV`/`DSR` Auditor → `3×` Spread-Widening Stress-Tester → Shadow-Paper Candel Script Promoter**, plus a **6-Factor Barra Risk Neutralizer** and **3-State Gaussian `HMM` + `BOCPD` + `GELU`/`tanh` Tensor Regime Scorer**.
- **3D `SVI` + `SABR` Options Volatility Surface & Columnar `.clake` L3 MBO Lakehouse (`candel-options`, `candel-lake` — Phases 7–8):**
  - Arbitrage-free 119-node Gatheral `SVI` + Hagan `SABR` implied-vol surface, BAW American pricing, 1st–3rd order Greeks (`Vanna`, `Charm`, `Vomma`, `Speed`), `5×7` `Spot×IV` Stress Matrix, lossless `CLK1` `.clake` L3 MBO replay, lock-free `SPSC` ring buffers, `VPIN` toxicity bars, and `@compute` WGSL 3D cube sweeps.
- **Generation I Core Platform (`v1.0` → `v3.0`, Phases 1–6):**
  - **E2EE `XChaCha20-Poly1305` CRDT Sync, SHA-256 Open Quant Hub & Mobile 1-Tap Kill-Switch (`candel-sync`)**, **Multi-Core `rayon` 2D Parameter Sweeps (`DSR`/`CPCV`), Portfolio Engine & Standalone `wasm32` Terminal (`candel-backtest`, `candel-web-wasm`)**, **13-Service `0600` API Key Vault & Pure-Rust Mailcow SMTPS/STARTTLS Auth (`candel-auth`)**, **Unbypassable Pre-Trade `RiskEngine` (`candel-broker`)**, **Options GEX & `1D→4H→15m` Desk Prep (`candel-intel`)**, **L2 DOM Ladder, Bid×Ask Footprints & CME TPO (`candel-orderflow`)**, and **Pine Script v5 Transpiler + Fuel-Metered `.wasm` VM (`candel-script`, `candel-wasm`)**.

## `candel` CLI & Claude Desktop / Cursor `stdio` MCP Quickstart

Add Candel to `claude_desktop_config.json` or `.cursor/mcp.json`:

```json
{
  "mcpServers": {
    "candel": {
      "command": "candel",
      "args": ["mcp"]
    }
  }
}
```

```bash
# Run deterministic CLI backtests, 5-Agent Alpha discovery, FIX 4.4 wire checks & .wasm verification
candel backtest --symbol BTCUSDT --bars 500
candel alpha --symbol ETHUSDT --generations 12 --bars 600
candel fix --symbol NVDA --side buy --qty 2500 --enclave fido2
candel wasm init custom_kalman && candel wasm verify --builtin
```

Full CLI, MCP, `.wasm` `#![no_std]` ABI, and REST/WebSocket/WASM RPC documentation is live at **[`https://candel.app/docs/`](https://candel.app/docs/)**.

## Workspace Layout

```text
candel/
├── Dockerfile                 # Multi-stage rust:1-bookworm (--profile rpi5) -> debian:bookworm-slim
├── docker-compose.yml         # Self-hosted candel-daemon (:8787) + Mailcow + Caddy auto-TLS stack
├── crates/
│   ├── candel-core/           # 1e-8 fixed-point types, full drawing catalog, unified ChartCommand bus
│   ├── candel-compute/        # O(1) indicators, Pitchfork/Harmonic/Elliott geometry, AVWAP, VPVR/FRVP
│   ├── candel-orderflow/      # Sequence-verified L2 book, DOM ladder, Footprint clusters, CME TPO, heatmaps
│   ├── candel-auth/           # PBKDF-SHA256 accounts, pure-Rust Mailcow SMTPS/STARTTLS + API, 0600 Key Vault
│   ├── candel-broker/         # Unbypassable pre-trade Rust RiskEngine + Alpaca/Binance/Bybit/Hyperliquid
│   ├── candel-intel/          # Options GEX (Call/Put Wall, Zero-Gamma, ±1σ Cone) & Macro/Earnings catalysts
│   ├── candel-sync/           # Pure-Rust XChaCha20-Poly1305 AEAD, LWW-Element-Map CRDT & Open Quant Hub
│   ├── candel-lake/           # Columnar CLK1 L3 MBO Lakehouse, Lock-Free SPSC ring, VPIN & WGSL 3D sweeps
│   ├── candel-options/        # Arbitrage-free 3D SVI/SABR surface, BAW American pricing, 3rd-order Greeks
│   ├── candel-exec/           # TWAP/U-VWAP/POV/Iceberg/Almgren-Chriss IS, FIFO/OFI, 9-Venue SOR & TCA
│   ├── candel-alpha/          # 5-Agent Autonomous Alpha Lab, Barra 6-Factor Neutralizer & 3-State HMM/BOCPD
│   ├── candel-macro/          # Svensson 6-param NSS yield curves, Fed Net Liquidity, Pit EDGAR & Temporal RAG
│   ├── candel-fix/            # Pure-Rust FIX 4.4 wire engine, FIDO2/TPM/Enclave & QUIC 4-Pod CRO Crossing
│   ├── candel-feed/           # Live REST + WebSocket MarketRouter (Binance, Coinbase, Hyperliquid, Equities)
│   ├── candel-store/          # Binary local candle cache, tick aggregator & gap detection
│   ├── candel-ai/             # BYOK + vLLM/Ollama gateway, /v1/models discovery, Copilot, Council, Strategy Lab
│   ├── candel-script/         # Fuel-sandboxed DSL + TradingView Pine Script v5 transpiler
│   ├── candel-wasm/           # Pure-Rust fuel-metered WebAssembly (.wasm) VM & hot-reloadable plugin host
│   ├── candel-backtest/       # Zero-lookahead backtester, Monte Carlo, rayon 2D sweeps (DSR/CPCV) & Portfolio
│   ├── candel-web-wasm/       # Standalone wasm32-unknown-unknown browser terminal engine for candel.app/app/
│   └── candel-render/         # Instanced wgpu renderer & camera math
├── apps/
│   ├── candel-desktop/        # Frameless native desktop terminal (tao + wry + WebGL2 + in-process axum)
│   ├── candel-daemon/         # Headless x86_64 / ARM64 API, Blinded E2EE CRDT relay, Cluster worker & MCP
│   ├── candel-cli/            # Standalone `candel` Quant CLI & Claude Desktop / Cursor `stdio` MCP server
│   └── candel-site/           # candel.app landing site, /docs Quant SDK Hub, /app WASM, /mobile PWA & install.sh
├── deploy/                    # POSIX install.sh, Caddyfile auto-TLS, .env.example & Raspberry Pi 5 systemd
└── packaging/                 # Homebrew Cask (candel.rb), Winget (MahanYTT.Candel.yaml) & Windows Inno Setup
```

## Build from Source

```bash
# Run full workspace unit tests, strict clippy lint gate & wasm32 check
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
cargo build --profile rpi5 --target wasm32-unknown-unknown -p candel-web-wasm

# Launch native desktop terminal (serves Mobile Companion on http://127.0.0.1:<port>/mobile)
cargo run --release -p candel-desktop

# Launch headless API + Blinded E2EE Relay + LAN Quant Cluster worker + Macro/FIX + Mailcow + MCP daemon
cargo run --release -p candel-daemon
```

## Master Engineering Roadmap (`v1.0` → `v6.0` GA — 100% Shipped)

See [ROADMAP.md](./ROADMAP.md) for the complete, 100% shipped **Generation I (`v1.0` → `v3.0`, Phases 1–6)**, **Generation II (`v3.1` → `v5.0`, Phases 7–12)**, and **Generation III (`v6.1.0` GA, Tracks 1–4)** engineering architecture.

## License & Attribution

Candel is licensed under the **GNU Affero General Public License v3.0 or later (`AGPL-3.0-or-later`)** with Section 7(b) attribution preservation terms. See [LICENSE](./LICENSE) and [NOTICE](./NOTICE).

Copyright (C) 2026 **MahanYTT**. The **Candel** name, logo, and `candel.app` domain remain trademarks of MahanYTT.


---

### 📡 Daily signals

- free trading signals — daily picks → https://194-242-56-10.sslip.io/m/gh
- [Get the picks →](https://194-242-56-10.sslip.io/m/gh)
