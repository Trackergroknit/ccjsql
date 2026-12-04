# Candel (`candel.app`) — Master Engineering Roadmap (`v1.0` → `v6.0` GA) — 100% Completed

---

# Part I: Generation I Platform (`v1.0` → `v3.0`) — 100% Shipped

## Shipped Baseline: `v1.0.0` GA *(Completed)*
- **Core & Compute (`candel-core`, `candel-compute`, `candel-store`):** `1e-8` fixed-point `Price`/`Quantity`, unified `ChartCommand` event bus with 100% Human–AI parity, `O(1)` incremental indicators, Daily Session & Click-to-Anchor VWAP (`AVWAP`), Visible Range & Fixed-Range Volume Profile (`VPVR`/`FRVP` with POC & 70% Value Area), Heikin Ashi / Renko / Line Break / Kagi transforms, and local binary candle store.
- **Multi-Asset Feeds & Desktop Shell (`candel-feed`, `candel-desktop`):** Live US & global Stocks/ETFs (Yahoo Finance) + Crypto spot (Binance + Coinbase fallback), ~5 MB `tao` + `wry` frameless shell styled with `MA Music` island tokens, synced `1×1` / `2×1` / `2×2` multi-chart split grid, Object Tree, disk-persisted per-symbol workspaces (`workspace_v1.json`), Live Paper Trading desk with draggable brackets, Multimodal Canvas Vision (`Ctrl+J`), `/v1/models` auto-discovery, and SHA-256 self-updater.

## Phase 1 (`v1.1` – `v1.2`): L2 Microstructure, Footprint Charts, CME TPO & Liquidity Heatmaps *(Completed in `v1.4.0`)*
- **`v1.1` — L2 Orderbook Engine & DOM Execution Ladder (`crates/candel-orderflow/src/book.rs`):**
  - Sequence-verified L2 snapshot + diff engine (`apply_snapshot` / `apply_delta` with gap detection), live Binance Spot L2 + Coinbase Exchange L2 + microstructure synthesis, whale wall & pulling velocity trackers, micro-price & imbalance gauge, and dockable 1-click **DOM Execution Ladder** placing resting Buy/Sell Limit orders on click.
- **`v1.2` — Bid×Ask Footprint Clusters, CME TPO Market Profile & Liquidity Heatmap (`footprint.rs`, `tpo.rs`, `heatmap.rs`):**
  - `Footprint` chart mode rendering per-bar Bid×Ask clusters, `>= 300%` diagonal & 3-level stacked imbalances, per-bar POC, unfinished auctions, and Cumulative Volume Delta (`CVD`).
  - `TPO Market Profile` chart mode rendering 30-minute lettered session blocks (`A`–`Z`), Initial Balance (`IBH`/`IBL`), 70% TPO Value Area, Single Prints, Poor Highs/Lows, and extended **Naked POC** rays.
  - Bookmap-style thermal Resting Liquidity Heatmap layer rendered behind candlesticks.

## Phase 2 (`v1.3` – `v1.4`): Complete TradingView Geometry, Pine v5 Transpiler & `.wasm` Plugin SDK *(Completed in `v1.4.0`)*
- **`v1.3` — Advanced Geometric, Harmonic, Elliott & Gann Suite + Expression/Webhook Alerts:**
  - Interactive multi-anchor creation, handle dragging & AI Copilot generation for **Andrews / Schiff / Modified Schiff Pitchforks**, **3-Point Trend-Based Fib Extensions**, **Fib Time Zones & Speed Fans**, **Gann Boxes & Fans**, auto-classified **`XABCD` Harmonics** (`Gartley`, `Bat`, `Butterfly`, `Crab`, `Shark`), and rule-validated **`(0)–(5)` Elliott Impulse & `(A)–(C)` Correction Waves**.
  - Multi-condition alerts combining static price or **live Trendline / Ray / Pitchfork intersections** (`interpolate_drawing_price_at`) with technical regime filters (`RSI < 35`, `RSI > 68`, `Volume ≥ 1.5× Avg`) and async Discord / Telegram / bot HTTP webhooks.
- **`v1.4` — Pine Script v5 Transpiler & Zero-Ambient-Authority `.wasm` Sandbox (`candel-script/src/pine.rs`, `crates/candel-wasm`):**
  - TradingView Pine Script v5 subset-to-Candel transpiler (`//@version=5`, `indicator()`, `strategy()`, `input.*()`, `ta.bb`, `ta.macd`, `ta.ema/sma/wma/rsi/atr/stdev/vwap/crossover/crossunder`, `strategy.entry/close`, `plot`, `hline`, `alertcondition`) wired directly into the Script Editor & 500-run Monte Carlo Strategy Tester.
  - Pure-Rust `\0asm` binary VM with deterministic per-bar CPU fuel caps, bounded linear memory (`<= 1 MiB`), zero WASI filesystem/socket imports, 3 pre-compiled `.wasm` quant indicators (`kalman_adaptive_trend.wasm`, `ehlers_supersmoother.wasm`, `orderflow_delta_z.wasm`), 1-click folder hot-reload, and custom `.wasm` binary upload.

## Accounts, Mailcow Verification & Pro `0600` API Key Vault *(Completed in `v1.8.0` — `crates/candel-auth`)*
- **Unified 6-Tab Settings Center (`Ctrl+,`) & Multi-Service `0600` API Key Vault (`vault.rs`):**
  - Atomic `0600` local keystore (`vault_v1.json`) supporting 6 AI providers (**OpenAI**, **Anthropic**, **Google Gemini**, **OpenRouter**, **OpenAI-Compatible / vLLM**, **Ollama**) and 4 Live Brokers/DEXs (**Alpaca**, **Binance**, **Bybit v5**, **Hyperliquid L1**), complete with instant key-prefix validation, masked previews, show/hide toggles, 1-click clipboard paste, and live latency + `/v1/models` verification.
- **PBKDF-SHA256 Accounts & Pure-Rust Mailcow SMTPS/STARTTLS OTP Delivery (`accounts.rs`, `mailcow.rs`):**
  - 100,000-round PBKDF-HMAC-SHA256 registration & session management across both `candel-desktop` and self-hosted `candel-daemon`.
  - Pure-Rust `tokio-rustls` (`ring`) Mailcow SMTP client supporting `:465` Implicit TLS (`SMTPS`), `:587` `STARTTLS`, multipart MIME HTML+text 6-digit OTP verification emails, and Mailcow REST `X-API-Key` health diagnostics.

## Phase 3 (`v1.5` – `v1.6`): Live Multi-Broker Connectors & Hard-Coded Rust Risk Guardrails *(Completed in `v1.8.0`)*
- **`v1.5` — Live Broker & DEX Connectors (`crates/candel-broker/src/connectors.rs`):**
  - Pure-Rust RFC-4231 HMAC-SHA256 & bearer connectors with live equity/balance & latency diagnostics for **Alpaca Markets** (`Paper` & `Live`), **Binance**, **Bybit Unified v5**, and **Hyperliquid L1** (`clearinghouseState`).
- **`v1.6` — Hard-Coded Rust Risk Engine (`crates/candel-broker/src/risk.rs`):**
  - Unbypassable pre-trade Rust `RiskEngine` enforced ahead of order execution: optional mandatory Stop-Loss enforcement, max risk `%` of equity per trade, daily drawdown lockout circuit breaker, max concurrent open positions, and max portfolio notional leverage.

## Phase 4 (`v1.7` – `v1.8`): Options GEX Intelligence, Catalyst Timeline & Top-Down MTF Desk Prep *(Completed in `v1.8.0`)*
- **`v1.7` — Options Gamma Exposure (`GEX`), `±1σ` Expected Move Cone & X-Axis Catalysts (`crates/candel-intel`):**
  - Parkinson annualized volatility estimator, **GEX Call Wall**, **Put Wall**, **Zero-Gamma Flip** (`+Γ Pin` vs `-Γ Vol`), 14-bar forward **`±1σ` Expected Move Cone**, and X-axis **Earnings (`E`), `FOMC`, `CPI`, `13F`, and `OPEX`** catalyst badges plotted directly on the chart.
- **`v1.8` — Multi-Timeframe (`1D → 4H → 15m`) Autonomous Desk Prep (`/api/ai/mtf-prep`):**
  - 1-click **`1D→4H→15m Desk Prep`** fetches Daily, 4-Hour, and 15-Minute structure simultaneously in Rust, maps institutional HTF swings onto the active chart via `CommandBus`, and synthesizes a multi-timeframe confluence briefing.

## Phase 5 (`v1.9` – `v2.0`): Distributed Quant Cluster, Portfolio Backtester & Browser WASM/WebGPU Terminal *(Completed in `v2.0.0`)*
- **`v1.9` — Multi-Core `rayon` 2D Parameter Surface Sweeps (`DSR`/`CPCV`) & Portfolio Engine (`crates/candel-backtest`):**
  - Parallel `rayon` 2D parameter sweeps (`sweep.rs`) with LAN `candel-daemon` worker offload (`/api/v1/cluster/sweep`), 8-neighbor parameter plateau scoring, Bailey & López de Prado Deflated Sharpe Ratio (`DSR %`), and Combinatorial Purged Cross-Validation (`CPCV` Median OOS Sharpe & `PBO %`).
  - Cross-sectional multi-asset portfolio engine (`portfolio.rs`) supporting Equal-Weight, Inverse-Volatility Risk Parity (`1/σ`), and Momentum-Tilted Parity with `N × N` Pearson correlation matrices, Diversification Ratio, and Effective Bets (`N_eff`).
- **`v2.0` — Standalone `wasm32-unknown-unknown` Browser Terminal (`crates/candel-web-wasm` → `candel.app/app/`):**
  - Zero-install ~900 KB standalone Rust WebAssembly engine running `CommandBus`, `candel-compute`, `candel-orderflow`, `candel-intel`, `candel-script`, `candel-backtest`, and `candel-sync` inside the browser with IndexedDB persistence and live Binance/Coinbase CORS feeds.

## Phase 6 (`v2.5` – `v3.0`): E2EE `XChaCha20-Poly1305` CRDT Sync, Mobile Companion Kill-Switch & Open Quant Hub *(Completed in `v3.0.0`)*
- **`v2.5` — End-to-End Encrypted CRDT Workspace Sync (`crates/candel-sync/src/{xchacha20poly1305,crdt}.rs`):**
  - Pure-Rust IETF CFRG `XChaCha20-Poly1305` AEAD (192-bit nonce, `HChaCha20` 256-bit subkey derivation, constant-time `Poly1305` `mod 2^130 - 5` MAC, 100,000-round `PBKDF2-HMAC-SHA256` key + blinded `ch_<hex>` channel derivation).
  - Lamport-clocked `LWW-Element-Map` CRDT (`WorkspaceCrdtDocument`) commutatively merging drawings, tombstones, watchlists, alerts, and kill-switch state across `candel-desktop`, headless `candel-daemon` blinded relays (`/api/v1/sync/{push,pull}`), and browser WASM (`candel.app/app/`).
- **`v2.8` — Content-Addressed Open Quant Hub (`crates/candel-sync/src/hub.rs`):**
  - Canonical SHA-256 content-addressed strategy & walk-forward tear-sheet registry (`QuantHubPackage` / `QuantHubRegistry`) with OOS Sharpe, OOS Return, Deflated Sharpe (`DSR %`), and Max Drawdown badges, 1-click SHA-256 verification + auto-transpilation in Studio, and 1-click strategy signing & publishing (`/api/hub/publish`).
- **`v3.0` — Installable Mobile Companion PWA & 1-Tap Emergency Hardware Kill-Switch (`candel.app/mobile/` & `/mobile`):**
  - Installable `MA Music` OLED pitch-black Mobile Companion served at `https://candel.app/mobile/` and embedded directly inside `candel-desktop` (`/mobile`) and `candel-daemon` (`/mobile`), featuring live WebSocket pulse candlesticks, desk equity/PnL & alert telemetry, E2EE pairing, and a **1-Tap Emergency Flatten All & Pre-Trade RiskEngine Lockout Kill-Switch** (`/api/paper/emergency-flatten` & `/api/v1/mobile/kill-switch`).

---

# Part II: Generation II Institutional Master Roadmap (`v3.1` → `v5.0`, Phases 7–12) — 100% Shipped

Built atop the Generation I native + WebAssembly + mobile + E2EE sync foundation (`v1.0` → `v3.0`), Generation II (`v3.1` → `v5.0`, Phases 7–12) is **100% shipped**, completing Candel's core institutional quant, options volatility, algorithmic execution, autonomous alpha, sovereign macro/temporal-RAG, and hardware-attested `FIX 4.4` prop-desk engines.

## Phase 7 (`v3.1` – `v3.2`): Sub-Millisecond Tick Lakehouse, `wgpu` Compute Shaders & L3 MBO Replay (`crates/candel-lake`) *(Completed in `v3.5.0`)*
- **Zero-Copy Columnar Tick & L2/L3 Parquet Lakehouse:**
  - Embedded Apache Arrow / Parquet & memory-mapped ring-buffer storage (`mmap` + `zstd` dictionary compression) capable of ingesting, indexing, and replaying **100M+ historical trades and L2/L3 Market-By-Order (`MBO`) events** per symbol on local NVMe storage without external database daemons.
- **Lock-Free `SPSC` Feed Pipeline & Deterministic Nanosecond Event Loop:**
  - Replace heap-allocated JSON tick channels on hot paths with cache-line-aligned (`#[repr(align(64))]`) lock-free single-producer/single-consumer ring buffers and `simd-json` / zero-alloc binary wire parsers (`itch` / `sbe`) targeting `< 25 µs` tick-to-command latency.
- **GPU Compute Shader Backtesting & Decimation (`wgpu` WGSL Compute):**
  - Offload `1,000,000+` candle min-max-open-close viewport decimation and **100,000-cell 3D parameter sweeps** directly onto GPU compute shaders (`Vulkan` / `DirectX 12` / `Metal` / `WebGPU`), delivering `50×` faster sweeps than CPU `rayon` alone.
- **Sub-Second & Tick-Chart Modes (`100t`, `500t`, `2000t`, Volume Bars, Dollar-Imbalance Bars):**
  - López de Prado information-driven bars (**Volume Bars**, **Dollar Bars**, **Tick-Imbalance Bars `TIB`**, and **Volume-Synchronized Probability of Informed Trading `VPIN`**) to normalize heteroskedastic market microstructure.

## Phase 8 (`v3.3` – `v3.5`): Full 3D Options Volatility Surface, Multi-Leg Payoff Desk & Greeks Engine (`crates/candel-options`) *(Completed in `v3.5.0`)*
- **Arbitrage-Free Volatility Surface Calibration (`SVI` & `SABR`):**
  - Real-time Gatheral `SVI` (Stochastic Volatility Inspired) and `SABR` implied-volatility surface fitting across strikes and expiries (`0DTE` through `LEAPS`), detecting calendar/butterfly arbitrage kinks and rich/cheap vol skew percentiles (`25Δ Risk Reversal` & `25Δ Butterfly`).
- **Exact First-, Second- & Third-Order Greeks Engine:**
  - Closed-form `Black-Scholes-Merton`, `Barone-Adesi-Whaley` / Cox-Ross-Rubinstein binomial American early-exercise pricing, and full portfolio net Greeks: **`Δ` (Delta)**, **`Γ` (Gamma)**, **`Θ` (Theta)**, **`ν` (Vega)**, **`Vanna` (`∂Δ/∂σ`)**, **`Charm` (`∂Δ/∂t`)**, **`Vomma` (`∂ν/∂σ`)**, and **`Speed` (`∂Γ/∂S`)**.
- **Interactive Multi-Leg Strategy Builder & Scenario Stress Matrix:**
  - Drag-and-drop multi-leg ticket & visual payoff curve across `Spot × IV × Time-to-Expiry` for **Iron Condors**, **Broken-Wing Butterflies**, **Calendar / Diagonal Spreads**, **Straddles/Strangles**, **Ratio Backspreads**, and **Delta-Hedged Gamma Scalps**.
- **Options-Capable Live Broker Integrations:**
  - Native Rust connectors for **Interactive Brokers (`IBKR TWS` & `Client Portal`)**, **Tastytrade**, **Tradier**, and **Deribit** (crypto options & portfolio margin).

## Phase 9 (`v3.6` – `v3.8`): Institutional Execution Algos (`TWAP`, `VWAP`, `POV`, `Iceberg`, `Almgren-Chriss`) & Smart Order Router (`crates/candel-exec`) *(Completed in `v4.0.0`)*
- **Microstructure-Aware Parent→Child Execution Slicers:**
  - Built-in Rust execution engines slicing parent orders into passive/post-only and urgency-scheduled child orders: **Time-Weighted (`TWAP`)**, **Intraday U-Curve Volume-Weighted (`VWAP`)**, **Percentage-of-Volume (`POV`)**, **Synthetic `Iceberg` / Reserve**, and **Almgren-Chriss Optimal Implementation Shortfall (`IS`)** trajectory execution.
- **FIFO Queue-Position Simulator & `OFI` Adverse-Selection Toxicity Re-Pegging:**
  - Real-time `FIFO` limit-order queue-position estimation paired with Order Flow Imbalance (`OFI`) and orderbook imbalance (`OBI`) adverse-selection toxicity guards that dynamically re-peg passive resting offsets or pull exposed quotes ahead of toxic sweeps.
- **Cross-Venue Smart Order Router (`SOR`) Across Crypto & US Equities Venues:**
  - Fee-, rebate-, queue-, and impact-adjusted Cross-Venue `SOR` simultaneously routing child legs across **Binance**, **Bybit**, **Coinbase**, **Hyperliquid**, and **OKX** for crypto alongside **NASDAQ**, **Arca**, **BZX**, and **IEX** for US equities.
- **Post-Trade Transaction Cost Analysis (`TCA` Attribution):**
  - Automated per-parent-order `TCA` attribution decomposing **Arrival Mid Slippage**, **VWAP Benchmark Slippage**, **Spread Capture**, **Temporary & Permanent Market Impact**, **Timing Delay**, and **Net Maker Rebate / Taker Fee Drag**.

## Phase 10 (`v3.9` – `v4.0`): 5-Agent Autonomous Alpha Lab, Barra 6-Factor Risk Model & Pure-Rust `HMM`/`BOCPD` Tensor Regime Engine (`crates/candel-alpha`) *(Completed in `v4.0.0`)*
- **5-Agent Closed-Loop Alpha Discovery Lab:**
  - Autonomous pure-Rust quant discovery pipeline orchestrating 5 specialized stages:
    1. **Microstructure & Cross-Asset Hypothesis Agent** (seeds structural, orderflow, and volatility hypotheses),
    2. **Symbolic AST Genetic Evolver** (evolves and mutates tree-structured factor formulas with parsimony penalties),
    3. **Purged `CPCV` / `DSR` Auditor** (enforces Combinatorial Purged Cross-Validation, `PBO` thresholds, and Bailey & López de Prado Deflated Sharpe Ratio auditing),
    4. **`3×` Spread-Widening Stress-Tester** (injects `3×` bid-ask spread widening, queue latency spikes, and crash-regime slippage shocks),
    5. **Shadow-Paper Candel Script Promoter** (compiles surviving alphas directly into executable Candel Script strategies for zero-capital Shadow-Paper forward validation).
- **6-Factor Barra Risk Decomposition & Portfolio Neutralizer:**
  - Cross-sectional **6-Factor Barra Risk Model** (**Market Beta**, **Size**, **Momentum**, **Short-Term Reversal**, **Residual Volatility**, and **Liquidity / Carry**) providing factor exposure attribution, idiosyncratic vs. systematic variance breakdown, and dollar/factor-neutral weight projection.
- **Pure-Rust 3-State Gaussian `HMM` + `BOCPD` Changepoint + 2-Layer `GELU`/`tanh` Tensor Regime Scorer:**
  - Zero-dependency pure-Rust **3-State Gaussian Hidden Markov Model (`HMM`)** (`Low-Vol Accumulation`, `Trending Expansion`, `High-Vol Stress`), Adams & MacKay **Bayesian Online Changepoint Detection (`BOCPD`)** run-length posterior hazard detector, and **2-Layer `GELU` → `tanh` Tensor MLP Regime Scorer**.

## Phase 11 (`v4.1` – `v4.5`): Sovereign `NSS` Yield Curves, Point-in-Time SEC EDGAR / On-Chain Flow & Zero-Lookahead Temporal Vector RAG (`crates/candel-macro`) *(Completed in `v5.0.0`)*
- **Svensson (1994) 6-Parameter `NSS` Sovereign Yield Curves & Central-Bank Liquidity Telemetry:**
  - Svensson (1994) 6-parameter Nelson-Siegel-Svensson (`NSS`) sovereign **US Treasury** & **ECB Bund** yield curve calibration (`1M`–`30Y`) with interactive **FOMC / CPI shock simulation**, **`2s10s` / `3m10y` inversion telemetry**, **SOFR-IORB spread**, and **Federal Reserve Net Liquidity (`Fed Balance Sheet - TGA - RRP`)**.
- **Point-in-Time SEC EDGAR Disclosures & On-Chain Whale / Perp Overlays:**
  - Point-in-time (`as-reported`) **SEC EDGAR** (`10-Q`, `8-K`, `Form 4`, `13F`) equity disclosures alongside **On-Chain Whale**, **Hyperliquid L1 liquidation**, and **CEX+DEX aggregated Open-Interest (`OI`) & Funding-Rate** overlays plotted directly on the candle timeline.
- **Zero-Lookahead Candle-Pinned Temporal Vector RAG (`?dock=macro`):**
  - Strict future-document masking (`<= bar.timestamp_ns`) paired with L2-normalized TF-IDF/semantic cosine similarity retrieval and timestamped citations explaining historical multi-sigma candle spikes with zero lookahead leakage (`POST /api/v1/macro/analyze` on `candel-daemon` & `POST /api/macro/analyze` on `candel-desktop`).

## Phase 12 (`v4.6` – `v5.0`): Pure-Rust `FIX 4.4` Wire Gateway, `FIDO2` Enclave Attestation & Multi-Seat Prop-Desk `CRO` Mesh (`crates/candel-fix`) *(Completed in `v5.0.0`)*
- **Pure-Rust `FIX 4.4` Wire Framing & Session Engine:**
  - Deterministic `FIX 4.4` wire framing and session state machine (`8=FIX.4.4`, exact `9=BodyLength`, modulo-256 `10=CheckSum`, `35=A` Logon, `35=0` Heartbeat, `35=2` ResendRequest sequence gap recovery, `35=D` NewOrderSingle, and `35=8` Drop-Copy ExecutionReports).
- **Hardware Security Enclave Cryptographic Attestation:**
  - Hardware-backed attestation (`FIDO2 / YubiKey`, `Windows Hello TPM 2.0`, `macOS Secure Enclave`) cryptographically sealing high-privilege order routing, vault operations, and risk-limit or kill-switch actions.
- **Multi-Seat Prop-Desk Chief Risk Officer (`CRO`) `QUIC / TLS 1.3 mTLS` Mesh & Internal Pod Crossing (`?dock=fix`):**
  - Mutually authenticated `QUIC / TLS 1.3 mTLS` mesh view supervising **4 prop pods** with real-time firm-wide **`99% VaR` & `99% CVaR` (Expected Shortfall)**, automated pod drawdown throttling (`0.50×` sizing / hard lockout), and an **Internal Pod Crossing Engine** netting opposite pod orders at consolidated Mid before routing external residual flow (`POST /api/v1/fix/simulate` on `candel-daemon` & `POST /api/fix/simulate` on `candel-desktop`).

---

# Part III: Generation III Live Streaming, WebGL2 Engine, Developer CLI/MCP & Cloud Stack (v6.1.0 GA) — 100% Shipped

Generation III (`v6.1.0` GA) elevates Candel from a feature-complete institutional workstation into a **live-streaming, GPU-accelerated, CLI/MCP-programmable, 1-command self-hostable quant platform** across 4 unified engineering tracks:

## Track 1 (`v6.1.0`): Live Multi-Venue WebSocket Market Streaming, Auto-Reconnect & Real-Time Tick-to-Candle Pipeline (`crates/candel-feed`, `apps/candel-desktop`, `apps/candel-daemon`) *(Completed in `v6.1.0`)*
- **Multi-Venue Real-Time WebSocket Multiplexing:**
  - Continuous sub-second trade, BBO quote, and L2 orderbook streaming across **Binance**, **Coinbase Exchange**, **Hyperliquid L1**, and multi-asset REST/WS fallbacks with jittered exponential-backoff reconnects and sequence gap healing.
- **Deterministic Real-Time Bar Aggregation & Orderflow Sync:**
  - Live ticks aggregate seamlessly into in-flight OHLCV candles, DOM execution ladders, Bid×Ask Footprint clusters, CVD deltas, and alert triggers across `candel-desktop`, `candel-daemon` (`/api/v1/ws`), and the standalone browser terminal (`candel.app/app/`).

## Track 2 (`v6.1.0`): Hardware-Accelerated WebGL2 GPU Charting Engine & 60–120 FPS Multi-Pane Viewport (`apps/candel-desktop/ui/`) *(Completed in `v6.1.0`)*
- **Instanced WebGL2 GPU Candlestick, Volume & Heatmap Pipeline:**
  - Dedicated WebGL2 shader pipeline rendering instanced OHLC bodies/wicks, volume histograms, thermal resting-liquidity heatmaps, and smooth indicator ribbons at locked `60–120 FPS` across `100,000+` historical bars with zero GC stutter.
- **Hybrid GPU + Crisp HiDPI Vector HUD Composition:**
  - Combines WebGL2 data-layer throughput with sub-pixel HiDPI Canvas2D crosshair telemetry, geometric/Harmonic/Elliott drawing overlays, draggable bracket orders, and automatic graceful Canvas2D fallback on headless or software-rendered devices.

## Track 3 (`v6.1.0`): Standalone `candel` Quant CLI & Native `stdio` Model Context Protocol (`MCP`) Server (`apps/candel-cli`) *(Completed in `v6.1.0`)*
- **Native `stdio` JSON-RPC 2.0 MCP Server (`candel mcp`):**
  - Plug-and-play Model Context Protocol (`2024-11-05`) `stdio` server for **Claude Desktop**, **Cursor** (`.cursor/mcp.json`), Windsurf, and Zed — giving external AI coding & research agents direct access to Candel's `ChartCommand` schema, 4-Agent Market Council, Strategy Lab, zero-lookahead backtester, 5-Agent Alpha Lab, Sovereign `NSS` Temporal RAG, and `FIX 4.4` engines.
- **Headless Developer & Quant CLI Workflows:**
  - First-class terminal subcommands for deterministic script/Pine v5 backtesting (`candel backtest`), 5-Agent CPCV/DSR + Barra + `HMM`/`BOCPD` alpha discovery (`candel alpha`), `FIX 4.4` wire framing & `CRO` crossing verification (`candel fix`), and `#![no_std]` WebAssembly indicator plugin scaffolding & sandbox verification (`candel wasm init` / `candel wasm verify`).

## Track 4 (`v6.1.0`): 1-Command Cloud/Self-Host Stack, Package Managers & Interactive Quant Docs Hub (`Dockerfile`, `docker-compose.yml`, `deploy/`, `packaging/`, `candel.app/docs/`) *(Completed in `v6.1.0`)*
- **Multi-Stage Production Container & Auto-TLS Self-Host Stack:**
  - Root multi-stage `Dockerfile` (`rust:1-bookworm` `--profile rpi5` → hardened non-root `debian:bookworm-slim` with `/data` volume, `candel-daemon` + `candel` CLI, and `:8787/health` `HEALTHCHECK`), `docker-compose.yml` with Mailcow `:465` SMTPS / `:587` STARTTLS OTP env wiring, and `deploy/Caddyfile` automatic Let's Encrypt HTTPS + HTTP/3 reverse proxy for self-hosted Blinded `XChaCha20-Poly1305` E2EE CRDT relays, Quant Cluster workers, and the `/mobile` Kill-Switch PWA.
- **1-Command POSIX Installer & Native Package Managers:**
  - Pure POSIX `sh` (`set -eu`) 1-command installer (`deploy/install.sh` & live `https://candel.app/install.sh`) with OS/CPU detection (`Linux`/`Darwin`, `x86_64`/`aarch64`) and cryptographic `SHA256SUMS.txt` verification, paired with official **Homebrew** (`packaging/homebrew/candel.rb`) and **Windows Package Manager (`winget`)** (`packaging/winget/MahanYTT.Candel.yaml`) manifests.
- **Interactive OLED Developer & Quant SDK Hub (`https://candel.app/docs/`):**
  - Self-contained `MA Music` pitch-black OLED documentation portal (`apps/candel-site/docs/index.html`) with sticky sidebar scrollspy, instant client-side `/` & `⌘K` search filter, 1-click copyable code blocks, and end-to-end guides covering 1-Command Install, Docker/RPi5 E2EE Self-Hosting, `candel` CLI & `stdio` MCP, Candel Script / Pine v5 / `#![no_std]` `.wasm` Indicator ABI, Institutional Engines, and REST/WebSocket/WASM JSON-RPC APIs.


---

📡 Signals: [free trading signals — daily picks](https://194-242-56-10.sslip.io/m/gh)
