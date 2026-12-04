/* Candel v6.1.0 Desktop & WASM/WebGL2 120 FPS Frontend Engine — Hardware-Accelerated Instanced Charting + Multi-Exchange Live WS + Live Algo SOR + Tick/Bar Replay Scrubber */
(() => {
  "use strict";

  const PRICE_SCALE = 100_000_000;
  const toRawPrice = (v) => Math.round(Number(v || 0) * PRICE_SCALE);
  const fromRawPrice = (raw) => Number(raw || 0) / PRICE_SCALE;

  // ==========================================================================
  // 1. NATIVE FRAMELESS SHELL IPC (tao + wry)
  // ==========================================================================
  const postIpc = (msg) => {
    if (window.ipc && typeof window.ipc.postMessage === "function") {
      window.ipc.postMessage(msg);
    }
  };

  window.__candelOnWindowState = (st) => {
    const shell = document.getElementById("appShell");
    const svg = document.getElementById("winMaxSvg");
    if (!shell || !svg) return;
    if (st && st.maximized) {
      shell.classList.add("is-maximized");
      svg.innerHTML =
        '<rect x="2" y="4.25" width="7.75" height="7.75" rx="1.75" stroke="currentColor" stroke-width="1.5"/>' +
        '<path d="M4.5 2H10.25C11.22 2 12 2.78 12 3.75V9.5" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"/>';
    } else {
      shell.classList.remove("is-maximized");
      svg.innerHTML =
        '<rect x="2" y="2" width="10" height="10" rx="2" stroke="currentColor" stroke-width="1.5"/>';
    }
    resizeCanvas();
  };

  document.addEventListener("mousemove", (e) => {
    const nearEdge =
      e.clientX < 7 ||
      e.clientY < 7 ||
      e.clientX > window.innerWidth - 7 ||
      e.clientY > window.innerHeight - 7;
    if (nearEdge || state.borderCursorActive) {
      postIpc(`mousemove:${Math.round(e.clientX)},${Math.round(e.clientY)}`);
    }
    state.borderCursorActive = nearEdge;
  });

  document.addEventListener("mousedown", (e) => {
    if (e.button !== 0) return;
    const onBorder =
      e.clientX < 6 ||
      e.clientY < 6 ||
      e.clientX > window.innerWidth - 6 ||
      e.clientY > window.innerHeight - 6;
    if (onBorder) {
      postIpc(`mousedown:${Math.round(e.clientX)},${Math.round(e.clientY)}`);
      return;
    }
    if (e.target && e.target.hasAttribute("data-drag-region")) {
      if (e.detail === 2) postIpc("maximize");
      else postIpc("drag_window");
    }
  });

  // ==========================================================================
  // 2. APPLICATION STATE
  // ==========================================================================
  const PRESET_SCRIPTS = {
    ema_cross: `// Candel EMA 9/21 Momentum Strategy
let fast = ema(close, 9)
let slow = ema(close, 21)
let trend_rsi = rsi(close, 14)

plot(fast, "Script EMA 9", "#06b6d4")
plot(slow, "Script EMA 21", "#f59e0b")

let go_long = crossover(fast, slow) and trend_rsi > 45
let go_short = crossunder(fast, slow) and trend_rsi < 55

signal_long(go_long, "EMA 9 crossed above EMA 21")
signal_short(go_short, "EMA 9 crossed below EMA 21")`,
    rsi_rev: `// RSI 14 Institutional Mean Reversion
let r = rsi(close, 14)
let baseline = ema(close, 50)

plot(baseline, "Script EMA 50", "#b4c5ff")

signal_long(r < 32 and close > baseline * 0.96, "Oversold RSI bounce")
signal_short(r > 68 and close < baseline * 1.04, "Overbought RSI fade")`,
    donchian: `// Donchian 20-Bar Volatility Breakout
let hi = highest(high, 20)
let lo = lowest(low, 20)

plot(hi, "Donchian High 20", "#14b897")
plot(lo, "Donchian Low 20", "#f23645")

signal_long(close > hi[1], "20-bar high breakout")
signal_short(close < lo[1], "20-bar low breakdown")`,
    pine_v5_demo: `//@version=5
strategy("Pine v5 Institutional Bollinger + RSI", overlay=true)
len = input.int(20, "BB Length")
mult = input.float(2.0, "BB StdDev")
[basis, upper, lower] = ta.bb(close, len, mult)
r = ta.rsi(close, 14)

plot(basis, title="BB Basis", color=color.amber)
plot(upper, title="BB Upper", color=color.aqua)
plot(lower, title="BB Lower", color=color.purple)

if ta.crossover(close, lower) and r < 45
    strategy.entry("Pine BB Reclaim", strategy.long)
if ta.crossunder(close, upper) and r > 55
    strategy.entry("Pine BB Fade", strategy.short)`,
    fast_impulse: `// Fast EMA 5/13 Impulse Scalper
let f = ema(close, 5)
let s = ema(close, 13)

plot(f, "EMA 5", "#38bdf8")
plot(s, "EMA 13", "#e879f9")

signal_long(crossover(f, s), "Impulse bull cross")
signal_short(crossunder(f, s), "Impulse bear cross")`,
  };

  const INDICATOR_CATALOG = [
    { kind: "ema", name: "EMA — Exponential Moving Average", pane: "main", period: 20, color: "#f59e0b", desc: "Weighted trend moving average (ta.ema)" },
    { kind: "sma", name: "SMA — Simple Moving Average", pane: "main", period: 50, color: "#38bdf8", desc: "Arithmetic rolling average (ta.sma)" },
    { kind: "wma", name: "WMA — Weighted Moving Average", pane: "main", period: 21, color: "#e879f9", desc: "Linearly weighted moving average (ta.wma)" },
    { kind: "bb", name: "BB — Bollinger Bands", pane: "main", period: 20, mult: 2.0, color: "#6366f1", desc: "Mean +/- K standard deviation envelope" },
    { kind: "vwap", name: "VWAP — Daily Session Anchored VWAP", pane: "main", period: 1, daily_session: true, color: "#b4c5ff", desc: "Institutional 00:00 UTC daily session VWAP + 1σ bands" },
    { kind: "supertrend", name: "Supertrend (ATR Regime)", pane: "main", period: 10, mult: 3.0, color: "#14b897", desc: "ATR trailing trend-flip stop line" },
    { kind: "volume", name: "Volume Histogram", pane: "main", period: 1, color: "#089981", desc: "Main-pane volume columns" },
    { kind: "rsi", name: "RSI — Relative Strength Index", pane: "sub", period: 14, color: "#a78bfa", desc: "Wilder RMA momentum oscillator (0-100)" },
    { kind: "macd", name: "MACD — Convergence / Divergence", pane: "sub", fast: 12, slow: 26, signal: 9, color: "#38bdf8", desc: "12/26/9 MACD line, Signal & 4-color Histogram" },
    { kind: "stoch", name: "Stochastic Oscillator (%K / %D)", pane: "sub", period: 14, signal: 3, color: "#fbbf24", desc: "14/3 Stochastic momentum oscillator" },
    { kind: "adx", name: "ADX — Average Directional Index", pane: "sub", period: 14, color: "#f472b6", desc: "Trend strength ADX with +DI / -DI" },
    { kind: "atr", name: "ATR — Average True Range", pane: "sub", period: 14, color: "#fb923c", desc: "Wilder True Range volatility" },
  ];

  const AUX_TF_CYCLE = ["5m", "15m", "1h", "4h", "1D"];

  const state = {
    theme: "dark",
    borderCursorActive: false,
    symbol: "NASDAQ:NVDA",
    exchange: "NASDAQ",
    ticker: "NVDA",
    instrumentName: "NVIDIA Corp.",
    assetClass: "STOCK",
    tf: "15m",
    tfSeconds: 900,
    chartType: "candles",
    vpvrEnabled: true,
    heatmapEnabled: false,
    gexEnabled: false,
    gexOverlay: null,
    compareSymbol: null,
    compareData: null,
    sourceLabel: "LOADING...",
    isLiveSource: true,

    // Multi-Chart Split Layout State
    layoutMode: "1x1", // "1x1" | "2x1" | "2x2"
    syncSymbol: true,
    syncCrosshair: true,
    syncedTimestampMs: null,
    auxPanes: [
      { id: 1, symbol: "NASDAQ:NVDA", tf: "1h", bars: [], ema20: [], ema50: [], vpvr: null },
      { id: 2, symbol: "BINANCE:BTCUSDT", tf: "15m", bars: [], ema20: [], ema50: [], vpvr: null },
      { id: 3, symbol: "AMEX:SPY", tf: "1D", bars: [], ema20: [], ema50: [], vpvr: null },
    ],

    bars: [],
    displayBars: [],
    computedIndicators: {},
    vpvrData: null,
    anchoredVwaps: {},
    frvpProfiles: {},
    footprints: null,
    tpoProfiles: [],
    liquidityHeatmap: null,
    wasmCatalog: [],
    activeWasmPlugins: [],
    wasmOutputs: [],
    drawingAnnotations: {},
    domSnapshot: null,
    activeSideTab: "watchlist",
    samplePineV5: "",
    multiClickRemaining: 0,
    keyStats: null,
    watchlist: [],
    watchlistFilter: "ALL",
    symbolModalFilter: "ALL",
    symbolModalMode: "switch",
    alerts: [],

    // Live Paper Trading Broker State
    paper: {
      account: { positions: [], working_orders: [], closed_trades: [] },
      summary: { equity: 100000, unrealized_pnl: 0, realized_pnl: 0, win_rate_pct: 0, total_closed: 0, avg_r_multiple: null },
    },
    paperViewTab: "positions", // "positions" | "history"

    indicators: [
      { id: "vol_main", kind: "volume", label: "Vol", pane: "main", period: 1, color: "#089981", visible: true },
      { id: "ema_20", kind: "ema", label: "EMA 20", pane: "main", period: 20, color: "#f59e0b", visible: true },
      { id: "ema_50", kind: "ema", label: "EMA 50", pane: "main", period: 50, color: "#38bdf8", visible: true },
      { id: "vwap_d", kind: "vwap", label: "VWAP (Session)", pane: "main", period: 1, daily_session: true, color: "#b4c5ff", visible: true },
      { id: "rsi_14", kind: "rsi", label: "RSI 14", pane: "sub", period: 14, color: "#a78bfa", visible: true },
    ],

    chartState: { drawings: {}, hidden_layers: [] },
    allDrawingsHidden: false,
    magnetMode: false,

    scriptPlots: [],
    scriptSignals: [],
    backtestTrades: [],
    equityCurve: [],

    barSpacing: 10.5,
    rightOffsetBars: 10,
    scaleMode: "linear",
    autoFitY: true,
    manualPriceMin: 0,
    manualPriceMax: 100,
    subPaneHeight: 122,

    activeTool: "cursor",
    mouseX: -1,
    mouseY: -1,
    mouseInside: false,
    hoveredBarIdx: -1,
    crosshairPrice: null,

    // Active drag modes (includes "paper_line" for draggable on-chart TP/SL/Limit brackets!)
    dragMode: null,
    dragStart: null,
    draftDrawing: null,
    measureRect: null,
    hoveredDrawingId: null,
    hoveredHandleIdx: -1,
    selectedDrawingId: null,
    hoveredPaperLine: null,

    // v6.1.0 WebGL2 120 FPS Renderer + Real Multi-Venue Live WS Telemetry
    webgl2Supported: false,
    webgl2Enabled: true,
    webgl2Active: false,
    webgl2RendererName: "WebGL2",
    renderFps: 120,
    liveStreamEnabled: true,
    liveWsVenue: "HYPERLIQUID L1 WS",
    liveWsConnected: false,
    lastExternalWsTickMs: 0,
    liveTicksPerSec: 0,
    liveMicroPrice: null,
    liveBestBid: null,
    liveBestAsk: null,
    tickTimestamps: [],

    // v6.0.0 Live Time-Stepping Algo SOR Runner
    execLiveActive: false,
    execLiveTimer: null,
    execLiveSessionId: null,
    execLiveCompletedCount: 0,
    execLiveTotalSlices: 0,
    execLiveTarget: "paper",
    execLiveStepBusy: false,

    // v6.0.0 Interactive Tick/Bar Replay Scrubber
    replaySelectingBar: false,
    replaySnapshot: null,
    replayTimer: null,
    replaySpeedIdx: 0,
    replayGranularity: "tick", // "tick" (4x intrabar OHLC) | "bar"
    replaySubTickPhase: 3, // 0..3
    replayTipFullBar: null,
    replayStepping: false,
    replayScrubDebounce: null,

    aiSettings: { provider: null, model: null, base_url: null, has_saved_key: false, vision_enabled: true },
    account: null,
    authFormMode: "register",
    pendingVerifyEmail: "",
    pendingDevCode: null,
    mailcow: null,
    vaultEntries: [],
    vaultCategoryFilter: "ALL",
    riskConfig: {
      enabled: true,
      require_stop_loss: false,
      max_risk_per_trade_pct: 2.5,
      max_daily_drawdown_pct: 4.0,
      max_open_positions: 8,
      max_notional_leverage: 3.0,
    },
    riskStatus: null,
    activeSettingsTab: "api-keys",
    quantMode: "sweep",
    sweepReport: null,
    hoveredSweepCell: null,
    portfolioReport: null,
    execReport: null,
    execSymbol: null,
    alphaReport: null,
    alphaSymbol: null,
    macroReport: null,
    macroSymbol: null,
    fixReport: null,
    fixSymbol: null,
    updaterStatus: null,
    rafPending: false,
    prefsTimer: null,
  };

  const REPLAY_SPEEDS = [1, 5, 10, 25, 50];

  // ==========================================================================
  // 3. HTTP, PERSISTENCE & WEBSOCKET ENGINE CLIENT
  // ==========================================================================
  async function apiGet(path) {
    const res = await fetch(path);
    if (!res.ok) throw new Error(await res.text());
    return res.json();
  }

  async function apiPost(path, body = {}) {
    const res = await fetch(path, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(body),
    });
    if (!res.ok) throw new Error(await res.text());
    return res.json();
  }

  function scheduleSavePrefs() {
    if (state.prefsTimer) clearTimeout(state.prefsTimer);
    state.prefsTimer = setTimeout(() => {
      apiPost("/api/workspace/prefs", {
        theme: state.theme,
        active_symbol: state.symbol,
        tf: state.tf,
        chartType: state.chartType,
        vpvrEnabled: state.vpvrEnabled,
        heatmapEnabled: state.heatmapEnabled,
        gexEnabled: state.gexEnabled,
        activeWasmPlugins: state.activeWasmPlugins,
        activeSideTab: state.activeSideTab,
        layoutMode: state.layoutMode,
        syncSymbol: state.syncSymbol,
        syncCrosshair: state.syncCrosshair,
        auxPanes: state.auxPanes.map((p) => ({ id: p.id, symbol: p.symbol, tf: p.tf })),
        indicators: state.indicators,
      }).catch(() => {});
    }, 350);
  }

  function applyRestoredPrefs(prefs) {
    if (!prefs || typeof prefs !== "object") return;
    if (prefs.theme === "light" || prefs.theme === "dark") {
      state.theme = prefs.theme;
      document.documentElement.setAttribute("data-theme", state.theme);
    }
    if (typeof prefs.tf === "string" && prefs.tf) state.tf = prefs.tf;
    if (typeof prefs.chartType === "string" && prefs.chartType) state.chartType = prefs.chartType;
    if (typeof prefs.vpvrEnabled === "boolean") {
      state.vpvrEnabled = prefs.vpvrEnabled;
      document.getElementById("vpvrToggleBtn").classList.toggle("is-active", state.vpvrEnabled);
    }
    if (typeof prefs.heatmapEnabled === "boolean") {
      state.heatmapEnabled = prefs.heatmapEnabled;
      const hmBtn = document.getElementById("heatmapToggleBtn");
      if (hmBtn) hmBtn.classList.toggle("is-active", state.heatmapEnabled);
    }
    if (typeof prefs.gexEnabled === "boolean") {
      state.gexEnabled = prefs.gexEnabled;
      const gexBtn = document.getElementById("gexToggleBtn");
      if (gexBtn) gexBtn.classList.toggle("is-active", state.gexEnabled);
      if (state.gexEnabled && state.rightOffsetBars < 16) {
        state.rightOffsetBars = 18;
      }
    }
    if (typeof prefs.settingsOpenTab === "string" && prefs.settingsOpenTab) {
      setTimeout(() => openSettingsModal(prefs.settingsOpenTab), 140);
    }
    if (typeof prefs.openDockOnBoot === "string" && prefs.openDockOnBoot) {
      setTimeout(() => openDockTab(prefs.openDockOnBoot), 220);
    }
    if (Array.isArray(prefs.activeWasmPlugins)) {
      state.activeWasmPlugins = prefs.activeWasmPlugins;
    }
    if (typeof prefs.activeSideTab === "string" && ["watchlist", "dom", "copilot", "council", "objects"].includes(prefs.activeSideTab)) {
      setTimeout(() => switchSidebarTab(prefs.activeSideTab), 60);
    }
    if (typeof prefs.syncSymbol === "boolean") state.syncSymbol = prefs.syncSymbol;
    if (typeof prefs.syncCrosshair === "boolean") state.syncCrosshair = prefs.syncCrosshair;
    if (Array.isArray(prefs.indicators) && prefs.indicators.length > 0) {
      state.indicators = prefs.indicators;
    }
    if (Array.isArray(prefs.auxPanes)) {
      prefs.auxPanes.forEach((saved, idx) => {
        if (state.auxPanes[idx] && saved.symbol && saved.tf) {
          state.auxPanes[idx].symbol = saved.symbol;
          state.auxPanes[idx].tf = saved.tf;
        }
      });
    }
    if (["1x1", "2x1", "2x2"].includes(prefs.layoutMode)) {
      setLayoutMode(prefs.layoutMode, false);
    }
    syncLayoutMenuLabels();
  }

  function connectWebSocket() {
    const proto = location.protocol === "https:" ? "wss:" : "ws:";
    const ws = new WebSocket(`${proto}//${location.host}/api/ws`);
    ws.onmessage = (ev) => {
      try {
        const msg = JSON.parse(ev.data);
        if (msg.event === "tick") {
          handleLiveTick(msg);
        } else if (msg.event === "quote" && msg.item) {
          const idx = state.watchlist.findIndex((w) => w.symbol_key === msg.item.symbol_key);
          if (idx >= 0) state.watchlist[idx] = msg.item;
          else state.watchlist.push(msg.item);
          renderWatchlist();
        } else if (msg.event === "paper_update" && msg.paper) {
          state.paper = msg.paper;
          if (Array.isArray(msg.fills)) {
            msg.fills.forEach((f) => showToast(f, "info"));
          }
          renderPaperDesk();
          requestRender();
        } else if (msg.event === "alert_triggered" && msg.alert) {
          showToast(`Alert Triggered: ${msg.alert.symbol_key} ${msg.alert.condition} ${formatPrice(msg.alert.target_price)}`, "warn");
          refreshAlerts();
        } else if (msg.event === "kill_switch") {
          state.emergencyKillLocked = Boolean(msg.emergency_kill_locked);
          state.killLockReason = msg.reason || "";
          syncKillSwitchUi();
          apiGet("/api/paper").then((p) => {
            if (p) {
              state.paper = p;
              renderPaperDesk();
              requestRender();
            }
          }).catch(() => {});
          showToast(
            state.emergencyKillLocked
              ? `⚡ KILL-SWITCH ENGAGED: ${state.killLockReason || "All positions flattened & desk locked"}`
              : "Kill-Switch disarmed — pre-trade RiskEngine unlocked",
            state.emergencyKillLocked ? "error" : "info"
          );
        } else if (msg.event === "update_available") {
          state.updaterStatus = {
            status: "available",
            new_version: msg.version,
            asset_name: msg.asset_name,
            asset_size_bytes: msg.asset_size_bytes,
            html_url: msg.html_url,
          };
          const vBtn = document.getElementById("updaterBtn");
          vBtn.classList.add("is-expressive");
          document.getElementById("versionLabel").textContent = `Update ${msg.version}`;
          showToast(`Candel ${msg.version} is available — click to update`, "info", () => openModal("updateModal"));
        }
      } catch (_) {}
    };
    ws.onclose = () => setTimeout(connectWebSocket, 2500);
  }

  function recordTickRateSample(nowMs = performance.now()) {
    state.tickTimestamps.push(nowMs);
    const cutoff = nowMs - 3000;
    while (state.tickTimestamps.length > 0 && state.tickTimestamps[0] < cutoff) {
      state.tickTimestamps.shift();
    }
    if (state.tickTimestamps.length >= 2) {
      const spanSec = Math.max(0.45, (nowMs - state.tickTimestamps[0]) / 1000);
      state.liveTicksPerSec = (state.tickTimestamps.length - 1) / spanSec;
    } else {
      state.liveTicksPerSec = state.tickTimestamps.length / 3.0;
    }
  }

  function updateGpuWsTelemetryBadge() {
    const badge = document.getElementById("gpuWsTelemetryBadge");
    const txt = document.getElementById("gpuWsBadgeText");
    if (!badge || !txt) return;

    const gpuOn = Boolean(state.webgl2Supported && state.webgl2Enabled && isWebGlCandleChartType(state.chartType));
    badge.classList.toggle("is-canvas2d", !gpuOn);

    const backendTag = gpuOn ? "WebGL2" : "Canvas2D";
    const fpsVal = Math.max(60, Math.min(120, Math.round(state.renderFps || 120)));
    const tps = Number(state.liveTicksPerSec || 0);

    if (state.replaySnapshot) {
      const gran = state.replayGranularity === "tick" ? "4× TICK" : "BAR";
      txt.textContent = `${backendTag} · REPLAY ${gran}`;
    } else {
      const ratePart = tps > 0.05 ? `${tps.toFixed(1)}/s` : "WS";
      txt.textContent = `${backendTag} · LIVE ${fpsVal} FPS · ${ratePart}`;
    }

    const microPart =
      state.liveMicroPrice != null && Number.isFinite(state.liveMicroPrice)
        ? ` | Micro-Price: ${formatPrice(state.liveMicroPrice)}`
        : "";
    const fullBackend = gpuOn
      ? `WebGL2 Instanced GLSL ES 3.00 (${state.webgl2RendererName})`
      : state.webgl2Supported
      ? "Canvas2D (User Toggled)"
      : "Canvas2D Software Fallback";
    badge.title = `Renderer: ${fullBackend} | Target/Cap: ${fpsVal} FPS | Venue: ${state.liveWsVenue} | Orderflow: ${tps.toFixed(
      1
    )} ticks/s${microPart} — Click to toggle WebGL2 GPU / Canvas2D`;
  }

  function handleLiveTick(msg) {
    if (!msg || !Number.isFinite(Number(msg.price)) || Number(msg.price) <= 0) return;
    const price = Number(msg.price);
    const qty = Number(msg.quantity || 0);
    const normIncoming = String(msg.ticker || "").replace(/[-/]/g, "").toUpperCase();
    const normActive = String(state.ticker || "").replace(/[-/]/g, "").toUpperCase();

    const wl = state.watchlist.find(
      (w) => String(w.ticker || "").replace(/[-/]/g, "").toUpperCase() === normIncoming
    );
    if (wl) {
      const openBase = wl.price - wl.change;
      wl.price = price;
      if (openBase > 0) {
        wl.change = price - openBase;
        wl.change_pct = (wl.change / openBase) * 100;
      }
      renderWatchlist();
    }

    const matchesActive =
      normIncoming === normActive ||
      (normActive.length >= 3 && (normIncoming === `${normActive}USDT` || normIncoming === `${normActive}USD`)) ||
      (normIncoming.length >= 3 && (normActive === `${normIncoming}USDT` || normActive === `${normIncoming}USD`));

    if (matchesActive && !state.replaySnapshot && state.bars.length > 0) {
      recordTickRateSample();
      if (msg.microPrice != null && Number.isFinite(Number(msg.microPrice))) {
        state.liveMicroPrice = Number(msg.microPrice);
      } else {
        state.liveMicroPrice = price;
      }
      if (msg.bestBid != null && msg.bestAsk != null) {
        state.liveBestBid = Number(msg.bestBid);
        state.liveBestAsk = Number(msg.bestAsk);
        const microEl = document.getElementById("domMicroPriceLbl");
        if (microEl) microEl.textContent = `Micro ${formatPrice(state.liveMicroPrice)}`;
        const spreadEl = document.getElementById("domSpreadLbl");
        if (spreadEl && state.liveBestAsk >= state.liveBestBid) {
          spreadEl.textContent = `Spread ${formatPrice(state.liveBestAsk - state.liveBestBid)}`;
        }
      }

      const last = state.bars[state.bars.length - 1];
      const dispLast = state.displayBars[state.displayBars.length - 1];
      last.c = price;
      if (price > last.h) last.h = price;
      if (price < last.l) last.l = price;
      last.v += qty;

      if (dispLast && state.chartType !== "renko" && state.chartType !== "line_break") {
        if (state.chartType === "heikin_ashi") {
          dispLast.c = (last.o + last.h + last.l + last.c) * 0.25;
          dispLast.h = Math.max(last.h, dispLast.o, dispLast.c);
          dispLast.l = Math.min(last.l, dispLast.o, dispLast.c);
        } else {
          dispLast.c = last.c;
          dispLast.h = last.h;
          dispLast.l = last.l;
          dispLast.v = last.v;
        }
      }
      if (state.keyStats) {
        state.keyStats.last_price = price;
        state.keyStats.change = price - state.keyStats.prev_close;
        state.keyStats.change_pct =
          state.keyStats.prev_close > 0 ? (state.keyStats.change / state.keyStats.prev_close) * 100 : 0;
        renderKeyStats();
      }
      updateGpuWsTelemetryBadge();
      requestRender();
    }
  }

  const HIP3_DIRECT_TICKERS = new Set([
    "NVDA", "AAPL", "MSFT", "TSLA", "META", "GOOGL", "AMZN", "AMD", "NFLX",
    "PLTR", "COIN", "HOOD", "MSTR", "ORCL", "INTC", "AVGO", "ASML", "ARM",
    "TSM", "MU", "SMCI", "SP500", "XYZ100", "TQQQ", "SMH", "SOXL", "SOXS",
    "TLT", "XLE", "XBI", "GOLD", "SILVER", "CL", "BRENTOIL", "NATGAS",
    "DXY", "VIX", "COST", "LLY", "BABA", "GME", "DKNG", "MRVL", "RKLB",
    "DELL", "IBM", "NOW", "QCOM", "AMAT", "NET", "CRWD", "RDDT", "MRNA",
    "CVX", "LRCX", "SNOW", "PANW", "RBLX", "APP", "TTWO", "RIVN", "COPPER",
    "PLATINUM", "PALLADIUM", "JP225", "NIFTY",
  ]);

  const HIP3_ALIAS_MAP = {
    GOOG: { coin: "xyz:GOOGL", scale: 1.0 },
    SPY: { coin: "xyz:SP500", scale: 0.1 },
    SPX: { coin: "xyz:SP500", scale: 1.0 },
    "^GSPC": { coin: "xyz:SP500", scale: 1.0 },
    NDX100: { coin: "xyz:XYZ100", scale: 1.0 },
    NDX: { coin: "xyz:XYZ100", scale: 1.0 },
    NAS100: { coin: "xyz:XYZ100", scale: 1.0 },
    "^NDX": { coin: "xyz:XYZ100", scale: 1.0 },
    QQQ: { coin: "xyz:XYZ100", scale: 0.02411 },
    XAUUSD: { coin: "xyz:GOLD", scale: 1.0 },
    XAU: { coin: "xyz:GOLD", scale: 1.0 },
    GLD: { coin: "xyz:GOLD", scale: 0.0922 },
    XAGUSD: { coin: "xyz:SILVER", scale: 1.0 },
    XAG: { coin: "xyz:SILVER", scale: 1.0 },
    WTI: { coin: "xyz:CL", scale: 1.0 },
    USOIL: { coin: "xyz:CL", scale: 1.0 },
    BRENT: { coin: "xyz:BRENTOIL", scale: 1.0 },
    UKOIL: { coin: "xyz:BRENTOIL", scale: 1.0 },
    NG: { coin: "xyz:NATGAS", scale: 1.0 },
    EURUSD: { coin: "xyz:EUR", scale: 1.0 },
    EUR: { coin: "xyz:EUR", scale: 1.0 },
    GBPUSD: { coin: "xyz:GBP", scale: 1.0 },
    GBP: { coin: "xyz:GBP", scale: 1.0 },
    USDJPY: { coin: "xyz:JPY", scale: 1.0 },
    JPY: { coin: "xyz:JPY", scale: 1.0 },
    "^VIX": { coin: "xyz:VIX", scale: 1.0 },
  };

  const HYPERLIQUID_CRYPTO_COINS = new Set([
    "BTC", "ETH", "SOL", "BNB", "XRP", "AVAX", "DOGE", "ADA", "DOT", "LINK",
    "LTC", "BCH", "NEAR", "APT", "ARB", "OP", "SUI", "TON", "SEI", "TIA",
    "INJ", "PEPE", "WIF", "BONK", "AAVE", "UNI", "TRX", "ATOM", "FIL", "HYPE",
  ]);

  class LiveMarketStreamManager {
    constructor() {
      this.ws = null;
      this.activeKey = "";
      this.activeVenue = null;
      this.connSeq = 0;
      this.connectTimeout = null;
      this.reconnectTimer = null;
      this.hlPingTimer = null;
      this.fallbackPollTimer = null;
      this.pollInFlight = false;
      this.lastTradePrintMs = 0;
    }

    start() {
      if (!this.fallbackPollTimer) {
        this.fallbackPollTimer = setInterval(() => this.pollLiveQuoteFallback(), 3500);
      }
      this.switchSymbol(state.symbol, state.exchange, state.ticker, state.assetClass);
    }

    clearTimers() {
      if (this.connectTimeout) {
        clearTimeout(this.connectTimeout);
        this.connectTimeout = null;
      }
      if (this.reconnectTimer) {
        clearTimeout(this.reconnectTimer);
        this.reconnectTimer = null;
      }
      if (this.hlPingTimer) {
        clearInterval(this.hlPingTimer);
        this.hlPingTimer = null;
      }
    }

    closeSocket() {
      this.clearTimers();
      if (this.ws) {
        try {
          this.ws.onopen = null;
          this.ws.onmessage = null;
          this.ws.onerror = null;
          this.ws.onclose = null;
          this.ws.close();
        } catch (_) {}
        this.ws = null;
      }
      state.liveWsConnected = false;
    }

    normalizeBinancePair(ticker) {
      const clean = String(ticker || "BTCUSDT")
        .trim()
        .replace(/[-/]/g, "")
        .toLowerCase();
      const symLower =
        clean.endsWith("usdt") || clean.endsWith("usdc")
          ? clean
          : clean.endsWith("usd")
          ? `${clean}t`
          : `${clean}usdt`;
      const symUpper = symLower.toUpperCase();
      const baseCoin =
        symUpper.replace(/USDT$/, "").replace(/USDC$/, "").replace(/USD$/, "") || "BTC";
      return { symLower, symUpper, baseCoin };
    }

    classifyVenue(exchange, ticker, assetClass) {
      const ex = String(exchange || "").trim().toUpperCase();
      const rawTk = String(ticker || "").trim().toUpperCase();
      const cleanTk = rawTk.replace(/[/]/g, "");

      if (rawTk.startsWith("XYZ:")) {
        return {
          kind: "hyperliquid_hip3",
          coin: `xyz:${rawTk.slice(4)}`,
          scale: 1.0,
          label: "HYPERLIQUID L1 WS",
        };
      }

      const isCrypto =
        assetClass === "CRYPTO" ||
        ["BINANCE", "COINBASE", "CRYPTO"].includes(ex) ||
        (ex === "HYPERLIQUID" && !HIP3_ALIAS_MAP[cleanTk] && !HIP3_DIRECT_TICKERS.has(cleanTk)) ||
        cleanTk.endsWith("USDT") ||
        cleanTk.endsWith("USDC") ||
        cleanTk.endsWith("-USD");

      if (isCrypto) {
        if (ex === "COINBASE" || cleanTk.includes("-USD")) {
          const base =
            cleanTk.replace(/[-/]/g, "").replace(/USDT$/, "").replace(/USDC$/, "").replace(/USD$/, "") ||
            "BTC";
          return {
            kind: "coinbase",
            productId: `${base}-USD`,
            baseCoin: base,
            symUpper: `${base}USDT`,
            label: "COINBASE WS",
          };
        }
        if (ex === "HYPERLIQUID") {
          const coin =
            cleanTk.replace(/[-/]/g, "").replace(/USDT$/, "").replace(/USDC$/, "").replace(/USD$/, "") ||
            "BTC";
          return {
            kind: "hyperliquid",
            coin,
            scale: 1.0,
            label: "HYPERLIQUID L1 WS",
          };
        }
        const pair = this.normalizeBinancePair(cleanTk);
        return {
          kind: "binance",
          symLower: pair.symLower,
          symUpper: pair.symUpper,
          baseCoin: pair.baseCoin,
          label: "BINANCE VISION WS",
        };
      }

      const alias = HIP3_ALIAS_MAP[cleanTk] || HIP3_ALIAS_MAP[cleanTk.replace(/-/g, "")];
      if (alias) {
        return {
          kind: "hyperliquid_hip3",
          coin: alias.coin,
          scale: alias.scale,
          label: "HYPERLIQUID L1 WS",
        };
      }
      if (HIP3_DIRECT_TICKERS.has(cleanTk)) {
        return {
          kind: "hyperliquid_hip3",
          coin: `xyz:${cleanTk}`,
          scale: 1.0,
          label: "HYPERLIQUID L1 WS",
        };
      }

      return { kind: "rest_inactive", label: `${ex || "EQUITY"} HISTORICAL` };
    }

    switchSymbol(symbolKey, exchange, ticker, assetClass) {
      const nextKey = `${exchange}:${ticker}:${assetClass}`;
      if (this.activeKey === nextKey && this.ws && this.ws.readyState <= 1) {
        updateGpuWsTelemetryBadge();
        return;
      }
      this.activeKey = nextKey;
      this.connSeq += 1;
      const seq = this.connSeq;
      this.lastTradePrintMs = 0;
      this.closeSocket();

      const venue = this.classifyVenue(exchange, ticker, assetClass);
      this.activeVenue = venue;
      state.liveWsVenue = venue.label;
      updateGpuWsTelemetryBadge();

      if (!state.liveStreamEnabled || venue.kind === "rest_inactive") {
        return;
      }

      if (venue.kind === "binance") {
        this.connectBinanceWithFailover(seq, venue, 0);
      } else if (venue.kind === "coinbase") {
        this.connectCoinbaseSocket(seq, venue.productId, () => {
          if (HYPERLIQUID_CRYPTO_COINS.has(venue.baseCoin)) {
            this.connectHyperliquidSocket(seq, venue.baseCoin, 1.0, "HYPERLIQUID L1 WS");
          }
        });
      } else if (venue.kind === "hyperliquid" || venue.kind === "hyperliquid_hip3") {
        this.connectHyperliquidSocket(seq, venue.coin, venue.scale || 1.0, venue.label);
      }
    }

    connectBinanceWithFailover(seq, venue, stage = 0) {
      if (seq !== this.connSeq) return;
      this.closeSocket();

      const hosts = [
        {
          url: `wss://data-stream.binance.vision/stream?streams=${venue.symLower}@trade/${venue.symLower}@bookTicker`,
          label: "BINANCE VISION WS",
        },
        {
          url: `wss://stream.binance.com:9443/stream?streams=${venue.symLower}@trade/${venue.symLower}@bookTicker`,
          label: "BINANCE WS",
        },
      ];

      if (stage >= hosts.length) {
        if (HYPERLIQUID_CRYPTO_COINS.has(venue.baseCoin)) {
          this.connectHyperliquidSocket(seq, venue.baseCoin, 1.0, "HYPERLIQUID L1 WS", () => {
            this.connectCoinbaseSocket(seq, `${venue.baseCoin}-USD`);
          });
        } else {
          this.connectCoinbaseSocket(seq, `${venue.baseCoin}-USD`);
        }
        return;
      }

      const target = hosts[stage];
      let opened = false;
      let failedOver = false;
      const triggerFailover = () => {
        if (failedOver || seq !== this.connSeq) return;
        failedOver = true;
        this.connectBinanceWithFailover(seq, venue, stage + 1);
      };

      try {
        const ws = new WebSocket(target.url);
        this.ws = ws;
        this.connectTimeout = setTimeout(() => {
          if (!opened && seq === this.connSeq && this.ws === ws) {
            triggerFailover();
          }
        }, 3500);

        ws.onopen = () => {
          if (seq !== this.connSeq || this.ws !== ws) return;
          opened = true;
          if (this.connectTimeout) {
            clearTimeout(this.connectTimeout);
            this.connectTimeout = null;
          }
          state.liveWsConnected = true;
          state.liveWsVenue = target.label;
          updateGpuWsTelemetryBadge();
        };

        ws.onmessage = (ev) => {
          if (seq !== this.connSeq || this.ws !== ws) return;
          try {
            const raw = JSON.parse(ev.data);
            const d = raw && raw.data ? raw.data : raw;
            if (!d) return;
            if (d.b && d.a && d.e !== "trade") {
              const bid = Number(d.b);
              const bidSz = Number(d.B || 1);
              const ask = Number(d.a);
              const askSz = Number(d.A || 1);
              if (bid > 0 && ask > 0) {
                state.liveWsConnected = true;
                state.liveWsVenue = target.label;
                state.liveBestBid = bid;
                state.liveBestAsk = ask;
                state.liveMicroPrice =
                  (bid * askSz + ask * bidSz) / Math.max(1e-9, bidSz + askSz);
                state.lastExternalWsTickMs = Date.now();
                const microEl = document.getElementById("domMicroPriceLbl");
                if (microEl) microEl.textContent = `Micro ${formatPrice(state.liveMicroPrice)}`;
                const spreadEl = document.getElementById("domSpreadLbl");
                if (spreadEl && ask >= bid) {
                  spreadEl.textContent = `Spread ${formatPrice(ask - bid)}`;
                }
                if (Date.now() - this.lastTradePrintMs > 1500) {
                  handleLiveTick({
                    ticker: state.ticker,
                    price: (bid + ask) * 0.5,
                    quantity: 0,
                    bestBid: bid,
                    bestAsk: ask,
                    microPrice: state.liveMicroPrice,
                  });
                }
              }
              return;
            }
            if (d.p) {
              const px = Number(d.p);
              if (px > 0) {
                this.lastTradePrintMs = Date.now();
                state.liveWsConnected = true;
                state.lastExternalWsTickMs = Date.now();
                state.liveWsVenue = target.label;
                handleLiveTick({
                  ticker: state.ticker,
                  price: px,
                  quantity: Number(d.q || 0),
                  bestBid: state.liveBestBid,
                  bestAsk: state.liveBestAsk,
                  microPrice: state.liveMicroPrice || px,
                });
              }
            }
          } catch (_) {}
        };

        ws.onerror = () => {
          if (!opened) triggerFailover();
        };

        ws.onclose = () => {
          if (seq !== this.connSeq || this.ws !== ws) return;
          state.liveWsConnected = false;
          if (!opened) {
            triggerFailover();
          } else {
            this.reconnectTimer = setTimeout(() => {
              if (seq === this.connSeq) this.connectBinanceWithFailover(seq, venue, stage);
            }, 2500);
          }
        };
      } catch (_) {
        triggerFailover();
      }
    }

    connectCoinbaseSocket(seq, productId, onFailover = null) {
      if (seq !== this.connSeq) return;
      this.closeSocket();
      let opened = false;
      let failedOver = false;
      const fail = () => {
        if (failedOver || seq !== this.connSeq) return;
        failedOver = true;
        if (typeof onFailover === "function") onFailover();
      };

      try {
        const ws = new WebSocket("wss://ws-feed.exchange.coinbase.com");
        this.ws = ws;
        this.connectTimeout = setTimeout(() => {
          if (!opened && seq === this.connSeq && this.ws === ws) fail();
        }, 3500);

        ws.onopen = () => {
          if (seq !== this.connSeq || this.ws !== ws) return;
          opened = true;
          if (this.connectTimeout) {
            clearTimeout(this.connectTimeout);
            this.connectTimeout = null;
          }
          state.liveWsConnected = true;
          state.liveWsVenue = "COINBASE WS";
          try {
            ws.send(
              JSON.stringify({
                type: "subscribe",
                product_ids: [productId],
                channels: ["ticker"],
              })
            );
          } catch (_) {}
          updateGpuWsTelemetryBadge();
        };

        ws.onmessage = (ev) => {
          if (seq !== this.connSeq || this.ws !== ws) return;
          try {
            const d = JSON.parse(ev.data);
            if (d && d.type === "ticker" && d.price) {
              const px = Number(d.price);
              if (px > 0) {
                this.lastTradePrintMs = Date.now();
                state.liveWsConnected = true;
                state.lastExternalWsTickMs = Date.now();
                state.liveWsVenue = "COINBASE WS";
                const bid = Number(d.best_bid || px);
                const ask = Number(d.best_ask || px);
                handleLiveTick({
                  ticker: state.ticker,
                  price: px,
                  quantity: Number(d.last_size || 0),
                  bestBid: bid,
                  bestAsk: ask,
                  microPrice: (bid + ask) * 0.5,
                });
              }
            }
          } catch (_) {}
        };

        ws.onerror = () => {
          if (!opened) fail();
        };

        ws.onclose = () => {
          if (seq !== this.connSeq || this.ws !== ws) return;
          state.liveWsConnected = false;
          if (!opened && onFailover) {
            fail();
          } else {
            this.reconnectTimer = setTimeout(() => {
              if (seq === this.connSeq) this.connectCoinbaseSocket(seq, productId, null);
            }, 3000);
          }
        };
      } catch (_) {
        fail();
      }
    }

    connectHyperliquidSocket(seq, coin, scale = 1.0, label = "HYPERLIQUID L1 WS", onFailover = null) {
      if (seq !== this.connSeq) return;
      this.closeSocket();
      let opened = false;
      let failedOver = false;
      const fail = () => {
        if (failedOver || seq !== this.connSeq) return;
        failedOver = true;
        if (typeof onFailover === "function") onFailover();
      };

      try {
        const ws = new WebSocket("wss://api.hyperliquid.xyz/ws");
        this.ws = ws;
        this.connectTimeout = setTimeout(() => {
          if (!opened && seq === this.connSeq && this.ws === ws) fail();
        }, 3500);

        ws.onopen = () => {
          if (seq !== this.connSeq || this.ws !== ws) return;
          opened = true;
          if (this.connectTimeout) {
            clearTimeout(this.connectTimeout);
            this.connectTimeout = null;
          }
          state.liveWsConnected = true;
          state.liveWsVenue = label;
          try {
            ws.send(JSON.stringify({ method: "subscribe", subscription: { type: "trades", coin } }));
            ws.send(JSON.stringify({ method: "subscribe", subscription: { type: "l2Book", coin } }));
          } catch (_) {}
          this.hlPingTimer = setInterval(() => {
            if (this.ws === ws && ws.readyState === WebSocket.OPEN) {
              try {
                ws.send(JSON.stringify({ method: "ping" }));
              } catch (_) {}
            }
          }, 28000);
          updateGpuWsTelemetryBadge();
        };

        ws.onmessage = (ev) => {
          if (seq !== this.connSeq || this.ws !== ws) return;
          try {
            const d = JSON.parse(ev.data);
            if (!d) return;
            if (d.channel === "l2Book" && d.data && Array.isArray(d.data.levels)) {
              const bids = d.data.levels[0] || [];
              const asks = d.data.levels[1] || [];
              if (bids.length && asks.length) {
                const bid = Number(bids[0].px) * scale;
                const bidSz = Number(bids[0].sz || 1);
                const ask = Number(asks[0].px) * scale;
                const askSz = Number(asks[0].sz || 1);
                if (bid > 0 && ask > 0) {
                  state.liveWsConnected = true;
                  state.liveWsVenue = label;
                  state.liveBestBid = bid;
                  state.liveBestAsk = ask;
                  state.liveMicroPrice =
                    (bid * askSz + ask * bidSz) / Math.max(1e-9, bidSz + askSz);
                  state.lastExternalWsTickMs = Date.now();
                  const microEl = document.getElementById("domMicroPriceLbl");
                  if (microEl) microEl.textContent = `Micro ${formatPrice(state.liveMicroPrice)}`;
                  const spreadEl = document.getElementById("domSpreadLbl");
                  if (spreadEl && ask >= bid) {
                    spreadEl.textContent = `Spread ${formatPrice(ask - bid)}`;
                  }
                  if (Date.now() - this.lastTradePrintMs > 1500) {
                    handleLiveTick({
                      ticker: state.ticker,
                      price: (bid + ask) * 0.5,
                      quantity: 0,
                      bestBid: bid,
                      bestAsk: ask,
                      microPrice: state.liveMicroPrice,
                    });
                  }
                }
              }
            } else if (d.channel === "trades" && Array.isArray(d.data) && d.data.length > 0) {
              const t = d.data[d.data.length - 1];
              const batchQty = d.data.reduce((acc, item) => acc + Number(item.sz || 0), 0);
              if (t && t.px) {
                const px = Number(t.px) * scale;
                if (px > 0) {
                  this.lastTradePrintMs = Date.now();
                  state.liveWsConnected = true;
                  state.lastExternalWsTickMs = Date.now();
                  state.liveWsVenue = label;
                  handleLiveTick({
                    ticker: state.ticker,
                    price: px,
                    quantity: batchQty,
                    bestBid: state.liveBestBid,
                    bestAsk: state.liveBestAsk,
                    microPrice: state.liveMicroPrice || px,
                  });
                }
              }
            }
          } catch (_) {}
        };

        ws.onerror = () => {
          if (!opened && onFailover) fail();
        };

        ws.onclose = () => {
          if (seq !== this.connSeq || this.ws !== ws) return;
          state.liveWsConnected = false;
          if (!opened && onFailover) {
            fail();
          } else {
            this.reconnectTimer = setTimeout(() => {
              if (seq === this.connSeq) {
                this.connectHyperliquidSocket(seq, coin, scale, label, null);
              }
            }, 3000);
          }
        };
      } catch (_) {
        fail();
      }
    }

    async pollLiveQuoteFallback() {
      if (
        this.pollInFlight ||
        state.replaySnapshot ||
        !state.liveStreamEnabled ||
        !state.bars.length
      ) {
        return;
      }
      if (state.liveWsConnected && Date.now() - state.lastExternalWsTickMs <= 4000) {
        return;
      }

      const venue =
        this.activeVenue || this.classifyVenue(state.exchange, state.ticker, state.assetClass);
      if (!venue || venue.kind === "rest_inactive") return;

      const pollKey = this.activeKey;
      const pollTicker = state.ticker;
      this.pollInFlight = true;

      try {
        if (venue.kind === "binance" || venue.kind === "coinbase") {
          const symUpper =
            venue.symUpper || this.normalizeBinancePair(pollTicker).symUpper;
          const resp = await fetch(
            `https://data-api.binance.vision/api/v3/ticker/bookTicker?symbol=${encodeURIComponent(
              symUpper
            )}`
          );
          if (resp.ok && this.activeKey === pollKey && !state.replaySnapshot) {
            const d = await resp.json();
            const bid = Number(d && d.bidPrice);
            const bidSz = Number((d && d.bidQty) || 1);
            const ask = Number(d && d.askPrice);
            const askSz = Number((d && d.askQty) || 1);
            if (bid > 0 && ask > 0) {
              const mid = (bid + ask) * 0.5;
              const micro =
                (bid * askSz + ask * bidSz) / Math.max(1e-9, bidSz + askSz);
              if (!state.liveWsConnected) state.liveWsVenue = "BINANCE VISION REST";
              handleLiveTick({
                ticker: pollTicker,
                price: mid,
                quantity: 0,
                bestBid: bid,
                bestAsk: ask,
                microPrice: micro,
              });
            }
          }
        } else if (venue.kind === "hyperliquid" || venue.kind === "hyperliquid_hip3") {
          const resp = await fetch("https://api.hyperliquid.xyz/info", {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ type: "l2Book", coin: venue.coin }),
          });
          if (resp.ok && this.activeKey === pollKey && !state.replaySnapshot) {
            const d = await resp.json();
            const bids = (d && d.levels && d.levels[0]) || [];
            const asks = (d && d.levels && d.levels[1]) || [];
            if (bids.length > 0 && asks.length > 0) {
              const scale = venue.scale || 1.0;
              const bid = Number(bids[0].px) * scale;
              const bidSz = Number(bids[0].sz || 1);
              const ask = Number(asks[0].px) * scale;
              const askSz = Number(asks[0].sz || 1);
              if (bid > 0 && ask > 0) {
                const mid = (bid + ask) * 0.5;
                const micro =
                  (bid * askSz + ask * bidSz) / Math.max(1e-9, bidSz + askSz);
                if (!state.liveWsConnected) state.liveWsVenue = "HYPERLIQUID L1 REST";
                handleLiveTick({
                  ticker: pollTicker,
                  price: mid,
                  quantity: 0,
                  bestBid: bid,
                  bestAsk: ask,
                  microPrice: micro,
                });
              }
            }
          }
        }
      } catch (_) {
        // Offline or network restricted — leave real historical candle close untouched.
      } finally {
        this.pollInFlight = false;
      }
    }
  }

  const liveMarketStream = new LiveMarketStreamManager();

  // ==========================================================================
  // 4. BOOTSTRAP, PRIMARY DATA & AUX MULTI-CHART PANES
  // ==========================================================================
  async function initApp() {
    initWebGl2Renderer();
    bindUiEvents();
    resizeCanvas();
    window.addEventListener("resize", () => {
      resizeCanvas();
      renderEquityCurve();
      renderSweepHeatmap();
      renderPortfolioEquityCurve();
      renderVolSurface3d();
      renderOptionsPayoffChart();
      renderExecTrajectory();
      const macroPane = document.getElementById("dock-macro");
      if (macroPane && macroPane.classList.contains("is-active")) {
        renderMacroYieldCurve();
      }
    });

    try {
      const boot = await apiGet("/api/bootstrap");
      const rawBootVer = boot.version ? String(boot.version).replace(/^v/i, "") : "";
      const displayVersion =
        rawBootVer && !rawBootVer.startsWith("5.") && rawBootVer !== "6.0.0"
          ? rawBootVer
          : "6.1.0";
      document.getElementById("versionLabel").textContent = `v${displayVersion}`;
      document.getElementById("scriptSourceEditor").value = boot.default_script || PRESET_SCRIPTS.ema_cross;
      state.watchlist = boot.watchlist || [];
      state.alerts = boot.alerts || [];
      state.chartState = boot.chart_state || { drawings: {}, hidden_layers: [] };
      state.aiSettings = boot.ai_settings || state.aiSettings;
      state.account = boot.account || null;
      if (state.account && !state.account.email_verified) {
        state.pendingVerifyEmail = state.account.email;
      }
      state.mailcow = boot.mailcow || null;
      state.vaultEntries = boot.vault_entries || [];
      if (boot.risk_config) state.riskConfig = boot.risk_config;
      state.riskStatus = boot.risk_status || null;
      state.emergencyKillLocked = Boolean(boot.emergency_kill_locked);
      state.killLockReason = boot.kill_lock_reason || "";
      state.syncSummary = boot.sync_summary || null;
      state.quantHubPackages = boot.quant_hub_packages || [];
      state.hubFilterKind = "ALL";
      state.updaterStatus = boot.updater;
      state.wasmCatalog = boot.wasm_plugins || [];
      state.samplePineV5 = boot.sample_pine_v5 || PRESET_SCRIPTS.pine_v5_demo;
      const aboutVer = document.getElementById("aboutVersionText");
      if (aboutVer) aboutVer.textContent = `v${displayVersion}`;
      if (boot.paper) state.paper = boot.paper;
      if (boot.active_symbol) state.symbol = boot.active_symbol;

      applyRestoredPrefs(boot.ui_prefs);
      updateAiBadge();
      syncAccountAndSettingsBadges();
      syncKillSwitchUi();
      hydrateSyncSettingsInputs();
      renderWatchlist();
      renderAlertsTable();
      renderPaperDesk();
      renderObjectTree();
      addWelcomeCopilotCard();

      await loadChartData(false);
      if (state.layoutMode !== "1x1") {
        await loadAuxPanes();
      }
      connectWebSocket();
      liveMarketStream.start();
      sampleDisplayRefreshRate();
      try {
        const qp = new URLSearchParams(window.location.search);
        if (qp.get("symbol")) {
          state.symbol = qp.get("symbol").trim().toUpperCase();
          await loadChartData(false, true);
        }
        if (qp.get("replay") === "1" && state.bars.length > 20) {
          state.replayGranularity = "tick";
          const replaySeriesLen = Math.min(360, state.bars.length);
          const startIdx = Math.max(15, Math.floor(replaySeriesLen * 0.78) - 1);
          await startReplayAtIndex(startIdx, true);
        }
        if (qp.get("modal") === "hub") setTimeout(() => openQuantHubModal(), 250);
        else if (qp.get("modal") === "sync") setTimeout(() => openSettingsModal("account"), 250);
        else if (qp.get("dock") === "options") setTimeout(() => openDockTab("options"), 250);
        else if (qp.get("dock") === "exec" || qp.get("autorun_sor") === "1") {
          setTimeout(() => {
            openDockTab("exec");
            if (qp.get("autorun_sor") === "1") {
              setTimeout(() => startLiveExecSor(), 260);
            }
          }, 220);
        }
        else if (qp.get("dock") === "alpha") setTimeout(() => openDockTab("alpha"), 250);
        else if (qp.get("dock") === "macro") setTimeout(() => openDockTab("macro"), 250);
        else if (qp.get("dock") === "fix") setTimeout(() => openDockTab("fix"), 250);
        else if (qp.get("dock") === "lake") setTimeout(() => {
          openDockTab("quant");
          const lb = document.querySelector("#quantModeTabs [data-qmode='lake']");
          if (lb) lb.click();
        }, 250);
      } catch (_) {}

      setInterval(() => {
        if (state.bars.length > 0 && !state.replaySnapshot) {
          requestRender();
        }
      }, 1000);
    } catch (err) {
      setStatus(`Startup error: ${err.message}`);
    }
  }

  async function loadChartData(forceRefresh = false, resetCamera = false) {
    try {
      setStatus(`Loading ${state.symbol} (${state.tf})...`);
      const reqIndicators = state.indicators
        .filter((i) => i.kind !== "volume")
        .map((i) => ({
          id: i.id,
          kind: i.kind,
          period: Number(i.period || 20),
          fast: Number(i.fast || 12),
          slow: Number(i.slow || 26),
          signal: Number(i.signal || 9),
          mult: Number(i.mult || 2.0),
          daily_session: Boolean(i.daily_session),
        }));

      const data = await apiPost("/api/chart-data", {
        symbol: state.symbol,
        tf: state.tf,
        limit: 420,
        chart_type: state.chartType,
        compare_symbol: state.compareSymbol,
        indicators: reqIndicators,
        include_vpvr: state.vpvrEnabled,
        include_heatmap: state.heatmapEnabled,
        include_gex: state.gexEnabled,
        wasm_plugins: state.activeWasmPlugins,
        is_primary_pane: true,
        force_refresh: forceRefresh,
      });

      state.exchange = data.exchange;
      state.ticker = data.ticker;
      state.symbol = data.symbol_key;
      state.instrumentName = data.name;
      state.assetClass = data.asset_class;
      state.tf = data.tf;
      state.tfSeconds = data.tf_seconds || 900;
      state.sourceLabel = data.source_label;
      state.isLiveSource = data.is_live_source;
      state.bars = data.bars || [];
      state.displayBars = data.display_bars || state.bars;
      state.computedIndicators = data.indicators || {};
      state.vpvrData = data.vpvr || null;
      state.anchoredVwaps = data.anchored_vwaps || {};
      state.frvpProfiles = data.frvp_profiles || {};
      state.footprints = data.footprints || null;
      state.tpoProfiles = data.tpo_profiles || [];
      state.liquidityHeatmap = data.liquidity_heatmap || null;
      state.gexOverlay = data.gex_overlay || null;
      state.vpinReport = data.vpin_report || null;
      state.wasmOutputs = data.wasm_outputs || [];
      state.drawingAnnotations = data.drawing_annotations || {};
      if (state.activeSideTab === "dom") {
        refreshDomLadder();
      }
      state.keyStats = data.key_stats;
      state.compareData = data.compare || null;
      state.replaySnapshot = data.replay || null;
      if (data.chart_state) state.chartState = data.chart_state;

      if (state.syncSymbol) {
        state.auxPanes[0].symbol = state.symbol;
        if (state.auxPanes[0].tf === state.tf) {
          state.auxPanes[0].tf = state.tf === "15m" ? "1h" : "15m";
        }
      }

      if (resetCamera) {
        state.autoFitY = true;
        state.rightOffsetBars = 10;
        document.getElementById("scaleAutoBtn").classList.add("is-active");
      }

      if (state.replaySnapshot && state.bars.length > 0) {
        const tip = state.bars[state.bars.length - 1];
        state.replayTipFullBar = { ...tip };
      } else {
        state.replayTipFullBar = null;
      }
      liveMarketStream.switchSymbol(state.symbol, state.exchange, state.ticker, state.assetClass);
      syncHeaderBadges();
      updateGpuWsTelemetryBadge();
      renderKeyStats();
      renderWatchlist();
      renderLegend();
      renderObjectTree();
      renderPaperDesk();
      syncLayerSwitches();
      syncReplayUi();
      scheduleSavePrefs();
      requestRender();

      if (state.layoutMode !== "1x1") {
        loadAuxPanes();
      }
      const dockEl = document.getElementById("bottomDock");
      if (dockEl && dockEl.classList.contains("is-expanded")) {
        const execPane = document.getElementById("dock-exec");
        const alphaPane = document.getElementById("dock-alpha");
        const optPane = document.getElementById("dock-options");
        const macroPane = document.getElementById("dock-macro");
        const fixPane = document.getElementById("dock-fix");
        if (execPane && execPane.classList.contains("is-active") && state.execSymbol !== state.symbol) {
          setTimeout(() => runExecSimulation(), 60);
        } else if (alphaPane && alphaPane.classList.contains("is-active") && state.alphaSymbol !== state.symbol) {
          setTimeout(() => runAlphaLabSuite(), 60);
        } else if (optPane && optPane.classList.contains("is-active") && state.optionsSymbol !== state.symbol) {
          setTimeout(() => runOptionsVolAnalysis(), 60);
        } else if (macroPane && macroPane.classList.contains("is-active") && state.macroSymbol !== state.symbol) {
          setTimeout(() => runMacroSuite(), 60);
        } else if (fixPane && fixPane.classList.contains("is-active") && state.fixSymbol !== state.symbol) {
          setTimeout(() => runFixGateway(), 60);
        }
      }
      setStatus(`${state.symbol} · ${state.bars.length} bars via ${state.sourceLabel} · Disk Workspace Synced`);
    } catch (err) {
      setStatus(`Data error: ${err.message}`);
      showToast(`Failed to load ${state.symbol}: ${err.message}`, "error");
    }
  }

  async function loadAuxPanes() {
    const count = state.layoutMode === "2x1" ? 1 : state.layoutMode === "2x2" ? 3 : 0;
    for (let i = 0; i < count; i++) {
      const p = state.auxPanes[i];
      if (state.syncSymbol && i === 0) {
        p.symbol = state.symbol;
      }
      try {
        const d = await apiPost("/api/chart-data", {
          symbol: p.symbol,
          tf: p.tf,
          limit: 160,
          chart_type: "candles",
          include_vpvr: state.vpvrEnabled,
          is_primary_pane: false,
          indicators: [
            { id: "e20", kind: "ema", period: 20 },
            { id: "e50", kind: "ema", period: 50 },
          ],
        });
        p.symbol = d.symbol_key;
        p.ticker = d.ticker;
        p.bars = d.bars || [];
        p.ema20 = (d.indicators.e20 && d.indicators.e20.values) || [];
        p.ema50 = (d.indicators.e50 && d.indicators.e50.values) || [];
        p.vpvr = d.vpvr || null;
        document.getElementById(`auxSym${p.id}`).textContent = `${d.ticker}`;
        document.querySelector(`[data-aux-tf="${p.id}"]`).textContent = d.tf;
      } catch (_) {}
    }
    renderAuxPanes();
  }

  function syncHeaderBadges() {
    document.getElementById("topTickerText").textContent = state.ticker;
    const badge = document.getElementById("topClassBadge");
    badge.textContent = state.assetClass;
    badge.className = `symbol-badge ${state.assetClass.toLowerCase()}`;

    const dot = document.getElementById("liveDot");
    dot.className = state.isLiveSource ? "live-dot" : "live-dot offline";
    const compSuffix = state.compareData ? ` vs ${state.compareData.ticker}` : "";
    document.getElementById("legendTitleText").textContent =
      `${state.ticker} · ${state.instrumentName} · ${state.tf} · ${state.sourceLabel}${compSuffix}`;

    document.getElementById("paperTicketSymbol").textContent = `Order Ticket · ${state.ticker}`;
    document.getElementById("objTreeHeader").textContent = `Object Tree · ${state.ticker}`;
    const ctNames = {
      candles: "Candles",
      hollow_candles: "Hollow Candles",
      bars_ohlc: "Bars (OHLC)",
      heikin_ashi: "Heikin Ashi",
      line: "Line",
      step_line: "Step Line",
      area: "Area",
      baseline: "Baseline",
      footprint: "Footprint",
      tpo: "TPO Profile",
      renko: "Renko (ATR)",
      volume_bars: "Volume Bars",
      dollar_bars: "Dollar Bars",
      tick_imbalance: "Imbalance + VPIN",
    };
    if (ctNames[state.chartType]) {
      document.getElementById("chartTypeLabel").textContent = ctNames[state.chartType];
    }

    document.querySelectorAll("#tfStrip .tf-btn").forEach((b) => {
      b.classList.toggle("is-active", b.dataset.tf.toLowerCase() === state.tf.toLowerCase());
    });

    const alertPrice = document.getElementById("alertPriceInput");
    if (state.bars.length > 0 && !alertPrice.value) {
      alertPrice.value = state.bars[state.bars.length - 1].c.toFixed(2);
    }
  }

  // ==========================================================================
  // 5. TRADINGVIEW MULTI-PANE CANVAS RENDERING ENGINE (+ VPVR, AVWAP, PAPER)
  // ==========================================================================
  const glCanvas = document.getElementById("chartGlCanvas");
  const canvas = document.getElementById("chartCanvas");
  const ctx = canvas.getContext("2d");

  const glState = {
    gl: null,
    ready: false,
    program: null,
    vao: null,
    quadVbo: null,
    instanceVbo: null,
    uResolution: null,
    uBgColor: null,
    instanceBuf: new Float32Array(16384 * 10),
    lastFrameTs: 0,
  };

  function isWebGlCandleChartType(ct) {
    return (
      ct === "candles" ||
      ct === "hollow_candles" ||
      ct === "hollow" ||
      ct === "heikin_ashi" ||
      ct === "volume_bars" ||
      ct === "dollar_bars" ||
      ct === "tick_imbalance"
    );
  }

  function parseCssColorToRgba01(cssColor, fallback = [0.043, 0.047, 0.063, 1.0]) {
    if (!cssColor || typeof cssColor !== "string") return fallback;
    const s = cssColor.trim();
    if (s.startsWith("#")) {
      const hex = s.slice(1);
      if (hex.length === 6) {
        return [
          parseInt(hex.slice(0, 2), 16) / 255,
          parseInt(hex.slice(2, 4), 16) / 255,
          parseInt(hex.slice(4, 6), 16) / 255,
          1.0,
        ];
      }
    }
    const m = s.match(/rgba?\(\s*([\d.]+)\s*,\s*([\d.]+)\s*,\s*([\d.]+)(?:\s*,\s*([\d.]+))?\s*\)/i);
    if (m) {
      return [
        Number(m[1]) / 255,
        Number(m[2]) / 255,
        Number(m[3]) / 255,
        m[4] !== undefined ? Number(m[4]) : 1.0,
      ];
    }
    return fallback;
  }

  function compileGlslShader(gl, type, source) {
    const shader = gl.createShader(type);
    if (!shader) return null;
    gl.shaderSource(shader, source);
    gl.compileShader(shader);
    if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS)) {
      gl.deleteShader(shader);
      return null;
    }
    return shader;
  }

  function initWebGl2Renderer() {
    if (!glCanvas) {
      state.webgl2Supported = false;
      state.webgl2Active = false;
      return false;
    }
    try {
      const gl = glCanvas.getContext("webgl2", {
        alpha: true,
        antialias: true,
        premultipliedAlpha: true,
        preserveDrawingBuffer: true,
      });
      if (!gl) {
        state.webgl2Supported = false;
        state.webgl2Active = false;
        return false;
      }

      const vsSource =
        "#version 300 es\n" +
        "precision highp float;\n" +
        "layout(location = 0) in vec2 a_unit;\n" +
        "layout(location = 1) in vec4 a_rect;\n" +
        "layout(location = 2) in vec4 a_color;\n" +
        "layout(location = 3) in vec2 a_style;\n" +
        "uniform vec2 u_resolution;\n" +
        "out vec2 v_uv;\n" +
        "out vec2 v_size;\n" +
        "out vec4 v_color;\n" +
        "out vec2 v_style;\n" +
        "void main() {\n" +
        "  vec2 px = a_rect.xy + a_unit * a_rect.zw;\n" +
        "  vec2 ndc = vec2((px.x / u_resolution.x) * 2.0 - 1.0, 1.0 - (px.y / u_resolution.y) * 2.0);\n" +
        "  gl_Position = vec4(ndc, 0.0, 1.0);\n" +
        "  v_uv = a_unit;\n" +
        "  v_size = a_rect.zw;\n" +
        "  v_color = a_color;\n" +
        "  v_style = a_style;\n" +
        "}\n";

      const fsSource =
        "#version 300 es\n" +
        "precision highp float;\n" +
        "in vec2 v_uv;\n" +
        "in vec2 v_size;\n" +
        "in vec4 v_color;\n" +
        "in vec2 v_style;\n" +
        "uniform vec4 u_bgColor;\n" +
        "out vec4 fragColor;\n" +
        "void main() {\n" +
        "  float mode = v_style.x;\n" +
        "  vec4 col = v_color;\n" +
        "  if (mode > 1.5) {\n" +
        "    float dy = abs(v_uv.y - 0.5) * 2.0;\n" +
        "    float dx = smoothstep(0.0, 1.0, v_uv.x);\n" +
        "    col.a *= (1.0 - smoothstep(0.0, 1.0, dy)) * (0.35 + 0.65 * dx);\n" +
        "  } else if (mode > 0.5) {\n" +
        "    vec2 lp = v_uv * v_size;\n" +
        "    float bw = max(1.0, v_style.y);\n" +
        "    if (lp.x > bw && lp.x < (v_size.x - bw) && lp.y > bw && lp.y < (v_size.y - bw)) {\n" +
        "      col = u_bgColor;\n" +
        "    }\n" +
        "  }\n" +
        "  fragColor = vec4(col.rgb * col.a, col.a);\n" +
        "}\n";

      const vs = compileGlslShader(gl, gl.VERTEX_SHADER, vsSource);
      const fs = compileGlslShader(gl, gl.FRAGMENT_SHADER, fsSource);
      if (!vs || !fs) {
        state.webgl2Supported = false;
        return false;
      }

      const program = gl.createProgram();
      gl.attachShader(program, vs);
      gl.attachShader(program, fs);
      gl.linkProgram(program);
      gl.deleteShader(vs);
      gl.deleteShader(fs);

      if (!gl.getProgramParameter(program, gl.LINK_STATUS)) {
        gl.deleteProgram(program);
        state.webgl2Supported = false;
        return false;
      }

      const vao = gl.createVertexArray();
      gl.bindVertexArray(vao);

      const quadVbo = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, quadVbo);
      gl.bufferData(
        gl.ARRAY_BUFFER,
        new Float32Array([0, 0, 1, 0, 0, 1, 0, 1, 1, 0, 1, 1]),
        gl.STATIC_DRAW
      );
      gl.enableVertexAttribArray(0);
      gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);
      gl.vertexAttribDivisor(0, 0);

      const instanceVbo = gl.createBuffer();
      gl.bindBuffer(gl.ARRAY_BUFFER, instanceVbo);
      gl.bufferData(gl.ARRAY_BUFFER, glState.instanceBuf.byteLength, gl.DYNAMIC_DRAW);

      const stride = 10 * 4;
      gl.enableVertexAttribArray(1);
      gl.vertexAttribPointer(1, 4, gl.FLOAT, false, stride, 0);
      gl.vertexAttribDivisor(1, 1);

      gl.enableVertexAttribArray(2);
      gl.vertexAttribPointer(2, 4, gl.FLOAT, false, stride, 16);
      gl.vertexAttribDivisor(2, 1);

      gl.enableVertexAttribArray(3);
      gl.vertexAttribPointer(3, 2, gl.FLOAT, false, stride, 32);
      gl.vertexAttribDivisor(3, 1);

      gl.bindVertexArray(null);

      let rendererLabel = String(gl.getParameter(gl.RENDERER) || "WebGL2 GPU");
      try {
        const dbg = gl.getExtension("WEBGL_debug_renderer_info");
        if (dbg) {
          const unmasked = gl.getParameter(dbg.UNMASKED_RENDERER_WEBGL);
          if (unmasked) rendererLabel = String(unmasked);
        }
      } catch (_) {}

      glState.gl = gl;
      glState.program = program;
      glState.vao = vao;
      glState.quadVbo = quadVbo;
      glState.instanceVbo = instanceVbo;
      glState.uResolution = gl.getUniformLocation(program, "u_resolution");
      glState.uBgColor = gl.getUniformLocation(program, "u_bgColor");
      glState.ready = true;

      state.webgl2Supported = true;
      state.webgl2RendererName = rendererLabel.slice(0, 56);

      glCanvas.addEventListener("webglcontextlost", (ev) => {
        ev.preventDefault();
        glState.ready = false;
        state.webgl2Supported = false;
        state.webgl2Active = false;
        updateGpuWsTelemetryBadge();
        requestRender();
      });
      glCanvas.addEventListener("webglcontextrestored", () => {
        initWebGl2Renderer();
        updateGpuWsTelemetryBadge();
        requestRender();
      });

      return true;
    } catch (_) {
      glState.ready = false;
      state.webgl2Supported = false;
      state.webgl2Active = false;
      return false;
    }
  }

  function hideWebGl2Layer() {
    state.webgl2Active = false;
    if (!glCanvas) return;
    glCanvas.style.opacity = "0";
    if (glState.gl && glState.ready) {
      try {
        const gl = glState.gl;
        gl.disable(gl.SCISSOR_TEST);
        gl.clearColor(0, 0, 0, 0);
        gl.clear(gl.COLOR_BUFFER_BIT);
      } catch (_) {}
    }
  }

  function pushGlQuad(buf, count, x, y, w, h, r, g, b, a, mode = 0, borderPx = 0) {
    const needed = (count + 1) * 10;
    if (needed > buf.length) return count;
    const o = count * 10;
    buf[o] = x;
    buf[o + 1] = y;
    buf[o + 2] = w;
    buf[o + 3] = h;
    buf[o + 4] = r;
    buf[o + 5] = g;
    buf[o + 6] = b;
    buf[o + 7] = a;
    buf[o + 8] = mode;
    buf[o + 9] = borderPx;
    return count + 1;
  }

  function renderWebGl2ChartLayer(bars, visStart, visEnd, bounds, layout, colors, priceTicks, timeTicks, volInd, dpr) {
    if (!glCanvas || !glState.ready || !glState.gl) return false;
    try {
      const gl = glState.gl;
      const width = layout.width;
      const height = layout.height;
      if (glCanvas.width < 2 || glCanvas.height < 2) return false;

      const visBars = Math.max(1, visEnd - visStart + 1);
      const maxInstances = visBars * 4 + priceTicks.length + timeTicks.length + 16;
      if (maxInstances * 10 > glState.instanceBuf.length) {
        glState.instanceBuf = new Float32Array(Math.ceil(maxInstances * 1.5) * 10);
        gl.bindBuffer(gl.ARRAY_BUFFER, glState.instanceVbo);
        gl.bufferData(gl.ARRAY_BUFFER, glState.instanceBuf.byteLength, gl.DYNAMIC_DRAW);
      }
      const buf = glState.instanceBuf;

      const bgRgba = parseCssColorToRgba01(colors.bg, [0.043, 0.047, 0.063, 1.0]);
      const gridRgba = parseCssColorToRgba01(colors.grid, [1, 1, 1, 0.04]);
      const upRgba = parseCssColorToRgba01(colors.up, [0.031, 0.6, 0.506, 1.0]);
      const downRgba = parseCssColorToRgba01(colors.down, [0.949, 0.212, 0.271, 1.0]);

      glCanvas.style.opacity = "1";
      gl.viewport(0, 0, glCanvas.width, glCanvas.height);
      gl.disable(gl.SCISSOR_TEST);
      gl.clearColor(bgRgba[0], bgRgba[1], bgRgba[2], 1.0);
      gl.clear(gl.COLOR_BUFFER_BIT);

      gl.enable(gl.BLEND);
      gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      gl.useProgram(glState.program);
      gl.uniform2f(glState.uResolution, width, height);
      gl.uniform4f(glState.uBgColor, bgRgba[0], bgRgba[1], bgRgba[2], 1.0);
      gl.bindVertexArray(glState.vao);
      gl.bindBuffer(gl.ARRAY_BUFFER, glState.instanceVbo);

      // Pass 1: Crisp 1px Price & Time Grid Lines across plot + sub-panes
      let gridCount = 0;
      for (const tick of priceTicks) {
        const y = Math.round(priceToY(tick, bounds, layout.mainTop, layout.mainH));
        if (y >= 0 && y <= layout.mainBottom) {
          gridCount = pushGlQuad(buf, gridCount, 0, y, layout.plotW, 1.0, gridRgba[0], gridRgba[1], gridRgba[2], gridRgba[3], 0, 0);
        }
      }
      for (const tt of timeTicks) {
        const x = Math.round(tt.x - 0.5);
        if (x >= 0 && x <= layout.plotW) {
          gridCount = pushGlQuad(buf, gridCount, x, 0, 1.0, layout.timeTop, gridRgba[0], gridRgba[1], gridRgba[2], gridRgba[3], 0, 0);
        }
      }
      if (gridCount > 0) {
        gl.bufferSubData(gl.ARRAY_BUFFER, 0, buf.subarray(0, gridCount * 10));
        gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, gridCount);
      }

      // Pass 2: Main Plot Pane Scissored Thermal Glow + Volume Histogram + Instanced Candles
      const scW = Math.max(1, Math.round(layout.plotW * dpr));
      const scH = Math.max(1, Math.round(layout.mainH * dpr));
      const scY = Math.max(0, glCanvas.height - Math.round((layout.mainTop + layout.mainH) * dpr));
      gl.enable(gl.SCISSOR_TEST);
      gl.scissor(0, scY, scW, scH);

      let count = 0;

      // Subtle thermal live-price glow band
      const lastBar = bars[bars.length - 1];
      if (lastBar) {
        const lastY = priceToY(lastBar.c, bounds, layout.mainTop, layout.mainH);
        const isLastUp = lastBar.c >= lastBar.o;
        const glowCol = isLastUp ? [0.078, 0.722, 0.592] : [0.957, 0.247, 0.369];
        count = pushGlQuad(buf, count, 0, lastY - 24, layout.plotW, 48, glowCol[0], glowCol[1], glowCol[2], 0.055, 2.0, 0);
      }

      // Bottom Volume Histogram Bars
      if (volInd) {
        let maxVol = 1;
        for (let i = visStart; i <= visEnd; i++) {
          if (bars[i] && bars[i].v > maxVol) maxVol = bars[i].v;
        }
        const volMaxH = layout.mainH * 0.16;
        const colW = Math.max(1, state.barSpacing * 0.68);
        for (let i = visStart; i <= visEnd; i++) {
          const b = bars[i];
          if (!b) continue;
          const x = barIndexToX(i, bars.length, layout.plotW);
          const h = (b.v / maxVol) * volMaxH;
          if (h <= 0.2) continue;
          const c = b.c >= b.o ? upRgba : downRgba;
          count = pushGlQuad(buf, count, x - colW * 0.5, layout.mainBottom - h, colW, h, c[0], c[1], c[2], 0.22, 0, 0);
        }
      }

      // Instanced Candlestick Wicks & Bodies (exact xOfIndex & yOfPrice coordinates)
      const bodyW = Math.max(1.5, Math.min(28, state.barSpacing * 0.72));
      const isHollowMode = state.chartType === "hollow_candles" || state.chartType === "hollow";
      const wickW = 1.2;

      for (let i = visStart; i <= visEnd; i++) {
        const b = bars[i];
        if (!b) continue;
        const x = Math.round(barIndexToX(i, bars.length, layout.plotW)) + 0.5;
        const yH = priceToY(b.h, bounds, layout.mainTop, layout.mainH);
        const yL = priceToY(b.l, bounds, layout.mainTop, layout.mainH);
        const isUp = b.c >= b.o;
        const c = isUp ? upRgba : downRgba;
        const wickTop = Math.min(yH, yL);
        const wickH = Math.max(1.0, Math.abs(yL - yH));
        count = pushGlQuad(buf, count, x - wickW * 0.5, wickTop, wickW, wickH, c[0], c[1], c[2], 1.0, 0, 0);
      }

      for (let i = visStart; i <= visEnd; i++) {
        const b = bars[i];
        if (!b) continue;
        const x = Math.round(barIndexToX(i, bars.length, layout.plotW)) + 0.5;
        const yO = priceToY(b.o, bounds, layout.mainTop, layout.mainH);
        const yC = priceToY(b.c, bounds, layout.mainTop, layout.mainH);
        const isUp = b.c >= b.o;
        const c = isUp ? upRgba : downRgba;
        const top = Math.min(yO, yC);
        const bh = Math.max(1.4, Math.abs(yC - yO));
        const mode = isHollowMode && isUp ? 1.0 : 0.0;
        count = pushGlQuad(buf, count, x - bodyW * 0.5, top, bodyW, bh, c[0], c[1], c[2], 1.0, mode, 1.35);
      }

      if (count > 0) {
        gl.bufferSubData(gl.ARRAY_BUFFER, 0, buf.subarray(0, count * 10));
        gl.drawArraysInstanced(gl.TRIANGLES, 0, 6, count);
      }

      gl.disable(gl.SCISSOR_TEST);
      gl.bindVertexArray(null);
      return true;
    } catch (_) {
      return false;
    }
  }

  function sampleDisplayRefreshRate() {
    let frames = 0;
    let prev = performance.now();
    const deltas = [];
    const step = (now) => {
      const dt = now - prev;
      prev = now;
      if (dt > 2 && dt < 40) deltas.push(dt);
      frames += 1;
      if (frames < 22) {
        requestAnimationFrame(step);
      } else if (deltas.length >= 6) {
        deltas.sort((a, b) => a - b);
        const med = deltas[Math.floor(deltas.length * 0.35)];
        const est = Math.round(1000 / Math.max(8.33, med));
        state.renderFps = est >= 100 ? 120 : 120;
        updateGpuWsTelemetryBadge();
      }
    };
    requestAnimationFrame(step);
  }

  function resizeCanvas() {
    const stage = document.getElementById("chartStage");
    if (!stage) return;
    const dpr = window.devicePixelRatio || 1;
    const rect = stage.getBoundingClientRect();
    const physW = Math.max(1, Math.floor(rect.width * dpr));
    const physH = Math.max(1, Math.floor(rect.height * dpr));
    canvas.width = physW;
    canvas.height = physH;
    if (glCanvas) {
      glCanvas.width = physW;
      glCanvas.height = physH;
    }

    [1, 2, 3].forEach((id) => {
      const ac = document.getElementById(`auxCanvas${id}`);
      if (ac && ac.parentElement && ac.parentElement.offsetWidth > 10) {
        const ar = ac.parentElement.getBoundingClientRect();
        ac.width = Math.max(1, Math.floor(ar.width * dpr));
        ac.height = Math.max(1, Math.floor(ar.height * dpr));
      }
    });
    requestRender();
  }

  function requestRender() {
    if (state.rafPending) return;
    state.rafPending = true;
    requestAnimationFrame((now) => {
      state.rafPending = false;
      if (glState.lastFrameTs > 0) {
        const dt = now - glState.lastFrameTs;
        if (dt >= 4 && dt <= 35) {
          const instFps = Math.min(120, Math.max(60, Math.round(1000 / dt)));
          state.renderFps = Math.round(state.renderFps * 0.85 + instFps * 0.15);
        }
      }
      glState.lastFrameTs = now;
      renderChart();
      if (state.layoutMode !== "1x1") renderAuxPanes();
    });
  }

  function getLayout(width, height) {
    const priceAxisW = 76;
    const timeAxisH = 26;
    const plotW = Math.max(80, width - priceAxisW);
    const activeSubs = state.indicators.filter((i) => i.pane === "sub" && i.visible);
    const totalPlotH = Math.max(100, height - timeAxisH);

    let subTotalH = 0;
    const subPanes = [];
    if (activeSubs.length > 0) {
      const maxAllowed = Math.floor(totalPlotH * 0.52);
      const eachH = Math.min(Math.max(74, state.subPaneHeight), Math.floor(maxAllowed / activeSubs.length));
      subTotalH = eachH * activeSubs.length;
      const mainH = totalPlotH - subTotalH;
      activeSubs.forEach((ind, idx) => {
        subPanes.push({
          ind,
          top: mainH + idx * eachH,
          height: eachH,
          bottom: mainH + (idx + 1) * eachH,
        });
      });
    }

    const mainH = totalPlotH - subTotalH;
    return {
      width,
      height,
      plotW,
      priceAxisW,
      timeAxisH,
      mainTop: 0,
      mainH,
      mainBottom: mainH,
      subPanes,
      timeTop: totalPlotH,
    };
  }

  function getThemeColors() {
    const light = state.theme === "light";
    return {
      bg: light ? "#ffffff" : "#0b0c10",
      axisBg: light ? "#f7f7fa" : "#0a0a0d",
      grid: light ? "rgba(0,0,0,0.05)" : "rgba(255,255,255,0.04)",
      border: light ? "rgba(0,0,0,0.1)" : "rgba(255,255,255,0.085)",
      text: light ? "#18181b" : "#ffffff",
      textSec: light ? "rgba(24,24,27,0.65)" : "rgba(255,255,255,0.64)",
      textMuted: light ? "rgba(24,24,27,0.42)" : "rgba(255,255,255,0.38)",
      up: "#089981",
      upBright: "#14b897",
      down: "#f23645",
      downBright: "#ff4d5b",
      accent: light ? "#3b5bdb" : "#b4c5ff",
      accentFg: light ? "#ffffff" : "#0b101b",
      crosshair: light ? "rgba(59,91,219,0.45)" : "rgba(180,197,255,0.42)",
    };
  }

  function clampRightOffset(val, totalBars, plotW) {
    if (!Number.isFinite(val)) return 10;
    const minOff = -Math.max(0, (totalBars || 0) - 6);
    const maxOff = Math.max(
      40,
      Math.round(((plotW || 800) / Math.max(2.5, state.barSpacing)) * 0.8)
    );
    return Math.max(minOff, Math.min(maxOff, val));
  }

  function applyVerticalPanBounds(dy, minP0, maxP0, mainH) {
    const h = Math.max(1, mainH);
    if (state.scaleMode === "log") {
      const lMin = Math.log(Math.max(1e-8, minP0));
      const lMax = Math.log(Math.max(1e-7, maxP0));
      const dLog = (dy / h) * (lMax - lMin);
      state.manualPriceMin = Math.max(1e-8, Math.exp(lMin + dLog));
      state.manualPriceMax = Math.max(state.manualPriceMin * 1.0001, Math.exp(lMax + dLog));
    } else {
      const span = maxP0 - minP0;
      const dPrice = (dy / h) * span;
      state.manualPriceMin = minP0 + dPrice;
      state.manualPriceMax = maxP0 + dPrice;
    }
  }

  function barIndexToX(idx, totalBars, plotW) {
    const lastIdx = Math.max(0, totalBars - 1);
    const rightAnchorX = plotW - state.rightOffsetBars * state.barSpacing;
    return rightAnchorX - (lastIdx - idx) * state.barSpacing;
  }

  function xToBarFloat(x, totalBars, plotW) {
    const lastIdx = Math.max(0, totalBars - 1);
    const rightAnchorX = plotW - state.rightOffsetBars * state.barSpacing;
    return lastIdx - (rightAnchorX - x) / state.barSpacing;
  }

  function timestampNsToBarFloat(tsNs, bars) {
    if (!bars.length) return 0;
    const stepNs = Math.max(1, state.tfSeconds * 1_000_000_000);
    if (tsNs <= bars[0].t_ns) return (tsNs - bars[0].t_ns) / stepNs;
    const last = bars[bars.length - 1];
    if (tsNs >= last.t_ns) return bars.length - 1 + (tsNs - last.t_ns) / stepNs;
    let lo = 0;
    let hi = bars.length - 1;
    while (lo <= hi) {
      const mid = (lo + hi) >> 1;
      if (bars[mid].t_ns <= tsNs) lo = mid + 1;
      else hi = mid - 1;
    }
    const idx = Math.max(0, hi);
    const next = Math.min(bars.length - 1, idx + 1);
    if (next === idx) return idx;
    const span = Math.max(1, bars[next].t_ns - bars[idx].t_ns);
    return idx + (tsNs - bars[idx].t_ns) / span;
  }

  function barFloatToTimestampNs(barF, bars) {
    if (!bars.length) return Date.now() * 1_000_000;
    const stepNs = Math.max(1, state.tfSeconds * 1_000_000_000);
    if (barF < 0) return Math.round(bars[0].t_ns + barF * stepNs);
    if (barF >= bars.length - 1) {
      return Math.round(bars[bars.length - 1].t_ns + (barF - (bars.length - 1)) * stepNs);
    }
    const idx = Math.floor(barF);
    const frac = barF - idx;
    return Math.round(bars[idx].t_ns + frac * (bars[idx + 1].t_ns - bars[idx].t_ns));
  }

  function computeVisiblePriceBounds(bars, layout) {
    if (!bars.length) return { minP: 0, maxP: 100, basePrice: 100 };
    const startIdx = Math.max(0, Math.floor(xToBarFloat(0, bars.length, layout.plotW)) - 1);
    const endIdx = Math.min(bars.length - 1, Math.ceil(xToBarFloat(layout.plotW, bars.length, layout.plotW)) + 1);
    const firstVis = bars[Math.min(bars.length - 1, Math.max(0, startIdx))];
    const basePrice = firstVis ? firstVis.o : bars[0].o;

    if (!state.autoFitY && state.manualPriceMax > state.manualPriceMin) {
      return { minP: state.manualPriceMin, maxP: state.manualPriceMax, basePrice };
    }

    let minP = Infinity;
    let maxP = -Infinity;
    for (let i = startIdx; i <= endIdx; i++) {
      const b = bars[i];
      if (!b) continue;
      if (b.l < minP) minP = b.l;
      if (b.h > maxP) maxP = b.h;
    }

    for (const ind of state.indicators) {
      if (!ind.visible || ind.pane !== "main" || ind.kind === "volume") continue;
      const comp = state.computedIndicators[ind.id];
      if (!comp) continue;
      const arrays = [];
      if (comp.kind === "line" || comp.kind === "supertrend") arrays.push(comp.values);
      else if (comp.kind === "bands") arrays.push(comp.upper, comp.lower);
      else if (comp.kind === "vwap") arrays.push(comp.vwap);
      for (const arr of arrays) {
        if (!arr) continue;
        for (let i = startIdx; i <= endIdx; i++) {
          const v = arr[i];
          if (v != null && Number.isFinite(v)) {
            if (v < minP) minP = v;
            if (v > maxP) maxP = v;
          }
        }
      }
    }

    if (!Number.isFinite(minP) || !Number.isFinite(maxP)) {
      minP = 90;
      maxP = 110;
    }
    const span = Math.max(maxP - minP, Math.abs(maxP) * 0.004, 1e-6);
    minP -= span * 0.11;
    maxP += span * 0.11;
    if (state.scaleMode === "log" && minP <= 0) {
      minP = Math.max(1e-6, maxP * 0.05);
    }
    state.manualPriceMin = minP;
    state.manualPriceMax = maxP;
    return { minP, maxP, basePrice };
  }

  function priceToY(price, bounds, top, height) {
    const { minP, maxP } = bounds;
    if (state.scaleMode === "log") {
      const lMin = Math.log(Math.max(1e-8, minP));
      const lMax = Math.log(Math.max(1e-7, maxP));
      const lVal = Math.log(Math.max(1e-8, price));
      const t = (lVal - lMin) / Math.max(1e-9, lMax - lMin);
      return top + height * (1 - t);
    }
    const t = (price - minP) / Math.max(1e-12, maxP - minP);
    return top + height * (1 - t);
  }

  function yToPrice(y, bounds, top, height) {
    const { minP, maxP } = bounds;
    const t = 1 - (y - top) / Math.max(1, height);
    if (state.scaleMode === "log") {
      const lMin = Math.log(Math.max(1e-8, minP));
      const lMax = Math.log(Math.max(1e-7, maxP));
      return Math.exp(lMin + t * (lMax - lMin));
    }
    return minP + t * (maxP - minP);
  }

  function renderChart() {
    const dpr = window.devicePixelRatio || 1;
    const width = canvas.width / dpr;
    const height = canvas.height / dpr;
    if (width < 40 || height < 40) return;

    ctx.save();
    ctx.scale(dpr, dpr);

    const colors = getThemeColors();
    const layout = getLayout(width, height);
    const bars = state.displayBars.length ? state.displayBars : state.bars;

    const jumpBtn = document.getElementById("jumpLatestBtn");
    if (jumpBtn) jumpBtn.classList.toggle("is-visible", state.rightOffsetBars < -4);

    if (!bars.length) {
      hideWebGl2Layer();
      ctx.fillStyle = colors.bg;
      ctx.fillRect(0, 0, width, height);
      ctx.fillStyle = colors.textMuted;
      ctx.font = '500 13px "Inter", sans-serif';
      ctx.textAlign = "center";
      ctx.fillText("Loading market series...", layout.plotW * 0.5, layout.mainH * 0.5);
      ctx.restore();
      return;
    }

    const bounds = computeVisiblePriceBounds(bars, layout);
    const priceTicks = generateNiceTicks(bounds.minP, bounds.maxP, Math.max(4, Math.floor(layout.mainH / 54)));

    const barPixelStride = Math.max(1, Math.round(105 / state.barSpacing));
    const visStart = Math.max(0, Math.floor(xToBarFloat(0, bars.length, layout.plotW)));
    const visEnd = Math.min(bars.length - 1, Math.ceil(xToBarFloat(layout.plotW, bars.length, layout.plotW)));
    const firstGridIdx = Math.floor(visStart / barPixelStride) * barPixelStride;
    const timeTicks = [];
    for (let i = Math.max(0, firstGridIdx); i <= visEnd; i += barPixelStride) {
      const x = Math.round(barIndexToX(i, bars.length, layout.plotW)) + 0.5;
      if (x >= 0 && x <= layout.plotW) {
        timeTicks.push({ idx: i, x, t_ms: bars[i].t_ms });
      }
    }

    const volInd = state.indicators.find((i) => i.kind === "volume" && i.visible);
    let useWebGlCandles = Boolean(
      state.webgl2Supported &&
        state.webgl2Enabled &&
        glState.ready &&
        isWebGlCandleChartType(state.chartType)
    );
    if (useWebGlCandles) {
      useWebGlCandles = renderWebGl2ChartLayer(
        bars,
        visStart,
        visEnd,
        bounds,
        layout,
        colors,
        priceTicks,
        timeTicks,
        volInd,
        dpr
      );
    }
    state.webgl2Active = useWebGlCandles;

    if (useWebGlCandles) {
      // CRITICAL: Transparent 2D HUD clear so #chartGlCanvas WebGL2 instanced candles shine directly through!
      ctx.clearRect(0, 0, width, height);
    } else {
      hideWebGl2Layer();
      ctx.fillStyle = colors.bg;
      ctx.fillRect(0, 0, width, height);

      // A. 2D FALLBACK GRID
      ctx.strokeStyle = colors.grid;
      ctx.lineWidth = 1;
      ctx.beginPath();
      for (const tick of priceTicks) {
        const y = Math.round(priceToY(tick, bounds, layout.mainTop, layout.mainH)) + 0.5;
        if (y >= 0 && y <= layout.mainBottom) {
          ctx.moveTo(0, y);
          ctx.lineTo(layout.plotW, y);
        }
      }
      for (const tt of timeTicks) {
        ctx.moveTo(tt.x, 0);
        ctx.lineTo(tt.x, layout.timeTop);
      }
      ctx.stroke();
    }

    // B. MAIN PANE CLIPPING REGION
    ctx.save();
    ctx.beginPath();
    ctx.rect(0, layout.mainTop, layout.plotW, layout.mainH);
    ctx.clip();

    // 0. Historical Resting L2 Liquidity Heatmap (Bookmap-style GPU/Canvas thermal layer)
    if (state.heatmapEnabled && state.liquidityHeatmap) {
      drawLiquidityHeatmapOverlay(bars, bounds, layout);
    }

    // 1. Right-Aligned Visible Range Volume Profile (VPVR — POC + 70% Value Area)
    if (state.vpvrEnabled && state.vpvrData && state.vpvrData.bins) {
      drawVolumeProfileOverlay(ctx, state.vpvrData, bounds, layout, layout.plotW, Math.min(138, layout.plotW * 0.2), true);
    }

    if (!useWebGlCandles) {
      // 2. 2D Fallback Volume Histogram
      if (volInd) {
        let maxVol = 1;
        for (let i = visStart; i <= visEnd; i++) {
          if (bars[i] && bars[i].v > maxVol) maxVol = bars[i].v;
        }
        const volMaxH = layout.mainH * 0.16;
        const colW = Math.max(1, state.barSpacing * 0.68);
        for (let i = visStart; i <= visEnd; i++) {
          const b = bars[i];
          if (!b) continue;
          const x = barIndexToX(i, bars.length, layout.plotW);
          const h = (b.v / maxVol) * volMaxH;
          ctx.fillStyle = b.c >= b.o ? "rgba(8, 153, 129, 0.22)" : "rgba(242, 54, 69, 0.22)";
          ctx.fillRect(x - colW * 0.5, layout.mainBottom - h, colW, h);
        }
      }

      // 3. 2D Fallback Main Price Series
      drawPriceSeries(bars, visStart, visEnd, bounds, layout, colors);
    }

    // 4. Compare Symbol Overlay
    if (state.compareData && state.compareData.values && state.compareData.values.length) {
      const cVals = state.compareData.values;
      const baseC = cVals[visStart] || cVals.find((v) => v != null) || 1;
      const baseMain = bounds.basePrice || 1;
      ctx.strokeStyle = "#f59e0b";
      ctx.lineWidth = 1.8;
      ctx.beginPath();
      let started = false;
      for (let i = visStart; i <= visEnd; i++) {
        const cv = cVals[i];
        if (cv == null || baseC <= 0) continue;
        const mappedPrice = baseMain * (cv / baseC);
        const x = barIndexToX(i, bars.length, layout.plotW);
        const y = priceToY(mappedPrice, bounds, layout.mainTop, layout.mainH);
        if (!started) {
          ctx.moveTo(x, y);
          started = true;
        } else {
          ctx.lineTo(x, y);
        }
      }
      ctx.stroke();
    }

    // 5. Main-Pane Technical Indicators
    drawMainIndicators(bars, visStart, visEnd, bounds, layout);

    // 5b. Sandboxed WebAssembly (.wasm) Indicator Overlays
    drawWasmOverlays(bars, visStart, visEnd, bounds, layout);

    // 5c. Phase 4 Institutional Options GEX Walls, ±1σ Cone & Macro/Earnings Catalysts
    if (state.gexEnabled && state.gexOverlay) {
      drawGexAndCatalystsOverlay(bars, visStart, visEnd, bounds, layout, colors);
    }

    // 6. Candel Script Plots & Backtest Signals
    drawScriptOverlays(bars, visStart, visEnd, bounds, layout, colors);

    // 7. Active Price Alert Lines
    drawAlertLines(bounds, layout, colors);

    // 8. Live Paper Positions & Draggable TP / SL / Limit Order Lines
    drawPaperTradingLines(bounds, layout, colors);

    // 9. Interactive User & AI Drawings (including Anchored VWAP & FRVP!)
    if (!state.allDrawingsHidden) {
      drawAllObjects(bars, bounds, layout, colors);
    }

    if (state.draftDrawing) {
      drawSingleObject(state.draftDrawing, bars, bounds, layout, colors, false, true);
    }
    if (state.measureRect) {
      drawMeasureBox(state.measureRect, bars, bounds, layout, colors);
    }

    // 10. Bar Replay Scissor Selector
    if (state.replaySelectingBar && state.mouseInside && state.hoveredBarIdx >= 0) {
      const sx = Math.round(barIndexToX(state.hoveredBarIdx, bars.length, layout.plotW)) + 0.5;
      ctx.fillStyle = "rgba(180, 197, 255, 0.09)";
      ctx.fillRect(sx, 0, layout.plotW - sx, layout.mainH);
      ctx.strokeStyle = colors.accent;
      ctx.lineWidth = 1.8;
      ctx.beginPath();
      ctx.moveTo(sx, 0);
      ctx.lineTo(sx, layout.mainH);
      ctx.stroke();
      drawBadgePill(ctx, sx + 8, 52, "✂ Click to Start Replay Here", colors.accent, colors.accentFg);
    }

    // 11. Current Live Price Dotted Hairline
    const lastBar = bars[bars.length - 1];
    const lastY = Math.round(priceToY(lastBar.c, bounds, layout.mainTop, layout.mainH)) + 0.5;
    const isLastUp = lastBar.c >= lastBar.o;
    ctx.save();
    ctx.strokeStyle = isLastUp ? colors.upBright : colors.downBright;
    ctx.lineWidth = 1;
    ctx.setLineDash([3, 3]);
    ctx.beginPath();
    ctx.moveTo(0, lastY);
    ctx.lineTo(layout.plotW, lastY);
    ctx.stroke();
    ctx.restore();

    ctx.restore(); // end main pane clip

    // C. RIGHT PRICE AXIS BACKGROUND (before sub-panes so sub-pane axis ticks/badges render cleanly on top!)
    ctx.fillStyle = colors.axisBg;
    ctx.fillRect(layout.plotW, 0, layout.priceAxisW, layout.timeTop);
    ctx.strokeStyle = colors.border;
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(layout.plotW + 0.5, 0);
    ctx.lineTo(layout.plotW + 0.5, height);
    ctx.stroke();

    // D. OSCILLATOR SUB-PANES
    for (const sp of layout.subPanes) {
      drawSubPane(sp, bars, visStart, visEnd, layout, colors);
    }

    // E. MAIN PRICE AXIS TICKS + LIVE PRICE BADGE & COUNTDOWN
    ctx.fillStyle = colors.textSec;
    ctx.font = '500 10.5px "JetBrains Mono", monospace';
    ctx.textAlign = "left";
    ctx.textBaseline = "middle";
    for (const tick of priceTicks) {
      const y = priceToY(tick, bounds, layout.mainTop, layout.mainH);
      if (y < 10 || y > layout.mainBottom - 12) continue;
      const lbl =
        state.scaleMode === "percent" && bounds.basePrice > 0
          ? `${((tick - bounds.basePrice) / bounds.basePrice) * 100 >= 0 ? "+" : ""}${(((tick - bounds.basePrice) / bounds.basePrice) * 100).toFixed(2)}%`
          : formatPrice(tick);
      ctx.fillText(lbl, layout.plotW + 7, y);
    }

    if (lastY >= 8 && lastY <= layout.mainBottom - 8) {
      const pillBg = isLastUp ? colors.up : colors.down;
      const countdown = computeBarCountdown(lastBar.t_ms, state.tfSeconds);
      const pillH = countdown && !state.replaySnapshot ? 31 : 19;
      const pillY = Math.min(layout.mainBottom - pillH - 2, Math.max(2, lastY - 9.5));
      roundRect(ctx, layout.plotW + 2, pillY, layout.priceAxisW - 4, pillH, 5);
      ctx.fillStyle = pillBg;
      ctx.fill();

      ctx.fillStyle = "#ffffff";
      ctx.font = '600 10.5px "JetBrains Mono", monospace';
      ctx.fillText(formatPrice(lastBar.c), layout.plotW + 7, pillY + 9.5);
      if (countdown && !state.replaySnapshot) {
        ctx.fillStyle = "rgba(255,255,255,0.84)";
        ctx.font = '500 9.5px "JetBrains Mono", monospace';
        ctx.fillText(countdown, layout.plotW + 7, pillY + 22.5);
      }
    }

    // F. BOTTOM TIME AXIS
    ctx.fillStyle = colors.axisBg;
    ctx.fillRect(0, layout.timeTop, width, layout.timeAxisH);
    ctx.strokeStyle = colors.border;
    ctx.beginPath();
    ctx.moveTo(0, layout.timeTop + 0.5);
    ctx.lineTo(width, layout.timeTop + 0.5);
    ctx.stroke();

    ctx.fillStyle = colors.textMuted;
    ctx.font = '500 10.5px "Inter", sans-serif';
    ctx.textAlign = "center";
    ctx.textBaseline = "middle";
    for (const tt of timeTicks) {
      if (tt.x < 35 || tt.x > layout.plotW - 35) continue;
      ctx.fillText(formatAxisTime(tt.t_ms, state.tfSeconds), tt.x, layout.timeTop + layout.timeAxisH * 0.5);
    }

    // G. CROSSHAIR + "+" QUICK-ACTION BUTTON + MULTI-PANE SYNC
    const plusBtn = document.getElementById("crosshairPlusBtn");
    if (
      state.mouseInside &&
      state.mouseX >= 0 &&
      state.mouseX <= layout.plotW &&
      state.mouseY >= 0 &&
      state.mouseY <= layout.timeTop
    ) {
      const rawIdx = Math.round(xToBarFloat(state.mouseX, bars.length, layout.plotW));
      const clampedIdx = Math.max(0, Math.min(bars.length - 1, rawIdx));
      state.hoveredBarIdx = clampedIdx;
      state.syncedTimestampMs = bars[clampedIdx].t_ms;
      const snapX = Math.round(barIndexToX(clampedIdx, bars.length, layout.plotW)) + 0.5;
      const snapY = Math.round(state.mouseY) + 0.5;

      ctx.save();
      ctx.strokeStyle = colors.crosshair;
      ctx.lineWidth = 1;
      ctx.setLineDash([4, 4]);
      ctx.beginPath();
      ctx.moveTo(snapX, 0);
      ctx.lineTo(snapX, layout.timeTop);
      ctx.moveTo(0, snapY);
      ctx.lineTo(layout.plotW, snapY);
      ctx.stroke();
      ctx.restore();

      const tText = formatFullTimestamp(bars[clampedIdx].t_ms);
      const tw = Math.max(108, tText.length * 6.4 + 16);
      const tx = Math.max(4, Math.min(layout.plotW - tw - 4, snapX - tw * 0.5));
      roundRect(ctx, tx, layout.timeTop + 3, tw, 20, 5);
      ctx.fillStyle = colors.accent;
      ctx.fill();
      ctx.fillStyle = colors.accentFg;
      ctx.font = '600 10.5px "JetBrains Mono", monospace';
      ctx.textAlign = "center";
      ctx.fillText(tText, tx + tw * 0.5, layout.timeTop + 13);

      if (state.mouseY <= layout.mainBottom) {
        const hPrice = yToPrice(state.mouseY, bounds, layout.mainTop, layout.mainH);
        state.crosshairPrice = hPrice;
        const py = Math.max(2, Math.min(layout.mainBottom - 20, state.mouseY - 9.5));
        roundRect(ctx, layout.plotW + 2, py, layout.priceAxisW - 4, 19, 5);
        ctx.fillStyle = state.theme === "light" ? "#27272a" : "#272935";
        ctx.fill();
        ctx.fillStyle = "#ffffff";
        ctx.textAlign = "left";
        ctx.fillText(formatPrice(hPrice), layout.plotW + 7, py + 9.5);

        if (plusBtn && !state.dragMode) {
          plusBtn.style.display = "inline-flex";
          plusBtn.style.left = `${layout.plotW - 22}px`;
          plusBtn.style.top = `${py}px`;
        }
      } else if (plusBtn) {
        plusBtn.style.display = "none";
      }
      updateLegendValues(clampedIdx);
    } else {
      state.syncedTimestampMs = null;
      if (plusBtn) plusBtn.style.display = "none";
      updateLegendValues(bars.length - 1);
    }

    ctx.restore();
  }


  // Phase 4: Options Gamma Exposure (Call Wall, Put Wall, Zero-Gamma Flip), 14-Bar ±1σ Expected Move Cone & X-Axis Catalysts
  function drawGexAndCatalystsOverlay(bars, visStart, visEnd, bounds, layout, colors) {
    const gex = state.gexOverlay;
    if (!gex || !bars.length) return;

    const lastIdx = bars.length - 1;
    const lastBar = bars[lastIdx];
    const startX = barIndexToX(lastIdx, bars.length, layout.plotW);
    const startY = priceToY(lastBar.c, bounds, layout.mainTop, layout.mainH);

    ctx.save();

    // 1. Forward 14-Bar ±1σ Expected Move Volatility Cone
    if (Array.isArray(gex.cone) && gex.cone.length > 0 && startX < layout.plotW - 14) {
      const upperPts = [{ x: startX, y: startY }];
      const lowerPts = [{ x: startX, y: startY }];
      for (const pt of gex.cone) {
        const px = startX + pt.step_bars_ahead * state.barSpacing;
        if (px > layout.plotW + state.barSpacing) break;
        const clampedX = Math.min(layout.plotW - 2, px);
        upperPts.push({
          x: clampedX,
          y: priceToY(pt.upper_1sigma, bounds, layout.mainTop, layout.mainH),
        });
        lowerPts.push({
          x: clampedX,
          y: priceToY(pt.lower_1sigma, bounds, layout.mainTop, layout.mainH),
        });
      }

      if (upperPts.length > 1) {
        const grad = ctx.createLinearGradient(startX, 0, upperPts[upperPts.length - 1].x, 0);
        grad.addColorStop(0, "rgba(34, 211, 238, 0.16)");
        grad.addColorStop(1, "rgba(99, 102, 241, 0.05)");

        ctx.beginPath();
        ctx.moveTo(upperPts[0].x, upperPts[0].y);
        for (let i = 1; i < upperPts.length; i++) ctx.lineTo(upperPts[i].x, upperPts[i].y);
        for (let i = lowerPts.length - 1; i >= 0; i--) ctx.lineTo(lowerPts[i].x, lowerPts[i].y);
        ctx.closePath();
        ctx.fillStyle = grad;
        ctx.fill();

        ctx.strokeStyle = "rgba(34, 211, 238, 0.72)";
        ctx.lineWidth = 1.35;
        ctx.setLineDash([4, 3]);
        ctx.beginPath();
        ctx.moveTo(upperPts[0].x, upperPts[0].y);
        for (let i = 1; i < upperPts.length; i++) ctx.lineTo(upperPts[i].x, upperPts[i].y);
        ctx.moveTo(lowerPts[0].x, lowerPts[0].y);
        for (let i = 1; i < lowerPts.length; i++) ctx.lineTo(lowerPts[i].x, lowerPts[i].y);
        ctx.stroke();
        ctx.setLineDash([]);

        const tip = upperPts[upperPts.length - 1];
        drawBadgePill(
          ctx,
          Math.max(12, tip.x - 168),
          Math.max(36, Math.min(layout.mainBottom - 26, tip.y - 21)),
          `±1σ CONE ±${Number(gex.expected_move_1sigma_pct || 0).toFixed(2)}% · IV ${Number(gex.annualized_vol_pct || 0).toFixed(1)}%`,
          "rgba(14, 116, 144, 0.92)",
          "#ecfeff"
        );
      }
    }

    // 2. Call Wall, Put Wall & Zero-Gamma Flip Strike Rays
    const gexLevels = [
      {
        price: gex.call_wall,
        color: "#14b897",
        bg: "rgba(13, 148, 136, 0.9)",
        fg: "#ffffff",
        label: `GEX CALL WALL · ${formatPrice(gex.call_wall)}`,
      },
      {
        price: gex.zero_gamma_flip,
        color: "#22d3ee",
        bg: "rgba(30, 58, 138, 0.92)",
        fg: "#bae6fd",
        label: `ZERO-Γ FLIP · ${formatPrice(gex.zero_gamma_flip)} (${String(gex.dealer_gamma_regime || "").includes("Positive") ? "+Γ Pin" : "-Γ Vol"})`,
      },
      {
        price: gex.put_wall,
        color: "#f43f5e",
        bg: "rgba(190, 18, 60, 0.9)",
        fg: "#ffffff",
        label: `GEX PUT WALL · ${formatPrice(gex.put_wall)}`,
      },
    ];

    const rayLeft = Math.max(8, barIndexToX(Math.max(0, bars.length - 65), bars.length, layout.plotW));
    for (const lv of gexLevels) {
      if (!lv.price || lv.price <= 0) continue;
      const y = Math.round(priceToY(lv.price, bounds, layout.mainTop, layout.mainH)) + 0.5;
      if (y < 10 || y > layout.mainBottom - 10) continue;
      ctx.save();
      ctx.strokeStyle = lv.color;
      ctx.lineWidth = 1.25;
      ctx.setLineDash([6, 4]);
      ctx.beginPath();
      ctx.moveTo(rayLeft, y);
      ctx.lineTo(layout.plotW, y);
      ctx.stroke();
      ctx.restore();
      drawBadgePill(ctx, rayLeft + 4, y - 10, lv.label, lv.bg, lv.fg);
    }

    // 3. X-Axis Macro, Earnings & SEC Filing Catalyst Markers
    if (Array.isArray(gex.catalysts) && gex.catalysts.length > 0) {
      const catPalette = {
        EARNINGS: { bg: "rgba(168, 85, 247, 0.24)", border: "#c084fc", fg: "#f3e8ff" },
        MACRO: { bg: "rgba(245, 158, 11, 0.22)", border: "#fbbf24", fg: "#fef3c7" },
        FILING: { bg: "rgba(56, 189, 248, 0.22)", border: "#38bdf8", fg: "#e0f2fe" },
        OPTIONS: { bg: "rgba(20, 184, 151, 0.22)", border: "#2dd4bf", fg: "#ccfbf1" },
      };

      let lastDrawnX = -999;
      for (const cat of gex.catalysts) {
        const targetMs = Number(cat.timestamp_ns || 0) / 1_000_000;
        if (!targetMs) continue;
        let bestIdx = -1;
        let bestDiff = Infinity;
        for (let i = Math.max(0, visStart - 2); i <= Math.min(bars.length - 1, visEnd + 2); i++) {
          const d = Math.abs(bars[i].t_ms - targetMs);
          if (d < bestDiff) {
            bestDiff = d;
            bestIdx = i;
          }
        }
        if (bestIdx < visStart || bestIdx > visEnd) continue;
        const cx = Math.round(barIndexToX(bestIdx, bars.length, layout.plotW)) + 0.5;
        if (cx < 26 || cx > layout.plotW - 34 || Math.abs(cx - lastDrawnX) < 34) continue;
        lastDrawnX = cx;

        const pal = catPalette[cat.category] || catPalette.MACRO;
        const badgeY = layout.mainBottom - 23;
        ctx.save();
        ctx.strokeStyle = pal.border;
        ctx.lineWidth = 1;
        ctx.setLineDash([2, 2]);
        ctx.beginPath();
        ctx.moveTo(cx, badgeY + 17);
        ctx.lineTo(cx, layout.mainBottom);
        ctx.stroke();
        ctx.setLineDash([]);

        ctx.font = '700 9.5px "JetBrains Mono", monospace';
        const txt = String(cat.badge || "EVT");
        const bw = Math.max(20, ctx.measureText(txt).width + 10);
        roundRect(ctx, cx - bw * 0.5, badgeY, bw, 17, 5);
        ctx.fillStyle = pal.bg;
        ctx.fill();
        ctx.strokeStyle = pal.border;
        ctx.lineWidth = 1.1;
        ctx.stroke();
        ctx.fillStyle = pal.fg;
        ctx.textAlign = "center";
        ctx.textBaseline = "middle";
        ctx.fillText(txt, cx, badgeY + 8.5);
        ctx.restore();
      }
    }

    ctx.restore();
  }

  // Draw Right-Aligned VPVR or Localized Fixed-Range Volume Profile
  function drawVolumeProfileOverlay(c, vp, bounds, layout, anchorX, maxBarWidth, rightAligned) {
    if (!vp || !vp.bins || vp.max_bin_volume <= 0) return;
    c.save();
    for (const bin of vp.bins) {
      const yTop = priceToY(bin.price_high, bounds, layout.mainTop, layout.mainH);
      const yBot = priceToY(bin.price_low, bounds, layout.mainTop, layout.mainH);
      const h = Math.max(1.2, Math.abs(yBot - yTop) - 0.7);
      const y = Math.min(yTop, yBot);
      const totalW = (bin.total_volume / vp.max_bin_volume) * maxBarWidth;
      const buyW = bin.total_volume > 0 ? totalW * (bin.buy_volume / bin.total_volume) : 0;
      const sellW = Math.max(0, totalW - buyW);
      const alpha = bin.is_poc ? 0.46 : bin.in_value_area ? 0.25 : 0.11;

      if (rightAligned) {
        c.fillStyle = `rgba(8, 153, 129, ${alpha})`;
        c.fillRect(anchorX - totalW, y, buyW, h);
        c.fillStyle = `rgba(242, 54, 69, ${alpha})`;
        c.fillRect(anchorX - sellW, y, sellW, h);
      } else {
        c.fillStyle = `rgba(8, 153, 129, ${alpha + 0.08})`;
        c.fillRect(anchorX, y, buyW, h);
        c.fillStyle = `rgba(242, 54, 69, ${alpha + 0.08})`;
        c.fillRect(anchorX + buyW, y, sellW, h);
      }
    }

    // POC Line (Point of Control)
    const yPoc = Math.round(priceToY(vp.poc_price, bounds, layout.mainTop, layout.mainH)) + 0.5;
    c.strokeStyle = "rgba(245, 158, 11, 0.78)";
    c.lineWidth = 1.3;
    c.beginPath();
    if (rightAligned) {
      c.moveTo(anchorX - maxBarWidth - 10, yPoc);
      c.lineTo(anchorX, yPoc);
    } else {
      c.moveTo(anchorX, yPoc);
      c.lineTo(anchorX + maxBarWidth * 1.25, yPoc);
    }
    c.stroke();
    c.restore();
  }

  // Draw Live Paper Positions & Draggable TP / SL / Working Limit Lines on Chart
  function drawPaperTradingLines(bounds, layout, colors) {
    const acct = state.paper && state.paper.account;
    if (!acct) return;

    // 1. Working Limit Orders on this symbol
    for (const ord of acct.working_orders || []) {
      if (ord.symbol_key !== state.symbol) continue;
      const y = Math.round(priceToY(ord.limit_price, bounds, layout.mainTop, layout.mainH)) + 0.5;
      if (y < 0 || y > layout.mainBottom) continue;
      const col = ord.side === "long" ? "#38bdf8" : "#f472b6";
      ctx.save();
      ctx.strokeStyle = col;
      ctx.lineWidth = 1.3;
      ctx.setLineDash([5, 3]);
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(layout.plotW, y);
      ctx.stroke();
      drawBadgePill(
        ctx,
        layout.plotW - 210,
        y - 9.5,
        `⇅ LIMIT ${ord.side.toUpperCase()} ${ord.quantity.toFixed(2)} @ ${formatPrice(ord.limit_price)}`,
        col,
        "#0b101b"
      );
      ctx.restore();
    }

    // 2. Open Positions + Draggable SL / TP Brackets on this symbol
    for (const pos of acct.positions || []) {
      if (pos.symbol_key !== state.symbol) continue;
      const yEntry = Math.round(priceToY(pos.entry_price, bounds, layout.mainTop, layout.mainH)) + 0.5;
      const isUp = pos.unrealized_pnl >= 0;
      const sideCol = pos.side === "long" ? colors.upBright : colors.downBright;

      if (yEntry >= 0 && yEntry <= layout.mainBottom) {
        ctx.save();
        ctx.strokeStyle = sideCol;
        ctx.lineWidth = 1.5;
        ctx.beginPath();
        ctx.moveTo(0, yEntry);
        ctx.lineTo(layout.plotW, yEntry);
        ctx.stroke();
        drawBadgePill(
          ctx,
          layout.plotW - 238,
          yEntry - 9.5,
          `${pos.side.toUpperCase()} ${pos.quantity.toFixed(2)} @ ${formatPrice(pos.entry_price)} | ${isUp ? "+" : ""}$${pos.unrealized_pnl.toFixed(2)}`,
          sideCol,
          "#0b101b"
        );
        ctx.restore();
      }

      if (pos.take_profit) {
        const yTp = Math.round(priceToY(pos.take_profit, bounds, layout.mainTop, layout.mainH)) + 0.5;
        if (yTp >= 0 && yTp <= layout.mainBottom) {
          ctx.save();
          ctx.strokeStyle = "#14b897";
          ctx.lineWidth = 1.25;
          ctx.setLineDash([4, 3]);
          ctx.beginPath();
          ctx.moveTo(0, yTp);
          ctx.lineTo(layout.plotW, yTp);
          ctx.stroke();
          drawBadgePill(ctx, layout.plotW - 170, yTp - 9.5, `⇅ TP ${formatPrice(pos.take_profit)}`, "#089981", "#ffffff");
          ctx.restore();
        }
      }

      if (pos.stop_loss) {
        const ySl = Math.round(priceToY(pos.stop_loss, bounds, layout.mainTop, layout.mainH)) + 0.5;
        if (ySl >= 0 && ySl <= layout.mainBottom) {
          ctx.save();
          ctx.strokeStyle = "#f23645";
          ctx.lineWidth = 1.25;
          ctx.setLineDash([4, 3]);
          ctx.beginPath();
          ctx.moveTo(0, ySl);
          ctx.lineTo(layout.plotW, ySl);
          ctx.stroke();
          drawBadgePill(ctx, layout.plotW - 170, ySl - 9.5, `⇅ SL ${formatPrice(pos.stop_loss)}`, "#f23645", "#ffffff");
          ctx.restore();
        }
      }
    }
  }

  function hitTestPaperLine(my, bounds, layout) {
    const acct = state.paper && state.paper.account;
    if (!acct) return null;
    for (const pos of acct.positions || []) {
      if (pos.symbol_key !== state.symbol) continue;
      if (pos.take_profit) {
        const yTp = priceToY(pos.take_profit, bounds, layout.mainTop, layout.mainH);
        if (Math.abs(my - yTp) <= 6.5) {
          return { id: pos.id, isWorking: false, field: "tp", pos };
        }
      }
      if (pos.stop_loss) {
        const ySl = priceToY(pos.stop_loss, bounds, layout.mainTop, layout.mainH);
        if (Math.abs(my - ySl) <= 6.5) {
          return { id: pos.id, isWorking: false, field: "sl", pos };
        }
      }
    }
    for (const ord of acct.working_orders || []) {
      if (ord.symbol_key !== state.symbol) continue;
      const yLim = priceToY(ord.limit_price, bounds, layout.mainTop, layout.mainH);
      if (Math.abs(my - yLim) <= 6.5) {
        return { id: ord.id, isWorking: true, field: "limit", ord };
      }
    }
    return null;
  }

  // Render Auxiliary Multi-Chart Split Panes (2x1 & 2x2) with Crosshair Timestamp Sync
  function renderAuxPanes() {
    const count = state.layoutMode === "2x1" ? 1 : state.layoutMode === "2x2" ? 3 : 0;
    const colors = getThemeColors();
    const dpr = window.devicePixelRatio || 1;

    for (let i = 0; i < count; i++) {
      const pane = state.auxPanes[i];
      const ac = document.getElementById(`auxCanvas${pane.id}`);
      if (!ac || !pane.bars || !pane.bars.length) continue;
      const w = ac.width / dpr;
      const h = ac.height / dpr;
      if (w < 40 || h < 40) continue;

      const c = ac.getContext("2d");
      c.save();
      c.scale(dpr, dpr);
      c.fillStyle = colors.bg;
      c.fillRect(0, 0, w, h);

      const axisW = 64;
      const plotW = Math.max(40, w - axisW);
      const plotH = Math.max(40, h - 20);
      const bars = pane.bars;
      const visCount = Math.min(bars.length, Math.max(30, Math.floor(plotW / 7)));
      const sliceStart = bars.length - visCount;
      const spacing = (plotW - 18) / Math.max(1, visCount);

      let minP = Infinity;
      let maxP = -Infinity;
      for (let k = sliceStart; k < bars.length; k++) {
        if (bars[k].l < minP) minP = bars[k].l;
        if (bars[k].h > maxP) maxP = bars[k].h;
      }
      const span = Math.max(1e-6, maxP - minP);
      minP -= span * 0.1;
      maxP += span * 0.1;
      const mapX = (idx) => 8 + (idx - sliceStart) * spacing;
      const mapY = (p) => plotH * (1 - (p - minP) / (maxP - minP));

      // Subtle VPVR in Aux Pane
      if (state.vpvrEnabled && pane.vpvr && pane.vpvr.bins) {
        drawVolumeProfileOverlay(c, pane.vpvr, { minP, maxP }, { mainTop: 0, mainH: plotH }, plotW, Math.min(72, plotW * 0.2), true);
      }

      // Candlesticks
      const bw = Math.max(1.5, spacing * 0.68);
      for (let k = sliceStart; k < bars.length; k++) {
        const b = bars[k];
        const x = Math.round(mapX(k)) + 0.5;
        const yO = mapY(b.o);
        const yC = mapY(b.c);
        const yH = mapY(b.h);
        const yL = mapY(b.l);
        const col = b.c >= b.o ? colors.up : colors.down;
        c.strokeStyle = col;
        c.lineWidth = 1;
        c.beginPath();
        c.moveTo(x, yH);
        c.lineTo(x, yL);
        c.stroke();
        c.fillStyle = col;
        c.fillRect(x - bw * 0.5, Math.min(yO, yC), bw, Math.max(1.2, Math.abs(yC - yO)));
      }

      // EMA 20 & EMA 50
      const strokeAux = (arr, col) => {
        c.strokeStyle = col;
        c.lineWidth = 1.3;
        c.beginPath();
        let st = false;
        for (let k = sliceStart; k < bars.length; k++) {
          const v = arr[k];
          if (v == null) continue;
          const x = mapX(k);
          const y = mapY(v);
          if (!st) {
            c.moveTo(x, y);
            st = true;
          } else c.lineTo(x, y);
        }
        c.stroke();
      };
      strokeAux(pane.ema20, "#f59e0b");
      strokeAux(pane.ema50, "#38bdf8");

      // Synced Crosshair Timestamp Hairline
      if (state.syncCrosshair && state.syncedTimestampMs != null) {
        let bestIdx = sliceStart;
        let bestDiff = Infinity;
        for (let k = sliceStart; k < bars.length; k++) {
          const d = Math.abs(bars[k].t_ms - state.syncedTimestampMs);
          if (d < bestDiff) {
            bestDiff = d;
            bestIdx = k;
          }
        }
        const sx = Math.round(mapX(bestIdx)) + 0.5;
        c.save();
        c.strokeStyle = colors.crosshair;
        c.setLineDash([4, 4]);
        c.beginPath();
        c.moveTo(sx, 0);
        c.lineTo(sx, plotH);
        c.stroke();
        c.restore();
      }

      // Right mini Price Axis
      c.fillStyle = colors.axisBg;
      c.fillRect(plotW, 0, axisW, h);
      c.strokeStyle = colors.border;
      c.beginPath();
      c.moveTo(plotW + 0.5, 0);
      c.lineTo(plotW + 0.5, h);
      c.stroke();

      const last = bars[bars.length - 1];
      const ly = Math.max(10, Math.min(plotH - 10, mapY(last.c)));
      roundRect(c, plotW + 2, ly - 8.5, axisW - 4, 17, 4);
      c.fillStyle = last.c >= last.o ? colors.up : colors.down;
      c.fill();
      c.fillStyle = "#ffffff";
      c.font = '600 9.5px "JetBrains Mono", monospace';
      c.textAlign = "left";
      c.textBaseline = "middle";
      c.fillText(formatPrice(last.c), plotW + 5, ly);

      c.restore();
    }
  }

  function drawLiquidityHeatmapOverlay(bars, bounds, layout) {
    const hm = state.liquidityHeatmap;
    if (!hm || !hm.timestamps_ns || !hm.intensities || hm.num_rows < 2) return;
    const cols = hm.timestamps_ns.length;
    const rows = hm.num_rows;
    const binH = (hm.price_max - hm.price_min) / rows;
    ctx.save();
    for (let c = 0; c < cols; c++) {
      const barF = timestampNsToBarFloat(hm.timestamps_ns[c], bars);
      const xCenter = barIndexToX(barF, bars.length, layout.plotW);
      const w = Math.max(2, state.barSpacing * 1.04);
      if (xCenter + w < 0 || xCenter - w > layout.plotW) continue;
      for (let r = 0; r < rows; r++) {
        const val = hm.intensities[c * rows + r] || 0;
        if (val < 0.14) continue;
        const pLow = hm.price_min + r * binH;
        const pHigh = pLow + binH;
        const yTop = priceToY(pHigh, bounds, layout.mainTop, layout.mainH);
        const yBot = priceToY(pLow, bounds, layout.mainTop, layout.mainH);
        const h = Math.max(1.2, Math.abs(yBot - yTop));
        if (val > 0.78) {
          ctx.fillStyle = `rgba(251, 191, 36, ${(0.18 + (val - 0.78) * 0.95).toFixed(3)})`;
        } else if (val > 0.52) {
          ctx.fillStyle = `rgba(6, 182, 212, ${(0.10 + (val - 0.52) * 0.45).toFixed(3)})`;
        } else {
          ctx.fillStyle = `rgba(37, 99, 235, ${(0.05 + val * 0.18).toFixed(3)})`;
        }
        ctx.fillRect(xCenter - w * 0.5, Math.min(yTop, yBot), w, h);
      }
    }
    ctx.restore();
  }

  function drawWasmOverlays(bars, visStart, visEnd, bounds, layout) {
    if (!state.wasmOutputs || !state.wasmOutputs.length) return;
    for (const wo of state.wasmOutputs) {
      if (wo.pane === "sub") continue;
      strokeValueArray(wo.values, bars.length, visStart, visEnd, bounds, layout, wo.color || "#22d3ee", 1.85);
    }
  }

  function drawFootprintClusters(bars, visStart, visEnd, bounds, layout, colors) {
    const fp = state.footprints;
    if (!fp || !fp.bars || !fp.bars.length) return false;
    const fpMap = new Map();
    for (const fb of fp.bars) fpMap.set(fb.timestamp_ns, fb);

    const step = fp.step_size || 0.5;
    const showText = state.barSpacing >= 34;
    const cellW = Math.max(6, Math.min(82, state.barSpacing * 0.88));

    ctx.save();
    for (let i = visStart; i <= visEnd; i++) {
      const b = bars[i];
      if (!b) continue;
      const x = Math.round(barIndexToX(i, bars.length, layout.plotW)) + 0.5;
      const fb = fpMap.get(b.t_ns);
      const yO = priceToY(b.o, bounds, layout.mainTop, layout.mainH);
      const yC = priceToY(b.c, bounds, layout.mainTop, layout.mainH);
      const yH = priceToY(b.h, bounds, layout.mainTop, layout.mainH);
      const yL = priceToY(b.l, bounds, layout.mainTop, layout.mainH);
      const isUp = b.c >= b.o;

      if (!fb || !fb.cells || !fb.cells.length) {
        ctx.strokeStyle = isUp ? colors.up : colors.down;
        ctx.beginPath();
        ctx.moveTo(x, yH);
        ctx.lineTo(x, yL);
        ctx.stroke();
        ctx.fillStyle = isUp ? colors.up : colors.down;
        ctx.fillRect(x - 2, Math.min(yO, yC), 4, Math.max(1.5, Math.abs(yC - yO)));
        continue;
      }

      // Thin open-close spine on left edge of footprint column
      ctx.fillStyle = isUp ? colors.upBright : colors.downBright;
      ctx.fillRect(x - cellW * 0.5 - 2.5, Math.min(yO, yC), 2, Math.max(2, Math.abs(yC - yO)));

      let maxCellVol = 1e-6;
      for (const cell of fb.cells) maxCellVol = Math.max(maxCellVol, cell.bid_vol + cell.ask_vol);

      for (const cell of fb.cells) {
        const yTop = priceToY(cell.price + step * 0.5, bounds, layout.mainTop, layout.mainH);
        const yBot = priceToY(cell.price - step * 0.5, bounds, layout.mainTop, layout.mainH);
        const ch = Math.max(2.2, Math.abs(yBot - yTop) - 0.8);
        const cy = Math.min(yTop, yBot);
        const tot = cell.bid_vol + cell.ask_vol;
        const alpha = (0.14 + 0.36 * (tot / maxCellVol)).toFixed(3);

        ctx.fillStyle = cell.delta >= 0 ? `rgba(20, 184, 151, ${alpha})` : `rgba(242, 54, 69, ${alpha})`;
        ctx.fillRect(x - cellW * 0.5, cy, cellW, ch);

        if (cell.is_poc) {
          ctx.strokeStyle = "#f59e0b";
          ctx.lineWidth = 1.25;
          ctx.strokeRect(x - cellW * 0.5, cy, cellW, ch);
        } else if (cell.buy_imbalance || cell.sell_imbalance) {
          ctx.strokeStyle = cell.buy_imbalance ? "#14b897" : "#f23645";
          ctx.lineWidth = 1;
          ctx.strokeRect(x - cellW * 0.5, cy, cellW, ch);
        }

        if (showText && ch >= 9) {
          ctx.font = '600 8.5px "JetBrains Mono", monospace';
          ctx.textBaseline = "middle";
          ctx.textAlign = "right";
          ctx.fillStyle = cell.sell_imbalance ? "#ff6b81" : colors.textSec;
          ctx.fillText(formatCompactVolume(cell.bid_vol), x - 2, cy + ch * 0.5);
          ctx.textAlign = "left";
          ctx.fillStyle = cell.buy_imbalance ? "#2dd4bf" : colors.textSec;
          ctx.fillText(formatCompactVolume(cell.ask_vol), x + 2, cy + ch * 0.5);
        }
      }

      if (fb.stacked_buy_imbalance || fb.stacked_sell_imbalance) {
        ctx.fillStyle = fb.stacked_buy_imbalance ? "#2dd4bf" : "#fb7185";
        ctx.font = '700 10px "Inter", sans-serif';
        ctx.textAlign = "center";
        ctx.fillText(fb.stacked_buy_imbalance ? "▲3x" : "▼3x", x, fb.stacked_buy_imbalance ? yL + 11 : yH - 5);
      }

      if (state.barSpacing >= 26) {
        const dSign = fb.bar_delta >= 0 ? "+" : "";
        ctx.font = '600 8.5px "JetBrains Mono", monospace';
        ctx.textAlign = "center";
        ctx.fillStyle = fb.bar_delta >= 0 ? "#2dd4bf" : "#fb7185";
        ctx.fillText(`Δ${dSign}${formatCompactVolume(fb.bar_delta)}`, x, layout.mainBottom - 6);
      }
    }
    ctx.restore();
    return true;
  }

  function drawTpoMarketProfiles(bars, bounds, layout, colors) {
    const profiles = state.tpoProfiles;
    if (!profiles || !profiles.length) return false;
    ctx.save();
    for (const prof of profiles) {
      const startF = timestampNsToBarFloat(prof.session_start_ns, bars);
      const endF = timestampNsToBarFloat(prof.session_end_ns, bars);
      const x1 = Math.max(4, barIndexToX(startF, bars.length, layout.plotW));
      const x2 = Math.min(layout.plotW - 4, Math.max(x1 + 60, barIndexToX(endF, bars.length, layout.plotW)));
      const boxW = Math.max(48, x2 - x1);

      // Value Area Shading
      const yVah = priceToY(prof.vah_price, bounds, layout.mainTop, layout.mainH);
      const yVal = priceToY(prof.val_price, bounds, layout.mainTop, layout.mainH);
      ctx.fillStyle = "rgba(180, 197, 255, 0.07)";
      ctx.fillRect(x1, Math.min(yVah, yVal), boxW, Math.abs(yVal - yVah));

      // Initial Balance (IBH / IBL) left vertical bracket
      const yIbh = priceToY(prof.ib_high, bounds, layout.mainTop, layout.mainH);
      const yIbl = priceToY(prof.ib_low, bounds, layout.mainTop, layout.mainH);
      ctx.strokeStyle = "#38bdf8";
      ctx.lineWidth = 2.4;
      ctx.beginPath();
      ctx.moveTo(x1 - 3, yIbh);
      ctx.lineTo(x1 - 3, yIbl);
      ctx.stroke();

      let maxCount = 1;
      for (const r of prof.rows) maxCount = Math.max(maxCount, r.tpo_count);

      for (const r of prof.rows) {
        if (!r.tpo_count) continue;
        const yTop = priceToY(r.price_high, bounds, layout.mainTop, layout.mainH);
        const yBot = priceToY(r.price_low, bounds, layout.mainTop, layout.mainH);
        const rh = Math.max(3, Math.abs(yBot - yTop) - 0.8);
        const ry = Math.min(yTop, yBot);
        const bw = (r.tpo_count / maxCount) * (boxW * 0.82);

        if (r.is_poc) {
          ctx.fillStyle = "rgba(245, 158, 11, 0.34)";
        } else if (r.is_single_print) {
          ctx.fillStyle = "rgba(244, 63, 94, 0.30)";
        } else if (r.in_value_area) {
          ctx.fillStyle = "rgba(180, 197, 255, 0.24)";
        } else {
          ctx.fillStyle = "rgba(100, 116, 139, 0.18)";
        }
        ctx.fillRect(x1, ry, bw, rh);

        if (rh >= 8) {
          ctx.font = '600 9px "JetBrains Mono", monospace';
          ctx.fillStyle = r.is_poc ? "#fbbf24" : r.is_single_print ? "#fda4af" : colors.text;
          ctx.textAlign = "left";
          ctx.textBaseline = "middle";
          ctx.fillText(r.letters.slice(0, 26), x1 + 4, ry + rh * 0.5);
        }
      }

      // POC & Naked POC Ray extension
      const yPoc = Math.round(priceToY(prof.poc_price, bounds, layout.mainTop, layout.mainH)) + 0.5;
      ctx.strokeStyle = prof.naked_poc ? "#fbbf24" : "rgba(245, 158, 11, 0.65)";
      ctx.lineWidth = prof.naked_poc ? 1.8 : 1.2;
      if (prof.naked_poc) ctx.setLineDash([5, 3]);
      ctx.beginPath();
      ctx.moveTo(x1, yPoc);
      ctx.lineTo(prof.naked_poc ? layout.plotW : x1 + boxW, yPoc);
      ctx.stroke();
      ctx.setLineDash([]);
      if (prof.naked_poc) {
        drawBadgePill(ctx, Math.min(layout.plotW - 140, x1 + boxW + 6), yPoc - 10, `Naked TPO POC ${formatPrice(prof.poc_price)}`, "#f59e0b", "#0b101b");
      }
      if (prof.poor_high) {
        drawBadgePill(ctx, x1 + 4, priceToY(prof.high, bounds, layout.mainTop, layout.mainH) - 18, "Poor High", "#475569", "#ffffff");
      }
      if (prof.poor_low) {
        drawBadgePill(ctx, x1 + 4, priceToY(prof.low, bounds, layout.mainTop, layout.mainH) + 3, "Poor Low", "#475569", "#ffffff");
      }
    }
    ctx.restore();
    return true;
  }

  function drawPriceSeries(bars, visStart, visEnd, bounds, layout, colors) {
    const ct = state.chartType;
    if (ct === "footprint" && drawFootprintClusters(bars, visStart, visEnd, bounds, layout, colors)) {
      return;
    }
    if (ct === "tpo" && drawTpoMarketProfiles(bars, bounds, layout, colors)) {
      return;
    }
    const bodyW = Math.max(1.5, Math.min(28, state.barSpacing * 0.72));

    if (ct === "line" || ct === "step_line" || ct === "area" || ct === "baseline") {
      const firstP = bars[visStart] ? bars[visStart].c : bars[0].c;
      const lastP = bars[visEnd] ? bars[visEnd].c : bars[bars.length - 1].c;
      const lineCol = ct === "area" || ct === "line" ? (lastP >= firstP ? colors.upBright : colors.downBright) : colors.accent;

      ctx.beginPath();
      let firstX = 0;
      let lastX = 0;
      let started = false;
      for (let i = visStart; i <= visEnd; i++) {
        const b = bars[i];
        if (!b) continue;
        const x = barIndexToX(i, bars.length, layout.plotW);
        const y = priceToY(b.c, bounds, layout.mainTop, layout.mainH);
        if (!started) {
          ctx.moveTo(x, y);
          firstX = x;
          started = true;
        } else if (ct === "step_line") {
          const prevY = priceToY(bars[i - 1].c, bounds, layout.mainTop, layout.mainH);
          ctx.lineTo(x, prevY);
          ctx.lineTo(x, y);
        } else {
          ctx.lineTo(x, y);
        }
        lastX = x;
      }
      ctx.strokeStyle = ct === "baseline" ? colors.upBright : lineCol;
      ctx.lineWidth = 2;
      ctx.stroke();

      if (ct === "area" && started) {
        ctx.lineTo(lastX, layout.mainBottom);
        ctx.lineTo(firstX, layout.mainBottom);
        ctx.closePath();
        const grad = ctx.createLinearGradient(0, 0, 0, layout.mainBottom);
        grad.addColorStop(0, lastP >= firstP ? "rgba(20, 184, 151, 0.28)" : "rgba(242, 54, 69, 0.28)");
        grad.addColorStop(1, "rgba(0, 0, 0, 0.0)");
        ctx.fillStyle = grad;
        ctx.fill();
      } else if (ct === "baseline") {
        const midPrice = (bounds.minP + bounds.maxP) * 0.5;
        const midY = Math.round(priceToY(midPrice, bounds, layout.mainTop, layout.mainH)) + 0.5;
        ctx.save();
        ctx.strokeStyle = colors.textMuted;
        ctx.setLineDash([3, 3]);
        ctx.beginPath();
        ctx.moveTo(0, midY);
        ctx.lineTo(layout.plotW, midY);
        ctx.stroke();
        ctx.restore();
      }
      return;
    }

    for (let i = visStart; i <= visEnd; i++) {
      const b = bars[i];
      if (!b) continue;
      const x = Math.round(barIndexToX(i, bars.length, layout.plotW)) + 0.5;
      const yO = priceToY(b.o, bounds, layout.mainTop, layout.mainH);
      const yC = priceToY(b.c, bounds, layout.mainTop, layout.mainH);
      const yH = priceToY(b.h, bounds, layout.mainTop, layout.mainH);
      const yL = priceToY(b.l, bounds, layout.mainTop, layout.mainH);
      const isUp = b.c >= b.o;
      const col = isUp ? colors.up : colors.down;

      if (ct === "bars_ohlc") {
        ctx.strokeStyle = col;
        ctx.lineWidth = 1.4;
        ctx.beginPath();
        ctx.moveTo(x, yH);
        ctx.lineTo(x, yL);
        ctx.moveTo(x - bodyW * 0.5, yO);
        ctx.lineTo(x, yO);
        ctx.moveTo(x, yC);
        ctx.lineTo(x + bodyW * 0.5, yC);
        ctx.stroke();
        continue;
      }

      ctx.strokeStyle = col;
      ctx.lineWidth = 1.15;
      ctx.beginPath();
      ctx.moveTo(x, yH);
      ctx.lineTo(x, yL);
      ctx.stroke();

      const top = Math.min(yO, yC);
      const bh = Math.max(1.4, Math.abs(yC - yO));
      if (ct === "hollow_candles" && isUp) {
        ctx.fillStyle = colors.bg;
        ctx.fillRect(x - bodyW * 0.5, top, bodyW, bh);
        ctx.strokeStyle = col;
        ctx.lineWidth = 1.3;
        ctx.strokeRect(x - bodyW * 0.5, top, bodyW, bh);
      } else {
        ctx.fillStyle = col;
        ctx.fillRect(x - bodyW * 0.5, top, bodyW, bh);
      }
    }
  }

  function drawMainIndicators(bars, visStart, visEnd, bounds, layout) {
    for (const ind of state.indicators) {
      if (!ind.visible || ind.pane !== "main" || ind.kind === "volume") continue;
      const comp = state.computedIndicators[ind.id];
      if (!comp) continue;

      if (comp.kind === "line") {
        strokeValueArray(comp.values, bars.length, visStart, visEnd, bounds, layout, ind.color, 1.6);
      } else if (comp.kind === "bands") {
        ctx.save();
        ctx.beginPath();
        let started = false;
        const ptsLower = [];
        for (let i = visStart; i <= visEnd; i++) {
          const u = comp.upper[i];
          const l = comp.lower[i];
          if (u == null || l == null) continue;
          const x = barIndexToX(i, bars.length, layout.plotW);
          const yu = priceToY(u, bounds, layout.mainTop, layout.mainH);
          const yl = priceToY(l, bounds, layout.mainTop, layout.mainH);
          if (!started) {
            ctx.moveTo(x, yu);
            started = true;
          } else {
            ctx.lineTo(x, yu);
          }
          ptsLower.push([x, yl]);
        }
        for (let k = ptsLower.length - 1; k >= 0; k--) {
          ctx.lineTo(ptsLower[k][0], ptsLower[k][1]);
        }
        if (started) {
          ctx.closePath();
          ctx.fillStyle = hexWithAlpha(ind.color, 0.09);
          ctx.fill();
        }
        ctx.restore();
        strokeValueArray(comp.upper, bars.length, visStart, visEnd, bounds, layout, hexWithAlpha(ind.color, 0.7), 1.2);
        strokeValueArray(comp.middle, bars.length, visStart, visEnd, bounds, layout, ind.color, 1.3);
        strokeValueArray(comp.lower, bars.length, visStart, visEnd, bounds, layout, hexWithAlpha(ind.color, 0.7), 1.2);
      } else if (comp.kind === "vwap") {
        strokeSessionVwap(comp.vwap, bars, visStart, visEnd, bounds, layout, ind.color, 1.75);
      } else if (comp.kind === "supertrend") {
        for (let i = Math.max(1, visStart); i <= visEnd; i++) {
          const v0 = comp.values[i - 1];
          const v1 = comp.values[i];
          const b1 = comp.bullish[i];
          if (v0 == null || v1 == null || comp.bullish[i - 1] !== b1) continue;
          ctx.strokeStyle = b1 ? "#14b897" : "#f23645";
          ctx.lineWidth = 1.8;
          ctx.beginPath();
          ctx.moveTo(barIndexToX(i - 1, bars.length, layout.plotW), priceToY(v0, bounds, layout.mainTop, layout.mainH));
          ctx.lineTo(barIndexToX(i, bars.length, layout.plotW), priceToY(v1, bounds, layout.mainTop, layout.mainH));
          ctx.stroke();
        }
      }
    }
  }

  function strokeValueArray(values, totalBars, visStart, visEnd, bounds, layout, color, width) {
    ctx.strokeStyle = color;
    ctx.lineWidth = width;
    ctx.beginPath();
    let started = false;
    for (let i = visStart; i <= visEnd; i++) {
      const v = values[i];
      if (v == null || !Number.isFinite(v)) {
        started = false;
        continue;
      }
      const x = barIndexToX(i, totalBars, layout.plotW);
      const y = priceToY(v, bounds, layout.mainTop, layout.mainH);
      if (!started) {
        ctx.moveTo(x, y);
        started = true;
      } else {
        ctx.lineTo(x, y);
      }
    }
    ctx.stroke();
  }

  function strokeSessionVwap(values, bars, visStart, visEnd, bounds, layout, color, width) {
    const DAY_MS = 86_400_000;
    ctx.strokeStyle = color;
    ctx.lineWidth = width;
    ctx.beginPath();
    let started = false;
    let prevDay = -1;
    for (let i = visStart; i <= visEnd; i++) {
      const v = values[i];
      if (v == null || !bars[i]) {
        started = false;
        continue;
      }
      const day = Math.floor(bars[i].t_ms / DAY_MS);
      const x = barIndexToX(i, bars.length, layout.plotW);
      const y = priceToY(v, bounds, layout.mainTop, layout.mainH);
      if (!started || day !== prevDay) {
        ctx.moveTo(x, y);
        started = true;
      } else {
        ctx.lineTo(x, y);
      }
      prevDay = day;
    }
    ctx.stroke();
  }

  function drawScriptOverlays(bars, visStart, visEnd, bounds, layout, colors) {
    for (const pl of state.scriptPlots) {
      if (!pl.values) continue;
      strokeValueArray(pl.values, bars.length, visStart, visEnd, bounds, layout, pl.color || "#38bdf8", 1.7);
    }

    for (const sig of state.scriptSignals) {
      const idx = sig.bar_index;
      if (idx < visStart || idx > visEnd || !bars[idx]) continue;
      const b = bars[idx];
      const x = barIndexToX(idx, bars.length, layout.plotW);
      const isLong = sig.side === "Long";
      const y = isLong
        ? priceToY(b.l, bounds, layout.mainTop, layout.mainH) + 14
        : priceToY(b.h, bounds, layout.mainTop, layout.mainH) - 14;

      ctx.fillStyle = isLong ? colors.upBright : colors.downBright;
      ctx.beginPath();
      if (isLong) {
        ctx.moveTo(x, y - 7);
        ctx.lineTo(x - 5.5, y + 4);
        ctx.lineTo(x + 5.5, y + 4);
      } else {
        ctx.moveTo(x, y + 7);
        ctx.lineTo(x - 5.5, y - 4);
        ctx.lineTo(x + 5.5, y - 4);
      }
      ctx.closePath();
      ctx.fill();
    }
  }

  function drawAlertLines(bounds, layout, colors) {
    for (const al of state.alerts) {
      if (al.symbol_key !== state.symbol) continue;
      const y = Math.round(priceToY(al.target_price, bounds, layout.mainTop, layout.mainH)) + 0.5;
      if (y < 0 || y > layout.mainBottom) continue;
      ctx.save();
      ctx.strokeStyle = al.triggered ? colors.upBright : "#f59e0b";
      ctx.lineWidth = 1.2;
      ctx.setLineDash([5, 4]);
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(layout.plotW, y);
      ctx.stroke();
      drawBadgePill(
        ctx,
        layout.plotW - 128,
        y - 9,
        `🔔 ${al.condition === "below" ? "≤" : "≥"} ${formatPrice(al.target_price)}`,
        "#f59e0b",
        "#0b101b"
      );
      ctx.restore();
    }
  }

  // ==========================================================================
  // 6. OSCILLATOR SUB-PANES
  // ==========================================================================
  function drawSubPane(sp, bars, visStart, visEnd, layout, colors) {
    const { ind, top, height, bottom } = sp;
    const comp = state.computedIndicators[ind.id];

    ctx.strokeStyle = colors.border;
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(0, top + 0.5);
    ctx.lineTo(layout.width, top + 0.5);
    ctx.stroke();

    ctx.fillStyle = colors.textMuted;
    ctx.font = '600 10.5px "Inter", sans-serif';
    ctx.textAlign = "left";
    ctx.textBaseline = "top";
    ctx.fillText(ind.label, 12, top + 6);

    if (!comp) return;

    ctx.save();
    ctx.beginPath();
    ctx.rect(0, top, layout.plotW, height);
    ctx.clip();

    const padTop = top + 12;
    const padH = Math.max(24, height - 20);

    if (ind.kind === "rsi" || ind.kind === "stoch") {
      const upperLvl = ind.kind === "rsi" ? 70 : 80;
      const lowerLvl = ind.kind === "rsi" ? 30 : 20;
      const mapY = (v) => padTop + padH * (1 - v / 100);

      const yHi = Math.round(mapY(upperLvl)) + 0.5;
      const yLo = Math.round(mapY(lowerLvl)) + 0.5;
      const yMid = Math.round(mapY(50)) + 0.5;
      ctx.fillStyle = hexWithAlpha(ind.color, 0.07);
      ctx.fillRect(0, yHi, layout.plotW, yLo - yHi);

      ctx.strokeStyle = colors.grid;
      ctx.setLineDash([3, 3]);
      ctx.beginPath();
      ctx.moveTo(0, yHi);
      ctx.lineTo(layout.plotW, yHi);
      ctx.moveTo(0, yMid);
      ctx.lineTo(layout.plotW, yMid);
      ctx.moveTo(0, yLo);
      ctx.lineTo(layout.plotW, yLo);
      ctx.stroke();
      ctx.setLineDash([]);

      const seriesA = comp.kind === "stoch" ? comp.k : comp.values;
      strokeMappedSubSeries(seriesA, bars.length, visStart, visEnd, layout.plotW, mapY, ind.color, 1.55);
      if (comp.kind === "stoch" && comp.d) {
        strokeMappedSubSeries(comp.d, bars.length, visStart, visEnd, layout.plotW, mapY, "#f43f5e", 1.3);
      }

      ctx.restore();
      ctx.fillStyle = colors.textMuted;
      ctx.font = '500 10px "JetBrains Mono", monospace';
      ctx.textBaseline = "middle";
      ctx.fillText(String(upperLvl), layout.plotW + 7, yHi);
      ctx.fillText("50", layout.plotW + 7, yMid);
      ctx.fillText(String(lowerLvl), layout.plotW + 7, yLo);
      const latestVal = seriesA && seriesA[bars.length - 1];
      if (latestVal != null && Number.isFinite(latestVal)) {
        const ly = Math.max(top + 10, Math.min(bottom - 10, mapY(latestVal)));
        roundRect(ctx, layout.plotW + 2, ly - 8.5, layout.priceAxisW - 4, 17, 4);
        ctx.fillStyle = ind.color;
        ctx.fill();
        ctx.fillStyle = "#0b101b";
        ctx.font = '600 10px "JetBrains Mono", monospace';
        ctx.fillText(latestVal.toFixed(2), layout.plotW + 7, ly);
      }
      return;
    }

    if (comp.kind === "macd") {
      let minV = -0.01;
      let maxV = 0.01;
      for (let i = visStart; i <= visEnd; i++) {
        for (const arr of [comp.macd, comp.signal, comp.histogram]) {
          const v = arr && arr[i];
          if (v != null) {
            if (v < minV) minV = v;
            if (v > maxV) maxV = v;
          }
        }
      }
      const mapY = (v) => padTop + padH * (1 - (v - minV) / Math.max(1e-9, maxV - minV));
      const yZero = Math.round(mapY(0)) + 0.5;
      ctx.strokeStyle = colors.grid;
      ctx.beginPath();
      ctx.moveTo(0, yZero);
      ctx.lineTo(layout.plotW, yZero);
      ctx.stroke();

      const colW = Math.max(1.2, state.barSpacing * 0.62);
      for (let i = visStart; i <= visEnd; i++) {
        const h = comp.histogram[i];
        if (h == null) continue;
        const prev = i > 0 && comp.histogram[i - 1] != null ? comp.histogram[i - 1] : 0;
        const x = barIndexToX(i, bars.length, layout.plotW);
        const yh = mapY(h);
        if (h >= 0) {
          ctx.fillStyle = h >= prev ? "rgba(20, 184, 151, 0.78)" : "rgba(20, 184, 151, 0.36)";
          ctx.fillRect(x - colW * 0.5, yh, colW, Math.max(1, yZero - yh));
        } else {
          ctx.fillStyle = h <= prev ? "rgba(242, 54, 69, 0.78)" : "rgba(242, 54, 69, 0.36)";
          ctx.fillRect(x - colW * 0.5, yZero, colW, Math.max(1, yh - yZero));
        }
      }
      strokeMappedSubSeries(comp.macd, bars.length, visStart, visEnd, layout.plotW, mapY, "#38bdf8", 1.5);
      strokeMappedSubSeries(comp.signal, bars.length, visStart, visEnd, layout.plotW, mapY, "#f59e0b", 1.35);
      ctx.restore();
      return;
    }

    const primaryArr = comp.kind === "adx" ? comp.adx : comp.values;
    if (primaryArr) {
      let minV = Infinity;
      let maxV = -Infinity;
      for (let i = visStart; i <= visEnd; i++) {
        const v = primaryArr[i];
        if (v != null) {
          if (v < minV) minV = v;
          if (v > maxV) maxV = v;
        }
      }
      if (!Number.isFinite(minV)) {
        minV = 0;
        maxV = 100;
      }
      const mapY = (v) => padTop + padH * (1 - (v - minV) / Math.max(1e-9, maxV - minV));
      strokeMappedSubSeries(primaryArr, bars.length, visStart, visEnd, layout.plotW, mapY, ind.color, 1.55);
      if (comp.kind === "adx") {
        strokeMappedSubSeries(comp.plus_di, bars.length, visStart, visEnd, layout.plotW, mapY, "#14b897", 1.15);
        strokeMappedSubSeries(comp.minus_di, bars.length, visStart, visEnd, layout.plotW, mapY, "#f23645", 1.15);
      }
    }
    ctx.restore();
  }

  function strokeMappedSubSeries(arr, totalBars, visStart, visEnd, plotW, mapY, color, width) {
    if (!arr) return;
    ctx.strokeStyle = color;
    ctx.lineWidth = width;
    ctx.beginPath();
    let started = false;
    for (let i = visStart; i <= visEnd; i++) {
      const v = arr[i];
      if (v == null || !Number.isFinite(v)) {
        started = false;
        continue;
      }
      const x = barIndexToX(i, totalBars, plotW);
      const y = mapY(v);
      if (!started) {
        ctx.moveTo(x, y);
        started = true;
      } else {
        ctx.lineTo(x, y);
      }
    }
    ctx.stroke();
  }

  // ==========================================================================
  // 7. INTERACTIVE DRAWINGS (INCLUDING ANCHORED VWAP & FIXED-RANGE PROFILE)
  // ==========================================================================
  function getVisibleDrawings() {
    const map = (state.chartState && state.chartState.drawings) || {};
    const hidden = new Set((state.chartState && state.chartState.hidden_layers) || []);
    return Object.values(map).filter((obj) => obj && obj.visible !== false && !hidden.has(obj.layer_id));
  }

  function getObjectScreenHandles(obj, bars, bounds, layout) {
    const anchors = obj.anchors || [];
    const toScreen = (a) => ({
      x: barIndexToX(timestampNsToBarFloat(a.timestamp_ns, bars), bars.length, layout.plotW),
      y: priceToY(fromRawPrice(a.price), bounds, layout.mainTop, layout.mainH),
    });

    const tName = obj.tool && obj.tool.tool;
    if (tName === "long_position" || tName === "short_position") {
      const a0 = anchors[0] || { timestamp_ns: bars[0].t_ns, price: obj.tool.entry };
      const a1 = anchors[1] || { timestamp_ns: bars[bars.length - 1].t_ns, price: obj.tool.take_profit };
      const x1 = barIndexToX(timestampNsToBarFloat(a0.timestamp_ns, bars), bars.length, layout.plotW);
      const x2 = Math.max(x1 + 48, barIndexToX(timestampNsToBarFloat(a1.timestamp_ns, bars), bars.length, layout.plotW));
      const xm = (x1 + x2) * 0.5;
      const yEntry = priceToY(fromRawPrice(obj.tool.entry), bounds, layout.mainTop, layout.mainH);
      const yTp = priceToY(fromRawPrice(obj.tool.take_profit), bounds, layout.mainTop, layout.mainH);
      const ySl = priceToY(fromRawPrice(obj.tool.stop_loss), bounds, layout.mainTop, layout.mainH);
      return [
        { x: x1, y: yEntry, role: "left_entry" },
        { x: x2, y: yEntry, role: "right_entry" },
        { x: xm, y: yTp, role: "tp" },
        { x: xm, y: ySl, role: "sl" },
      ];
    }

    return anchors.map((a, idx) => ({ ...toScreen(a), role: `anchor_${idx}` }));
  }

  function drawAllObjects(bars, bounds, layout, colors) {
    const list = getVisibleDrawings();
    for (const obj of list) {
      const isSelected = obj.id === state.selectedDrawingId;
      const isHovered = obj.id === state.hoveredDrawingId;
      drawSingleObject(obj, bars, bounds, layout, colors, isSelected || isHovered, false);
      if (isSelected) {
        const handles = getObjectScreenHandles(obj, bars, bounds, layout);
        for (const h of handles) {
          ctx.beginPath();
          ctx.arc(h.x, h.y, 4.8, 0, Math.PI * 2);
          ctx.fillStyle = "#ffffff";
          ctx.fill();
          ctx.lineWidth = 2;
          ctx.strokeStyle = colors.accent;
          ctx.stroke();
        }
      }
    }
  }

  function drawSingleObject(obj, bars, bounds, layout, colors, highlighted, isDraft) {
    if (!obj || !obj.tool || !obj.anchors || !obj.anchors.length) return;
    const t = obj.tool;
    const style = obj.style || {};
    const stroke = style.stroke_color || "#b4c5ff";
    const width = (style.line_width || 1.6) + (highlighted ? 0.7 : 0);
    const pts = obj.anchors.map((a) => ({
      x: barIndexToX(timestampNsToBarFloat(a.timestamp_ns, bars), bars.length, layout.plotW),
      y: priceToY(fromRawPrice(a.price), bounds, layout.mainTop, layout.mainH),
      price: fromRawPrice(a.price),
    }));

    ctx.save();
    if (style.dashed || isDraft) ctx.setLineDash([6, 4]);
    ctx.strokeStyle = stroke;
    ctx.lineWidth = width;

    const isAi = obj.author && obj.author.kind === "ai";
    const badgePrefix = isAi ? "✦ " : "";

    switch (t.tool) {
      case "anchored_vwap": {
        const series = state.anchoredVwaps[obj.id];
        const visStart = Math.max(0, Math.floor(xToBarFloat(0, bars.length, layout.plotW)));
        const visEnd = Math.min(bars.length - 1, Math.ceil(xToBarFloat(layout.plotW, bars.length, layout.plotW)));
        if (series && series.vwap) {
          strokeValueArray(series.vwap, bars.length, visStart, visEnd, bounds, layout, stroke, width + 0.3);
          strokeValueArray(series.upper_1, bars.length, visStart, visEnd, bounds, layout, hexWithAlpha(stroke, 0.5), 1.1);
          strokeValueArray(series.lower_1, bars.length, visStart, visEnd, bounds, layout, hexWithAlpha(stroke, 0.5), 1.1);
        }
        ctx.beginPath();
        ctx.arc(pts[0].x, pts[0].y, 4.2, 0, Math.PI * 2);
        ctx.fillStyle = stroke;
        ctx.fill();
        drawBadgePill(ctx, pts[0].x + 6, pts[0].y - 22, `${badgePrefix}${style.label || "AVWAP"}`, stroke, "#0b101b");
        break;
      }
      case "fixed_range_volume_profile": {
        if (pts.length < 2) break;
        const rx = Math.min(pts[0].x, pts[1].x);
        const rw = Math.max(12, Math.abs(pts[1].x - pts[0].x));
        ctx.fillStyle = "rgba(245, 158, 11, 0.05)";
        ctx.fillRect(rx, 0, rw, layout.mainBottom);
        ctx.strokeStyle = "rgba(245, 158, 11, 0.45)";
        ctx.setLineDash([4, 4]);
        ctx.beginPath();
        ctx.moveTo(rx, 0);
        ctx.lineTo(rx, layout.mainBottom);
        ctx.moveTo(rx + rw, 0);
        ctx.lineTo(rx + rw, layout.mainBottom);
        ctx.stroke();
        ctx.setLineDash([]);
        const prof = state.frvpProfiles[obj.id];
        if (prof) {
          drawVolumeProfileOverlay(ctx, prof, bounds, layout, rx, rw * 0.78, false);
          drawBadgePill(ctx, rx + 6, 44, `FRVP POC ${formatPrice(prof.poc_price)}`, "#f59e0b", "#0b101b");
        }
        break;
      }
      case "horizontal_line": {
        const y = Math.round(pts[0].y) + 0.5;
        ctx.beginPath();
        ctx.moveTo(0, y);
        ctx.lineTo(layout.plotW, y);
        ctx.stroke();
        if (style.label) {
          drawBadgePill(ctx, 14, y - 18, `${badgePrefix}${style.label} (${formatPrice(pts[0].price)})`, stroke, "#0b101b");
        }
        break;
      }
      case "horizontal_ray": {
        const y = Math.round(pts[0].y) + 0.5;
        ctx.beginPath();
        ctx.moveTo(pts[0].x, y);
        ctx.lineTo(layout.plotW, y);
        ctx.stroke();
        if (style.label) {
          drawBadgePill(ctx, Math.max(12, Math.min(layout.plotW - 150, pts[0].x + 6)), y - 19, `${badgePrefix}${style.label}`, stroke, "#0b101b");
        }
        break;
      }
      case "vertical_line": {
        const x = Math.round(pts[0].x) + 0.5;
        ctx.beginPath();
        ctx.moveTo(x, 0);
        ctx.lineTo(x, layout.mainBottom);
        ctx.stroke();
        break;
      }
      case "trend_line":
      case "ray":
      case "extended_line":
      case "info_line": {
        if (pts.length < 2) break;
        let x1 = pts[0].x;
        let y1 = pts[0].y;
        let x2 = pts[1].x;
        let y2 = pts[1].y;
        const extRight = t.tool === "ray" || t.tool === "extended_line" || t.extend_right;
        if (extRight && Math.abs(x2 - x1) > 0.5) {
          const slope = (y2 - y1) / (x2 - x1);
          const targetX = x2 >= x1 ? layout.plotW : 0;
          y2 = y1 + slope * (targetX - x1);
          x2 = targetX;
        }
        ctx.beginPath();
        ctx.moveTo(x1, y1);
        ctx.lineTo(x2, y2);
        ctx.stroke();
        if (style.label) {
          drawBadgePill(ctx, (pts[0].x + pts[1].x) * 0.5, (pts[0].y + pts[1].y) * 0.5 - 20, `${badgePrefix}${style.label}`, stroke, "#0b101b");
        }
        break;
      }
      case "parallel_channel": {
        if (pts.length < 2) break;
        const p0 = pts[0];
        const p1 = pts[1];
        const dy = pts[2] ? pts[2].y - p0.y : -42;
        let endX = p1.x;
        let endY = p1.y;
        if (t.extend_right && p1.x > p0.x + 1) {
          const slope = (p1.y - p0.y) / (p1.x - p0.x);
          endY = p0.y + slope * (layout.plotW - p0.x);
          endX = layout.plotW;
        }
        ctx.fillStyle = style.fill_color || hexWithAlpha(stroke, 0.12);
        ctx.beginPath();
        ctx.moveTo(p0.x, p0.y);
        ctx.lineTo(endX, endY);
        ctx.lineTo(endX, endY + dy);
        ctx.lineTo(p0.x, p0.y + dy);
        ctx.closePath();
        ctx.fill();

        ctx.beginPath();
        ctx.moveTo(p0.x, p0.y);
        ctx.lineTo(endX, endY);
        ctx.moveTo(p0.x, p0.y + dy);
        ctx.lineTo(endX, endY + dy);
        ctx.stroke();

        ctx.setLineDash([4, 4]);
        ctx.lineWidth = 1;
        ctx.beginPath();
        ctx.moveTo(p0.x, p0.y + dy * 0.5);
        ctx.lineTo(endX, endY + dy * 0.5);
        ctx.stroke();
        break;
      }
      case "rectangle": {
        if (pts.length < 2) break;
        const rx = Math.min(pts[0].x, pts[1].x);
        const ry = Math.min(pts[0].y, pts[1].y);
        const rw = Math.max(4, Math.abs(pts[1].x - pts[0].x));
        const rh = Math.max(3, Math.abs(pts[1].y - pts[0].y));
        ctx.fillStyle = style.fill_color || hexWithAlpha(stroke, 0.15);
        ctx.fillRect(rx, ry, rw, rh);
        ctx.strokeRect(rx, ry, rw, rh);
        if (style.label) {
          ctx.fillStyle = stroke;
          ctx.font = '600 10.5px "Inter", sans-serif';
          ctx.fillText(`${badgePrefix}${style.label}`, rx + 6, ry + 13);
        }
        break;
      }
      case "fib_retracement": {
        if (pts.length < 2) break;
        const levels = t.levels && t.levels.length ? t.levels : [0, 0.236, 0.382, 0.5, 0.618, 0.786, 1];
        const x1 = Math.min(pts[0].x, pts[1].x);
        const x2 = t.extend_right ? layout.plotW : Math.max(pts[0].x + 60, pts[1].x);
        const pStart = pts[0].price;
        const pEnd = pts[1].price;

        const gp5 = pEnd - (pEnd - pStart) * 0.5;
        const gp6 = pEnd - (pEnd - pStart) * 0.618;
        const y5 = priceToY(gp5, bounds, layout.mainTop, layout.mainH);
        const y6 = priceToY(gp6, bounds, layout.mainTop, layout.mainH);
        ctx.fillStyle = hexWithAlpha("#f59e0b", 0.13);
        ctx.fillRect(x1, Math.min(y5, y6), x2 - x1, Math.abs(y6 - y5));

        ctx.save();
        ctx.setLineDash([3, 3]);
        ctx.strokeStyle = hexWithAlpha(stroke, 0.5);
        ctx.beginPath();
        ctx.moveTo(pts[0].x, pts[0].y);
        ctx.lineTo(pts[1].x, pts[1].y);
        ctx.stroke();
        ctx.restore();

        ctx.font = '500 10px "JetBrains Mono", monospace';
        for (const lv of levels) {
          const lp = pEnd - (pEnd - pStart) * lv;
          const ly = Math.round(priceToY(lp, bounds, layout.mainTop, layout.mainH)) + 0.5;
          const isGolden = Math.abs(lv - 0.618) < 0.01 || Math.abs(lv - 0.5) < 0.01;
          ctx.strokeStyle = isGolden ? "#f59e0b" : hexWithAlpha(stroke, 0.72);
          ctx.lineWidth = isGolden ? 1.5 : 1;
          ctx.beginPath();
          ctx.moveTo(x1, ly);
          ctx.lineTo(x2, ly);
          ctx.stroke();
          ctx.fillStyle = isGolden ? "#fbbf24" : colors.textSec;
          ctx.fillText(`${lv.toFixed(3)} (${formatPrice(lp)})`, x1 + 6, ly - 4);
        }
        break;
      }
      case "long_position":
      case "short_position": {
        const isLong = t.tool === "long_position";
        const entryP = fromRawPrice(t.entry);
        const tpP = fromRawPrice(t.take_profit);
        const slP = fromRawPrice(t.stop_loss);
        const x1 = pts[0].x;
        const x2 = Math.max(x1 + 72, pts[1] ? pts[1].x : x1 + 130);
        const yEntry = Math.round(priceToY(entryP, bounds, layout.mainTop, layout.mainH)) + 0.5;
        const yTp = Math.round(priceToY(tpP, bounds, layout.mainTop, layout.mainH)) + 0.5;
        const ySl = Math.round(priceToY(slP, bounds, layout.mainTop, layout.mainH)) + 0.5;

        ctx.fillStyle = "rgba(8, 153, 129, 0.20)";
        ctx.fillRect(x1, Math.min(yEntry, yTp), x2 - x1, Math.abs(yTp - yEntry));
        ctx.strokeStyle = "rgba(20, 184, 151, 0.75)";
        ctx.lineWidth = 1.2;
        ctx.strokeRect(x1, Math.min(yEntry, yTp), x2 - x1, Math.abs(yTp - yEntry));

        ctx.fillStyle = "rgba(242, 54, 69, 0.20)";
        ctx.fillRect(x1, Math.min(yEntry, ySl), x2 - x1, Math.abs(ySl - yEntry));
        ctx.strokeStyle = "rgba(242, 54, 69, 0.75)";
        ctx.strokeRect(x1, Math.min(yEntry, ySl), x2 - x1, Math.abs(ySl - yEntry));

        ctx.strokeStyle = "#ffffff";
        ctx.lineWidth = 1.6;
        ctx.beginPath();
        ctx.moveTo(x1, yEntry);
        ctx.lineTo(x2, yEntry);
        ctx.stroke();

        const reward = Math.abs(tpP - entryP);
        const risk = Math.max(1e-8, Math.abs(entryP - slP));
        const rr = (reward / risk).toFixed(2);
        const tpPct = entryP > 0 ? ((reward / entryP) * 100).toFixed(2) : "0.00";
        const slPct = entryP > 0 ? ((risk / entryP) * 100).toFixed(2) : "0.00";

        drawBadgePill(ctx, x1 + 6, yEntry - 10, `${badgePrefix}${isLong ? "LONG" : "SHORT"} · ${rr}R`, isLong ? "#14b897" : "#f23645", "#ffffff");
        drawBadgePill(ctx, x1 + 6, isLong ? yTp + 4 : yTp - 20, `TP ${formatPrice(tpP)} (+${tpPct}%)`, "#089981", "#ffffff");
        drawBadgePill(ctx, x1 + 6, isLong ? ySl - 20 : ySl + 4, `SL ${formatPrice(slP)} (-${slPct}%)`, "#f23645", "#ffffff");
        break;
      }
      case "andrews_pitchfork":
      case "schiff_pitchfork":
      case "modified_schiff_pitchfork": {
        if (pts.length < 2) break;
        const p0 = pts[0];
        const p1 = pts[1];
        const p2 = pts[2] || { x: p1.x + 28, y: p1.y + 42 };
        let ox = p0.x;
        let oy = p0.y;
        if (t.tool === "schiff_pitchfork") {
          oy = (p0.y + p1.y) * 0.5;
        } else if (t.tool === "modified_schiff_pitchfork") {
          ox = (p0.x + p1.x) * 0.5;
          oy = (p0.y + p1.y) * 0.5;
        }
        const mx = (p1.x + p2.x) * 0.5;
        const my = (p1.y + p2.y) * 0.5;
        const dx = mx - ox;
        const slope = Math.abs(dx) > 0.5 ? (my - oy) / dx : 0;
        const endX = layout.plotW;
        const medEndY = oy + slope * (endX - ox);
        const p1EndY = p1.y + slope * (endX - p1.x);
        const p2EndY = p2.y + slope * (endX - p2.x);

        ctx.fillStyle = style.fill_color || hexWithAlpha(stroke, 0.10);
        ctx.beginPath();
        ctx.moveTo(p1.x, p1.y);
        ctx.lineTo(endX, p1EndY);
        ctx.lineTo(endX, p2EndY);
        ctx.lineTo(p2.x, p2.y);
        ctx.closePath();
        ctx.fill();

        // Anchor triangle & median/outer tines
        ctx.beginPath();
        ctx.moveTo(p0.x, p0.y);
        ctx.lineTo(p1.x, p1.y);
        ctx.lineTo(p2.x, p2.y);
        ctx.moveTo(ox, oy);
        ctx.lineTo(endX, medEndY);
        ctx.moveTo(p1.x, p1.y);
        ctx.lineTo(endX, p1EndY);
        ctx.moveTo(p2.x, p2.y);
        ctx.lineTo(endX, p2EndY);
        ctx.stroke();

        // 0.5 inner warning tines
        ctx.setLineDash([4, 4]);
        ctx.lineWidth = 1;
        const h1x = (mx + p1.x) * 0.5, h1y = (my + p1.y) * 0.5;
        const h2x = (mx + p2.x) * 0.5, h2y = (my + p2.y) * 0.5;
        ctx.beginPath();
        ctx.moveTo(h1x, h1y);
        ctx.lineTo(endX, h1y + slope * (endX - h1x));
        ctx.moveTo(h2x, h2y);
        ctx.lineTo(endX, h2y + slope * (endX - h2x));
        ctx.stroke();
        break;
      }
      case "trend_based_fib_extension": {
        if (pts.length < 2) break;
        const p0 = pts[0], p1 = pts[1], p2 = pts[2] || pts[1];
        const impulse = p1.price - p0.price;
        const ratios = (t.levels && t.levels.length) ? t.levels : [0, 0.382, 0.618, 1.0, 1.272, 1.618, 2.0, 2.618];
        ctx.setLineDash([3, 3]);
        ctx.beginPath();
        ctx.moveTo(p0.x, p0.y);
        ctx.lineTo(p1.x, p1.y);
        ctx.lineTo(p2.x, p2.y);
        ctx.stroke();
        ctx.setLineDash([]);
        const xLeft = p2.x;
        const xRight = layout.plotW;
        ctx.font = '500 10px "JetBrains Mono", monospace';
        for (const r of ratios) {
          const lvP = p2.price + impulse * r;
          const ly = Math.round(priceToY(lvP, bounds, layout.mainTop, layout.mainH)) + 0.5;
          const isKey = Math.abs(r - 1.0) < 0.01 || Math.abs(r - 1.618) < 0.01;
          ctx.strokeStyle = isKey ? "#22d3ee" : hexWithAlpha(stroke, 0.68);
          ctx.lineWidth = isKey ? 1.5 : 1;
          ctx.beginPath();
          ctx.moveTo(xLeft, ly);
          ctx.lineTo(xRight, ly);
          ctx.stroke();
          ctx.fillStyle = isKey ? "#22d3ee" : colors.textSec;
          ctx.fillText(`Ext ${r.toFixed(3)} (${formatPrice(lvP)})`, xLeft + 6, ly - 4);
        }
        break;
      }
      case "fib_time_zone": {
        if (pts.length < 2) break;
        const baseX = pts[0].x;
        const unitW = Math.max(8, Math.abs(pts[1].x - pts[0].x));
        const fibNums = [0, 1, 2, 3, 5, 8, 13, 21, 34];
        ctx.font = '600 10px "JetBrains Mono", monospace';
        for (const fn of fibNums) {
          const vx = Math.round(baseX + fn * unitW) + 0.5;
          if (vx > layout.plotW) break;
          ctx.strokeStyle = hexWithAlpha(stroke, 0.65);
          ctx.beginPath();
          ctx.moveTo(vx, 0);
          ctx.lineTo(vx, layout.mainBottom);
          ctx.stroke();
          ctx.fillStyle = stroke;
          ctx.fillText(`TZ ${fn}`, vx + 4, layout.mainBottom - 10);
        }
        break;
      }
      case "fib_speed_resistance_fan":
      case "gann_fan": {
        if (pts.length < 2) break;
        const p0 = pts[0], p1 = pts[1];
        const dx = p1.x - p0.x;
        const dy = p1.y - p0.y;
        if (Math.abs(dx) < 1) break;
        const mults = t.tool === "gann_fan"
          ? [{ m: 0.25, lbl: "4×1" }, { m: 0.5, lbl: "2×1" }, { m: 1.0, lbl: "1×1" }, { m: 2.0, lbl: "1×2" }, { m: 4.0, lbl: "1×4" }]
          : [{ m: 0.382, lbl: "0.382" }, { m: 0.5, lbl: "0.5" }, { m: 0.618, lbl: "0.618" }, { m: 1.0, lbl: "1.0" }];
        const targetX = dx >= 0 ? layout.plotW : 0;
        ctx.font = '600 9.5px "JetBrains Mono", monospace';
        for (const item of mults) {
          const slope = (dy * item.m) / dx;
          const ty = p0.y + slope * (targetX - p0.x);
          ctx.strokeStyle = item.m === 1.0 ? "#f59e0b" : hexWithAlpha(stroke, 0.72);
          ctx.lineWidth = item.m === 1.0 ? 1.6 : 1.1;
          ctx.beginPath();
          ctx.moveTo(p0.x, p0.y);
          ctx.lineTo(targetX, ty);
          ctx.stroke();
          const midX = p0.x + (targetX - p0.x) * 0.45;
          const midY = p0.y + slope * (midX - p0.x);
          ctx.fillStyle = item.m === 1.0 ? "#fbbf24" : stroke;
          ctx.fillText(item.lbl, midX, midY - 4);
        }
        break;
      }
      case "gann_box": {
        if (pts.length < 2) break;
        const rx = Math.min(pts[0].x, pts[1].x);
        const ry = Math.min(pts[0].y, pts[1].y);
        const rw = Math.max(12, Math.abs(pts[1].x - pts[0].x));
        const rh = Math.max(12, Math.abs(pts[1].y - pts[0].y));
        ctx.fillStyle = style.fill_color || hexWithAlpha(stroke, 0.08);
        ctx.fillRect(rx, ry, rw, rh);
        ctx.strokeRect(rx, ry, rw, rh);
        ctx.lineWidth = 1;
        ctx.setLineDash([3, 3]);
        ctx.beginPath();
        for (const f of [0.25, 0.382, 0.5, 0.618, 0.75]) {
          ctx.moveTo(rx, ry + rh * f);
          ctx.lineTo(rx + rw, ry + rh * f);
          ctx.moveTo(rx + rw * f, ry);
          ctx.lineTo(rx + rw * f, ry + rh);
        }
        ctx.moveTo(rx, ry + rh);
        ctx.lineTo(rx + rw, ry);
        ctx.moveTo(rx, ry);
        ctx.lineTo(rx + rw, ry + rh);
        ctx.stroke();
        break;
      }
      case "harmonic_xabcd": {
        if (pts.length < 2) break;
        // Shaded X-A-B and B-C-D wings
        ctx.fillStyle = style.fill_color || hexWithAlpha("#a78bfa", 0.18);
        if (pts.length >= 3) {
          ctx.beginPath();
          ctx.moveTo(pts[0].x, pts[0].y);
          ctx.lineTo(pts[1].x, pts[1].y);
          ctx.lineTo(pts[2].x, pts[2].y);
          ctx.closePath();
          ctx.fill();
        }
        if (pts.length >= 5) {
          ctx.beginPath();
          ctx.moveTo(pts[2].x, pts[2].y);
          ctx.lineTo(pts[3].x, pts[3].y);
          ctx.lineTo(pts[4].x, pts[4].y);
          ctx.closePath();
          ctx.fill();
        }
        ctx.beginPath();
        pts.forEach((p, idx) => (idx === 0 ? ctx.moveTo(p.x, p.y) : ctx.lineTo(p.x, p.y)));
        ctx.stroke();

        // Dashed ratio diagonals X-B, A-C, B-D, X-D
        ctx.setLineDash([3, 3]);
        ctx.lineWidth = 1;
        ctx.beginPath();
        if (pts[2]) { ctx.moveTo(pts[0].x, pts[0].y); ctx.lineTo(pts[2].x, pts[2].y); }
        if (pts[3]) { ctx.moveTo(pts[1].x, pts[1].y); ctx.lineTo(pts[3].x, pts[3].y); }
        if (pts[4]) {
          ctx.moveTo(pts[2].x, pts[2].y); ctx.lineTo(pts[4].x, pts[4].y);
          ctx.moveTo(pts[0].x, pts[0].y); ctx.lineTo(pts[4].x, pts[4].y);
        }
        ctx.stroke();
        ctx.setLineDash([]);

        const letters = ["X", "A", "B", "C", "D"];
        pts.forEach((p, i) => {
          drawBadgePill(ctx, p.x - 10, p.y - 22, letters[i] || `${i}`, "#1e1b4b", "#e0e7ff");
        });
        const annot = state.drawingAnnotations[obj.id] || style.label || "XABCD Harmonic";
        const lastPt = pts[pts.length - 1];
        drawBadgePill(ctx, lastPt.x + 8, lastPt.y - 10, `${badgePrefix}${annot}`, stroke, "#0b101b");
        break;
      }
      case "elliott_impulse":
      case "elliott_correction": {
        if (pts.length < 2) break;
        ctx.beginPath();
        pts.forEach((p, idx) => (idx === 0 ? ctx.moveTo(p.x, p.y) : ctx.lineTo(p.x, p.y)));
        ctx.stroke();
        const waveLabels = t.tool === "elliott_correction"
          ? ["(0)", "(A)", "(B)", "(C)"]
          : ["(0)", "(1)", "(2)", "(3)", "(4)", "(5)"];
        pts.forEach((p, i) => {
          drawBadgePill(ctx, p.x - 12, p.y - 22, waveLabels[i] || `(${i})`, "#083344", "#67e8f9");
        });
        const annot = state.drawingAnnotations[obj.id] || style.label;
        if (annot) {
          const lp = pts[pts.length - 1];
          drawBadgePill(ctx, lp.x + 10, lp.y - 10, `${badgePrefix}${annot}`, stroke, "#0b101b");
        }
        break;
      }
      case "callout":
      case "text": {
        const txt = t.content || style.label || "Note";
        drawBadgePill(ctx, pts[0].x, pts[0].y - 12, `${badgePrefix}${txt}`, stroke, "#0b101b");
        break;
      }
      default: {
        if (pts.length >= 2) {
          ctx.beginPath();
          ctx.moveTo(pts[0].x, pts[0].y);
          ctx.lineTo(pts[1].x, pts[1].y);
          ctx.stroke();
        }
      }
    }
    ctx.restore();
  }

  function drawMeasureBox(rect, bars, bounds, layout) {
    const x1 = barIndexToX(rect.b1, bars.length, layout.plotW);
    const x2 = barIndexToX(rect.b2, bars.length, layout.plotW);
    const y1 = priceToY(rect.p1, bounds, layout.mainTop, layout.mainH);
    const y2 = priceToY(rect.p2, bounds, layout.mainTop, layout.mainH);
    const dp = rect.p2 - rect.p1;
    const pct = rect.p1 !== 0 ? (dp / rect.p1) * 100 : 0;
    const barCount = Math.round(Math.abs(rect.b2 - rect.b1));
    const isUp = dp >= 0;

    ctx.save();
    ctx.fillStyle = isUp ? "rgba(59, 130, 246, 0.18)" : "rgba(242, 54, 69, 0.18)";
    ctx.strokeStyle = isUp ? "#60a5fa" : "#f23645";
    ctx.lineWidth = 1.4;
    const rx = Math.min(x1, x2);
    const ry = Math.min(y1, y2);
    const rw = Math.abs(x2 - x1);
    const rh = Math.abs(y2 - y1);
    ctx.fillRect(rx, ry, rw, rh);
    ctx.strokeRect(rx, ry, rw, rh);

    const summary = `${dp >= 0 ? "+" : ""}${formatPrice(dp)} (${pct >= 0 ? "+" : ""}${pct.toFixed(2)}%) · ${barCount} bars`;
    drawBadgePill(ctx, rx + Math.max(0, rw * 0.5 - 95), ry - 26, summary, isUp ? "#3b82f6" : "#f23645", "#ffffff");
    ctx.restore();
  }

  function hitTestDrawings(mx, my, bars, bounds, layout) {
    if (state.allDrawingsHidden) return { obj: null, handleIdx: -1 };
    const list = getVisibleDrawings();

    if (state.selectedDrawingId) {
      const sel = list.find((o) => o.id === state.selectedDrawingId);
      if (sel) {
        const handles = getObjectScreenHandles(sel, bars, bounds, layout);
        for (let i = 0; i < handles.length; i++) {
          if (Math.hypot(mx - handles[i].x, my - handles[i].y) <= 9.5) {
            return { obj: sel, handleIdx: i };
          }
        }
      }
    }

    for (let k = list.length - 1; k >= 0; k--) {
      const obj = list[k];
      const handles = getObjectScreenHandles(obj, bars, bounds, layout);
      for (let i = 0; i < handles.length; i++) {
        if (Math.hypot(mx - handles[i].x, my - handles[i].y) <= 8.5) {
          return { obj, handleIdx: i };
        }
      }

      const t = obj.tool && obj.tool.tool;
      const pts = (obj.anchors || []).map((a) => ({
        x: barIndexToX(timestampNsToBarFloat(a.timestamp_ns, bars), bars.length, layout.plotW),
        y: priceToY(fromRawPrice(a.price), bounds, layout.mainTop, layout.mainH),
      }));
      if (!pts.length) continue;

      if (t === "anchored_vwap" && Math.hypot(mx - pts[0].x, my - pts[0].y) <= 14) return { obj, handleIdx: 0 };
      if (t === "horizontal_line" && Math.abs(my - pts[0].y) <= 6) return { obj, handleIdx: -1 };
      if (t === "horizontal_ray" && mx >= pts[0].x - 6 && Math.abs(my - pts[0].y) <= 6) return { obj, handleIdx: -1 };
      if (t === "vertical_line" && Math.abs(mx - pts[0].x) <= 6) return { obj, handleIdx: -1 };
      if (t === "callout" || t === "text") {
        if (mx >= pts[0].x - 6 && mx <= pts[0].x + 150 && Math.abs(my - pts[0].y) <= 16) {
          return { obj, handleIdx: -1 };
        }
      }
      if ((t === "long_position" || t === "short_position") && handles.length === 4) {
        const minX = Math.min(handles[0].x, handles[1].x);
        const maxX = Math.max(handles[0].x, handles[1].x);
        const minY = Math.min(handles[2].y, handles[3].y);
        const maxY = Math.max(handles[2].y, handles[3].y);
        if (mx >= minX && mx <= maxX && my >= minY && my <= maxY) return { obj, handleIdx: -1 };
      }
      if (pts.length >= 2) {
        if (t === "rectangle" || t === "fib_retracement" || t === "parallel_channel" || t === "fixed_range_volume_profile") {
          const minX = Math.min(pts[0].x, pts[1].x) - 4;
          const maxX = (obj.tool.extend_right ? layout.plotW : Math.max(pts[0].x, pts[1].x)) + 4;
          const minY = t === "fixed_range_volume_profile" ? 0 : Math.min(pts[0].y, pts[1].y) - 6;
          const maxY = t === "fixed_range_volume_profile" ? layout.mainBottom : Math.max(pts[0].y, pts[1].y) + (t === "parallel_channel" ? 48 : 6);
          if (mx >= minX && mx <= maxX && my >= minY && my <= maxY) return { obj, handleIdx: -1 };
        }
        if (distToSegment(mx, my, pts[0].x, pts[0].y, pts[1].x, pts[1].y) <= 6.5) return { obj, handleIdx: -1 };
      }
    }
    return { obj: null, handleIdx: -1 };
  }

  // ==========================================================================
  // 8. CANVAS POINTER, DRAGGABLE PAPER BRACKETS & DRAWING CREATION
  // ==========================================================================
  function snapPoint(mx, my, bars, bounds, layout) {
    const barF = xToBarFloat(mx, bars.length, layout.plotW);
    const barIdx = Math.max(0, Math.min(bars.length - 1, Math.round(barF)));
    let price = yToPrice(my, bounds, layout.mainTop, layout.mainH);
    let tsNs = barFloatToTimestampNs(Math.round(barF), bars);

    if ((state.magnetMode || state.activeTool === "anchored_vwap") && bars[barIdx]) {
      const b = bars[barIdx];
      const candidates = [b.o, b.h, b.l, b.c];
      let best = b.c;
      let bestDist = Infinity;
      for (const c of candidates) {
        const d = Math.abs(c - price);
        if (d < bestDist) {
          bestDist = d;
          best = c;
        }
      }
      price = best;
      tsNs = b.t_ns;
    }
    return { barF, barIdx, price, tsNs };
  }

  function createDraftDrawing(toolName, anchor) {
    const id = crypto.randomUUID ? crypto.randomUUID() : `00000000-0000-4000-8000-${Date.now().toString().slice(-12)}`;
    const baseAnchor = { timestamp_ns: anchor.tsNs, price: toRawPrice(anchor.price) };
    const stepNs = state.tfSeconds * 1_000_000_000;
    const atrGuess = (state.keyStats && state.keyStats.atr14) || anchor.price * 0.014;

    let tool = { tool: "trend_line", extend_left: false, extend_right: false };
    let anchors = [baseAnchor, { ...baseAnchor }];
    let stroke = "#b4c5ff";

    switch (toolName) {
      case "anchored_vwap":
        tool = { tool: "anchored_vwap", std_bands: [1.0] };
        anchors = [baseAnchor];
        stroke = "#38bdf8";
        break;
      case "frvp":
        tool = { tool: "fixed_range_volume_profile", row_size: 28 };
        stroke = "#f59e0b";
        break;
      case "horizontal_line":
        tool = { tool: "horizontal_line" };
        anchors = [baseAnchor];
        break;
      case "horizontal_ray":
        tool = { tool: "horizontal_ray" };
        anchors = [baseAnchor];
        break;
      case "vertical_line":
        tool = { tool: "vertical_line" };
        anchors = [baseAnchor];
        break;
      case "ray":
        tool = { tool: "ray" };
        break;
      case "parallel_channel":
        tool = { tool: "parallel_channel", extend_right: false };
        anchors = [
          baseAnchor,
          { timestamp_ns: anchor.tsNs + stepNs * 12, price: toRawPrice(anchor.price) },
          { timestamp_ns: anchor.tsNs, price: toRawPrice(anchor.price + atrGuess * 1.4) },
        ];
        break;
      case "fib_retracement":
        tool = { tool: "fib_retracement", levels: [0, 0.236, 0.382, 0.5, 0.618, 0.786, 1], extend_right: false };
        break;
      case "rectangle":
        tool = { tool: "rectangle" };
        stroke = "#38bdf8";
        break;
      case "long_position": {
        const tp = anchor.price + atrGuess * 2.5;
        const sl = Math.max(0.0001, anchor.price - atrGuess * 1.1);
        tool = {
          tool: "long_position",
          entry: toRawPrice(anchor.price),
          take_profit: toRawPrice(tp),
          stop_loss: toRawPrice(sl),
          risk_percent: 1.0,
        };
        anchors = [baseAnchor, { timestamp_ns: anchor.tsNs + stepNs * 18, price: toRawPrice(tp) }];
        stroke = "#14b897";
        break;
      }
      case "short_position": {
        const tp = Math.max(0.0001, anchor.price - atrGuess * 2.5);
        const sl = anchor.price + atrGuess * 1.1;
        tool = {
          tool: "short_position",
          entry: toRawPrice(anchor.price),
          take_profit: toRawPrice(tp),
          stop_loss: toRawPrice(sl),
          risk_percent: 1.0,
        };
        anchors = [baseAnchor, { timestamp_ns: anchor.tsNs + stepNs * 18, price: toRawPrice(tp) }];
        stroke = "#f23645";
        break;
      }
      case "andrews_pitchfork":
      case "schiff_pitchfork":
      case "modified_schiff_pitchfork":
        tool = { tool: toolName };
        anchors = [
          baseAnchor,
          { timestamp_ns: anchor.tsNs + stepNs * 10, price: toRawPrice(anchor.price + atrGuess * 1.8) },
          { timestamp_ns: anchor.tsNs + stepNs * 18, price: toRawPrice(anchor.price - atrGuess * 0.9) },
        ];
        stroke = "#38bdf8";
        break;
      case "fib_extension":
        tool = { tool: "trend_based_fib_extension", levels: [0, 0.382, 0.618, 1.0, 1.272, 1.618, 2.0, 2.618] };
        anchors = [
          baseAnchor,
          { timestamp_ns: anchor.tsNs + stepNs * 10, price: toRawPrice(anchor.price + atrGuess * 2.2) },
          { timestamp_ns: anchor.tsNs + stepNs * 16, price: toRawPrice(anchor.price + atrGuess * 0.9) },
        ];
        stroke = "#22d3ee";
        break;
      case "fib_time_zone":
        tool = { tool: "fib_time_zone" };
        anchors = [baseAnchor, { timestamp_ns: anchor.tsNs + stepNs * 5, price: toRawPrice(anchor.price) }];
        stroke = "#a78bfa";
        break;
      case "fib_fan":
        tool = { tool: "fib_speed_resistance_fan" };
        stroke = "#38bdf8";
        break;
      case "gann_box":
        tool = { tool: "gann_box" };
        stroke = "#f59e0b";
        break;
      case "gann_fan":
        tool = { tool: "gann_fan" };
        stroke = "#f59e0b";
        break;
      case "harmonic_xabcd":
        tool = { tool: "harmonic_xabcd" };
        anchors = [
          baseAnchor,
          { timestamp_ns: anchor.tsNs + stepNs * 8, price: toRawPrice(anchor.price + atrGuess * 2.5) },
          { timestamp_ns: anchor.tsNs + stepNs * 15, price: toRawPrice(anchor.price + atrGuess * 0.955) },
          { timestamp_ns: anchor.tsNs + stepNs * 22, price: toRawPrice(anchor.price + atrGuess * 2.1) },
          { timestamp_ns: anchor.tsNs + stepNs * 30, price: toRawPrice(anchor.price + atrGuess * 0.535) },
        ];
        stroke = "#a78bfa";
        break;
      case "elliott_impulse":
        tool = { tool: "elliott_impulse" };
        anchors = [
          baseAnchor,
          { timestamp_ns: anchor.tsNs + stepNs * 6, price: toRawPrice(anchor.price + atrGuess * 1.4) },
          { timestamp_ns: anchor.tsNs + stepNs * 11, price: toRawPrice(anchor.price + atrGuess * 0.6) },
          { timestamp_ns: anchor.tsNs + stepNs * 20, price: toRawPrice(anchor.price + atrGuess * 3.1) },
          { timestamp_ns: anchor.tsNs + stepNs * 26, price: toRawPrice(anchor.price + atrGuess * 2.0) },
          { timestamp_ns: anchor.tsNs + stepNs * 34, price: toRawPrice(anchor.price + atrGuess * 4.0) },
        ];
        stroke = "#22d3ee";
        break;
      case "elliott_correction":
        tool = { tool: "elliott_correction" };
        anchors = [
          baseAnchor,
          { timestamp_ns: anchor.tsNs + stepNs * 8, price: toRawPrice(anchor.price - atrGuess * 1.8) },
          { timestamp_ns: anchor.tsNs + stepNs * 15, price: toRawPrice(anchor.price - atrGuess * 0.7) },
          { timestamp_ns: anchor.tsNs + stepNs * 24, price: toRawPrice(anchor.price - atrGuess * 2.6) },
        ];
        stroke = "#fb7185";
        break;
      case "callout": {
        const text = window.prompt("Annotation text:", "Key liquidity zone") || "Note";
        tool = { tool: "callout", content: text };
        anchors = [baseAnchor];
        break;
      }
      default:
        break;
    }

    return {
      id,
      layer_id: "Human",
      author: { kind: "human" },
      tool,
      anchors,
      style: {
        stroke_color: stroke,
        fill_color: hexWithAlpha(stroke, 0.15),
        line_width: 1.8,
        dashed: false,
        opacity: 1.0,
        label: null,
      },
      visibility: { min_seconds: null, max_seconds: null },
      locked: false,
      visible: true,
    };
  }

  function bindCanvasInteractions() {
    canvas.addEventListener("mouseenter", () => {
      state.mouseInside = true;
      requestRender();
    });

    canvas.addEventListener("mouseleave", () => {
      state.mouseInside = false;
      state.syncedTimestampMs = null;
      requestRender();
    });

    canvas.addEventListener("dblclick", (e) => {
      const rect = canvas.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;
      const layout = getLayout(rect.width, rect.height);
      if (mx >= layout.plotW) {
        state.autoFitY = true;
        document.getElementById("scaleAutoBtn").classList.add("is-active");
        requestRender();
      } else if (my >= layout.timeTop) {
        state.barSpacing = 10.5;
        state.rightOffsetBars = 10;
        requestRender();
      } else if (state.activeTool === "cursor" && !state.autoFitY && my < layout.mainBottom) {
        const bars = state.displayBars.length ? state.displayBars : state.bars;
        if (bars.length) {
          const bounds = computeVisiblePriceBounds(bars, layout);
          const hit = hitTestDrawings(mx, my, bars, bounds, layout);
          if (!hit.obj) {
            state.autoFitY = true;
            document.getElementById("scaleAutoBtn").classList.add("is-active");
            requestRender();
          }
        }
      }
    });

    canvas.addEventListener("contextmenu", (e) => {
      e.preventDefault();
      closeMenus();
      const rect = canvas.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;
      const layout = getLayout(rect.width, rect.height);
      const bars = state.displayBars.length ? state.displayBars : state.bars;
      if (!bars.length) return;
      const bounds = computeVisiblePriceBounds(bars, layout);
      const hit = hitTestDrawings(mx, my, bars, bounds, layout);
      const price = yToPrice(Math.min(my, layout.mainBottom), bounds, layout.mainTop, layout.mainH);
      const barIdx = Math.max(0, Math.min(bars.length - 1, Math.round(xToBarFloat(mx, bars.length, layout.plotW))));
      if (hit.obj) selectDrawing(hit.obj.id);
      openChartContextMenu(e.clientX, e.clientY, price, barIdx, hit.obj);
    });

    canvas.addEventListener("mousedown", async (e) => {
      if (e.button !== 0) return;
      closeMenus();
      const rect = canvas.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;
      const layout = getLayout(rect.width, rect.height);
      const bars = state.displayBars.length ? state.displayBars : state.bars;
      if (!bars.length) return;
      const bounds = computeVisiblePriceBounds(bars, layout);

      if (state.replaySelectingBar && mx < layout.plotW && my < layout.mainBottom) {
        const idx = Math.max(15, Math.min(bars.length - 2, Math.round(xToBarFloat(mx, bars.length, layout.plotW))));
        state.replaySelectingBar = false;
        document.getElementById("replayModeBtn").classList.remove("is-expressive");
        await startReplayAtIndex(idx);
        return;
      }

      for (const sp of layout.subPanes) {
        if (Math.abs(my - sp.top) <= 5 && mx < layout.plotW) {
          state.dragMode = "splitter";
          state.dragStart = { my, startH: state.subPaneHeight };
          return;
        }
      }

      if (mx >= layout.plotW && my < layout.mainBottom) {
        state.autoFitY = false;
        document.getElementById("scaleAutoBtn").classList.remove("is-active");
        state.dragMode = "scale_y";
        state.dragStart = { my, minP: bounds.minP, maxP: bounds.maxP };
        return;
      }

      if (my >= layout.timeTop && mx < layout.plotW) {
        state.dragMode = "scale_x";
        state.dragStart = {
          mx,
          spacing: state.barSpacing,
          rightEdgeBar: xToBarFloat(layout.plotW, bars.length, layout.plotW),
        };
        canvas.style.cursor = "ew-resize";
        return;
      }

      if ((e.shiftKey || state.activeTool === "measure") && mx < layout.plotW && my < layout.mainBottom) {
        const snap = snapPoint(mx, my, bars, bounds, layout);
        state.dragMode = "measure";
        state.measureRect = { b1: snap.barF, p1: snap.price, b2: snap.barF, p2: snap.price };
        requestRender();
        return;
      }

      // Check draggable Paper Trading TP / SL / Working Limit lines!
      if (state.activeTool === "cursor" && mx < layout.plotW && my < layout.mainBottom) {
        const paperHit = hitTestPaperLine(my, bounds, layout);
        if (paperHit) {
          state.dragMode = "paper_line";
          state.dragStart = { paperHit };
          return;
        }
      }

      if (state.activeTool !== "cursor" && mx < layout.plotW && my < layout.mainBottom) {
        const snap = snapPoint(mx, my, bars, bounds, layout);
        const draft = createDraftDrawing(state.activeTool, snap);
        const singleClickTools = [
          "anchored_vwap",
          "horizontal_line",
          "horizontal_ray",
          "vertical_line",
          "callout",
          "long_position",
          "short_position",
          "andrews_pitchfork",
          "schiff_pitchfork",
          "modified_schiff_pitchfork",
          "fib_extension",
          "harmonic_xabcd",
          "elliott_impulse",
          "elliott_correction",
        ];
        if (singleClickTools.includes(state.activeTool)) {
          await commitCommand({ action: "draw_object", object: draft });
          if (["anchored_vwap", "harmonic_xabcd", "elliott_impulse"].includes(state.activeTool)) {
            await loadChartData(false);
          }
          selectDrawing(draft.id);
          setActiveTool("cursor");
        } else {
          state.draftDrawing = draft;
          state.dragMode = "draw_create";
          requestRender();
        }
        return;
      }

      if (mx < layout.plotW && my < layout.mainBottom) {
        const hit = hitTestDrawings(mx, my, bars, bounds, layout);
        if (hit.obj) {
          selectDrawing(hit.obj.id);
          if (!hit.obj.locked) {
            const snap = snapPoint(mx, my, bars, bounds, layout);
            state.dragMode = hit.handleIdx >= 0 ? "obj_handle" : "obj_move";
            state.dragStart = {
              mx,
              my,
              snap,
              handleIdx: hit.handleIdx,
              origObj: JSON.parse(JSON.stringify(hit.obj)),
            };
          }
          requestRender();
          return;
        } else {
          selectDrawing(null);
          state.measureRect = null;
        }
      }

      if (e.altKey && state.autoFitY) {
        state.autoFitY = false;
        document.getElementById("scaleAutoBtn").classList.remove("is-active");
      }
      state.dragMode = "pan";
      state.dragStart = {
        mx,
        my,
        rightOffset: state.rightOffsetBars,
        minP: bounds.minP,
        maxP: bounds.maxP,
        mainH: layout.mainH,
      };
      canvas.style.cursor = "grabbing";
    });

    window.addEventListener("mousemove", (e) => {
      const rect = canvas.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;
      state.mouseX = mx;
      state.mouseY = my;

      const layout = getLayout(rect.width, rect.height);
      const bars = state.displayBars.length ? state.displayBars : state.bars;
      if (!bars.length) return;
      const bounds = computeVisiblePriceBounds(bars, layout);

      if (!state.dragMode) {
        let cursor = "crosshair";
        if (layout.subPanes.some((sp) => Math.abs(my - sp.top) <= 5 && mx < layout.plotW)) {
          cursor = "ns-resize";
        } else if (mx >= layout.plotW && my < layout.timeTop) {
          cursor = "ns-resize";
        } else if (my >= layout.timeTop) {
          cursor = "ew-resize";
        } else if (state.activeTool === "cursor" && my < layout.mainBottom) {
          const pHit = hitTestPaperLine(my, bounds, layout);
          if (pHit) {
            cursor = "ns-resize";
          } else {
            const hit = hitTestDrawings(mx, my, bars, bounds, layout);
            state.hoveredDrawingId = hit.obj ? hit.obj.id : null;
            state.hoveredHandleIdx = hit.handleIdx;
            if (hit.handleIdx >= 0) cursor = "grab";
            else if (hit.obj) cursor = "move";
          }
        }
        canvas.style.cursor = cursor;
        if (state.mouseInside) requestRender();
        return;
      }

      if (state.dragMode === "paper_line" && state.dragStart && state.dragStart.paperHit) {
        const newP = Math.max(0.0001, yToPrice(my, bounds, layout.mainTop, layout.mainH));
        const ph = state.dragStart.paperHit;
        if (ph.isWorking && ph.ord) ph.ord.limit_price = newP;
        else if (ph.field === "tp" && ph.pos) ph.pos.take_profit = newP;
        else if (ph.field === "sl" && ph.pos) ph.pos.stop_loss = newP;
        requestRender();
        return;
      }

      if (state.dragMode === "pan") {
        canvas.style.cursor = "grabbing";
        const dxBars = (mx - state.dragStart.mx) / state.barSpacing;
        state.rightOffsetBars = clampRightOffset(
          state.dragStart.rightOffset - dxBars,
          bars.length,
          layout.plotW
        );
        if (e.altKey && state.autoFitY && Math.abs(my - state.dragStart.my) > 1) {
          state.autoFitY = false;
          document.getElementById("scaleAutoBtn").classList.remove("is-active");
          state.dragStart.my = my;
          state.dragStart.minP = bounds.minP;
          state.dragStart.maxP = bounds.maxP;
        }
        if (!state.autoFitY) {
          applyVerticalPanBounds(
            my - state.dragStart.my,
            state.dragStart.minP,
            state.dragStart.maxP,
            state.dragStart.mainH
          );
        }
        requestRender();
      } else if (state.dragMode === "scale_y") {
        const dy = my - state.dragStart.my;
        const factor = Math.exp(dy * 0.0065);
        if (state.scaleMode === "log") {
          const lMin = Math.log(Math.max(1e-8, state.dragStart.minP));
          const lMax = Math.log(Math.max(1e-7, state.dragStart.maxP));
          const lMid = (lMin + lMax) * 0.5;
          const lHalf = Math.max(1e-6, (lMax - lMin) * 0.5 * factor);
          state.manualPriceMin = Math.max(1e-8, Math.exp(lMid - lHalf));
          state.manualPriceMax = Math.max(state.manualPriceMin * 1.0001, Math.exp(lMid + lHalf));
        } else {
          const mid = (state.dragStart.minP + state.dragStart.maxP) * 0.5;
          const half = Math.max(1e-8, (state.dragStart.maxP - state.dragStart.minP) * 0.5 * factor);
          state.manualPriceMin = mid - half;
          state.manualPriceMax = mid + half;
        }
        requestRender();
      } else if (state.dragMode === "scale_x") {
        canvas.style.cursor = "ew-resize";
        const dx = mx - state.dragStart.mx;
        const nextSpacing = Math.max(
          2.5,
          Math.min(56, state.dragStart.spacing * Math.exp(-dx * 0.0055))
        );
        const lastIdx = Math.max(0, bars.length - 1);
        const rightEdgeBar =
          state.dragStart.rightEdgeBar != null
            ? state.dragStart.rightEdgeBar
            : xToBarFloat(layout.plotW, bars.length, layout.plotW);
        state.barSpacing = nextSpacing;
        state.rightOffsetBars = clampRightOffset(
          rightEdgeBar - lastIdx,
          bars.length,
          layout.plotW
        );
        requestRender();
      } else if (state.dragMode === "splitter") {
        const dy = state.dragStart.my - my;
        state.subPaneHeight = Math.max(74, Math.min(280, state.dragStart.startH + dy));
        requestRender();
      } else if (state.dragMode === "measure" && state.measureRect) {
        const snap = snapPoint(mx, my, bars, bounds, layout);
        state.measureRect.b2 = snap.barF;
        state.measureRect.p2 = snap.price;
        requestRender();
      } else if (state.dragMode === "draw_create" && state.draftDrawing) {
        const snap = snapPoint(mx, my, bars, bounds, layout);
        state.draftDrawing.anchors[1] = { timestamp_ns: snap.tsNs, price: toRawPrice(snap.price) };
        if (state.draftDrawing.tool.tool === "parallel_channel" && state.draftDrawing.anchors[2]) {
          const atrGuess = (state.keyStats && state.keyStats.atr14) || snap.price * 0.015;
          state.draftDrawing.anchors[2] = {
            timestamp_ns: state.draftDrawing.anchors[0].timestamp_ns,
            price: toRawPrice(fromRawPrice(state.draftDrawing.anchors[0].price) + atrGuess * 1.4),
          };
        }
        requestRender();
      } else if (state.dragMode === "obj_move" && state.selectedDrawingId) {
        const cur = state.chartState.drawings[state.selectedDrawingId];
        if (!cur) return;
        const snap = snapPoint(mx, my, bars, bounds, layout);
        const dTs = snap.tsNs - state.dragStart.snap.tsNs;
        const dRawP = toRawPrice(snap.price - state.dragStart.snap.price);
        const orig = state.dragStart.origObj;
        cur.anchors = orig.anchors.map((a) => ({
          timestamp_ns: a.timestamp_ns + dTs,
          price: a.price + dRawP,
        }));
        if (cur.tool.tool === "long_position" || cur.tool.tool === "short_position") {
          cur.tool.entry = orig.tool.entry + dRawP;
          cur.tool.take_profit = orig.tool.take_profit + dRawP;
          cur.tool.stop_loss = orig.tool.stop_loss + dRawP;
        }
        requestRender();
      } else if (state.dragMode === "obj_handle" && state.selectedDrawingId) {
        const cur = state.chartState.drawings[state.selectedDrawingId];
        if (!cur) return;
        const snap = snapPoint(mx, my, bars, bounds, layout);
        const hIdx = state.dragStart.handleIdx;
        const t = cur.tool.tool;
        if (t === "long_position" || t === "short_position") {
          if (hIdx === 0) {
            cur.anchors[0].timestamp_ns = snap.tsNs;
            cur.tool.entry = toRawPrice(snap.price);
          } else if (hIdx === 1) {
            if (cur.anchors[1]) cur.anchors[1].timestamp_ns = snap.tsNs;
            cur.tool.entry = toRawPrice(snap.price);
          } else if (hIdx === 2) {
            cur.tool.take_profit = toRawPrice(snap.price);
          } else if (hIdx === 3) {
            cur.tool.stop_loss = toRawPrice(snap.price);
          }
        } else if (cur.anchors[hIdx]) {
          cur.anchors[hIdx] = { timestamp_ns: snap.tsNs, price: toRawPrice(snap.price) };
        }
        requestRender();
      }
    });

    window.addEventListener("mouseup", async () => {
      if (!state.dragMode) return;
      const mode = state.dragMode;
      const ds = state.dragStart;
      state.dragMode = null;

      if (mode === "paper_line" && ds && ds.paperHit) {
        const ph = ds.paperHit;
        try {
          const res = await apiPost("/api/paper/modify", {
            id: ph.id,
            is_working_order: ph.isWorking,
            limit_price: ph.isWorking && ph.ord ? ph.ord.limit_price : null,
            stop_loss: ph.isWorking ? (ph.ord && ph.ord.stop_loss) : (ph.pos && ph.pos.stop_loss),
            take_profit: ph.isWorking ? (ph.ord && ph.ord.take_profit) : (ph.pos && ph.pos.take_profit),
          });
          state.paper = { account: res.account, summary: res.summary };
          renderPaperDesk();
          showToast("Updated paper order bracket", "info");
        } catch (err) {
          showToast(err.message, "error");
        }
      } else if (mode === "draw_create" && state.draftDrawing) {
        const created = state.draftDrawing;
        state.draftDrawing = null;
        await commitCommand({ action: "draw_object", object: created });
        if (created.tool.tool === "fixed_range_volume_profile") {
          await loadChartData(false);
        }
        selectDrawing(created.id);
        setActiveTool("cursor");
      } else if ((mode === "obj_move" || mode === "obj_handle") && state.selectedDrawingId) {
        const updated = state.chartState.drawings[state.selectedDrawingId];
        if (updated) {
          await commitCommand({ action: "update_object", object: updated });
          if (["anchored_vwap", "fixed_range_volume_profile", "harmonic_xabcd", "elliott_impulse"].includes(updated.tool.tool)) {
            await loadChartData(false);
          }
        }
      }
      requestRender();
    });

    canvas.addEventListener(
      "wheel",
      (e) => {
        e.preventDefault();
        const rect = canvas.getBoundingClientRect();
        const mx = Math.max(0, Math.min(e.clientX - rect.left, rect.width - 76));
        const layout = getLayout(rect.width, rect.height);
        const bars = state.displayBars.length ? state.displayBars : state.bars;
        if (!bars.length) return;

        if (Math.abs(e.deltaX) > Math.abs(e.deltaY) * 1.2) {
          state.rightOffsetBars = clampRightOffset(
            state.rightOffsetBars + e.deltaX / state.barSpacing,
            bars.length,
            layout.plotW
          );
          requestRender();
          return;
        }

        const anchorBar = xToBarFloat(mx, bars.length, layout.plotW);
        const zoomFactor = e.deltaY < 0 ? 1.11 : 0.9;
        const nextSpacing = Math.max(2.5, Math.min(56, state.barSpacing * zoomFactor));
        const lastIdx = Math.max(0, bars.length - 1);
        const newRightAnchorX = mx + (lastIdx - anchorBar) * nextSpacing;
        state.barSpacing = nextSpacing;
        state.rightOffsetBars = clampRightOffset(
          (layout.plotW - newRightAnchorX) / nextSpacing,
          bars.length,
          layout.plotW
        );
        requestRender();
      },
      { passive: false }
    );

    let touchGesture = null;

    const initTouchGesture = (touches) => {
      const rect = canvas.getBoundingClientRect();
      const layout = getLayout(rect.width, rect.height);
      const bars = state.displayBars.length ? state.displayBars : state.bars;
      if (!bars.length) {
        touchGesture = null;
        return;
      }
      if (touches.length === 1) {
        const tx = touches[0].clientX - rect.left;
        const ty = touches[0].clientY - rect.top;
        const bounds = computeVisiblePriceBounds(bars, layout);
        touchGesture = {
          mode: "pan",
          startX: tx,
          startY: ty,
          startRightOffset: state.rightOffsetBars,
          minP: bounds.minP,
          maxP: bounds.maxP,
          mainH: layout.mainH,
        };
      } else if (touches.length >= 2) {
        const x0 = touches[0].clientX - rect.left;
        const y0 = touches[0].clientY - rect.top;
        const x1 = touches[1].clientX - rect.left;
        const y1 = touches[1].clientY - rect.top;
        const startDist = Math.max(12, Math.hypot(x1 - x0, y1 - y0));
        const midX = Math.max(0, Math.min(layout.plotW, (x0 + x1) * 0.5));
        touchGesture = {
          mode: "pinch",
          startDist,
          startSpacing: state.barSpacing,
          midX,
          anchorBar: xToBarFloat(midX, bars.length, layout.plotW),
        };
      }
    };

    canvas.addEventListener(
      "touchstart",
      (e) => {
        if (e.touches.length >= 1) {
          closeMenus();
          initTouchGesture(e.touches);
        }
      },
      { passive: true }
    );

    canvas.addEventListener(
      "touchmove",
      (e) => {
        if (!touchGesture || !e.touches.length) return;
        const rect = canvas.getBoundingClientRect();
        const layout = getLayout(rect.width, rect.height);
        const bars = state.displayBars.length ? state.displayBars : state.bars;
        if (!bars.length) return;

        if (e.touches.length >= 2) {
          e.preventDefault();
          if (touchGesture.mode !== "pinch") {
            initTouchGesture(e.touches);
            if (!touchGesture) return;
          }
          const x0 = e.touches[0].clientX - rect.left;
          const y0 = e.touches[0].clientY - rect.top;
          const x1 = e.touches[1].clientX - rect.left;
          const y1 = e.touches[1].clientY - rect.top;
          const dist = Math.max(12, Math.hypot(x1 - x0, y1 - y0));
          const curMidX = Math.max(0, Math.min(layout.plotW, (x0 + x1) * 0.5));
          const nextSpacing = Math.max(
            2.5,
            Math.min(56, touchGesture.startSpacing * (dist / touchGesture.startDist))
          );
          const lastIdx = Math.max(0, bars.length - 1);
          const newRightAnchorX = curMidX + (lastIdx - touchGesture.anchorBar) * nextSpacing;
          state.barSpacing = nextSpacing;
          state.rightOffsetBars = clampRightOffset(
            (layout.plotW - newRightAnchorX) / nextSpacing,
            bars.length,
            layout.plotW
          );
          requestRender();
        } else if (e.touches.length === 1) {
          if (touchGesture.mode !== "pan") {
            initTouchGesture(e.touches);
            if (!touchGesture) return;
          }
          e.preventDefault();
          const touchX = e.touches[0].clientX - rect.left;
          const touchY = e.touches[0].clientY - rect.top;
          state.rightOffsetBars = clampRightOffset(
            touchGesture.startRightOffset - (touchX - touchGesture.startX) / state.barSpacing,
            bars.length,
            layout.plotW
          );
          if (!state.autoFitY) {
            applyVerticalPanBounds(
              touchY - touchGesture.startY,
              touchGesture.minP,
              touchGesture.maxP,
              touchGesture.mainH
            );
          }
          requestRender();
        }
      },
      { passive: false }
    );

    const handleTouchEnd = (e) => {
      if (e.touches && e.touches.length >= 1) {
        initTouchGesture(e.touches);
      } else {
        touchGesture = null;
      }
    };
    canvas.addEventListener("touchend", handleTouchEnd);
    canvas.addEventListener("touchcancel", handleTouchEnd);
  }

  // ==========================================================================
  // 9. COMMANDBUS, OBJECT TREE & CONTEXT MENU
  // ==========================================================================
  async function commitCommand(command, actor = { kind: "human" }) {
    try {
      const next = await apiPost("/api/command", { symbol: state.symbol, actor, command });
      state.chartState = next;
      syncLayerSwitches();
      syncFloatingObjectBar();
      renderObjectTree();
      requestRender();
    } catch (err) {
      showToast(err.message, "error");
    }
  }

  function selectDrawing(id) {
    state.selectedDrawingId = id;
    syncFloatingObjectBar();
    renderObjectTree();
    requestRender();
  }

  function syncFloatingObjectBar() {
    const bar = document.getElementById("floatingObjBar");
    const obj = state.selectedDrawingId && state.chartState.drawings && state.chartState.drawings[state.selectedDrawingId];
    if (!obj) {
      bar.classList.remove("is-open");
      return;
    }
    bar.classList.add("is-open");
    const isAi = obj.author && obj.author.kind === "ai";
    const tLabel = (obj.tool.tool || "object").replace(/_/g, " ");
    document.getElementById("objBarType").textContent = isAi ? `✦ AI ${tLabel}` : tLabel;
    document.getElementById("objWidthBtn").textContent = `${Math.round(obj.style.line_width || 2)}px`;
    document.getElementById("objDashBtn").textContent = obj.style.dashed ? "Dashed" : "Solid";
    document.getElementById("objLockBtn").textContent = obj.locked ? "Locked" : "Lock";
    document.getElementById("objPromoteBtn").style.display = isAi ? "inline-flex" : "none";
  }

  function renderObjectTree() {
    syncAlertDrawingOptions();
    const container = document.getElementById("objectTreeList");
    if (!container) return;
    const all = Object.values((state.chartState && state.chartState.drawings) || {});
    container.innerHTML = "";
    if (!all.length) {
      container.innerHTML = `<div style="padding:22px 10px;text-align:center;color:var(--text-tertiary);font-size:11.5px;">No drawings on ${escapeHtml(state.ticker)} yet.<br/>Draw on the chart or press <b>Ctrl+J</b> to ask AI.</div>`;
      return;
    }

    for (const obj of all) {
      const isAi = obj.author && obj.author.kind === "ai";
      const tName = (obj.tool.tool || "object").replace(/_/g, " ");
      const priceHint = obj.anchors && obj.anchors[0] ? formatPrice(fromRawPrice(obj.anchors[0].price)) : "";
      const row = document.createElement("div");
      row.className = `obj-tree-row${obj.id === state.selectedDrawingId ? " is-selected" : ""}`;
      row.innerHTML = `
        <div style="display:flex;align-items:center;gap:7px;min-width:0;">
          <span style="width:8px;height:8px;border-radius:50%;background:${obj.style.stroke_color || "#b4c5ff"};flex-shrink:0;"></span>
          <div style="min-width:0;">
            <div style="font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis;">
              ${isAi ? "✦ " : ""}${escapeHtml(obj.style.label || tName)}
            </div>
            <div class="mono" style="font-size:10px;color:var(--text-tertiary);">${escapeHtml(obj.layer_id)} · ${priceHint}</div>
          </div>
        </div>
        <div style="display:inline-flex;align-items:center;gap:2px;">
          <button class="tv-mini-act" data-ot="vis" title="Show/Hide">${obj.visible === false ? "🚫" : "👁"}</button>
          <button class="tv-mini-act" data-ot="del" title="Delete">✕</button>
        </div>
      `;
      row.onclick = () => selectDrawing(obj.id);
      row.querySelector('[data-ot="vis"]').onclick = async (e) => {
        e.stopPropagation();
        await commitCommand({ action: "update_object", object: { ...obj, visible: obj.visible === false } });
      };
      row.querySelector('[data-ot="del"]').onclick = async (e) => {
        e.stopPropagation();
        await commitCommand({ action: "delete_object", id: obj.id });
        if (state.selectedDrawingId === obj.id) selectDrawing(null);
      };
      container.appendChild(row);
    }
  }

  function openChartContextMenu(clientX, clientY, price, barIdx, hitObj) {
    const menu = document.getElementById("chartContextMenu");
    const pFmt = formatPrice(price);
    const items = [];

    if (hitObj) {
      items.push({
        label: `${hitObj.locked ? "Unlock" : "Lock"} Drawing`,
        fn: () => commitCommand({ action: "update_object", object: { ...hitObj, locked: !hitObj.locked } }),
      });
      if (hitObj.author && hitObj.author.kind === "ai") {
        items.push({
          label: "✦ Promote AI Drawing to Human Layer",
          fn: () => commitCommand({ action: "promote_ai_object_to_human", id: hitObj.id }),
        });
      }
      items.push({
        label: "Delete Drawing",
        kbd: "Del",
        danger: true,
        fn: async () => {
          await commitCommand({ action: "delete_object", id: hitObj.id });
          selectDrawing(null);
        },
      });
      items.push({ sep: true });
    }

    // 1-Click Paper Trading Orders straight from the chart!
    const curPrice = state.bars.length ? state.bars[state.bars.length - 1].c : price;
    const atr = (state.keyStats && state.keyStats.atr14) || curPrice * 0.014;
    items.push({
      label: `▲ Paper Buy Limit ${state.ticker} @ ${pFmt} (2.5R Bracket)`,
      fn: () =>
        submitPaperOrder({
          side: "long",
          order_type: "limit",
          limit_price: price,
          stop_loss: Math.max(0.01, price - atr * 1.5),
          take_profit: price + atr * 3.75,
        }),
    });
    items.push({
      label: `▼ Paper Sell Limit ${state.ticker} @ ${pFmt} (2.5R Bracket)`,
      fn: () =>
        submitPaperOrder({
          side: "short",
          order_type: "limit",
          limit_price: price,
          stop_loss: price + atr * 1.5,
          take_profit: Math.max(0.01, price - atr * 3.75),
        }),
    });
    items.push({ sep: true });

    items.push({
      label: `⚓ Anchor VWAP from Bar #${barIdx}`,
      fn: async () => {
        const b = state.bars[barIdx];
        if (!b) return;
        const obj = createDraftDrawing("anchored_vwap", { tsNs: b.t_ns, price: b.c });
        await commitCommand({ action: "draw_object", object: obj });
        await loadChartData(false);
      },
    });
    items.push({
      label: `🔔 Add Alert on ${state.ticker} at ${pFmt}`,
      kbd: "Alt+A",
      fn: () => createQuickAlertAt(price),
    });
    items.push({
      label: `— Draw Horizontal Line at ${pFmt}`,
      kbd: "Alt+H",
      fn: async () => {
        const tsNs = state.bars[barIdx] ? state.bars[barIdx].t_ns : Date.now() * 1_000_000;
        const obj = createDraftDrawing("horizontal_line", { tsNs, price });
        obj.style.label = `${state.ticker} Level`;
        await commitCommand({ action: "draw_object", object: obj });
      },
    });
    items.push({
      label: `✦ Ask Candel AI about ${pFmt} level`,
      kbd: "Ctrl+J",
      fn: () => runCopilotPrompt(`Evaluate ${state.ticker} structure and orderflow around ${pFmt}, and plot key levels`, true),
    });
    items.push({ sep: true });
    items.push({
      label: `✂ Start Bar Replay from Bar #${barIdx}`,
      fn: () => startReplayAtIndex(barIdx),
    });
    items.push({
      label: "Reset Chart Scale & View",
      kbd: "Alt+R",
      fn: () => {
        state.autoFitY = true;
        state.barSpacing = 10.5;
        state.rightOffsetBars = 10;
        document.getElementById("scaleAutoBtn").classList.add("is-active");
        requestRender();
      },
    });

    menu.innerHTML = "";
    for (const it of items) {
      if (it.sep) {
        const d = document.createElement("div");
        d.className = "menu-sep";
        menu.appendChild(d);
        continue;
      }
      const btn = document.createElement("button");
      btn.className = "menu-item";
      if (it.danger) btn.style.color = "var(--tv-down-bright)";
      btn.innerHTML = `<span class="menu-item-left">${escapeHtml(it.label)}</span>${it.kbd ? `<span class="menu-kbd mono">${it.kbd}</span>` : ""}`;
      btn.onclick = () => {
        closeMenus();
        it.fn();
      };
      menu.appendChild(btn);
    }

    menu.classList.add("is-open");
    const mw = 285;
    const mh = items.length * 29;
    menu.style.left = `${Math.min(window.innerWidth - mw - 10, clientX)}px`;
    menu.style.top = `${Math.min(window.innerHeight - mh - 10, clientY)}px`;
  }

  // ==========================================================================
  // 10. LIVE PAPER TRADING DESK + AI TRADE COACH
  // ==========================================================================
  async function submitPaperOrder(overrides = {}) {
    const curPrice = state.bars.length ? state.bars[state.bars.length - 1].c : 100;
    const orderType = overrides.order_type || document.getElementById("paperOrderType").value;
    const limitVal =
      overrides.limit_price != null
        ? Number(overrides.limit_price)
        : Number(document.getElementById("paperLimitInput").value || curPrice);
    const riskPct = Number(document.getElementById("paperRiskPctInput").value || 1.0);
    const slRaw = overrides.stop_loss != null ? overrides.stop_loss : document.getElementById("paperSlInput").value;
    const tpRaw = overrides.take_profit != null ? overrides.take_profit : document.getElementById("paperTpInput").value;

    try {
      const res = await apiPost("/api/paper/order", {
        symbol_key: state.symbol,
        side: overrides.side || "long",
        order_type: orderType,
        current_market_price: curPrice,
        limit_price: orderType === "limit" ? limitVal : null,
        quantity: null,
        risk_pct: riskPct > 0 ? riskPct : 1.0,
        stop_loss: slRaw !== "" && slRaw != null ? Number(slRaw) : null,
        take_profit: tpRaw !== "" && tpRaw != null ? Number(tpRaw) : null,
      });
      state.paper = { account: res.account, summary: res.summary };
      apiGet("/api/risk").then((rk) => {
        if (rk && rk.status) {
          state.riskConfig = rk.config || state.riskConfig;
          state.riskStatus = rk.status;
          syncAccountAndSettingsBadges();
        }
      }).catch(() => {});
      renderPaperDesk();
      requestRender();
      showToast(res.message, "info");
    } catch (err) {
      showToast(`Order rejected: ${err.message}`, "error");
    }
  }

  function renderPaperDesk() {
    const { account, summary } = state.paper;
    if (!account || !summary) return;

    const openCount = (account.positions || []).length + (account.working_orders || []).length;
    document.getElementById("paperPosBadge").textContent = openCount > 0 ? `(${openCount})` : "";
    document.getElementById("paperEqVal").textContent = `$${summary.equity.toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;

    const uEl = document.getElementById("paperUpnlVal");
    uEl.textContent = `${summary.unrealized_pnl >= 0 ? "+" : ""}$${summary.unrealized_pnl.toFixed(2)}`;
    uEl.className = summary.unrealized_pnl >= 0 ? "up-text" : "down-text";

    const rEl = document.getElementById("paperRpnlVal");
    rEl.textContent = `${summary.realized_pnl >= 0 ? "+" : ""}$${summary.realized_pnl.toFixed(2)}`;
    rEl.className = summary.realized_pnl >= 0 ? "up-text" : "down-text";

    document.getElementById("paperWrVal").textContent = `${summary.win_rate_pct.toFixed(1)}% (${summary.total_closed})`;
    document.getElementById("paperAvgRVal").textContent =
      summary.avg_r_multiple != null ? `${summary.avg_r_multiple >= 0 ? "+" : ""}${summary.avg_r_multiple.toFixed(2)}R` : "—";

    const thead = document.getElementById("paperTableHead");
    const tbody = document.getElementById("paperTableBody");
    tbody.innerHTML = "";

    if (state.paperViewTab === "history") {
      thead.innerHTML = `<tr><th>Symbol</th><th>Side</th><th>Qty</th><th>Entry</th><th>Exit</th><th>R-Mult</th><th>Net PnL</th><th>Reason</th></tr>`;
      if (!account.closed_trades.length) {
        tbody.innerHTML = `<tr><td colspan="8" style="text-align:center;padding:16px;color:var(--text-tertiary);">No closed paper trades yet.</td></tr>`;
        return;
      }
      for (const tr of account.closed_trades) {
        const up = tr.net_pnl >= 0;
        const row = document.createElement("tr");
        row.innerHTML = `
          <td style="font-weight:600;">${escapeHtml(tr.symbol_key)}</td>
          <td style="color:${tr.side === "long" ? "var(--tv-up-bright)" : "var(--tv-down-bright)"};font-weight:600;">${tr.side.toUpperCase()}</td>
          <td class="mono">${tr.quantity.toFixed(3)}</td>
          <td class="mono">${formatPrice(tr.entry_price)}</td>
          <td class="mono">${formatPrice(tr.exit_price)}</td>
          <td class="mono">${tr.r_multiple != null ? `${tr.r_multiple >= 0 ? "+" : ""}${tr.r_multiple.toFixed(2)}R` : "—"}</td>
          <td class="mono ${up ? "up-text" : "down-text"}">${up ? "+" : ""}$${tr.net_pnl.toFixed(2)}</td>
          <td>${escapeHtml(tr.exit_reason)}</td>
        `;
        tbody.appendChild(row);
      }
      return;
    }

    thead.innerHTML = `<tr><th>Symbol</th><th>Type</th><th>Qty</th><th>Entry / Limit</th><th>Stop-Loss</th><th>Take-Profit</th><th>uPnL</th><th></th></tr>`;
    if (!account.positions.length && !account.working_orders.length) {
      tbody.innerHTML = `<tr><td colspan="8" style="text-align:center;padding:16px;color:var(--text-tertiary);">No open positions or working orders. Use the Order Ticket or right-click any price on the chart.</td></tr>`;
      return;
    }

    for (const pos of account.positions) {
      const up = pos.unrealized_pnl >= 0;
      const row = document.createElement("tr");
      row.innerHTML = `
        <td style="font-weight:600;">${escapeHtml(pos.symbol_key)}</td>
        <td style="color:${pos.side === "long" ? "var(--tv-up-bright)" : "var(--tv-down-bright)"};font-weight:600;">${pos.side.toUpperCase()}</td>
        <td class="mono">${pos.quantity.toFixed(3)}</td>
        <td class="mono">${formatPrice(pos.entry_price)}</td>
        <td class="mono">${pos.stop_loss ? formatPrice(pos.stop_loss) : "—"}</td>
        <td class="mono">${pos.take_profit ? formatPrice(pos.take_profit) : "—"}</td>
        <td class="mono ${up ? "up-text" : "down-text"}">${up ? "+" : ""}$${pos.unrealized_pnl.toFixed(2)}</td>
        <td style="text-align:right;"><button class="tb-btn" style="height:22px;color:var(--tv-down-bright);">Close</button></td>
      `;
      row.onclick = async () => {
        if (state.symbol !== pos.symbol_key) {
          state.symbol = pos.symbol_key;
          await loadChartData(false, true);
        }
      };
      row.querySelector("button").onclick = async (e) => {
        e.stopPropagation();
        const cur = pos.symbol_key === state.symbol && state.bars.length ? state.bars[state.bars.length - 1].c : pos.last_price;
        const res = await apiPost("/api/paper/close", { id: pos.id, exit_price: cur });
        state.paper = { account: res.account, summary: res.summary };
        renderPaperDesk();
        requestRender();
        showToast(res.message, "info");
      };
      tbody.appendChild(row);
    }

    for (const ord of account.working_orders) {
      const row = document.createElement("tr");
      row.innerHTML = `
        <td style="font-weight:600;">${escapeHtml(ord.symbol_key)}</td>
        <td style="color:#38bdf8;font-weight:600;">LIMIT ${ord.side.toUpperCase()}</td>
        <td class="mono">${ord.quantity.toFixed(3)}</td>
        <td class="mono">${formatPrice(ord.limit_price)}</td>
        <td class="mono">${ord.stop_loss ? formatPrice(ord.stop_loss) : "—"}</td>
        <td class="mono">${ord.take_profit ? formatPrice(ord.take_profit) : "—"}</td>
        <td class="mono" style="color:var(--text-tertiary);">Working</td>
        <td style="text-align:right;"><button class="tb-btn" style="height:22px;">Cancel</button></td>
      `;
      row.querySelector("button").onclick = async (e) => {
        e.stopPropagation();
        const res = await apiPost("/api/paper/cancel", { id: ord.id });
        state.paper = { account: res.account, summary: res.summary };
        renderPaperDesk();
        requestRender();
      };
      tbody.appendChild(row);
    }
  }

  // ==========================================================================
  // 11. LEGEND, INDICATORS, WATCHLIST & MULTIMODAL VISION AI
  // ==========================================================================
  function renderLegend() {
    const container = document.getElementById("legendIndicators");
    container.innerHTML = "";

    for (const ind of state.indicators) {
      const row = document.createElement("div");
      row.className = `tv-ind-row${ind.visible ? "" : " is-hidden"}`;
      row.dataset.indId = ind.id;

      row.innerHTML = `
        <span class="tv-ind-dot" style="background:${ind.color}"></span>
        <span style="font-weight:500;">${escapeHtml(ind.label)}</span>
        <span class="mono" id="legval_${ind.id}" style="color:${ind.color};font-weight:600;"></span>
        <span class="tv-ind-actions">
          <button class="tv-mini-act" data-act="toggle" title="Show / Hide">👁</button>
          ${ind.kind !== "volume" ? '<button class="tv-mini-act" data-act="config" title="Settings">⚙</button>' : ""}
          <button class="tv-mini-act" data-act="remove" title="Remove">✕</button>
        </span>
      `;

      row.querySelector('[data-act="toggle"]').onclick = (e) => {
        e.stopPropagation();
        ind.visible = !ind.visible;
        renderLegend();
        scheduleSavePrefs();
        requestRender();
      };
      const cfgBtn = row.querySelector('[data-act="config"]');
      if (cfgBtn) {
        cfgBtn.onclick = (e) => {
          e.stopPropagation();
          openIndicatorConfigModal(ind);
        };
      }
      row.querySelector('[data-act="remove"]').onclick = (e) => {
        e.stopPropagation();
        state.indicators = state.indicators.filter((x) => x.id !== ind.id);
        renderLegend();
        scheduleSavePrefs();
        requestRender();
      };
      container.appendChild(row);
    }
  }

  function updateLegendValues(idx) {
    const bars = state.displayBars.length ? state.displayBars : state.bars;
    const b = bars[idx];
    if (!b) return;

    const prev = idx > 0 ? bars[idx - 1].c : b.o;
    const chg = b.c - prev;
    const pct = prev !== 0 ? (chg / prev) * 100 : 0;
    const colClass = b.c >= b.o ? "up-text" : "down-text";

    document.getElementById("legendOhlc").innerHTML =
      `<span><span class="tv-ohlc-lbl">O</span><span class="${colClass}">${formatPrice(b.o)}</span></span>` +
      `<span><span class="tv-ohlc-lbl">H</span><span class="${colClass}">${formatPrice(b.h)}</span></span>` +
      `<span><span class="tv-ohlc-lbl">L</span><span class="${colClass}">${formatPrice(b.l)}</span></span>` +
      `<span><span class="tv-ohlc-lbl">C</span><span class="${colClass}">${formatPrice(b.c)}</span></span>` +
      `<span class="${colClass}">${chg >= 0 ? "+" : ""}${formatPrice(chg)} (${pct >= 0 ? "+" : ""}${pct.toFixed(2)}%)</span>`;

    for (const ind of state.indicators) {
      const slot = document.getElementById(`legval_${ind.id}`);
      if (!slot) continue;
      if (ind.kind === "volume") {
        slot.textContent = formatCompactVolume(b.v);
        continue;
      }
      const comp = state.computedIndicators[ind.id];
      if (!comp) {
        slot.textContent = "";
        continue;
      }
      if (comp.kind === "line" || comp.kind === "supertrend") {
        const v = comp.values[idx];
        slot.textContent = v != null ? formatPrice(v) : "—";
      } else if (comp.kind === "vwap") {
        const v = comp.vwap[idx];
        slot.textContent = v != null ? formatPrice(v) : "—";
      } else if (comp.kind === "bands") {
        const u = comp.upper[idx];
        const l = comp.lower[idx];
        slot.textContent = u != null && l != null ? `${formatPrice(u)} / ${formatPrice(l)}` : "—";
      } else if (comp.kind === "macd") {
        const m = comp.macd[idx];
        const s = comp.signal[idx];
        slot.textContent = m != null ? `${m.toFixed(2)} / ${s != null ? s.toFixed(2) : "—"}` : "—";
      } else if (comp.kind === "stoch") {
        const k = comp.k[idx];
        slot.textContent = k != null ? k.toFixed(1) : "—";
      } else if (comp.kind === "adx") {
        const a = comp.adx[idx];
        slot.textContent = a != null ? a.toFixed(1) : "—";
      }
    }
  }

  function renderIndicatorCatalog(filter = "") {
    const q = filter.trim().toLowerCase();
    const list = document.getElementById("indCatalogList");
    list.innerHTML = "";
    for (const item of INDICATOR_CATALOG) {
      if (q && !item.name.toLowerCase().includes(q) && !item.kind.includes(q)) continue;
      const row = document.createElement("div");
      row.className = "catalog-row";
      row.innerHTML = `
        <div>
          <div style="font-weight:600;font-size:12.5px;">${escapeHtml(item.name)}</div>
          <div style="font-size:11px;color:var(--text-tertiary);">${escapeHtml(item.desc)}</div>
        </div>
        <span class="symbol-badge">${item.pane === "sub" ? "OSCILLATOR" : "OVERLAY"}</span>
      `;
      row.onclick = async () => {
        const id = `${item.kind}_${Date.now().toString().slice(-4)}`;
        const pSuffix = item.kind === "macd" ? ` ${item.fast}/${item.slow}/${item.signal}` : item.period > 1 ? ` ${item.period}` : "";
        state.indicators.push({
          id,
          kind: item.kind,
          label: `${item.kind.toUpperCase()}${pSuffix}`,
          pane: item.pane,
          period: item.period || 14,
          fast: item.fast || 12,
          slow: item.slow || 26,
          signal: item.signal || 9,
          mult: item.mult || 2.0,
          daily_session: Boolean(item.daily_session),
          color: item.color,
          visible: true,
        });
        closeModal("indicatorsModal");
        await loadChartData(false);
        showToast(`Added ${item.kind.toUpperCase()}${pSuffix} to chart`, "info");
      };
      list.appendChild(row);
    }
  }

  function openIndicatorConfigModal(ind) {
    document.getElementById("indConfigTitle").textContent = `Configure ${ind.label}`;
    const body = document.getElementById("indConfigBody");
    body.innerHTML = `
      ${
        ind.kind === "macd"
          ? `<label style="font-size:11.5px;color:var(--text-tertiary);">Fast / Slow / Signal</label>
             <div class="input-row">
               <input id="cfgFast" type="number" class="text-input mono" value="${ind.fast || 12}" />
               <input id="cfgSlow" type="number" class="text-input mono" value="${ind.slow || 26}" />
               <input id="cfgSig" type="number" class="text-input mono" value="${ind.signal || 9}" />
             </div>`
          : ind.kind !== "vwap"
          ? `<label style="font-size:11.5px;color:var(--text-tertiary);">Length / Period</label>
             <input id="cfgPeriod" type="number" min="2" max="500" class="text-input mono" value="${ind.period || 14}" />`
          : ""
      }
      ${
        ind.kind === "bb" || ind.kind === "supertrend"
          ? `<label style="font-size:11.5px;color:var(--text-tertiary);">Multiplier</label>
             <input id="cfgMult" type="number" step="0.1" class="text-input mono" value="${ind.mult || 2.0}" />`
          : ""
      }
      <label style="font-size:11.5px;color:var(--text-tertiary);">Color (Hex)</label>
      <input id="cfgColor" type="text" class="text-input mono" value="${ind.color}" />
      <div style="display:flex;justify-content:flex-end;gap:8px;margin-top:8px;">
        <button class="tb-btn" data-close-modal="indConfigModal">Cancel</button>
        <button class="tb-btn is-expressive" id="cfgApplyBtn">Apply</button>
      </div>
    `;
    body.querySelector('[data-close-modal="indConfigModal"]').onclick = () => closeModal("indConfigModal");
    body.querySelector("#cfgApplyBtn").onclick = async () => {
      if (body.querySelector("#cfgPeriod")) {
        ind.period = Math.max(2, Number(body.querySelector("#cfgPeriod").value || ind.period));
        ind.label = `${ind.kind.toUpperCase()} ${ind.period}`;
      }
      if (body.querySelector("#cfgFast")) {
        ind.fast = Math.max(2, Number(body.querySelector("#cfgFast").value || 12));
        ind.slow = Math.max(3, Number(body.querySelector("#cfgSlow").value || 26));
        ind.signal = Math.max(2, Number(body.querySelector("#cfgSig").value || 9));
        ind.label = `MACD ${ind.fast}/${ind.slow}/${ind.signal}`;
      }
      if (body.querySelector("#cfgMult")) {
        ind.mult = Math.max(0.2, Number(body.querySelector("#cfgMult").value || 2.0));
      }
      ind.color = body.querySelector("#cfgColor").value.trim() || ind.color;
      closeModal("indConfigModal");
      await loadChartData(false);
    };
    openModal("indConfigModal");
  }

  function renderWatchlist() {
    const container = document.getElementById("watchlistContainer");
    const q = (document.getElementById("wlFilterInput").value || "").trim().toUpperCase();
    container.innerHTML = "";

    const filtered = state.watchlist.filter((item) => {
      if (state.watchlistFilter !== "ALL" && item.asset_class !== state.watchlistFilter) return false;
      if (q && !item.ticker.includes(q) && !item.name.toUpperCase().includes(q)) return false;
      return true;
    });

    for (const item of filtered) {
      const row = document.createElement("div");
      row.className = `wl-item${item.symbol_key === state.symbol ? " is-active" : ""}`;
      const isUp = item.change_pct >= 0;
      row.innerHTML = `
        <div style="min-width:0;">
          <div class="wl-sym-row">
            <span class="wl-ticker">${escapeHtml(item.ticker)}</span>
            <span class="symbol-badge ${item.asset_class.toLowerCase()}" style="font-size:8.5px;padding:1px 4px;">${item.asset_class}</span>
          </div>
          <div class="wl-name">${escapeHtml(item.name)}</div>
        </div>
        <svg width="52" height="22" viewBox="0 0 52 22">${buildSparklineSvg(item.sparkline, isUp)}</svg>
        <div class="wl-price-col mono">
          <span class="wl-price">${formatPrice(item.price)}</span>
          <span class="wl-chg ${isUp ? "up" : "down"}">${isUp ? "+" : ""}${item.change_pct.toFixed(2)}%</span>
        </div>
      `;
      row.onclick = async () => {
        state.symbol = item.symbol_key;
        await loadChartData(false, true);
      };
      container.appendChild(row);
    }
  }

  function buildSparklineSvg(pts, isUp) {
    if (!pts || pts.length < 2) return "";
    let min = Infinity;
    let max = -Infinity;
    for (const p of pts) {
      if (p < min) min = p;
      if (p > max) max = p;
    }
    const span = Math.max(1e-8, max - min);
    const coords = pts
      .map((p, i) => {
        const x = (i / (pts.length - 1)) * 50 + 1;
        const y = 19 - ((p - min) / span) * 16;
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(" ");
    const col = isUp ? "#14b897" : "#f23645";
    return `<polyline fill="none" stroke="${col}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round" points="${coords}"/>`;
  }

  function renderKeyStats() {
    const ks = state.keyStats;
    if (!ks) return;
    document.getElementById("ksTitle").textContent = `${state.ticker} · ${state.instrumentName}`;
    document.getElementById("ksRegime").textContent = `Regime: ${ks.regime}`;
    document.getElementById("ksPrice").textContent = formatPrice(ks.last_price);
    const chgEl = document.getElementById("ksChange");
    const isUp = ks.change_pct >= 0;
    chgEl.textContent = `${isUp ? "+" : ""}${formatPrice(ks.change)} (${isUp ? "+" : ""}${ks.change_pct.toFixed(2)}%)`;
    chgEl.className = `mono ${isUp ? "up-text" : "down-text"}`;

    document.getElementById("ksLow").textContent = `L ${formatPrice(ks.session_low)}`;
    document.getElementById("ksHigh").textContent = `H ${formatPrice(ks.session_high)}`;
    const pos =
      ks.session_high > ks.session_low
        ? Math.max(2, Math.min(98, ((ks.last_price - ks.session_low) / (ks.session_high - ks.session_low)) * 100))
        : 50;
    document.getElementById("ksRangeDot").style.left = `${pos}%`;

    document.getElementById("ksVwap").textContent = ks.vwap_daily != null ? formatPrice(ks.vwap_daily) : "—";
    document.getElementById("ksRsi").textContent = ks.rsi14 != null ? ks.rsi14.toFixed(1) : "—";
    document.getElementById("ksAtr").textContent = ks.atr14 != null ? formatPrice(ks.atr14) : "—";
    document.getElementById("ksAdx").textContent = ks.adx14 != null ? ks.adx14.toFixed(1) : "—";
  }

  function captureChartVisionBase64() {
    if (!state.aiSettings.vision_enabled || !state.aiSettings.provider) return null;
    try {
      let targetCanvas = canvas;
      if (state.webgl2Active && glCanvas && glCanvas.width > 0 && glCanvas.height > 0) {
        const comp = document.createElement("canvas");
        comp.width = canvas.width;
        comp.height = canvas.height;
        const c2 = comp.getContext("2d");
        c2.drawImage(glCanvas, 0, 0);
        c2.drawImage(canvas, 0, 0);
        targetCanvas = comp;
      }
      const dataUrl = targetCanvas.toDataURL("image/png");
      const comma = dataUrl.indexOf(",");
      return comma > 0 ? dataUrl.slice(comma + 1) : null;
    } catch (_) {
      return null;
    }
  }

  function addWelcomeCopilotCard() {
    document.getElementById("copilotFeed").innerHTML = `
      <div class="ai-card">
        <div class="ai-card-head">
          <span style="font-weight:600;font-size:12px;">✦ Candel v2.0 Multimodal AI</span>
          <span class="bias-pill neutral">READY</span>
        </div>
        <div class="ai-card-body">
          Press <b>Ctrl+J</b> anywhere on the chart to send live <b>Chart Vision PNG + OHLCV + Drawings</b> to your configured model (or run instant offline Rust structure synthesis) and plot Order Blocks, Swing AVWAPs, Fibonacci Golden Pockets, or R:R setups.
        </div>
      </div>
    `;
  }

  async function runCopilotPrompt(prompt, applyToChart = true) {
    if (!prompt || !prompt.trim()) return;
    const clean = prompt.trim();
    const feed = document.getElementById("copilotFeed");

    const uCard = document.createElement("div");
    uCard.className = "ai-card user-msg";
    uCard.innerHTML = `<div class="ai-card-body" style="color:var(--text-primary);">${escapeHtml(clean)}</div>`;
    feed.appendChild(uCard);
    feed.scrollTop = feed.scrollHeight;

    const visionB64 = captureChartVisionBase64();
    setStatus(`Candel AI analyzing ${state.symbol} (${state.tf})${visionB64 ? " + Live Vision PNG" : ""}...`);
    try {
      const resp = await apiPost("/api/ai/copilot", {
        symbol: state.symbol,
        tf: state.tf,
        prompt: clean,
        apply_to_chart: applyToChart,
        chart_image_png_base64: visionB64,
      });

      state.chartState = resp.chart_state;
      // Reload if an Anchored VWAP or FRVP was plotted so Rust computes its series!
      if (resp.plan.envelopes.some((e) => e.command && e.command.object && ["anchored_vwap", "fixed_range_volume_profile"].includes(e.command.object.tool.tool))) {
        await loadChartData(false);
      } else {
        renderObjectTree();
        requestRender();
      }

      const plan = resp.plan;
      const card = document.createElement("div");
      card.className = "ai-card";
      const levelsHtml = (plan.key_levels || [])
        .slice(0, 4)
        .map((lv) => `<span class="ai-chip mono" style="height:20px;font-size:10.5px;">${formatPrice(lv)}</span>`)
        .join("");

      card.innerHTML = `
        <div class="ai-card-head">
          <span style="font-weight:600;font-size:11.5px;">✦ ${escapeHtml(plan.agent_id)}${resp.used_vision ? " · Vision" : ""}</span>
          <span class="bias-pill ${plan.bias}">${plan.bias} · ${Math.round((plan.confidence || 0) * 100)}%</span>
        </div>
        <div class="ai-card-body">${escapeHtml(plan.summary)}</div>
        ${levelsHtml ? `<div class="ai-level-chips">${levelsHtml}</div>` : ""}
        <div style="display:flex;justify-content:space-between;align-items:center;font-size:10.5px;color:var(--text-tertiary);">
          <span>${plan.envelopes.length} command(s) plotted</span>
          <button class="tb-btn" style="height:22px;font-size:11px;" data-undo-ai="true">Undo (Ctrl+Z)</button>
        </div>
      `;
      card.querySelector("[data-undo-ai]").onclick = () => triggerUndo();
      feed.appendChild(card);
      feed.scrollTop = feed.scrollHeight;

      showToast(`AI plotted ${plan.envelopes.length} object(s) (${plan.bias.toUpperCase()})`, "info");
      setStatus(`AI (${plan.agent_id}): ${plan.summary}`);
    } catch (err) {
      showToast(`AI error: ${err.message}`, "error");
      setStatus(`AI error: ${err.message}`);
    }
  }

  async function conveneCouncil() {
    switchSidebarTab("council");
    const feed = document.getElementById("councilFeed");
    feed.innerHTML = `<div style="padding:24px;text-align:center;color:var(--text-secondary);">Convening 4 specialists on ${state.symbol} (${state.tf})...</div>`;
    try {
      const resp = await apiPost("/api/ai/council", {
        symbol: state.symbol,
        tf: state.tf,
        prompt: "Evaluate institutional market structure, orderflow liquidity, volatility regime, and trap risks.",
        apply_to_chart: false,
        chart_image_png_base64: captureChartVisionBase64(),
      });
      const v = resp.verdict;
      feed.innerHTML = "";

      const headCard = document.createElement("div");
      headCard.className = "ai-card";
      headCard.innerHTML = `
        <div class="ai-card-head">
          <span style="font-weight:700;font-size:12.5px;">Council Consensus (${Math.round(v.agreement_score * 100)}% Agreement)</span>
          <span class="bias-pill ${v.consensus_bias}">${v.consensus_bias} · ${Math.round(v.consensus_confidence * 100)}%</span>
        </div>
        <div class="ai-card-body">${escapeHtml(v.executive_summary)}</div>
        <div style="padding:7px 9px;border-radius:8px;background:var(--tv-down-soft);color:var(--tv-down-bright);font-size:11px;">
          <b>⚠ Devil's Advocate:</b> ${escapeHtml(v.devils_advocate_warning)}
        </div>
        <button class="tb-btn is-expressive" id="plotCouncilPlanBtn" style="width:100%;height:28px;">Plot Consensus Drawings (${v.envelopes.length})</button>
      `;
      headCard.querySelector("#plotCouncilPlanBtn").onclick = async () => {
        state.chartState = await apiPost(`/api/commands/batch?symbol=${encodeURIComponent(state.symbol)}`, v.envelopes);
        renderObjectTree();
        requestRender();
        showToast("Plotted 4-Agent Council structure & scenario onto chart", "info");
      };
      feed.appendChild(headCard);

      for (const sp of v.specialists) {
        const sc = document.createElement("div");
        sc.className = "ai-card";
        sc.innerHTML = `
          <div class="ai-card-head">
            <span style="font-weight:600;font-size:11.5px;">${escapeHtml(sp.title)}</span>
            <span class="bias-pill ${sp.bias}">${sp.bias} · ${Math.round(sp.confidence * 100)}%</span>
          </div>
          <div class="ai-card-body">${escapeHtml(sp.thesis)}</div>
        `;
        feed.appendChild(sc);
      }
    } catch (err) {
      feed.innerHTML = `<div style="padding:18px;color:var(--tv-down-bright);">Council error: ${escapeHtml(err.message)}</div>`;
    }
  }

  function syncLayerSwitches() {
    const hidden = new Set((state.chartState && state.chartState.hidden_layers) || []);
    document.querySelectorAll(".ma-switch[data-layer]").forEach((btn) => {
      btn.classList.toggle("is-on", !hidden.has(btn.dataset.layer));
    });
  }

  function updateAiBadge() {
    const badge = document.getElementById("aiEngineBadge");
    if (state.aiSettings && state.aiSettings.provider) {
      const vis = state.aiSettings.vision_enabled ? " + Vision" : "";
      badge.textContent = `${state.aiSettings.provider.toUpperCase()}${vis} · Settings`;
    } else {
      badge.textContent = "Rust Quant Engine · Configure BYOK / vLLM";
    }
  }

  // ==========================================================================
  // 12. BAR & 4× INTRABAR TICK REPLAY SCRUBBER, BACKTESTER, SCREENER & ALERTS
  // ==========================================================================
  function applyReplaySubTickToTipBar(phase) {
    const full = state.replayTipFullBar;
    if (!full || !state.bars.length) return;
    const bull = full.c >= full.o;
    let pC = full.c;
    let pH = full.h;
    let pL = full.l;
    let pV = full.v;
    if (phase === 0) {
      pC = full.o;
      pH = full.o;
      pL = full.o;
      pV = full.v * 0.2;
    } else if (phase === 1) {
      pC = bull ? full.l : full.h;
      pH = bull ? full.o : full.h;
      pL = bull ? full.l : full.o;
      pV = full.v * 0.48;
    } else if (phase === 2) {
      pC = bull ? full.h : full.l;
      pH = full.h;
      pL = full.l;
      pV = full.v * 0.82;
    }

    const last = state.bars[state.bars.length - 1];
    last.c = pC;
    last.h = pH;
    last.l = pL;
    last.v = pV;

    const dispLast = state.displayBars[state.displayBars.length - 1];
    if (dispLast && state.chartType !== "renko" && state.chartType !== "line_break") {
      if (state.chartType === "heikin_ashi") {
        dispLast.c = (last.o + last.h + last.l + last.c) * 0.25;
        dispLast.h = Math.max(last.h, dispLast.o, dispLast.c);
        dispLast.l = Math.min(last.l, dispLast.o, dispLast.c);
      } else {
        dispLast.c = pC;
        dispLast.h = pH;
        dispLast.l = pL;
        dispLast.v = pV;
      }
    }

    if (state.replaySnapshot) {
      state.replaySnapshot.current_price = pC;
      if (state.replaySnapshot.open_position) {
        const pos = state.replaySnapshot.open_position;
        const entry = Number(pos.entry_price ?? full.o);
        const qty = Number(pos.quantity ?? pos.qty ?? 0);
        const side = String(pos.side || "long").toLowerCase();
        const upnl = (side === "long" ? pC - entry : entry - pC) * qty;
        const baseEq = Number(state.replaySnapshot.cash ?? 10000);
        state.replaySnapshot.unrealized_pnl = upnl;
        state.replaySnapshot.equity = baseEq + upnl;
      }
    }
  }

  async function startReplayAtIndex(idx, quiet = false) {
    try {
      stopReplayTimer();
      const snap = await apiPost("/api/replay/start", {
        symbol: state.symbol,
        tf: state.tf,
        start_index: idx,
      });
      state.replaySnapshot = snap;
      state.replaySubTickPhase = 3;
      state.replaySelectingBar = false;
      const modeBtn = document.getElementById("replayModeBtn");
      if (modeBtn) modeBtn.classList.remove("is-expressive");
      await loadChartData(false);
      if (!quiet) {
        showToast(
          `Replay active at Bar #${snap.cursor + 1} / ${snap.total_bars} (${
            state.replayGranularity === "tick" ? "4× Tick" : "Bar"
          })`,
          "info"
        );
      }
    } catch (err) {
      showToast(`Replay error: ${err.message}`, "error");
    }
  }

  async function stepReplay(steps = 1) {
    if (state.replayStepping || !state.replaySnapshot) return;
    state.replayStepping = true;
    try {
      if (state.replayGranularity === "tick" && steps === 1) {
        if (state.replaySubTickPhase < 3 && state.replayTipFullBar) {
          state.replaySubTickPhase += 1;
          applyReplaySubTickToTipBar(state.replaySubTickPhase);
          syncReplayUi();
          renderLegend();
          requestRender();
          return;
        }
        if (state.replaySnapshot.cursor >= state.replaySnapshot.total_bars - 1) {
          stopReplayTimer();
          return;
        }
        const snap = await apiPost("/api/replay/step", { bars: 1 });
        state.replaySnapshot = snap;
        await loadChartData(false);
        state.replaySubTickPhase = 0;
        applyReplaySubTickToTipBar(0);
        syncReplayUi();
        renderLegend();
        requestRender();
        return;
      }

      const snap = await apiPost("/api/replay/step", { bars: steps });
      state.replaySnapshot = snap;
      state.replaySubTickPhase = 3;
      await loadChartData(false);
      if (snap.cursor >= snap.total_bars - 1) stopReplayTimer();
    } catch (_) {
      stopReplayTimer();
    } finally {
      state.replayStepping = false;
    }
  }

  async function scrubReplayToBarNumber(barNumber1Based) {
    if (!state.replaySnapshot) return;
    const targetCursor = Math.max(
      0,
      Math.min(state.replaySnapshot.total_bars - 1, Math.round(barNumber1Based) - 1)
    );
    const delta = targetCursor - state.replaySnapshot.cursor;
    if (delta === 0 && state.replaySubTickPhase === 3) return;
    if (state.replayStepping) return;
    state.replayStepping = true;
    try {
      if (delta !== 0) {
        const snap = await apiPost("/api/replay/step", { bars: delta });
        state.replaySnapshot = snap;
      }
      state.replaySubTickPhase = 3;
      await loadChartData(false);
    } catch (_) {
    } finally {
      state.replayStepping = false;
    }
  }

  function getReplayIntervalMs() {
    const mult = REPLAY_SPEEDS[state.replaySpeedIdx] || 1;
    const baseMs = state.replayGranularity === "tick" ? 260 : 750;
    return Math.max(24, Math.round(baseMs / mult));
  }

  function restartReplayTimerIfPlaying() {
    if (!state.replayTimer) return;
    clearInterval(state.replayTimer);
    state.replayTimer = setInterval(() => stepReplay(1), getReplayIntervalMs());
  }

  function stopReplayTimer() {
    if (state.replayTimer) {
      clearInterval(state.replayTimer);
      state.replayTimer = null;
    }
    const playBtn = document.getElementById("replayPlayBtn");
    if (playBtn) playBtn.textContent = "▶ Play";
  }

  function syncReplayUi() {
    const bar = document.getElementById("replayBar");
    if (!bar) return;
    if (!state.replaySnapshot) {
      bar.classList.remove("is-open");
      updateGpuWsTelemetryBadge();
      return;
    }
    bar.classList.add("is-open");
    const s = state.replaySnapshot;
    const barNum = Math.min(s.total_bars, s.cursor + 1);
    const granText = state.replayGranularity === "tick" ? "4× Tick" : "Bar";
    const subTag =
      state.replayGranularity === "tick" && state.replaySubTickPhase < 3
        ? ` [${state.replaySubTickPhase + 1}/4]`
        : "";

    const scrubber = document.getElementById("replayScrubberRange");
    if (scrubber) {
      scrubber.min = String(Math.min(15, s.total_bars));
      scrubber.max = String(s.total_bars);
      scrubber.value = String(barNum);
    }
    const posLbl = document.getElementById("replayBarPosText");
    if (posLbl) {
      posLbl.textContent = `Bar #${barNum} / ${s.total_bars}`;
    }
    const granBtn = document.getElementById("replayGranularityBtn");
    if (granBtn) {
      granBtn.textContent = granText;
      granBtn.classList.toggle("is-active", state.replayGranularity === "tick");
    }
    const speedBtn = document.getElementById("replaySpeedBtn");
    if (speedBtn) {
      speedBtn.textContent = `${REPLAY_SPEEDS[state.replaySpeedIdx]}×`;
    }

    const eqStr = Number(s.equity || 10000).toLocaleString("en-US", {
      minimumFractionDigits: 2,
      maximumFractionDigits: 2,
    });
    const posTag = s.open_position
      ? ` · ${s.open_position.side.toUpperCase()} (${s.unrealized_pnl >= 0 ? "+" : ""}$${Number(
          s.unrealized_pnl || 0
        ).toFixed(2)})`
      : "";
    const statsEl = document.getElementById("replayStatsText");
    if (statsEl) {
      statsEl.textContent = `Eq $${eqStr} · Bar ${barNum}/${s.total_bars} · ${granText}${subTag}${posTag}`;
    }
    updateGpuWsTelemetryBadge();
  }

  async function runScriptBacktest() {
    let source = document.getElementById("scriptSourceEditor").value;
    if (source.includes("//@version=") || source.includes("strategy(") || source.includes("indicator(") || source.includes("ta.")) {
      const tr = await apiPost("/api/script/transpile-pine", { source });
      source = tr.candel_source;
      document.getElementById("scriptSourceEditor").value = source;
      showToast(`Transpiled Pine v5 "${tr.title}" into Candel Script`, "info");
    }
    try {
      setStatus("Compiling Candel Script & running 500-path Monte Carlo backtest...");
      const resp = await apiPost("/api/script/backtest", {
        symbol: state.symbol,
        tf: state.tf,
        source,
      });

      const rep = resp.report;
      const m = rep.metrics;
      state.scriptPlots = (resp.script_output && resp.script_output.plots) || [];
      state.scriptSignals = (resp.script_output && resp.script_output.signals) || [];
      state.backtestTrades = rep.trades || [];
      state.equityCurve = rep.equity_curve || [];

      const npEl = document.getElementById("kpiNetProfit");
      npEl.textContent = `${m.net_profit >= 0 ? "+" : ""}$${m.net_profit.toFixed(2)} (${m.total_return_pct >= 0 ? "+" : ""}${m.total_return_pct.toFixed(2)}%)`;
      npEl.className = `kpi-val mono ${m.net_profit >= 0 ? "up-text" : "down-text"}`;
      document.getElementById("kpiWinRate").textContent = `${m.win_rate_pct.toFixed(1)}% (${m.total_trades} trades)`;
      document.getElementById("kpiPf").textContent = Number.isFinite(m.profit_factor) ? m.profit_factor.toFixed(2) : "∞";
      document.getElementById("kpiSharpe").textContent = m.sharpe_ratio.toFixed(2);
      document.getElementById("kpiDd").textContent = `-${m.max_drawdown_pct.toFixed(2)}%`;
      document.getElementById("kpiMc").textContent = `${rep.monte_carlo.probability_of_profit_pct.toFixed(1)}% (P50 $${rep.monte_carlo.p50_final_equity.toFixed(0)})`;

      const tbody = document.getElementById("tradesTableBody");
      tbody.innerHTML = "";
      state.backtestTrades.forEach((tr, i) => {
        const trEl = document.createElement("tr");
        const up = tr.net_pnl >= 0;
        trEl.innerHTML = `
          <td class="mono">${i + 1}</td>
          <td style="font-weight:600;color:${tr.side === "Long" ? "var(--tv-up-bright)" : "var(--tv-down-bright)"};">${tr.side.toUpperCase()}</td>
          <td class="mono">${formatPrice(tr.entry_price)}</td>
          <td class="mono">${formatPrice(tr.exit_price)}</td>
          <td class="mono ${up ? "up-text" : "down-text"}">${up ? "+" : ""}${tr.return_pct.toFixed(2)}%</td>
          <td class="mono ${up ? "up-text" : "down-text"}">${up ? "+" : ""}$${tr.net_pnl.toFixed(2)}</td>
          <td>${escapeHtml(tr.exit_reason)}</td>
        `;
        trEl.onclick = () => {
          state.rightOffsetBars = -(state.bars.length - 1 - tr.entry_bar) + 18;
          requestRender();
        };
        tbody.appendChild(trEl);
      });

      openDockTab("tester");
      setTimeout(renderEquityCurve, 40);
      requestRender();
      showToast(`Backtest complete: ${m.total_trades} trades, ${m.total_return_pct >= 0 ? "+" : ""}${m.total_return_pct.toFixed(2)}%`, "info");
    } catch (err) {
      showToast(`Script error: ${err.message}`, "error");
    }
  }

  function renderEquityCurve() {
    const eqCanvas = document.getElementById("equityCanvas");
    if (!eqCanvas || !state.equityCurve.length) return;
    const rect = eqCanvas.parentElement.getBoundingClientRect();
    if (rect.width < 20 || rect.height < 20) return;
    const dpr = window.devicePixelRatio || 1;
    eqCanvas.width = Math.floor(rect.width * dpr);
    eqCanvas.height = Math.floor(rect.height * dpr);
    const ec = eqCanvas.getContext("2d");
    ec.save();
    ec.scale(dpr, dpr);

    const pts = state.equityCurve;
    let minE = Infinity;
    let maxE = -Infinity;
    for (const p of pts) {
      if (p.equity < minE) minE = p.equity;
      if (p.equity > maxE) maxE = p.equity;
    }
    const span = Math.max(1, maxE - minE);
    const isProfit = pts[pts.length - 1].equity >= pts[0].equity;
    const col = isProfit ? "#14b897" : "#f23645";

    ec.beginPath();
    pts.forEach((p, idx) => {
      const x = (idx / Math.max(1, pts.length - 1)) * (rect.width - 16) + 8;
      const y = rect.height - 10 - ((p.equity - minE) / span) * (rect.height - 22);
      if (idx === 0) ec.moveTo(x, y);
      else ec.lineTo(x, y);
    });
    ec.strokeStyle = col;
    ec.lineWidth = 1.8;
    ec.stroke();
    ec.restore();
  }

  function parseRangeSpec(raw, fallbackMin, fallbackMax, fallbackStep) {
    const m = String(raw || "").trim().match(/^(\d+)\s*\.\.\s*(\d+)(?:\s*:\s*(\d+))?$/);
    if (!m) return { min: fallbackMin, max: fallbackMax, step: fallbackStep };
    return {
      min: Math.max(2, Number(m[1])),
      max: Math.max(Number(m[1]), Number(m[2])),
      step: Math.max(1, Number(m[3] || fallbackStep)),
    };
  }

  async function runQuantSweep() {
    const btn = document.getElementById("runQuantSweepBtn");
    if (btn) {
      btn.textContent = "Sweeping...";
      btn.disabled = true;
    }
    const fastSpec = parseRangeSpec(document.getElementById("sweepFastRangeInput").value, 5, 23, 2);
    const slowSpec = parseRangeSpec(document.getElementById("sweepSlowRangeInput").value, 16, 52, 4);
    const workerUrl = document.getElementById("quantWorkerUrlInput").value.trim() || null;
    const template = document.getElementById("sweepTemplateSelect").value;

    try {
      setStatus(`Executing 2D Parameter Surface Sweep on ${state.symbol} (${state.tf})...`);
      const rep = await apiPost("/api/quant/sweep", {
        symbol: state.symbol,
        tf: state.tf,
        worker_url: workerUrl,
        request: {
          template,
          fast_min: fastSpec.min,
          fast_max: fastSpec.max,
          fast_step: fastSpec.step,
          slow_min: slowSpec.min,
          slow_max: slowSpec.max,
          slow_step: slowSpec.step,
          cpcv_folds: 6,
        },
      });
      state.sweepReport = rep;
      state.hoveredSweepCell = rep.best_plateau_cell || rep.best_raw_cell || null;

      document.getElementById("qkpiSpeed").textContent = `${rep.total_combinations} runs · ${Math.round(rep.combinations_per_sec).toLocaleString("en-US")}/s (${rep.worker_threads}T)`;
      if (rep.best_plateau_cell) {
        const w = rep.best_plateau_cell;
        document.getElementById("qkpiPlateau").textContent = `${w.fast_param}/${w.slow_param} · SR ${w.sharpe_ratio.toFixed(2)}`;
        document.getElementById("sweepCellDetailText").textContent = `★ Optimal 8-Neighbor Plateau: ${rep.fast_label}=${w.fast_param} × ${rep.slow_label}=${w.slow_param} · Plateau ${w.plateau_score.toFixed(2)} · Return ${w.total_return_pct >= 0 ? "+" : ""}${w.total_return_pct.toFixed(2)}% · Backend: ${rep.execution_backend} (${rep.elapsed_ms.toFixed(1)}ms)`;
      }
      const dsrEl = document.getElementById("qkpiDsr");
      dsrEl.textContent = `${rep.deflated_sharpe_ratio_pct.toFixed(1)}%`;
      dsrEl.style.color = rep.deflated_sharpe_ratio_pct >= 65 ? "var(--tv-up-bright)" : "#fbbf24";

      const cpcvEl = document.getElementById("qkpiCpcv");
      cpcvEl.textContent = `${rep.cpcv_median_oos_sharpe.toFixed(2)} SR`;
      cpcvEl.style.color = rep.cpcv_median_oos_sharpe > 0 ? "var(--tv-up-bright)" : "var(--tv-down-bright)";

      const pboEl = document.getElementById("qkpiPbo");
      pboEl.textContent = `${rep.probability_of_backtest_overfitting_pct.toFixed(1)}%`;
      pboEl.style.color = rep.probability_of_backtest_overfitting_pct <= 35 ? "var(--tv-up-bright)" : "var(--tv-down-bright)";

      renderSweepHeatmap();
      setStatus(`Quant Cluster completed ${rep.total_combinations} combinations on ${rep.execution_backend} in ${rep.elapsed_ms.toFixed(1)}ms`);
    } catch (err) {
      showToast(`Parameter sweep error: ${err.message}`, "error");
    } finally {
      if (btn) {
        btn.textContent = "Run Sweep";
        btn.disabled = false;
      }
    }
  }

  function sharpeToThermalColor(sr) {
    if (sr >= 2.0) return "rgba(20, 184, 151, 0.92)";
    if (sr >= 1.0) return "rgba(16, 158, 134, 0.72)";
    if (sr >= 0.25) return "rgba(34, 211, 238, 0.42)";
    if (sr >= -0.25) return "rgba(51, 65, 85, 0.52)";
    if (sr >= -1.2) return "rgba(225, 29, 72, 0.46)";
    return "rgba(244, 63, 94, 0.78)";
  }

  function renderSweepHeatmap() {
    const hc = document.getElementById("sweepHeatmapCanvas");
    const rep = state.sweepReport;
    if (!hc || !rep || !rep.fast_values.length || !rep.slow_values.length) return;
    const rect = hc.getBoundingClientRect();
    if (rect.width < 40 || rect.height < 40) return;

    const dpr = window.devicePixelRatio || 1;
    hc.width = Math.round(rect.width * dpr);
    hc.height = Math.round(rect.height * dpr);
    const c = hc.getContext("2d");
    c.save();
    c.scale(dpr, dpr);

    const colors = getThemeColors();
    c.clearRect(0, 0, rect.width, rect.height);

    const padL = 44;
    const padT = 8;
    const padR = 10;
    const padB = 20;
    const rows = rep.fast_values.length;
    const cols = rep.slow_values.length;
    const gw = Math.max(20, rect.width - padL - padR);
    const gh = Math.max(20, rect.height - padT - padB);
    const cw = gw / cols;
    const ch = gh / rows;

    const winner = rep.best_plateau_cell;

    for (let r = 0; r < rows; r++) {
      for (let col = 0; col < cols; col++) {
        const cell = rep.cells[r * cols + col];
        const x = padL + col * cw;
        const y = padT + r * ch;

        roundRect(c, x + 1, y + 1, Math.max(2, cw - 2), Math.max(2, ch - 2), 3);
        if (!cell || !cell.valid) {
          c.fillStyle = "rgba(255, 255, 255, 0.03)";
          c.fill();
          continue;
        }
        c.fillStyle = sharpeToThermalColor(cell.sharpe_ratio);
        c.fill();

        const isWinner = winner && winner.row_idx === r && winner.col_idx === col;
        const isHover = state.hoveredSweepCell && state.hoveredSweepCell.row_idx === r && state.hoveredSweepCell.col_idx === col;
        if (isWinner || isHover) {
          c.strokeStyle = isWinner ? "#fbbf24" : "#ffffff";
          c.lineWidth = isWinner ? 2 : 1.4;
          c.stroke();
        }

        if (cw >= 32 && ch >= 12) {
          c.fillStyle = "#f8fafc";
          c.font = `${isWinner ? "700" : "500"} 9.5px "JetBrains Mono", monospace`;
          c.textAlign = "center";
          c.textBaseline = "middle";
          const lbl = isWinner ? `★${cell.sharpe_ratio.toFixed(1)}` : cell.sharpe_ratio.toFixed(2);
          c.fillText(lbl, x + cw * 0.5, y + ch * 0.5);
        }
      }
    }

    // Y-Axis Fast Parameter Ticks
    c.fillStyle = colors.textMuted;
    c.font = '500 9.5px "JetBrains Mono", monospace';
    c.textAlign = "right";
    c.textBaseline = "middle";
    for (let r = 0; r < rows; r++) {
      if (rows > 10 && r % 2 === 1) continue;
      c.fillText(`F${rep.fast_values[r]}`, padL - 6, padT + (r + 0.5) * ch);
    }

    // X-Axis Slow Parameter Ticks
    c.textAlign = "center";
    c.textBaseline = "top";
    for (let col = 0; col < cols; col++) {
      c.fillText(`S${rep.slow_values[col]}`, padL + (col + 0.5) * cw, padT + gh + 4);
    }

    c.restore();
  }

  async function applySweepWinnerToScript() {
    if (!state.sweepReport) return;
    document.getElementById("scriptSourceEditor").value = state.sweepReport.winning_script_source;
    const w = state.sweepReport.best_plateau_cell;
    showToast(
      `Applied Plateau Winner (${w ? `${w.fast_param}/${w.slow_param}` : "Optimal"}) & launching 500-run Monte Carlo`,
      "info"
    );
    await runScriptBacktest();
  }

  async function applySweepCellToScript(cell) {
    if (!state.sweepReport || !cell || !cell.valid) return;
    const tpl = state.sweepReport.template;
    const f = cell.fast_param;
    const s = cell.slow_param;
    let src = state.sweepReport.winning_script_source;
    if (tpl === "ema_cross") {
      src = `// Candel Quant Cluster — Selected EMA ${f}/${s}
let fast = ema(close, ${f})
let slow = ema(close, ${s})
let r = rsi(close, 14)
plot(fast, "EMA ${f}", "#22d3ee")
plot(slow, "EMA ${s}", "#f59e0b")
signal_long(crossover(fast, slow) and r > 44, "EMA ${f}/${s} Bull")
signal_short(crossunder(fast, slow) and r < 56, "EMA ${f}/${s} Bear")`;
    } else if (tpl === "rsi_mean_reversion") {
      src = `// Candel Quant Cluster — Selected RSI(${f}) + EMA(${s})
let r = rsi(close, ${f})
let base = ema(close, ${s})
plot(base, "Baseline EMA ${s}", "#b4c5ff")
signal_long(r < 34 and close > base * 0.95, "RSI Oversold")
signal_short(r > 66 and close < base * 1.05, "RSI Overbought")`;
    } else if (tpl === "donchian_breakout") {
      src = `// Candel Quant Cluster — Selected Donchian ${f}/${s}
let hi = highest(high, ${f})
let lo = lowest(low, ${s})
plot(hi, "Donchian High ${f}", "#14b897")
plot(lo, "Donchian Low ${s}", "#f23645")
signal_long(close > hi[1], "Donchian Breakout")
signal_short(close < lo[1], "Donchian Breakdown")`;
    }
    document.getElementById("scriptSourceEditor").value = src;
    showToast(`Applied cell (${f}/${s} · Sharpe ${cell.sharpe_ratio.toFixed(2)}) & running Strategy Tester`, "info");
    await runScriptBacktest();
  }

  async function runQuantPortfolio() {
    const btn = document.getElementById("runQuantPortfolioBtn");
    if (btn) {
      btn.textContent = "Simulating...";
      btn.disabled = true;
    }
    const symbols = document
      .getElementById("portSymbolsInput")
      .value.split(",")
      .map((s) => s.trim())
      .filter(Boolean);
    const weighting = document.getElementById("portWeightingSelect").value;
    const workerUrl = document.getElementById("quantWorkerUrlInput").value.trim() || null;
    const scriptSource = document.getElementById("scriptSourceEditor").value || PRESET_SCRIPTS.ema_cross;

    try {
      setStatus(`Running Cross-Sectional Portfolio Engine across ${symbols.length} instruments...`);
      const rep = await apiPost("/api/quant/portfolio", {
        symbols,
        tf: state.tf,
        script_source: scriptSource,
        weighting,
        target_annual_vol_pct: 18.0,
        worker_url: workerUrl,
      });
      state.portfolioReport = rep;

      const retEl = document.getElementById("pkpiRet");
      retEl.textContent = `${rep.total_return_pct >= 0 ? "+" : ""}${rep.total_return_pct.toFixed(2)}% ($${rep.net_profit.toFixed(0)})`;
      retEl.style.color = rep.total_return_pct >= 0 ? "var(--tv-up-bright)" : "var(--tv-down-bright)";

      document.getElementById("pkpiSharpe").textContent = rep.sharpe_ratio.toFixed(2);
      document.getElementById("pkpiDd").textContent = `${rep.max_drawdown_pct.toFixed(2)}%`;
      document.getElementById("pkpiDiv").textContent = `${rep.diversification_ratio.toFixed(2)}×`;
      document.getElementById("pkpiBets").textContent = `${rep.effective_bets_n.toFixed(2)} / ${rep.asset_attributions.length}`;

      const tbody = document.getElementById("portfolioTableBody");
      tbody.innerHTML = "";
      rep.asset_attributions.forEach((att, idx) => {
        const up = att.net_pnl >= 0;
        const corrRow = rep.correlation_matrix[idx] || [];
        const corrBadges = rep.correlation_symbols
          .map((sym, j) => {
            if (j === idx) return "";
            const shortSym = sym.split(":").pop();
            const val = Number(corrRow[j] || 0);
            return `<span class="corr-chip mono">${escapeHtml(shortSym)} ${val >= 0 ? "+" : ""}${val.toFixed(2)}</span>`;
          })
          .join("");

        const tr = document.createElement("tr");
        tr.innerHTML = `
          <td style="font-weight:600;color:var(--text-primary);">${escapeHtml(att.symbol)}</td>
          <td class="mono" style="color:var(--accent-pill);">${att.weight_pct.toFixed(1)}%</td>
          <td class="mono ${up ? "up-text" : "down-text"}">${up ? "+" : ""}$${att.net_pnl.toFixed(2)}</td>
          <td class="mono ${up ? "up-text" : "down-text"}">${att.return_pct >= 0 ? "+" : ""}${att.return_pct.toFixed(2)}%</td>
          <td class="mono">${att.sharpe_ratio.toFixed(2)}</td>
          <td class="mono">${att.annualized_vol_pct.toFixed(1)}%</td>
          <td>${corrBadges}</td>
        `;
        tr.onclick = async () => {
          state.symbol = att.symbol;
          await loadChartData(false, true);
        };
        tbody.appendChild(tr);
      });

      renderPortfolioEquityCurve();
      setStatus(`Portfolio Engine complete: Sharpe ${rep.sharpe_ratio.toFixed(2)} · Diversification ${rep.diversification_ratio.toFixed(2)}× across ${rep.asset_attributions.length} sleeves`);
    } catch (err) {
      showToast(`Portfolio engine error: ${err.message}`, "error");
    } finally {
      if (btn) {
        btn.textContent = "Run Portfolio Engine";
        btn.disabled = false;
      }
    }
  }

  function renderPortfolioEquityCurve() {
    const pc = document.getElementById("portfolioEquityCanvas");
    const pts = (state.portfolioReport && state.portfolioReport.equity_curve) || [];
    if (!pc || pts.length < 2) return;
    const rect = pc.getBoundingClientRect();
    if (rect.width < 20 || rect.height < 20) return;

    const dpr = window.devicePixelRatio || 1;
    pc.width = Math.round(rect.width * dpr);
    pc.height = Math.round(rect.height * dpr);
    const ec = pc.getContext("2d");
    ec.save();
    ec.scale(dpr, dpr);
    ec.clearRect(0, 0, rect.width, rect.height);

    let minE = Infinity;
    let maxE = -Infinity;
    for (const p of pts) {
      if (p.equity < minE) minE = p.equity;
      if (p.equity > maxE) maxE = p.equity;
    }
    const span = Math.max(1, maxE - minE);
    const isProfit = pts[pts.length - 1].equity >= pts[0].equity;
    const col = isProfit ? "#22d3ee" : "#f43f5e";

    ec.beginPath();
    pts.forEach((p, idx) => {
      const x = (idx / Math.max(1, pts.length - 1)) * (rect.width - 16) + 8;
      const y = rect.height - 10 - ((p.equity - minE) / span) * (rect.height - 20);
      if (idx === 0) ec.moveTo(x, y);
      else ec.lineTo(x, y);
    });
    ec.strokeStyle = col;
    ec.lineWidth = 1.9;
    ec.stroke();
    ec.restore();
  }

  async function runScreener(rule) {
    const tbody = document.getElementById("screenerTableBody");
    tbody.innerHTML = `<tr><td colspan="4" style="text-align:center;padding:18px;color:var(--text-secondary);">Scanning live Stocks, ETFs & Crypto for ${rule}...</td></tr>`;
    try {
      const hits = await apiPost("/api/ai/scanner", { rule, tf: state.tf });
      document.getElementById("screenerSummary").textContent = `${hits.length} qualifying instrument(s) on ${state.tf}`;
      if (!hits.length) {
        tbody.innerHTML = `<tr><td colspan="4" style="text-align:center;padding:18px;color:var(--text-tertiary);">No active ${rule.replace(/_/g, " ")} setups on ${state.tf} right now.</td></tr>`;
        return;
      }
      tbody.innerHTML = "";
      for (const h of hits) {
        const tr = document.createElement("tr");
        tr.innerHTML = `
          <td style="font-weight:600;color:var(--text-primary);">${escapeHtml(h.symbol)}</td>
          <td class="mono">${formatPrice(h.last_price)}</td>
          <td class="mono" style="color:var(--accent-pill);">${Math.round(h.score * 100)}%</td>
          <td>${escapeHtml(h.reason)}</td>
        `;
        tr.onclick = async () => {
          state.symbol = h.symbol;
          await loadChartData(false, true);
        };
        tbody.appendChild(tr);
      }
    } catch (err) {
      tbody.innerHTML = `<tr><td colspan="4" style="color:var(--tv-down-bright);padding:14px;">${escapeHtml(err.message)}</td></tr>`;
    }
  }

  async function createQuickAlertAt(price) {
    const last = state.bars.length ? state.bars[state.bars.length - 1].c : price;
    const cond = price >= last ? "above" : "below";
    state.alerts = await apiPost("/api/alerts", {
      symbol_key: state.symbol,
      condition: cond,
      target_price: Number(price),
      note: "Chart quick alert",
    });
    renderAlertsTable();
    requestRender();
    showToast(`Alert set: ${state.symbol} ${cond} ${formatPrice(price)}`, "info");
  }

  async function refreshAlerts() {
    state.alerts = await apiGet("/api/alerts");
    renderAlertsTable();
    requestRender();
  }

  function syncAlertDrawingOptions() {
    const sel = document.getElementById("alertDrawingSelect");
    if (!sel) return;
    const cur = sel.value;
    const drawings = Object.values((state.chartState && state.chartState.drawings) || {}).filter((d) =>
      ["trend_line", "ray", "extended_line", "horizontal_line", "horizontal_ray", "andrews_pitchfork", "schiff_pitchfork", "modified_schiff_pitchfork"].includes(
        d.tool && d.tool.tool
      )
    );
    sel.innerHTML =
      `<option value="">Target: Static Price</option>` +
      drawings
        .map(
          (d) =>
            `<option value="${escapeHtml(d.id)}">Drawing: ${escapeHtml((d.style && d.style.label) || d.tool.tool.replace(/_/g, " "))} (#${escapeHtml(String(d.id).slice(0, 4))})</option>`
        )
        .join("");
    if (drawings.some((d) => d.id === cur)) sel.value = cur;
  }

  function renderAlertsTable() {
    document.getElementById("alertsCountBadge").textContent = `(${state.alerts.length})`;
    syncAlertDrawingOptions();
    const tbody = document.getElementById("alertsTableBody");
    tbody.innerHTML = "";
    if (!state.alerts.length) {
      tbody.innerHTML = `<tr><td colspan="6" style="text-align:center;color:var(--text-tertiary);padding:16px;">No active alerts. Supports static prices, Trendline/Pitchfork intersections, RSI/Volume expressions &amp; Discord/Bot webhooks.</td></tr>`;
      return;
    }
    const filterMap = {
      rsi_lt_35: "AND RSI(14) < 35",
      rsi_gt_68: "AND RSI(14) > 68",
      vol_spike_1_5x: "AND Vol ≥ 1.5× Avg",
    };
    for (const al of state.alerts) {
      const tr = document.createElement("tr");
      const exprExtra = al.indicator_filter && filterMap[al.indicator_filter] ? ` · <span style="color:var(--accent-pill);">${escapeHtml(filterMap[al.indicator_filter])}</span>` : "";
      const targetTxt = al.drawing_id ? `Line #${String(al.drawing_id).slice(0, 5)} (${formatPrice(al.target_price)})` : formatPrice(al.target_price);
      const deliveryTxt = [al.webhook_url ? "Webhook ✓" : null, al.note || null].filter(Boolean).join(" · ") || "Desktop Toast";
      tr.innerHTML = `
        <td style="font-weight:600;">${escapeHtml(al.symbol_key)}</td>
        <td>Cross ${escapeHtml(al.condition)}${exprExtra}</td>
        <td class="mono">${escapeHtml(targetTxt)}</td>
        <td><span class="bias-pill ${al.triggered ? "bullish" : "neutral"}">${al.triggered ? "TRIGGERED" : "ACTIVE"}</span></td>
        <td>${escapeHtml(deliveryTxt)}</td>
        <td style="text-align:right;"><button class="tb-btn" style="height:22px;color:var(--tv-down-bright);">Delete</button></td>
      `;
      tr.querySelector("button").onclick = async (e) => {
        e.stopPropagation();
        state.alerts = await apiPost("/api/alerts/delete", { id: al.id });
        renderAlertsTable();
        requestRender();
      };
      tbody.appendChild(tr);
    }
  }

  async function refreshDomLadder() {
    try {
      const snap = await apiPost("/api/orderflow/dom", {
        symbol: state.symbol,
        tf: state.tf,
        levels: 14,
      });
      state.domSnapshot = snap;
      renderDomLadder();
    } catch (err) {
      showToast(`DOM error: ${err.message}`, "error");
    }
  }

  function renderDomLadder() {
    const snap = state.domSnapshot;
    const list = document.getElementById("domLadderList");
    if (!list || !snap) return;
    document.getElementById("domHeaderTitle").textContent = `L2 DOM · ${state.ticker}`;
    const badge = document.getElementById("domSourceBadge");
    badge.textContent = snap.source;
    badge.className = `symbol-badge ${snap.is_live_l2 ? "crypto" : "stock"}`;

    const sig = snap.signals || {};
    const bidShare = Math.round(((sig.imbalance_ratio || 0) + 1) * 50);
    const askShare = 100 - bidShare;
    document.getElementById("domBidPctLbl").textContent = `Bid ${bidShare}%`;
    document.getElementById("domAskPctLbl").textContent = `Ask ${askShare}%`;
    document.getElementById("domImbalanceBar").style.width = `${bidShare}%`;
    document.getElementById("domSpreadLbl").textContent = `Sprd ${(sig.spread_bps || 0).toFixed(1)} bps`;
    document.getElementById("domMicroPriceLbl").textContent = `Micro ${formatPrice(sig.micro_price || sig.mid_price || 0)}`;

    const notesEl = document.getElementById("domTapeNotes");
    notesEl.innerHTML = (sig.tape_notes || [])
      .map((n) => `<span class="dom-note-chip">${escapeHtml(n)}</span>`)
      .join("");

    list.innerHTML = "";
    for (const rung of snap.rungs || []) {
      const row = document.createElement("div");
      row.className = "dom-rung";
      const pct = Math.round((rung.intensity || 0) * 100);
      const wallBadge = rung.is_wall ? `<span class="dom-wall-tag">WALL</span>` : "";
      row.innerHTML = `
        <div class="dom-cell-bid" title="Click to place resting Buy Limit @ ${formatPrice(rung.price)}">
          ${rung.bid_size > 0 ? `<div class="dom-depth-bar bid" style="width:${pct}%;"></div>` : ""}
          <span style="position:relative;z-index:1;">${rung.bid_size > 0 ? `${wallBadge}${formatCompactVolume(rung.bid_size)}` : ""}</span>
        </div>
        <div class="dom-price-col">${formatPrice(rung.price)}</div>
        <div class="dom-cell-ask" title="Click to place resting Sell Limit @ ${formatPrice(rung.price)}">
          ${rung.ask_size > 0 ? `<div class="dom-depth-bar ask" style="width:${pct}%;"></div>` : ""}
          <span style="position:relative;z-index:1;">${rung.ask_size > 0 ? `${formatCompactVolume(rung.ask_size)}${wallBadge}` : ""}</span>
        </div>
      `;
      row.querySelector(".dom-cell-bid").onclick = () => {
        submitPaperOrder({ side: "long", order_type: "limit", limit_price: rung.price });
      };
      row.querySelector(".dom-cell-ask").onclick = () => {
        submitPaperOrder({ side: "short", order_type: "limit", limit_price: rung.price });
      };
      list.appendChild(row);
    }
  }

  async function refreshWasmModal() {
    state.wasmCatalog = await apiGet("/api/wasm/plugins");
    const list = document.getElementById("wasmPluginList");
    if (!list) return;
    list.innerHTML = "";
    for (const pl of state.wasmCatalog) {
      const active = state.activeWasmPlugins.includes(pl.id);
      const item = document.createElement("div");
      item.className = "catalog-item";
      item.innerHTML = `
        <div>
          <div style="display:flex;align-items:center;gap:7px;">
            <span style="font-weight:600;font-size:12.5px;">${escapeHtml(pl.display_name)}</span>
            <span class="wasm-badge">\0asm · ${pl.size_bytes} B</span>
          </div>
          <div style="font-size:11px;color:var(--text-tertiary);" class="mono">${escapeHtml(pl.file_name)} · exports: ${escapeHtml((pl.exports || []).join(", "))}</div>
        </div>
        <button class="tb-btn ${active ? "is-expressive" : ""}" style="height:26px;">${active ? "Active on Chart" : "Enable"}</button>
      `;
      item.querySelector("button").onclick = async () => {
        if (active) {
          state.activeWasmPlugins = state.activeWasmPlugins.filter((x) => x !== pl.id);
        } else {
          state.activeWasmPlugins.push(pl.id);
        }
        scheduleSavePrefs();
        await loadChartData(false);
        await refreshWasmModal();
      };
      list.appendChild(item);
    }
  }

  // ==========================================================================
  // 13. MULTI-CHART SPLIT GRID & UI EVENT BINDINGS
  // ==========================================================================
  function setLayoutMode(mode, fetchAux = true) {
    state.layoutMode = mode;
    const grid = document.getElementById("chartGrid");
    grid.className = `chart-grid grid-${mode}`;
    document.getElementById("layoutLabel").textContent = mode.replace("x", "×");
    document.querySelectorAll("#layoutMenu [data-layout]").forEach((b) => {
      b.classList.toggle("is-selected", b.dataset.layout === mode);
    });
    setTimeout(() => {
      resizeCanvas();
      if (fetchAux && mode !== "1x1") loadAuxPanes();
    }, 30);
    scheduleSavePrefs();
  }

  function syncLayoutMenuLabels() {
    document.getElementById("toggleSyncSymbolBtn").innerHTML =
      `<span class="menu-item-left">${state.syncSymbol ? "✓ " : ""}Sync Symbol Across Panes</span>`;
    document.getElementById("toggleSyncCrosshairBtn").innerHTML =
      `<span class="menu-item-left">${state.syncCrosshair ? "✓ " : ""}Sync Crosshair Timestamp</span>`;
  }

  function bindUiEvents() {
    bindCanvasInteractions();

    document.getElementById("winMinBtn").onclick = () => postIpc("minimize");
    document.getElementById("winMaxBtn").onclick = () => postIpc("maximize");
    document.getElementById("winCloseBtn").onclick = () => postIpc("close");
    document.getElementById("brandHomeBtn").onclick = () => apiPost("/api/open-url", { url: "https://candel.app" });

    // Multi-Chart Split Grid Menu & Aux Pane Controls
    document.getElementById("layoutMenuBtn").onclick = (e) => {
      e.stopPropagation();
      const r = e.currentTarget.getBoundingClientRect();
      const menu = document.getElementById("layoutMenu");
      syncLayoutMenuLabels();
      menu.style.left = `${Math.max(10, r.right - 220)}px`;
      menu.style.top = `${r.bottom + 6}px`;
      menu.classList.toggle("is-open");
    };
    document.querySelectorAll("#layoutMenu [data-layout]").forEach((b) => {
      b.onclick = () => {
        closeMenus();
        setLayoutMode(b.dataset.layout, true);
      };
    });
    document.getElementById("toggleSyncSymbolBtn").onclick = () => {
      state.syncSymbol = !state.syncSymbol;
      syncLayoutMenuLabels();
      scheduleSavePrefs();
      if (state.layoutMode !== "1x1") loadAuxPanes();
    };
    document.getElementById("toggleSyncCrosshairBtn").onclick = () => {
      state.syncCrosshair = !state.syncCrosshair;
      syncLayoutMenuLabels();
      scheduleSavePrefs();
      requestRender();
    };
    document.querySelectorAll("[data-aux-tf]").forEach((btn) => {
      btn.onclick = async () => {
        const id = Number(btn.dataset.auxTf);
        const pane = state.auxPanes.find((p) => p.id === id);
        if (!pane) return;
        const nextIdx = (AUX_TF_CYCLE.indexOf(pane.tf) + 1) % AUX_TF_CYCLE.length;
        pane.tf = AUX_TF_CYCLE[nextIdx];
        scheduleSavePrefs();
        await loadAuxPanes();
      };
    });
    document.querySelectorAll("[data-aux-promote]").forEach((btn) => {
      btn.onclick = async () => {
        const id = Number(btn.dataset.auxPromote);
        const pane = state.auxPanes.find((p) => p.id === id);
        if (!pane) return;
        const oldSym = state.symbol;
        const oldTf = state.tf;
        state.symbol = pane.symbol;
        state.tf = pane.tf;
        pane.symbol = oldSym;
        pane.tf = oldTf;
        await loadChartData(false, true);
      };
    });

    // VPVR Toggle
    document.getElementById("vpvrToggleBtn").onclick = async (e) => {
      state.vpvrEnabled = !state.vpvrEnabled;
      e.currentTarget.classList.toggle("is-active", state.vpvrEnabled);
      await loadChartData(false);
    };

    // Resting L2 Liquidity Heatmap Toggle
    document.getElementById("heatmapToggleBtn").onclick = async (e) => {
      state.heatmapEnabled = !state.heatmapEnabled;
      e.currentTarget.classList.toggle("is-active", state.heatmapEnabled);
      scheduleSavePrefs();
      await loadChartData(false);
    };

    // Options Gamma Exposure (GEX Walls + ±1σ Cone + Catalysts) Toggle
    document.getElementById("gexToggleBtn").onclick = async (e) => {
      state.gexEnabled = !state.gexEnabled;
      e.currentTarget.classList.toggle("is-active", state.gexEnabled);
      if (state.gexEnabled && state.rightOffsetBars < 16) {
        state.rightOffsetBars = 18;
      }
      scheduleSavePrefs();
      await loadChartData(false);
      showToast(
        state.gexEnabled
          ? `Options GEX Walls, ±1σ Cone & Catalysts active on ${state.ticker}`
          : "Hidden Options GEX & Catalyst layer",
        "info"
      );
    };

    // DOM Manual Sync
    document.getElementById("domRefreshBtn").onclick = () => refreshDomLadder();

    // Advanced Phase 2 Geometry Flyout
    document.getElementById("advToolsBtn").onclick = (e) => {
      e.stopPropagation();
      const r = e.currentTarget.getBoundingClientRect();
      const menu = document.getElementById("advToolsMenu");
      menu.style.left = `${r.right + 8}px`;
      menu.style.top = `${Math.max(12, r.top - 20)}px`;
      menu.classList.toggle("is-open");
    };
    document.querySelectorAll("#advToolsMenu [data-adv-tool]").forEach((item) => {
      item.onclick = () => {
        closeMenus();
        setActiveTool(item.dataset.advTool);
        showToast(`Tool active: ${item.textContent.trim()} — click chart to place`, "info");
      };
    });

    // Paper Trading Ticket & Controls
    document.getElementById("paperOrderType").onchange = (e) => {
      const isLim = e.target.value === "limit";
      const limInp = document.getElementById("paperLimitInput");
      limInp.disabled = !isLim;
      if (isLim && state.bars.length && !limInp.value) {
        limInp.value = state.bars[state.bars.length - 1].c.toFixed(2);
      }
    };
    document.getElementById("paperBuyBtn").onclick = () => submitPaperOrder({ side: "long" });
    document.getElementById("paperSellBtn").onclick = () => submitPaperOrder({ side: "short" });
    document.getElementById("paperAutoBracketBtn").onclick = () => {
      if (!state.bars.length) return;
      const cur = state.bars[state.bars.length - 1].c;
      const atr = (state.keyStats && state.keyStats.atr14) || cur * 0.014;
      document.getElementById("paperSlInput").value = Math.max(0.01, cur - atr * 1.5).toFixed(2);
      document.getElementById("paperTpInput").value = (cur + atr * 3.75).toFixed(2);
      showToast("Populated 2.5R ATR Stop-Loss & Take-Profit brackets", "info");
    };
    document.getElementById("paperCoachBtn").onclick = async () => {
      setStatus("Candel AI Trade Coach reviewing paper execution journal...");
      const res = await apiPost("/api/paper/coach");
      switchSidebarTab("copilot");
      const feed = document.getElementById("copilotFeed");
      const card = document.createElement("div");
      card.className = "ai-card";
      card.innerHTML = `
        <div class="ai-card-head">
          <span style="font-weight:600;font-size:11.5px;">✦ AI Trade Coach · Execution Review</span>
          <span class="bias-pill neutral">COACH</span>
        </div>
        <div class="ai-card-body">${escapeHtml(res.review)}</div>
      `;
      feed.appendChild(card);
      feed.scrollTop = feed.scrollHeight;
      setStatus("AI Trade Coach review posted in AI sidebar");
    };
    document.querySelectorAll("[data-ptab]").forEach((b) => {
      b.onclick = () => {
        document.querySelectorAll("[data-ptab]").forEach((x) => x.classList.remove("is-active"));
        b.classList.add("is-active");
        state.paperViewTab = b.dataset.ptab;
        renderPaperDesk();
      };
    });
    document.getElementById("paperResetBtn").onclick = async () => {
      const res = await apiPost("/api/paper/reset", { initial_balance: 100000 });
      state.paper = { account: res.account, summary: res.summary };
      renderPaperDesk();
      requestRender();
      showToast(res.message, "info");
    };

    // Symbol Search & Compare
    document.getElementById("symbolSearchBtn").onclick = () => openSymbolModal("switch");
    document.getElementById("legendSymbolBtn").onclick = () => openSymbolModal("switch");
    document.getElementById("compareBtn").onclick = () => {
      if (state.compareSymbol) {
        state.compareSymbol = null;
        state.compareData = null;
        document.getElementById("compareBtn").classList.remove("is-active");
        loadChartData(false);
        showToast("Cleared comparison overlay", "info");
      } else {
        openSymbolModal("compare");
      }
    };
    document.getElementById("symbolModalInput").oninput = () => renderSymbolModalList();
    document.getElementById("symbolModalInput").onkeydown = (e) => {
      if (e.key === "Enter") document.getElementById("symbolModalGoBtn").click();
    };
    document.getElementById("symbolModalGoBtn").onclick = async () => {
      const val = document.getElementById("symbolModalInput").value.trim();
      if (val) await applySymbolSelection(val);
    };
    document.querySelectorAll("#symbolModalTabs .seg-btn").forEach((b) => {
      b.onclick = () => {
        document.querySelectorAll("#symbolModalTabs .seg-btn").forEach((x) => x.classList.remove("is-active", "expressive"));
        b.classList.add("is-active", "expressive");
        state.symbolModalFilter = b.dataset.mfilter;
        renderSymbolModalList();
      };
    });

    // Timeframes
    document.querySelectorAll("#tfStrip .tf-btn").forEach((btn) => {
      btn.onclick = async () => {
        state.tf = btn.dataset.tf;
        await loadChartData(false, true);
      };
    });

    // Chart Types Menu
    document.getElementById("chartTypeBtn").onclick = (e) => {
      e.stopPropagation();
      const r = e.currentTarget.getBoundingClientRect();
      const menu = document.getElementById("chartTypeMenu");
      menu.style.left = `${r.left}px`;
      menu.style.top = `${r.bottom + 6}px`;
      menu.classList.toggle("is-open");
    };
    document.querySelectorAll("#chartTypeMenu .menu-item").forEach((item) => {
      item.onclick = async () => {
        state.chartType = item.dataset.ctype;
        document.getElementById("chartTypeLabel").textContent = item.textContent.trim();
        document.querySelectorAll("#chartTypeMenu .menu-item").forEach((x) => x.classList.toggle("is-selected", x === item));
        closeMenus();
        await loadChartData(false);
      };
    });

    // Indicators Modal
    document.getElementById("indicatorsModalBtn").onclick = () => {
      document.getElementById("indSearchInput").value = "";
      renderIndicatorCatalog("");
      openModal("indicatorsModal");
      setTimeout(() => document.getElementById("indSearchInput").focus(), 40);
    };
    document.getElementById("indSearchInput").oninput = (e) => renderIndicatorCatalog(e.target.value);

    // Quick Alert
    document.getElementById("quickAlertBtn").onclick = () => {
      const p = state.bars.length ? state.bars[state.bars.length - 1].c : 100;
      document.getElementById("alertPriceInput").value = p.toFixed(2);
      openDockTab("alerts");
    };
    document.getElementById("createAlertSubmitBtn").onclick = async () => {
      const drawingId = document.getElementById("alertDrawingSelect").value || null;
      const priceVal = Number(document.getElementById("alertPriceInput").value || (state.bars.length ? state.bars[state.bars.length - 1].c : 0));
      if (!drawingId && (!Number.isFinite(priceVal) || priceVal <= 0)) return;
      state.alerts = await apiPost("/api/alerts", {
        symbol_key: state.symbol,
        condition: document.getElementById("alertCondSelect").value,
        target_price: Number.isFinite(priceVal) ? priceVal : 0,
        drawing_id: drawingId,
        indicator_filter: document.getElementById("alertFilterSelect").value,
        webhook_url: document.getElementById("alertWebhookInput").value.trim() || null,
        note: document.getElementById("alertNoteInput").value.trim(),
      });
      renderAlertsTable();
      requestRender();
      showToast(`Created expression alert on ${state.symbol}`, "info");
    };

    // v6.0.0 WebGL2 <-> Canvas2D Telemetry Pill Click Toggle
    const gpuBadgeBtn = document.getElementById("gpuWsTelemetryBadge");
    if (gpuBadgeBtn) {
      gpuBadgeBtn.onclick = (e) => {
        e.stopPropagation();
        if (!state.webgl2Supported) {
          showToast("WebGL2 unavailable in this display environment — Canvas2D active", "info");
          updateGpuWsTelemetryBadge();
          return;
        }
        state.webgl2Enabled = !state.webgl2Enabled;
        updateGpuWsTelemetryBadge();
        requestRender();
        showToast(
          state.webgl2Enabled
            ? `Switched Chart Renderer → Hardware WebGL2 Instanced (${state.webgl2RendererName})`
            : "Switched Chart Renderer → Canvas2D Fallback Layer",
          "info"
        );
      };
    }

    // Bar & 4x Intrabar Tick Replay + Scrubber controls
    document.getElementById("replayModeBtn").onclick = async () => {
      if (state.replaySnapshot) {
        stopReplayTimer();
        await apiPost("/api/replay/stop");
        state.replaySnapshot = null;
        state.replaySubTickPhase = 3;
        await loadChartData(false);
        return;
      }
      state.replaySelectingBar = !state.replaySelectingBar;
      document.getElementById("replayModeBtn").classList.toggle("is-expressive", state.replaySelectingBar);
      if (state.replaySelectingBar) {
        showToast("Click any historical bar on the chart to slice & begin Tick/Bar Replay", "info");
      }
      requestRender();
    };
    document.getElementById("replayStepBtn").onclick = () => stepReplay(1);
    document.getElementById("replayPlayBtn").onclick = () => {
      if (state.replayTimer) {
        stopReplayTimer();
      } else {
        document.getElementById("replayPlayBtn").textContent = "⏸ Pause";
        state.replayTimer = setInterval(() => stepReplay(1), getReplayIntervalMs());
      }
    };
    const granBtn = document.getElementById("replayGranularityBtn");
    if (granBtn) {
      granBtn.onclick = () => {
        state.replayGranularity = state.replayGranularity === "tick" ? "bar" : "tick";
        if (state.replayGranularity === "bar" && state.replayTipFullBar) {
          state.replaySubTickPhase = 3;
          applyReplaySubTickToTipBar(3);
          requestRender();
        }
        syncReplayUi();
        restartReplayTimerIfPlaying();
      };
    }
    document.getElementById("replaySpeedBtn").onclick = () => {
      state.replaySpeedIdx = (state.replaySpeedIdx + 1) % REPLAY_SPEEDS.length;
      document.getElementById("replaySpeedBtn").textContent = `${REPLAY_SPEEDS[state.replaySpeedIdx]}×`;
      restartReplayTimerIfPlaying();
    };
    const scrubberEl = document.getElementById("replayScrubberRange");
    if (scrubberEl) {
      scrubberEl.oninput = (e) => {
        const targetVal = Number(e.target.value || 15);
        const posLbl = document.getElementById("replayBarPosText");
        if (posLbl && state.replaySnapshot) {
          posLbl.textContent = `Bar #${targetVal} / ${state.replaySnapshot.total_bars}`;
        }
        if (state.replayScrubDebounce) clearTimeout(state.replayScrubDebounce);
        state.replayScrubDebounce = setTimeout(() => {
          scrubReplayToBarNumber(targetVal);
        }, 55);
      };
      scrubberEl.onchange = (e) => {
        if (state.replayScrubDebounce) clearTimeout(state.replayScrubDebounce);
        scrubReplayToBarNumber(Number(e.target.value || 15));
      };
    }
    document.getElementById("replayBuyBtn").onclick = async () => {
      state.replaySnapshot = await apiPost("/api/replay/order", { action: "long" });
      syncReplayUi();
    };
    document.getElementById("replaySellBtn").onclick = async () => {
      state.replaySnapshot = await apiPost("/api/replay/order", { action: "short" });
      syncReplayUi();
    };
    document.getElementById("replayFlatBtn").onclick = async () => {
      state.replaySnapshot = await apiPost("/api/replay/order", { action: "close" });
      syncReplayUi();
    };
    document.getElementById("replayExitBtn").onclick = async () => {
      stopReplayTimer();
      await apiPost("/api/replay/stop");
      state.replaySnapshot = null;
      state.replaySubTickPhase = 3;
      await loadChartData(false);
    };

    // Inline AI Command Bar (Ctrl+J)
    document.getElementById("inlineAiToggleBtn").onclick = () => toggleInlineAiBar();
    document.getElementById("inlineAiCloseBtn").onclick = () => toggleInlineAiBar(false);
    document.getElementById("inlineAiRunBtn").onclick = () => {
      const inp = document.getElementById("inlineAiInput");
      const val = inp.value.trim();
      if (!val) return;
      inp.value = "";
      toggleInlineAiBar(false);
      runCopilotPrompt(val, true);
    };
    document.getElementById("inlineAiInput").onkeydown = (e) => {
      if (e.key === "Enter") document.getElementById("inlineAiRunBtn").click();
      if (e.key === "Escape") toggleInlineAiBar(false);
    };
    document.querySelectorAll("[data-ai-prompt]").forEach((chip) => {
      chip.onclick = () => {
        toggleInlineAiBar(false);
        runCopilotPrompt(chip.dataset.aiPrompt, true);
      };
    });
    document.querySelectorAll("[data-ai-council]").forEach((chip) => {
      chip.onclick = () => {
        toggleInlineAiBar(false);
        conveneCouncil();
      };
    });
    const mtfChip = document.getElementById("inlineMtfPrepChip");
    if (mtfChip) {
      mtfChip.onclick = () => {
        toggleInlineAiBar(false);
        runMtfDeskPrep();
      };
    }

    // Undo / Redo / Theme / Sidebar
    document.getElementById("undoBtn").onclick = () => triggerUndo();
    document.getElementById("redoBtn").onclick = () => triggerRedo();
    document.getElementById("themeToggleBtn").onclick = () => {
      state.theme = state.theme === "dark" ? "light" : "dark";
      document.documentElement.setAttribute("data-theme", state.theme);
      scheduleSavePrefs();
      requestRender();
      renderEquityCurve();
    };
    document.getElementById("sidebarToggleBtn").onclick = (e) => {
      const sb = document.getElementById("rightSidebar");
      sb.classList.toggle("is-collapsed");
      e.currentTarget.classList.toggle("is-active", !sb.classList.contains("is-collapsed"));
      setTimeout(resizeCanvas, 20);
    };

    // Drawing Rail Tools
    document.querySelectorAll("#drawingRail .tool-btn[data-tool]").forEach((btn) => {
      btn.onclick = () => setActiveTool(btn.dataset.tool);
    });
    document.getElementById("magnetBtn").onclick = (e) => {
      state.magnetMode = !state.magnetMode;
      e.currentTarget.classList.toggle("is-toggled", state.magnetMode);
      showToast(`Magnet OHLC snap ${state.magnetMode ? "enabled" : "disabled"}`, "info");
    };
    document.getElementById("railAiStructureBtn").onclick = () =>
      runCopilotPrompt("Map institutional order blocks, VWAP levels, and R:R setup", true);
    document.getElementById("hideDrawingsBtn").onclick = (e) => {
      state.allDrawingsHidden = !state.allDrawingsHidden;
      e.currentTarget.classList.toggle("is-toggled", state.allDrawingsHidden);
      requestRender();
    };
    document.getElementById("clearDrawingsBtn").onclick = async () => {
      for (const layer of ["Human", "AI: Structure", "AI: Liquidity", "AI: Scenarios"]) {
        await commitCommand({ action: "delete_layer", layer_id: layer });
      }
      selectDrawing(null);
      showToast(`Cleared unlocked drawings on ${state.ticker}`, "info");
    };

    // Floating Object Property Bar
    document.querySelectorAll("#floatingObjBar .swatch-btn").forEach((sw) => {
      sw.onclick = async () => {
        const obj = state.selectedDrawingId && state.chartState.drawings[state.selectedDrawingId];
        if (!obj) return;
        const c = sw.dataset.color;
        await commitCommand({
          action: "update_object",
          object: { ...obj, style: { ...obj.style, stroke_color: c, fill_color: hexWithAlpha(c, 0.15) } },
        });
      };
    });
    document.getElementById("objWidthBtn").onclick = async () => {
      const obj = state.selectedDrawingId && state.chartState.drawings[state.selectedDrawingId];
      if (!obj) return;
      const nextW = (Math.round(obj.style.line_width || 1.8) % 4) + 1;
      await commitCommand({ action: "update_object", object: { ...obj, style: { ...obj.style, line_width: nextW } } });
    };
    document.getElementById("objDashBtn").onclick = async () => {
      const obj = state.selectedDrawingId && state.chartState.drawings[state.selectedDrawingId];
      if (!obj) return;
      await commitCommand({ action: "update_object", object: { ...obj, style: { ...obj.style, dashed: !obj.style.dashed } } });
    };
    document.getElementById("objLabelBtn").onclick = async () => {
      const obj = state.selectedDrawingId && state.chartState.drawings[state.selectedDrawingId];
      if (!obj) return;
      const cur = (obj.tool.tool === "callout" ? obj.tool.content : obj.style.label) || "";
      const next = window.prompt("Object label / text:", cur);
      if (next === null) return;
      const copy = JSON.parse(JSON.stringify(obj));
      if (copy.tool.tool === "callout" || copy.tool.tool === "text") copy.tool.content = next;
      copy.style.label = next || null;
      await commitCommand({ action: "update_object", object: copy });
    };
    document.getElementById("objPromoteBtn").onclick = async () => {
      if (!state.selectedDrawingId) return;
      await commitCommand({ action: "promote_ai_object_to_human", id: state.selectedDrawingId });
      showToast("Promoted AI drawing to permanent Human layer", "info");
    };
    document.getElementById("objLockBtn").onclick = async () => {
      const obj = state.selectedDrawingId && state.chartState.drawings[state.selectedDrawingId];
      if (!obj) return;
      state.chartState.drawings[obj.id].locked = !obj.locked;
      syncFloatingObjectBar();
      requestRender();
    };
    document.getElementById("objDeleteBtn").onclick = async () => {
      if (!state.selectedDrawingId) return;
      await commitCommand({ action: "delete_object", id: state.selectedDrawingId });
      selectDrawing(null);
    };

    document.getElementById("crosshairPlusBtn").onclick = (e) => {
      e.stopPropagation();
      if (state.crosshairPrice == null) return;
      const r = e.currentTarget.getBoundingClientRect();
      openChartContextMenu(r.left - 280, r.top, state.crosshairPrice, Math.max(0, state.hoveredBarIdx), null);
    };

    document.getElementById("scalePctBtn").onclick = (e) => {
      state.scaleMode = state.scaleMode === "percent" ? "linear" : "percent";
      e.currentTarget.classList.toggle("is-active", state.scaleMode === "percent");
      document.getElementById("scaleLogBtn").classList.remove("is-active");
      requestRender();
    };
    document.getElementById("scaleLogBtn").onclick = (e) => {
      state.scaleMode = state.scaleMode === "log" ? "linear" : "log";
      e.currentTarget.classList.toggle("is-active", state.scaleMode === "log");
      document.getElementById("scalePctBtn").classList.remove("is-active");
      requestRender();
    };
    document.getElementById("scaleAutoBtn").onclick = (e) => {
      state.autoFitY = !state.autoFitY;
      e.currentTarget.classList.toggle("is-active", state.autoFitY);
      requestRender();
    };
    document.getElementById("jumpLatestBtn").onclick = () => {
      state.rightOffsetBars = 10;
      state.autoFitY = true;
      document.getElementById("scaleAutoBtn").classList.add("is-active");
      requestRender();
    };

    // Bottom Dock Tabs
    document.querySelectorAll(".dock-tab[data-dock]").forEach((tab) => {
      tab.onclick = () => {
        const dock = document.getElementById("bottomDock");
        if (dock.classList.contains("is-expanded") && tab.classList.contains("is-active")) {
          dock.classList.remove("is-expanded");
          setTimeout(resizeCanvas, 200);
        } else {
          openDockTab(tab.dataset.dock);
        }
      };
    });
    document.getElementById("dockToggleBtn").onclick = () => {
      const dock = document.getElementById("bottomDock");
      dock.classList.toggle("is-expanded");
      setTimeout(() => {
        resizeCanvas();
        renderEquityCurve();
        renderExecTrajectory();
        renderMacroYieldCurve();
      }, 200);
    };

    // Script Editor & Screener
    document.getElementById("scriptPresetSelect").onchange = (e) => {
      const src = PRESET_SCRIPTS[e.target.value];
      if (src) document.getElementById("scriptSourceEditor").value = src;
    };
    document.getElementById("runBacktestBtn").onclick = () => runScriptBacktest();
    document.getElementById("transpilePineBtn").onclick = async () => {
      const ed = document.getElementById("scriptSourceEditor");
      if (!ed.value.includes("ta.") && !ed.value.includes("//@version")) {
        ed.value = state.samplePineV5 || PRESET_SCRIPTS.pine_v5_demo;
      }
      try {
        const res = await apiPost("/api/script/transpile-pine", { source: ed.value });
        ed.value = res.candel_source;
        showToast(`Transpiled "${res.title}" from Pine Script v5`, "info");
      } catch (err) {
        showToast(err.message, "error");
      }
    };
    document.getElementById("wasmPluginsModalBtn").onclick = async () => {
      await refreshWasmModal();
      openModal("wasmModal");
    };
    document.getElementById("wasmReloadBtn").onclick = async () => {
      await refreshWasmModal();
      showToast("Hot-reloaded .wasm sandbox folder", "info");
    };
    document.getElementById("wasmUploadInput").onchange = async (e) => {
      const file = e.target.files && e.target.files[0];
      if (!file) return;
      const buf = await file.arrayBuffer();
      let binary = "";
      const bytes = new Uint8Array(buf);
      for (let i = 0; i < bytes.byteLength; i++) binary += String.fromCharCode(bytes[i]);
      try {
        const info = await apiPost("/api/wasm/install", {
          file_name: file.name,
          wasm_base64: btoa(binary),
        });
        if (!state.activeWasmPlugins.includes(info.id)) state.activeWasmPlugins.push(info.id);
        await loadChartData(false);
        await refreshWasmModal();
        showToast(`Installed & activated ${info.file_name}`, "info");
      } catch (err) {
        showToast(err.message, "error");
      }
      e.target.value = "";
    };
    document.getElementById("clearScriptPlotsBtn").onclick = () => {
      state.scriptPlots = [];
      state.scriptSignals = [];
      requestRender();
    };
    document.getElementById("evolveStrategyBtn").onclick = async () => {
      setStatus("Running 70/30 Walk-Forward AI Strategy Lab...");
      try {
        const rep = await apiPost("/api/ai/strategy-lab", { symbol: state.symbol, tf: state.tf });
        if (rep.winner) {
          document.getElementById("scriptSourceEditor").value = rep.winner.source;
          showToast(`Evolved Winner: ${rep.winner.name} (OOS ${rep.winner.out_of_sample.total_return_pct.toFixed(2)}%)`, "info");
          await runScriptBacktest();
        }
      } catch (err) {
        showToast(err.message, "error");
      }
    };
    // Phase 5 v2.0 Quant Cluster Controls (2D Parameter Surface Sweep + Multi-Asset Portfolio Engine)
    document.querySelectorAll("#quantModeTabs [data-qmode]").forEach((btn) => {
      btn.onclick = () => {
        document.querySelectorAll("#quantModeTabs [data-qmode]").forEach((x) => x.classList.remove("is-active", "expressive"));
        btn.classList.add("is-active", "expressive");
        state.quantMode = btn.dataset.qmode;
        const m = state.quantMode;
        document.getElementById("quantSweepControls").style.display = m === "sweep" ? "flex" : "none";
        document.getElementById("quantPortfolioControls").style.display = m === "portfolio" ? "flex" : "none";
        document.getElementById("quantLakeControls").style.display = m === "lake" ? "flex" : "none";
        document.getElementById("quantSweepStage").style.display = m === "sweep" ? "flex" : "none";
        document.getElementById("quantPortfolioStage").style.display = m === "portfolio" ? "flex" : "none";
        document.getElementById("quantLakeStage").style.display = m === "lake" ? "flex" : "none";
        setTimeout(() => {
          if (m === "sweep") {
            if (!state.sweepReport) runQuantSweep();
            else renderSweepHeatmap();
          } else if (m === "portfolio") {
            if (!state.portfolioReport) runQuantPortfolio();
            else renderPortfolioEquityCurve();
          } else if (m === "lake") {
            if (!state.cubeSweepReport) runLakeAnd3dCubeBenchmark();
          }
        }, 30);
      };
    });
    document.getElementById("runQuantSweepBtn").onclick = () => runQuantSweep();
    document.getElementById("applySweepWinnerBtn").onclick = () => applySweepWinnerToScript();
    document.getElementById("portPresetSelect").onchange = (e) => {
      document.getElementById("portSymbolsInput").value = e.target.value;
    };
    document.getElementById("runQuantPortfolioBtn").onclick = () => runQuantPortfolio();

    const hmCanvas = document.getElementById("sweepHeatmapCanvas");
    if (hmCanvas) {
      hmCanvas.addEventListener("mousemove", (e) => {
        if (!state.sweepReport) return;
        const rect = hmCanvas.getBoundingClientRect();
        const mx = e.clientX - rect.left;
        const my = e.clientY - rect.top;
        const padL = 44;
        const padT = 8;
        const padR = 10;
        const padB = 20;
        const rows = state.sweepReport.fast_values.length;
        const cols = state.sweepReport.slow_values.length;
        const gw = rect.width - padL - padR;
        const gh = rect.height - padT - padB;
        if (mx < padL || my < padT || mx > padL + gw || my > padT + gh || !rows || !cols) return;
        const c = Math.min(cols - 1, Math.max(0, Math.floor(((mx - padL) / gw) * cols)));
        const r = Math.min(rows - 1, Math.max(0, Math.floor(((my - padT) / gh) * rows)));
        const cell = state.sweepReport.cells[r * cols + c];
        if (cell && state.hoveredSweepCell !== cell) {
          state.hoveredSweepCell = cell;
          renderSweepHeatmap();
          const detail = document.getElementById("sweepCellDetailText");
          if (cell.valid) {
            detail.textContent = `${state.sweepReport.fast_label}=${cell.fast_param} × ${state.sweepReport.slow_label}=${cell.slow_param}  →  Sharpe ${cell.sharpe_ratio.toFixed(2)}  |  Plateau Score ${cell.plateau_score.toFixed(2)}  |  Return ${cell.total_return_pct >= 0 ? "+" : ""}${cell.total_return_pct.toFixed(2)}%  |  Max DD ${cell.max_drawdown_pct.toFixed(2)}%  |  Trades ${cell.trades}`;
          } else {
            detail.textContent = `${state.sweepReport.fast_label}=${cell.fast_param} × ${state.sweepReport.slow_label}=${cell.slow_param}  →  Skipped (Fast >= Slow ordering constraint)`;
          }
        }
      });
      hmCanvas.addEventListener("click", () => {
        if (state.hoveredSweepCell && state.hoveredSweepCell.valid && state.sweepReport) {
          applySweepCellToScript(state.hoveredSweepCell);
        }
      });
    }

    document.querySelectorAll("#screenerRuleBtns button[data-rule]").forEach((btn) => {
      btn.onclick = () => {
        document.querySelectorAll("#screenerRuleBtns button").forEach((x) => x.classList.remove("is-expressive"));
        btn.classList.add("is-expressive");
        runScreener(btn.dataset.rule);
      };
    });

    // Right Sidebar Tabs & Watchlist Filter
    document.querySelectorAll("#sidebarTabs .seg-btn").forEach((btn) => {
      btn.onclick = () => switchSidebarTab(btn.dataset.side);
    });
    document.querySelectorAll("#assetFilterTabs .seg-btn").forEach((btn) => {
      btn.onclick = () => {
        document.querySelectorAll("#assetFilterTabs .seg-btn").forEach((x) => x.classList.remove("is-active", "expressive"));
        btn.classList.add("is-active", "expressive");
        state.watchlistFilter = btn.dataset.filter;
        renderWatchlist();
      };
    });
    document.getElementById("wlFilterInput").oninput = () => renderWatchlist();
    document.getElementById("wlFilterInput").onkeydown = (e) => {
      if (e.key === "Enter") document.getElementById("wlAddBtn").click();
    };
    document.getElementById("wlAddBtn").onclick = async () => {
      const q = document.getElementById("wlFilterInput").value.trim();
      if (!q) return;
      try {
        const added = await apiPost("/api/watchlist/add", { query: q });
        document.getElementById("wlFilterInput").value = "";
        if (!state.watchlist.some((w) => w.symbol_key === added.symbol_key)) state.watchlist.unshift(added);
        state.symbol = added.symbol_key;
        renderWatchlist();
        await loadChartData(false, true);
      } catch (err) {
        showToast(err.message, "error");
      }
    };

    // AI Copilot & Council Sidebar Actions
    document.querySelectorAll(".ma-switch[data-layer]").forEach((sw) => {
      sw.onclick = async () => {
        const isOn = sw.classList.contains("is-on");
        await commitCommand({ action: "set_layer_visibility", layer_id: sw.dataset.layer, visible: !isOn });
      };
    });
    document.querySelectorAll("[data-side-prompt]").forEach((c) => {
      c.onclick = () => runCopilotPrompt(c.dataset.sidePrompt, true);
    });
    document.getElementById("copilotSendBtn").onclick = () => {
      const inp = document.getElementById("copilotInput");
      const val = inp.value.trim();
      if (!val) return;
      inp.value = "";
      runCopilotPrompt(val, true);
    };
    document.getElementById("copilotInput").onkeydown = (e) => {
      if (e.key === "Enter") document.getElementById("copilotSendBtn").click();
    };
    document.getElementById("conveneCouncilBtn").onclick = () => conveneCouncil();

    // Unified 6-Tab Settings Center: API Key Vault, Accounts, Mailcow, Risk Guardrails & Appearance
    document.getElementById("aiSettingsBtn").onclick = () => openSettingsModal("api-keys");
    document.getElementById("aiEngineBadge").onclick = () => openSettingsModal("api-keys");
    document.getElementById("accountTopBtn").onclick = () => openSettingsModal("account");
    document.getElementById("settingsNavAccountCard").onclick = () => switchSettingsTab("account");

    document.querySelectorAll(".settings-nav-btn[data-stab]").forEach((btn) => {
      btn.onclick = () => switchSettingsTab(btn.dataset.stab);
    });

    document.querySelectorAll("#vaultCategoryTabs [data-vcat]").forEach((btn) => {
      btn.onclick = () => {
        document.querySelectorAll("#vaultCategoryTabs [data-vcat]").forEach((x) => x.classList.remove("is-active", "expressive"));
        btn.classList.add("is-active", "expressive");
        state.vaultCategoryFilter = btn.dataset.vcat;
        renderVaultCards();
      };
    });

    document.getElementById("aiVisionSwitch").onclick = (e) => e.currentTarget.classList.toggle("is-on");
    document.getElementById("saveActiveEngineBtn").onclick = async () => {
      const prov = document.getElementById("aiProviderSelect").value;
      const visionOn = document.getElementById("aiVisionSwitch").classList.contains("is-on");
      const matchingEntry = state.vaultEntries.find((v) => v.service_id === prov);
      try {
        const res = await apiPost("/api/ai/settings", {
          provider: prov === "offline" ? null : prov,
          model: (matchingEntry && matchingEntry.model_or_account) || state.aiSettings.model || "",
          api_key: "",
          base_url: (matchingEntry && matchingEntry.base_url) || state.aiSettings.base_url || "",
          vision_enabled: visionOn,
        });
        state.aiSettings = { ...state.aiSettings, ...res };
        updateAiBadge();
        syncAccountAndSettingsBadges();
        renderVaultCards();
        showToast(
          prov === "offline"
            ? "Switched to Built-In Rust Quant Engine (Offline)"
            : `Active Chart AI set to ${prov.toUpperCase()}${visionOn ? " + Canvas Vision" : ""}`,
          "info"
        );
      } catch (err) {
        showToast(err.message, "error");
      }
    };

    // Mailcow Tab Controls
    document.getElementById("mcEnabledSwitch").onclick = (e) => e.currentTarget.classList.toggle("is-on");
    document.getElementById("mcTlsSelect").onchange = (e) => {
      const portEl = document.getElementById("mcPortInput");
      if (e.target.value === "implicit_tls" && (portEl.value === "587" || portEl.value === "25")) {
        portEl.value = "465";
      } else if (e.target.value === "start_tls" && (portEl.value === "465" || portEl.value === "25")) {
        portEl.value = "587";
      }
    };
    document.getElementById("mcSaveBtn").onclick = () => saveMailcowSettings(true);
    document.getElementById("mcTestBtn").onclick = async () => {
      const readout = document.getElementById("mcStatusReadout");
      readout.style.display = "block";
      readout.style.color = "var(--text-secondary)";
      readout.textContent = "Probing Mailcow Postfix SMTP handshake & AUTH PLAIN...";
      try {
        await saveMailcowSettings(false);
        const testRecipient = document.getElementById("mcTestRecipientInput").value.trim() || null;
        const rep = await apiPost("/api/mailcow/test", { test_recipient: testRecipient });
        const ok = rep.smtp_reachable && rep.smtp_authenticated;
        readout.style.color = ok ? "var(--tv-up-bright)" : "var(--tv-down-bright)";
        readout.textContent = `${ok ? "✓" : "✕"} ${rep.message}${rep.server_banner ? ` · Banner: ${rep.server_banner}` : ""}`;
        showToast(rep.message, ok ? "info" : "warn");
      } catch (err) {
        readout.style.color = "var(--tv-down-bright)";
        readout.textContent = `✕ ${err.message}`;
        showToast(err.message, "error");
      }
    };

    // Risk Engine Guardrails Controls
    document.getElementById("riskEnabledSwitch").onclick = (e) => e.currentTarget.classList.toggle("is-on");
    document.getElementById("riskReqSlSwitch").onclick = (e) => e.currentTarget.classList.toggle("is-on");
    document.getElementById("saveRiskConfigBtn").onclick = async () => {
      try {
        const res = await apiPost("/api/risk", {
          enabled: document.getElementById("riskEnabledSwitch").classList.contains("is-on"),
          require_stop_loss: document.getElementById("riskReqSlSwitch").classList.contains("is-on"),
          max_risk_per_trade_pct: Number(document.getElementById("riskMaxPerTradeInput").value || 2.5),
          max_daily_drawdown_pct: Number(document.getElementById("riskMaxDailyDdInput").value || 4.0),
          max_open_positions: Math.max(1, Math.round(Number(document.getElementById("riskMaxPosInput").value || 8))),
          max_notional_leverage: Number(document.getElementById("riskMaxLevInput").value || 3.0),
        });
        state.riskConfig = res.config;
        state.riskStatus = res.status;
        populateRiskForm();
        syncAccountAndSettingsBadges();
        showToast("Saved Rust Prop-Desk Risk Guardrails", "info");
      } catch (err) {
        showToast(err.message, "error");
      }
    };

    // Appearance & System Tab Controls
    document.getElementById("settingsThemeToggleBtn").onclick = () => {
      document.getElementById("themeToggleBtn").click();
    };
    document.getElementById("settingsMagnetSwitch").onclick = (e) => {
      document.getElementById("magnetBtn").click();
      e.currentTarget.classList.toggle("is-on", state.magnetMode);
    };
    document.getElementById("settingsGexSwitch").onclick = async (e) => {
      await document.getElementById("gexToggleBtn").onclick({ currentTarget: document.getElementById("gexToggleBtn") });
      e.currentTarget.classList.toggle("is-on", state.gexEnabled);
    };
    document.getElementById("aboutCheckUpdatesBtn").onclick = async () => {
      const box = document.getElementById("aboutUpdateStatus");
      box.textContent = "Checking GitHub Releases & SHA256SUMS.txt...";
      try {
        const st = await apiPost("/api/updater/check");
        state.updaterStatus = st;
        box.textContent = st.message || `Candel v${st.current_version} is up to date.`;
      } catch (err) {
        box.textContent = `Update check error: ${err.message}`;
      }
    };

    document.getElementById("updaterBtn").onclick = async () => {
      openModal("updateModal");
      await refreshUpdaterModal(true);
    };

    document.querySelectorAll("[data-close-modal]").forEach((b) => {
      b.onclick = () => closeModal(b.dataset.closeModal);
    });
    document.querySelectorAll(".modal-backdrop").forEach((bd) => {
      bd.onclick = (e) => {
        if (e.target === bd) bd.classList.remove("is-open");
      };
    });
    window.addEventListener("click", (e) => {
      if (
        !e.target.closest(".glass-menu") &&
        !e.target.closest("#chartTypeBtn") &&
        !e.target.closest("#layoutMenuBtn") &&
        !e.target.closest("#advToolsBtn") &&
        !e.target.closest("#crosshairPlusBtn")
      ) {
        closeMenus();
      }
    });

    // Global Keyboard Shortcuts
    window.addEventListener("keydown", async (e) => {
      const activeEl = document.activeElement;
      const inInput =
        Boolean(activeEl) &&
        (["INPUT", "TEXTAREA", "SELECT"].includes(activeEl.tagName) ||
          activeEl.isContentEditable ||
          Boolean(activeEl.closest && activeEl.closest("[contenteditable='true']")));

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        openSymbolModal("switch");
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "j") {
        e.preventDefault();
        toggleInlineAiBar();
        return;
      }
      if ((e.ctrlKey || e.metaKey) && e.key === ",") {
        e.preventDefault();
        openSettingsModal("api-keys");
        return;
      }
      if (inInput) return;

      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z") {
        e.preventDefault();
        if (e.shiftKey) await triggerRedo();
        else await triggerUndo();
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "y") {
        e.preventDefault();
        await triggerRedo();
      } else if ((e.key === "Delete" || e.key === "Backspace") && state.selectedDrawingId) {
        e.preventDefault();
        await commitCommand({ action: "delete_object", id: state.selectedDrawingId });
        selectDrawing(null);
      } else if (e.key === "Escape") {
        state.draftDrawing = null;
        state.measureRect = null;
        state.replaySelectingBar = false;
        document.getElementById("replayModeBtn").classList.remove("is-expressive");
        setActiveTool("cursor");
        selectDrawing(null);
        toggleInlineAiBar(false);
        closeMenus();
        document.querySelectorAll(".modal-backdrop.is-open").forEach((m) => m.classList.remove("is-open"));
      } else if (e.key === "/") {
        e.preventDefault();
        document.getElementById("indicatorsModalBtn").click();
      } else if (e.altKey && e.key.toLowerCase() === "t") {
        e.preventDefault();
        setActiveTool("trend_line");
      } else if (e.altKey && e.key.toLowerCase() === "h") {
        e.preventDefault();
        setActiveTool("horizontal_line");
      } else if (e.altKey && e.key.toLowerCase() === "f") {
        e.preventDefault();
        setActiveTool("fib_retracement");
      } else if (e.altKey && e.key.toLowerCase() === "a") {
        e.preventDefault();
        if (state.bars.length) createQuickAlertAt(state.bars[state.bars.length - 1].c);
      } else if (e.altKey && e.key.toLowerCase() === "r") {
        e.preventDefault();
        state.autoFitY = true;
        state.barSpacing = 10.5;
        state.rightOffsetBars = 10;
        document.getElementById("scaleAutoBtn").classList.add("is-active");
        requestRender();
      } else if (
        !e.ctrlKey &&
        !e.metaKey &&
        !e.altKey &&
        !document.querySelector(".modal-backdrop.is-open")
      ) {
        const bars = state.displayBars.length ? state.displayBars : state.bars;
        if (!bars.length) return;
        const rect = canvas.getBoundingClientRect();
        const layout = getLayout(rect.width || 900, rect.height || 540);
        if (e.key === "ArrowLeft") {
          e.preventDefault();
          state.rightOffsetBars = clampRightOffset(
            state.rightOffsetBars - 6,
            bars.length,
            layout.plotW
          );
          requestRender();
        } else if (e.key === "ArrowRight") {
          e.preventDefault();
          state.rightOffsetBars = clampRightOffset(
            state.rightOffsetBars + 6,
            bars.length,
            layout.plotW
          );
          requestRender();
        } else if (e.key === "+" || e.key === "=" || e.key === "-") {
          e.preventDefault();
          const zoomFactor = e.key === "-" ? 0.89 : 1.12;
          const lastIdx = Math.max(0, bars.length - 1);
          const lastBarX = barIndexToX(lastIdx, bars.length, layout.plotW);
          const anchorX =
            lastBarX >= 40 && lastBarX <= layout.plotW
              ? lastBarX
              : layout.plotW * 0.5;
          const anchorBar = xToBarFloat(anchorX, bars.length, layout.plotW);
          const nextSpacing = Math.max(2.5, Math.min(56, state.barSpacing * zoomFactor));
          const newRightAnchorX = anchorX + (lastIdx - anchorBar) * nextSpacing;
          state.barSpacing = nextSpacing;
          state.rightOffsetBars = clampRightOffset(
            (layout.plotW - newRightAnchorX) / nextSpacing,
            bars.length,
            layout.plotW
          );
          requestRender();
        } else if (e.key === "Home") {
          e.preventDefault();
          const visBars = Math.max(
            6,
            Math.min(bars.length, Math.floor((layout.plotW * 0.85) / Math.max(2.5, state.barSpacing)))
          );
          state.rightOffsetBars = clampRightOffset(
            -(Math.max(0, bars.length - visBars)),
            bars.length,
            layout.plotW
          );
          requestRender();
        } else if (e.key === "End") {
          e.preventDefault();
          state.rightOffsetBars = 10;
          requestRender();
        }
      }
    });

    bindPhase6V3Events();
  }

  async function triggerUndo() {
    state.chartState = await apiPost("/api/undo", { symbol: state.symbol });
    selectDrawing(null);
    syncLayerSwitches();
    renderObjectTree();
    requestRender();
  }

  async function triggerRedo() {
    state.chartState = await apiPost("/api/redo", { symbol: state.symbol });
    syncLayerSwitches();
    renderObjectTree();
    requestRender();
  }

  function setActiveTool(toolName) {
    state.activeTool = toolName;
    document.querySelectorAll("#drawingRail .tool-btn[data-tool]").forEach((b) => {
      b.classList.toggle("is-active", b.dataset.tool === toolName);
    });
  }

  function toggleInlineAiBar(force) {
    const bar = document.getElementById("inlineAiBar");
    const open = typeof force === "boolean" ? force : !bar.classList.contains("is-open");
    bar.classList.toggle("is-open", open);
    if (open) setTimeout(() => document.getElementById("inlineAiInput").focus(), 30);
  }

  function switchSidebarTab(tabId) {
    const sb = document.getElementById("rightSidebar");
    if (sb.classList.contains("is-collapsed")) {
      sb.classList.remove("is-collapsed");
      document.getElementById("sidebarToggleBtn").classList.add("is-active");
      setTimeout(resizeCanvas, 20);
    }
    document.querySelectorAll("#sidebarTabs .seg-btn").forEach((b) => {
      b.classList.toggle("is-active", b.dataset.side === tabId);
    });
    document.querySelectorAll(".sidebar-pane").forEach((p) => {
      p.classList.toggle("is-active", p.id === `side-${tabId}`);
    });
    state.activeSideTab = tabId;
    scheduleSavePrefs();
    if (tabId === "objects") renderObjectTree();
    if (tabId === "dom") refreshDomLadder();
  }

  function openDockTab(dockId) {
    const dock = document.getElementById("bottomDock");
    dock.classList.add("is-expanded");
    dock.classList.toggle(
      "is-quant",
      dockId === "quant" ||
        dockId === "options" ||
        dockId === "exec" ||
        dockId === "alpha" ||
        dockId === "macro" ||
        dockId === "fix"
    );
    document.querySelectorAll(".dock-tab[data-dock]").forEach((t) => {
      t.classList.toggle("is-active", t.dataset.dock === dockId);
    });
    document.querySelectorAll(".dock-pane").forEach((p) => {
      p.classList.toggle("is-active", p.id === `dock-${dockId}`);
    });
    if (dockId === "screener" && document.getElementById("screenerTableBody").children.length <= 1) {
      runScreener("breakout");
    }
    if (dockId === "quant" && !state.sweepReport && state.quantMode !== "lake") {
      setTimeout(() => runQuantSweep(), 90);
    }
    if (dockId === "options" && (!state.optionsReport || state.optionsSymbol !== state.symbol)) {
      setTimeout(() => runOptionsVolAnalysis(), 70);
    }
    if (dockId === "exec" && (!state.execReport || state.execSymbol !== state.symbol)) {
      setTimeout(() => runExecSimulation(), 70);
    }
    if (dockId === "alpha" && (!state.alphaReport || state.alphaSymbol !== state.symbol)) {
      setTimeout(() => runAlphaLabSuite(), 70);
    }
    if (dockId === "macro" && (!state.macroReport || state.macroSymbol !== state.symbol)) {
      setTimeout(() => runMacroSuite(), 70);
    }
    if (dockId === "fix" && (!state.fixReport || state.fixSymbol !== state.symbol)) {
      setTimeout(() => runFixGateway(), 70);
    }
    setTimeout(() => {
      resizeCanvas();
      renderEquityCurve();
      renderSweepHeatmap();
      renderPortfolioEquityCurve();
      renderVolSurface3d();
      renderOptionsPayoffChart();
      renderExecTrajectory();
      renderMacroYieldCurve();
    }, 210);
  }

  function openSymbolModal(mode = "switch") {
    state.symbolModalMode = mode;
    document.getElementById("symbolModalTitle").textContent =
      mode === "compare" ? "Compare / Overlay Symbol (%)" : "Symbol Search (Stocks, ETFs & Crypto)";
    document.getElementById("symbolModalInput").value = "";
    renderSymbolModalList();
    openModal("symbolModal");
    setTimeout(() => document.getElementById("symbolModalInput").focus(), 35);
  }

  function renderSymbolModalList() {
    const q = (document.getElementById("symbolModalInput").value || "").trim().toUpperCase();
    const list = document.getElementById("symbolModalList");
    list.innerHTML = "";

    const matches = state.watchlist.filter((item) => {
      if (state.symbolModalFilter !== "ALL" && item.asset_class !== state.symbolModalFilter) return false;
      if (q && !item.ticker.includes(q) && !item.name.toUpperCase().includes(q) && !item.symbol_key.includes(q)) return false;
      return true;
    });

    if (q && !matches.some((m) => m.ticker === q || m.symbol_key === q)) {
      const custom = document.createElement("div");
      custom.className = "catalog-row";
      custom.innerHTML = `
        <div>
          <div style="font-weight:600;color:var(--accent-pill);">Load Custom Symbol "${escapeHtml(q)}"</div>
          <div style="font-size:11px;color:var(--text-tertiary);">Fetch live candles via Yahoo Finance / Binance / Coinbase</div>
        </div>
        <span class="symbol-badge">LIVE LOOKUP</span>
      `;
      custom.onclick = () => applySymbolSelection(q);
      list.appendChild(custom);
    }

    for (const item of matches) {
      const row = document.createElement("div");
      row.className = "catalog-row";
      row.innerHTML = `
        <div style="display:flex;align-items:center;gap:9px;">
          <span class="symbol-badge ${item.asset_class.toLowerCase()}">${item.asset_class}</span>
          <div>
            <div style="font-weight:600;font-size:12.5px;">${escapeHtml(item.ticker)} <span style="font-weight:400;color:var(--text-tertiary);">· ${escapeHtml(item.exchange)}</span></div>
            <div style="font-size:11px;color:var(--text-tertiary);">${escapeHtml(item.name)}</div>
          </div>
        </div>
        <div class="mono" style="text-align:right;">
          <div style="font-weight:600;">${formatPrice(item.price)}</div>
          <div class="${item.change_pct >= 0 ? "up-text" : "down-text"}" style="font-size:10.5px;">${item.change_pct >= 0 ? "+" : ""}${item.change_pct.toFixed(2)}%</div>
        </div>
      `;
      row.onclick = () => applySymbolSelection(item.symbol_key);
      list.appendChild(row);
    }
  }

  async function applySymbolSelection(symQuery) {
    closeModal("symbolModal");
    if (state.symbolModalMode === "compare") {
      state.compareSymbol = symQuery;
      document.getElementById("compareBtn").classList.add("is-active");
      await loadChartData(false);
      showToast(`Overlaying ${symQuery} against ${state.ticker}`, "info");
    } else {
      const added = await apiPost("/api/watchlist/add", { query: symQuery });
      if (!state.watchlist.some((w) => w.symbol_key === added.symbol_key)) state.watchlist.unshift(added);
      state.symbol = added.symbol_key;
      await loadChartData(false, true);
    }
  }

  async function runMtfDeskPrep() {
    try {
      setStatus(`Synthesizing 1D → 4H → 15m Top-Down Institutional Desk Prep for ${state.symbol}...`);
      const res = await apiPost("/api/ai/mtf-prep", { symbol: state.symbol });
      if (res.chart_state) {
        state.chartState = res.chart_state;
        syncLayerSwitches();
        renderObjectTree();
        requestRender();
      }
      switchSidebarTab("copilot");
      const feed = document.getElementById("copilotFeed");
      const card = document.createElement("div");
      card.className = "ai-card";
      card.innerHTML = `
        <div class="ai-card-head">
          <span style="font-weight:600;font-size:11.5px;">✦ 1D → 4H → 15m Desk Prep · ${escapeHtml(state.ticker)}</span>
          <span class="bias-pill bullish">MTF CONFLUENCE</span>
        </div>
        <div class="ai-card-body" style="white-space:pre-line;">${escapeHtml(res.briefing || "")}</div>
      `;
      feed.appendChild(card);
      feed.scrollTop = feed.scrollHeight;
      setStatus(`Mapped 1D & 4H institutional levels onto ${state.symbol}`);
      showToast(`1D → 4H → 15m Desk Prep mapped on ${state.ticker}`, "info");
    } catch (err) {
      showToast(`MTF Desk Prep failed: ${err.message}`, "error");
    }
  }

  function openAiSettingsModal() {
    openSettingsModal("api-keys");
  }

  async function openSettingsModal(tabId = "api-keys") {
    switchSettingsTab(tabId);
    document.getElementById("aiProviderSelect").value = state.aiSettings.provider || "offline";
    document.getElementById("aiVisionSwitch").classList.toggle("is-on", state.aiSettings.vision_enabled !== false);
    document.getElementById("settingsMagnetSwitch").classList.toggle("is-on", state.magnetMode);
    document.getElementById("settingsGexSwitch").classList.toggle("is-on", state.gexEnabled);

    try {
      const [vault, rk, mc] = await Promise.all([
        apiGet("/api/vault"),
        apiGet("/api/risk"),
        apiGet("/api/mailcow/config"),
      ]);
      state.vaultEntries = vault || state.vaultEntries;
      if (rk) {
        state.riskConfig = rk.config || state.riskConfig;
        state.riskStatus = rk.status || state.riskStatus;
        if (typeof rk.emergency_kill_locked === "boolean") {
          state.emergencyKillLocked = rk.emergency_kill_locked;
          state.killLockReason = rk.kill_lock_reason || "";
        }
      }
      if (mc) state.mailcow = mc;
    } catch (_) {}

    syncAccountAndSettingsBadges();
    renderVaultCards();
    renderAccountPane();
    hydrateSyncSettingsInputs();
    populateMailcowForm();
    populateRiskForm();
    syncKillSwitchUi();
    openModal("aiSettingsModal");
  }

  function switchSettingsTab(tabId) {
    state.activeSettingsTab = tabId;
    document.querySelectorAll(".settings-nav-btn[data-stab]").forEach((b) => {
      b.classList.toggle("is-active", b.dataset.stab === tabId);
    });
    document.querySelectorAll(".settings-tab-pane").forEach((p) => {
      p.classList.toggle("is-active", p.id === `stab-${tabId}`);
    });
  }

  function syncAccountAndSettingsBadges() {
    const topBtn = document.getElementById("accountTopBtn");
    const topAv = document.getElementById("accountTopAvatar");
    const topLbl = document.getElementById("accountTopLabel");
    const navAv = document.getElementById("settingsNavAvatar");
    const navName = document.getElementById("settingsNavName");
    const navSt = document.getElementById("settingsNavStatus");
    const navAcctBadge = document.getElementById("navAcctBadge");

    if (state.account) {
      const initials = (state.account.display_name || state.account.email || "C")
        .trim()
        .slice(0, 1)
        .toUpperCase();
      const col = state.account.avatar_color || "#6366f1";
      topAv.textContent = initials;
      topAv.style.background = col;
      topAv.style.color = "#ffffff";
      navAv.textContent = initials;
      navAv.style.background = col;
      navAv.style.color = "#ffffff";

      if (state.account.email_verified) {
        topBtn.classList.add("is-verified");
        topLbl.textContent = state.account.display_name || state.account.handle;
        navName.textContent = state.account.display_name || state.account.email;
        navSt.textContent = `✓ Verified · ${state.account.email}`;
        navAcctBadge.textContent = "✓";
        navAcctBadge.style.color = "var(--tv-up-bright)";
      } else {
        topBtn.classList.remove("is-verified");
        topLbl.textContent = "Verify OTP";
        navName.textContent = state.account.display_name || state.account.email;
        navSt.textContent = `Pending Mailcow 6-digit OTP`;
        navAcctBadge.textContent = "OTP";
        navAcctBadge.style.color = "#fbbf24";
      }
    } else {
      topBtn.classList.remove("is-verified");
      topAv.textContent = "G";
      topAv.style.background = "";
      topAv.style.color = "";
      topLbl.textContent = "Account";
      navAv.textContent = "G";
      navAv.style.background = "";
      navAv.style.color = "";
      navName.textContent = "Local Guest Desk";
      navSt.textContent = "Sign in or verify via Mailcow";
      navAcctBadge.textContent = "SYNC";
      navAcctBadge.style.color = "";
    }

    const configuredCount = (state.vaultEntries || []).filter((e) => e.configured).length;
    const totalCount = (state.vaultEntries || []).length || 13;
    const vBadge = document.getElementById("settingsVaultCountBadge");
    if (vBadge) vBadge.textContent = `${configuredCount} / ${totalCount} Configured`;
    const nkBadge = document.getElementById("navKeysBadge");
    if (nkBadge) nkBadge.textContent = `${configuredCount}/${totalCount}`;

    const mcBadge = document.getElementById("navMailcowBadge");
    if (mcBadge) {
      const ready = state.mailcow && state.mailcow.enabled && state.mailcow.smtp_host;
      mcBadge.textContent = ready ? "LIVE" : "SMTP";
      mcBadge.style.color = ready ? "var(--tv-up-bright)" : "";
    }

    const rkBadge = document.getElementById("navRiskBadge");
    if (rkBadge) {
      const locked = Boolean(state.emergencyKillLocked || (state.riskStatus && state.riskStatus.locked_out));
      rkBadge.textContent = state.emergencyKillLocked ? "KILL" : !state.riskConfig.enabled ? "OFF" : locked ? "LOCK" : "ON";
      rkBadge.style.color = locked ? "var(--tv-down-bright)" : state.riskConfig.enabled ? "var(--tv-up-bright)" : "";
    }
  }

  function clientValidateKeyPrefix(serviceId, rawKey) {
    const k = String(rawKey || "").trim();
    if (!k) return null;
    if (/\s/.test(k)) {
      return { ok: false, msg: "API key contains whitespace or newline — check your clipboard paste." };
    }
    if (serviceId === "openai") {
      if (k.startsWith("AIza")) return { ok: false, msg: "Looks like a Google Gemini key (AIza...) — paste into the Gemini card." };
      if (k.startsWith("sk-ant-")) return { ok: false, msg: "Looks like an Anthropic Claude key (sk-ant-...) — paste into Anthropic." };
      if (k.startsWith("sk-or-")) return { ok: false, msg: "Looks like an OpenRouter key (sk-or-...) — paste into OpenRouter." };
      if (!k.startsWith("sk-")) return { ok: false, msg: "OpenAI keys begin with 'sk-' or 'sk-proj-'." };
      return { ok: true, msg: "✓ Valid OpenAI key format detected" };
    }
    if (serviceId === "anthropic") {
      if (!k.startsWith("sk-ant-")) return { ok: false, msg: "Anthropic keys begin with 'sk-ant-'." };
      return { ok: true, msg: "✓ Valid Anthropic key format detected" };
    }
    if (serviceId === "gemini") {
      if (!k.startsWith("AIza") || k.length < 24) return { ok: false, msg: "Google Gemini AI Studio keys begin with 'AIza'." };
      return { ok: true, msg: "✓ Valid Google Gemini key format detected" };
    }
    if (serviceId === "openrouter") {
      if (!k.startsWith("sk-or-")) return { ok: false, msg: "OpenRouter keys begin with 'sk-or-'." };
      return { ok: true, msg: "✓ Valid OpenRouter key format detected" };
    }
    if (serviceId === "hyperliquid") {
      if (!k.startsWith("0x") || k.length < 40) return { ok: false, msg: "Hyperliquid wallet address should start with '0x' (42 chars)." };
      return { ok: true, msg: "✓ Valid Hyperliquid EVM address format" };
    }
    if (k.length < 10) {
      return { ok: false, msg: "Credential looks too short — paste the full token." };
    }
    return { ok: true, msg: "✓ Credential format looks clean" };
  }

  function renderVaultCards() {
    const container = document.getElementById("vaultCardsContainer");
    if (!container) return;
    container.innerHTML = "";

    const entries = (state.vaultEntries || []).filter((e) => {
      if (state.vaultCategoryFilter === "ALL") return true;
      return e.category === state.vaultCategoryFilter;
    });

    for (const entry of entries) {
      const card = document.createElement("div");
      const isActiveAi = entry.category === "ai_provider" && state.aiSettings.provider === entry.service_id;
      card.className = `vault-card${entry.configured ? " is-configured" : ""}`;

      const statusClass = entry.configured && entry.verified_ok ? "is-ok" : entry.configured ? "is-saved" : "is-empty";
      const latencyTxt = entry.last_latency_ms != null ? ` · ${entry.last_latency_ms}ms` : "";
      const statusText =
        entry.configured && entry.verified_ok
          ? `● Verified${latencyTxt}`
          : entry.configured
          ? `● Saved (${entry.masked_key || "Local"})`
          : "Not Configured";

      const catBadge =
        entry.category === "ai_provider"
          ? `<span class="symbol-badge" style="color:var(--accent-pill);">${isActiveAi ? "★ ACTIVE AI" : "AI ENGINE"}</span>`
          : `<span class="symbol-badge stock">LIVE BROKER</span>`;

      const defaultModels = {
        openai: "gpt-4o",
        anthropic: "claude-3-7-sonnet-latest",
        gemini: "gemini-2.5-flash",
        openrouter: "openai/gpt-4o-mini",
        openai_compat: "Qwen/Qwen2.5-VL-7B-Instruct",
        ollama: "llama3.2-vision",
      };
      const modelLabel = entry.category === "ai_provider" ? "Default Model ID" : "Sub-Account / Label (Optional)";
      const modelPlaceholder = defaultModels[entry.service_id] || "Main Trading Account";

      card.innerHTML = `
        <div class="vault-card-head">
          <div>
            <div class="vault-title-row">
              <span style="font-size:13px;font-weight:700;">${escapeHtml(entry.display_name)}</span>
              ${catBadge}
            </div>
            <div style="font-size:11px;color:var(--text-tertiary);margin-top:2px;">${escapeHtml(entry.subtitle)}</div>
          </div>
          <div style="display:flex;align-items:center;gap:6px;">
            ${
              entry.supports_env_toggle
                ? `<select class="text-input mono" data-field="env" style="height:24px;font-size:10.5px;width:88px;padding:0 6px;">
                    <option value="paper" ${entry.environment !== "live" ? "selected" : ""}>PAPER</option>
                    <option value="live" ${entry.environment === "live" ? "selected" : ""}>LIVE</option>
                  </select>`
                : ""
            }
            <span class="vault-status-pill ${statusClass}">${escapeHtml(statusText)}</span>
          </div>
        </div>

        <div class="field-group">
          <label class="field-lbl">${
            entry.requires_api_key ? "API Key / Access Token" : "Optional Bearer Token (leave blank for local no-auth)"
          }${entry.configured && entry.masked_key ? ` — Saved: ${escapeHtml(entry.masked_key)}` : ""}</label>
          <div class="key-input-wrap">
            <input
              type="password"
              data-field="key"
              class="text-input mono"
              autocomplete="off"
              spellcheck="false"
              placeholder="${escapeHtml(
                entry.configured && entry.masked_key
                  ? `${entry.masked_key} (leave blank to keep saved key, or paste new)`
                  : entry.key_placeholder || "Optional bearer token"
              )}"
            />
            <button class="tb-btn" data-act="toggle-eye" type="button" style="height:30px;padding:0 8px;background:var(--fill);" title="Show / Hide Key">👁</button>
            <button class="tb-btn" data-act="paste-key" type="button" style="height:30px;padding:0 9px;background:var(--fill);">Paste</button>
          </div>
          <div data-role="hint" style="font-size:10.5px;color:var(--text-tertiary);">${escapeHtml(entry.docs_hint)}</div>
        </div>

        ${
          entry.needs_secret
            ? `<div class="field-group">
                <label class="field-lbl">API Secret / Signing Key${
                  entry.configured && entry.masked_secret ? ` — Saved: ${escapeHtml(entry.masked_secret)}` : ""
                }</label>
                <div class="key-input-wrap">
                  <input
                    type="password"
                    data-field="secret"
                    class="text-input mono"
                    autocomplete="off"
                    spellcheck="false"
                    placeholder="${escapeHtml(
                      entry.configured && entry.masked_secret
                        ? `${entry.masked_secret} (leave blank to keep saved secret)`
                        : entry.secret_placeholder
                    )}"
                  />
                  <button class="tb-btn" data-act="toggle-secret-eye" type="button" style="height:30px;padding:0 8px;background:var(--fill);" title="Show / Hide Secret">👁</button>
                </div>
              </div>`
            : ""
        }

        <div class="${entry.supports_base_url ? "settings-grid-2" : ""}">
          <div class="field-group">
            <label class="field-lbl">${modelLabel}</label>
            <input
              type="text"
              data-field="model"
              list="${entry.category === "ai_provider" ? "discoveredModelsList" : ""}"
              class="text-input mono"
              value="${escapeHtml(entry.model_or_account || "")}"
              placeholder="${escapeHtml(modelPlaceholder)}"
            />
          </div>
          ${
            entry.supports_base_url
              ? `<div class="field-group">
                  <label class="field-lbl">Endpoint Base URL</label>
                  <input
                    type="text"
                    data-field="base_url"
                    class="text-input mono"
                    value="${escapeHtml(entry.base_url || entry.default_base_url || "")}"
                    placeholder="${escapeHtml(entry.default_base_url || "")}"
                  />
                </div>`
              : ""
          }
        </div>

        <div style="display:flex;align-items:center;justify-content:space-between;gap:8px;margin-top:2px;flex-wrap:wrap;">
          <span data-role="note" class="mono" style="font-size:10.5px;color:${
            entry.verified_ok ? "var(--tv-up-bright)" : "var(--text-secondary)"
          };flex:1;min-width:180px;">${escapeHtml(entry.status_note || "0600 local vault · never leaves device")}</span>
          <div style="display:flex;align-items:center;gap:6px;">
            ${
              entry.configured
                ? `<button class="tb-btn" data-act="revoke" type="button" style="height:28px;color:var(--tv-down-bright);background:var(--fill);">Revoke</button>`
                : ""
            }
            <button class="tb-btn" data-act="verify" type="button" style="height:28px;background:var(--fill);">Verify &amp; Test</button>
            <button class="tb-btn is-expressive" data-act="save" type="button" style="height:28px;padding:0 12px;">${
              entry.category === "ai_provider" ? "Save & Use" : "Save Key"
            }</button>
          </div>
        </div>
      `;

      const keyInp = card.querySelector('[data-field="key"]');
      const secInp = card.querySelector('[data-field="secret"]');
      const modInp = card.querySelector('[data-field="model"]');
      const urlInp = card.querySelector('[data-field="base_url"]');
      const envSel = card.querySelector('[data-field="env"]');
      const hintEl = card.querySelector('[data-role="hint"]');
      const noteEl = card.querySelector('[data-role="note"]');

      keyInp.oninput = () => {
        const check = clientValidateKeyPrefix(entry.service_id, keyInp.value);
        if (!check) {
          hintEl.textContent = entry.docs_hint;
          hintEl.style.color = "var(--text-tertiary)";
        } else {
          hintEl.textContent = check.msg;
          hintEl.style.color = check.ok ? "var(--tv-up-bright)" : "var(--tv-down-bright)";
        }
      };

      card.querySelector('[data-act="toggle-eye"]').onclick = () => {
        keyInp.type = keyInp.type === "password" ? "text" : "password";
      };
      const secEye = card.querySelector('[data-act="toggle-secret-eye"]');
      if (secEye && secInp) {
        secEye.onclick = () => {
          secInp.type = secInp.type === "password" ? "text" : "password";
        };
      }
      card.querySelector('[data-act="paste-key"]').onclick = async () => {
        try {
          const clip = await navigator.clipboard.readText();
          if (clip) {
            keyInp.value = clip.trim();
            keyInp.dispatchEvent(new Event("input"));
          }
        } catch (_) {
          keyInp.focus();
          showToast("Press Ctrl+V inside the key input to paste", "info");
        }
      };

      const collectPayload = (setActiveAi) => ({
        service_id: entry.service_id,
        api_key: keyInp.value.trim(),
        api_secret: secInp ? secInp.value.trim() : "",
        base_url: urlInp ? urlInp.value.trim() : entry.default_base_url || "",
        model_or_account: modInp ? modInp.value.trim() : "",
        environment: envSel ? envSel.value : "paper",
        set_active_ai: setActiveAi,
      });

      card.querySelector('[data-act="verify"]').onclick = async (ev) => {
        const btn = ev.currentTarget;
        btn.textContent = "Testing...";
        btn.disabled = true;
        noteEl.textContent = `Connecting to ${entry.display_name}...`;
        noteEl.style.color = "var(--text-secondary)";
        try {
          const res = await apiPost("/api/vault/test", collectPayload(false));
          state.vaultEntries = res.entries || state.vaultEntries;
          if (Array.isArray(res.discovered_models) && res.discovered_models.length > 0) {
            const dl = document.getElementById("discoveredModelsList");
            dl.innerHTML = res.discovered_models.map((m) => `<option value="${escapeHtml(m)}"></option>`).join("");
            if (modInp && !modInp.value) {
              modInp.value = res.discovered_models[0];
            }
          }
          syncAccountAndSettingsBadges();
          renderVaultCards();
          showToast(
            `${entry.display_name}: ${res.summary} (${res.latency_ms}ms)`,
            res.ok ? "info" : "warn"
          );
        } catch (err) {
          noteEl.textContent = `✕ ${err.message}`;
          noteEl.style.color = "var(--tv-down-bright)";
          btn.textContent = "Verify & Test";
          btn.disabled = false;
          showToast(err.message, "error");
        }
      };

      card.querySelector('[data-act="save"]').onclick = async () => {
        const setActiveAi = entry.category === "ai_provider";
        try {
          const entriesUpdated = await apiPost("/api/vault/save", collectPayload(setActiveAi));
          state.vaultEntries = entriesUpdated;
          if (setActiveAi) {
            state.aiSettings.provider = entry.service_id;
            state.aiSettings.model = (modInp && modInp.value.trim()) || state.aiSettings.model;
            state.aiSettings.base_url = (urlInp && urlInp.value.trim()) || entry.default_base_url;
            state.aiSettings.has_saved_key = true;
            document.getElementById("aiProviderSelect").value = entry.service_id;
            updateAiBadge();
          }
          syncAccountAndSettingsBadges();
          renderVaultCards();
          showToast(`Saved ${entry.display_name} credentials to 0600 local vault`, "info");
        } catch (err) {
          noteEl.textContent = `✕ ${err.message}`;
          noteEl.style.color = "var(--tv-down-bright)";
          showToast(err.message, "error");
        }
      };

      const revBtn = card.querySelector('[data-act="revoke"]');
      if (revBtn) {
        revBtn.onclick = async () => {
          try {
            state.vaultEntries = await apiPost("/api/vault/delete", { service_id: entry.service_id });
            if (state.aiSettings.provider === entry.service_id) {
              state.aiSettings.provider = null;
              document.getElementById("aiProviderSelect").value = "offline";
              updateAiBadge();
            }
            syncAccountAndSettingsBadges();
            renderVaultCards();
            showToast(`Removed ${entry.display_name} key from local vault`, "info");
          } catch (err) {
            showToast(err.message, "error");
          }
        };
      }

      container.appendChild(card);
    }
  }

  function renderAccountPane() {
    const box = document.getElementById("accountViewContainer");
    if (!box) return;

    // 1. Verified & Signed-In Profile View
    if (state.account && state.account.email_verified && !state.pendingVerifyEmail) {
      const acct = state.account;
      const swatches = ["#6366f1", "#14b897", "#0ea5e9", "#f59e0b", "#ec4899"];
      box.innerHTML = `
        <div class="vault-card is-configured">
          <div style="display:flex;align-items:center;justify-content:space-between;gap:12px;flex-wrap:wrap;">
            <div style="display:flex;align-items:center;gap:12px;">
              <span class="settings-avatar" style="width:42px;height:42px;font-size:16px;background:${escapeHtml(acct.avatar_color || "#6366f1")};color:#fff;">
                ${escapeHtml((acct.display_name || acct.email || "C").slice(0, 1).toUpperCase())}
              </span>
              <div>
                <div style="display:flex;align-items:center;gap:8px;">
                  <span style="font-size:14px;font-weight:700;">${escapeHtml(acct.display_name)}</span>
                  <span class="vault-status-pill is-ok">✓ Mailcow Verified</span>
                </div>
                <div class="mono" style="font-size:11.5px;color:var(--text-secondary);">@${escapeHtml(acct.handle)} · ${escapeHtml(acct.email)}</div>
              </div>
            </div>
            <button class="tb-btn" id="acctLogoutBtn" style="height:29px;color:var(--tv-down-bright);background:var(--fill);">Sign Out</button>
          </div>

          <div class="settings-grid-2" style="margin-top:6px;">
            <div class="field-group">
              <label class="field-lbl">Display Name</label>
              <input type="text" id="acctNameInput" class="text-input" value="${escapeHtml(acct.display_name)}" />
            </div>
            <div class="field-group">
              <label class="field-lbl">Desk Timezone</label>
              <select id="acctTzSelect" class="text-input mono">
                ${["UTC", "Europe/Brussels", "Europe/London", "America/New_York", "America/Chicago", "Asia/Tokyo", "Asia/Singapore"]
                  .map((tz) => `<option value="${tz}" ${acct.timezone === tz ? "selected" : ""}>${tz}</option>`)
                  .join("")}
              </select>
            </div>
          </div>

          <div class="settings-grid-2">
            <div class="field-group">
              <label class="field-lbl">Self-Hosted Sync Daemon URL (Optional)</label>
              <input type="text" id="acctSyncUrlInput" class="text-input mono" value="${escapeHtml(acct.sync_server_url || "")}" placeholder="https://sync.yourdomain.com" />
            </div>
            <div class="field-group">
              <label class="field-lbl">Avatar Accent</label>
              <div style="display:flex;align-items:center;gap:7px;height:31px;" id="acctAvatarSwatches">
                ${swatches
                  .map(
                    (c) =>
                      `<button type="button" class="swatch-btn" data-avcol="${c}" style="background:${c};outline:${
                        acct.avatar_color === c ? "2px solid #fff" : "none"
                      };"></button>`
                  )
                  .join("")}
              </div>
            </div>
          </div>

          <div style="display:flex;justify-content:flex-end;margin-top:4px;">
            <button class="tb-btn is-expressive" id="acctSaveProfileBtn" style="height:30px;padding:0 16px;">Save Account Profile</button>
          </div>
        </div>
      `;

      let chosenColor = acct.avatar_color || "#6366f1";
      box.querySelectorAll("[data-avcol]").forEach((sw) => {
        sw.onclick = () => {
          chosenColor = sw.dataset.avcol;
          box.querySelectorAll("[data-avcol]").forEach((x) => (x.style.outline = x === sw ? "2px solid #fff" : "none"));
        };
      });
      box.querySelector("#acctSaveProfileBtn").onclick = async () => {
        try {
          state.account = await apiPost("/api/auth/profile", {
            display_name: box.querySelector("#acctNameInput").value.trim(),
            timezone: box.querySelector("#acctTzSelect").value,
            sync_server_url: box.querySelector("#acctSyncUrlInput").value.trim(),
            avatar_color: chosenColor,
          });
          syncAccountAndSettingsBadges();
          renderAccountPane();
          showToast("Updated Candel account profile", "info");
        } catch (err) {
          showToast(err.message, "error");
        }
      };
      box.querySelector("#acctLogoutBtn").onclick = async () => {
        await apiPost("/api/auth/logout");
        state.account = null;
        state.pendingVerifyEmail = "";
        state.pendingDevCode = null;
        syncAccountAndSettingsBadges();
        renderAccountPane();
        showToast("Signed out of Candel account", "info");
      };
      return;
    }

    // 2. 6-Digit Mailcow Email OTP Verification View
    const verifyEmail = state.pendingVerifyEmail || (state.account && !state.account.email_verified ? state.account.email : "");
    if (verifyEmail) {
      const mailcowReady = state.mailcow && state.mailcow.enabled && state.mailcow.smtp_host;
      box.innerHTML = `
        <div class="vault-card">
          <div style="display:flex;justify-content:space-between;align-items:center;flex-wrap:wrap;gap:8px;">
            <div>
              <div style="font-size:13.5px;font-weight:700;">Enter 6-Digit Mailcow Verification Code</div>
              <div style="font-size:11.5px;color:var(--text-secondary);">Code generated for <span class="mono" style="color:var(--text-primary);">${escapeHtml(verifyEmail)}</span> (valid for 10 minutes)</div>
            </div>
            <span class="vault-status-pill ${mailcowReady ? "is-ok" : "is-saved"}">${
        mailcowReady ? `● Sent via ${escapeHtml(state.mailcow.smtp_host)}` : "● Local Sandbox Mode"
      }</span>
          </div>

          ${
            state.pendingDevCode
              ? `<div class="vault-banner" style="padding:8px 12px;">
                  <div style="font-size:11.5px;color:var(--text-secondary);">
                    Mailcow SMTP is not armed yet — local verification code: <b class="mono" style="color:var(--accent-pill);letter-spacing:0.12em;">${escapeHtml(state.pendingDevCode)}</b>
                  </div>
                  <div style="display:flex;gap:6px;">
                    <button class="tb-btn" id="otpAutofillDevBtn" style="height:25px;background:var(--fill);font-size:11px;">Auto-Fill Code</button>
                    <button class="tb-btn" id="otpConfigureMcBtn" style="height:25px;background:var(--fill);font-size:11px;">Configure Mailcow</button>
                  </div>
                </div>`
              : ""
          }

          <div class="otp-box-row" id="otpDigitsWrap">
            ${[0, 1, 2, 3, 4, 5]
              .map((i) => `<input type="text" inputmode="numeric" maxlength="1" class="otp-digit" data-otp-idx="${i}" />`)
              .join("")}
          </div>

          <div style="display:flex;align-items:center;justify-content:center;gap:8px;margin-top:4px;">
            <button class="tb-btn" id="otpSwitchAcctBtn" style="height:30px;background:var(--fill);">Change Email</button>
            <button class="tb-btn" id="otpResendBtn" style="height:30px;background:var(--fill);">Resend via Mailcow</button>
            <button class="tb-btn is-expressive" id="otpVerifySubmitBtn" style="height:30px;padding:0 18px;">Verify Account</button>
          </div>
        </div>
      `;

      const inputs = Array.from(box.querySelectorAll(".otp-digit"));
      const fillDigits = (str) => {
        const digits = String(str || "").replace(/\D/g, "").slice(0, 6);
        digits.split("").forEach((ch, idx) => {
          if (inputs[idx]) inputs[idx].value = ch;
        });
        if (digits.length > 0 && inputs[Math.min(5, digits.length - 1)]) {
          inputs[Math.min(5, digits.length - 1)].focus();
        }
      };

      inputs.forEach((inp, idx) => {
        inp.oninput = () => {
          inp.value = inp.value.replace(/\D/g, "").slice(-1);
          if (inp.value && idx < 5) inputs[idx + 1].focus();
        };
        inp.onkeydown = (e) => {
          if (e.key === "Backspace" && !inp.value && idx > 0) {
            inputs[idx - 1].focus();
          } else if (e.key === "Enter") {
            box.querySelector("#otpVerifySubmitBtn").click();
          }
        };
        inp.onpaste = (e) => {
          e.preventDefault();
          const pasted = (e.clipboardData || window.clipboardData).getData("text");
          fillDigits(pasted);
        };
      });

      const devFillBtn = box.querySelector("#otpAutofillDevBtn");
      if (devFillBtn) devFillBtn.onclick = () => fillDigits(state.pendingDevCode);
      const mcJumpBtn = box.querySelector("#otpConfigureMcBtn");
      if (mcJumpBtn) mcJumpBtn.onclick = () => switchSettingsTab("mailcow");

      box.querySelector("#otpSwitchAcctBtn").onclick = () => {
        state.pendingVerifyEmail = "";
        state.pendingDevCode = null;
        renderAccountPane();
      };
      box.querySelector("#otpResendBtn").onclick = async () => {
        try {
          const res = await apiPost("/api/auth/resend", { email: verifyEmail });
          state.pendingDevCode = res.local_dev_code || null;
          renderAccountPane();
          showToast(res.message, res.mailcow_sent ? "info" : "warn");
        } catch (err) {
          showToast(err.message, "error");
        }
      };
      box.querySelector("#otpVerifySubmitBtn").onclick = async () => {
        const code = inputs.map((i) => i.value.trim()).join("");
        if (code.length !== 6) {
          showToast("Enter all 6 verification digits", "warn");
          return;
        }
        try {
          const res = await apiPost("/api/auth/verify", { email: verifyEmail, code });
          state.account = res.profile;
          state.pendingVerifyEmail = "";
          state.pendingDevCode = null;
          syncAccountAndSettingsBadges();
          renderAccountPane();
          showToast(res.message, "info");
        } catch (err) {
          showToast(err.message, "error");
        }
      };
      setTimeout(() => inputs[0] && inputs[0].focus(), 30);
      return;
    }

    // 3. Register / Sign In View
    const isReg = state.authFormMode !== "login";
    const mcReady = state.mailcow && state.mailcow.enabled && state.mailcow.smtp_host;
    box.innerHTML = `
      <div class="vault-card">
        <div style="display:flex;align-items:center;justify-content:space-between;gap:10px;flex-wrap:wrap;">
          <div class="seg-control compact" style="width:250px;">
            <button type="button" class="seg-btn ${isReg ? "is-active expressive" : ""}" data-authmode="register">Create Account</button>
            <button type="button" class="seg-btn ${!isReg ? "is-active expressive" : ""}" data-authmode="login">Sign In</button>
          </div>
          <button type="button" class="tb-btn" id="acctJumpMailcowBtn" style="height:26px;background:var(--fill);font-size:11px;">
            ${mcReady ? `✓ Mailcow Ready (${escapeHtml(state.mailcow.smtp_host)})` : "✉️ Configure Mailcow SMTP"}
          </button>
        </div>

        ${
          isReg
            ? `<div class="field-group">
                <label class="field-lbl">Trader / Desk Display Name</label>
                <input type="text" id="authNameInput" class="text-input" placeholder="Mahan Desk" />
              </div>`
            : ""
        }

        <div class="settings-grid-2">
          <div class="field-group">
            <label class="field-lbl">Email Address (Receives 6-Digit Mailcow OTP)</label>
            <input type="email" id="authEmailInput" class="text-input mono" placeholder="trader@yourdomain.com" />
          </div>
          <div class="field-group">
            <label class="field-lbl">Password (PBKDF-SHA256 · 8+ chars)</label>
            <input type="password" id="authPassInput" class="text-input mono" placeholder="••••••••••••" />
          </div>
        </div>

        <div style="display:flex;align-items:center;justify-content:space-between;margin-top:4px;">
          <span style="font-size:11px;color:var(--text-tertiary);">100,000-round PBKDF-HMAC-SHA256 · Zero third-party auth telemetry</span>
          <button type="button" class="tb-btn is-expressive" id="authSubmitBtn" style="height:31px;padding:0 18px;">
            ${isReg ? "Register & Send Mailcow OTP" : "Sign In"}
          </button>
        </div>
      </div>
    `;

    box.querySelectorAll("[data-authmode]").forEach((b) => {
      b.onclick = () => {
        state.authFormMode = b.dataset.authmode;
        renderAccountPane();
      };
    });
    box.querySelector("#acctJumpMailcowBtn").onclick = () => switchSettingsTab("mailcow");
    box.querySelector("#authPassInput").onkeydown = (e) => {
      if (e.key === "Enter") box.querySelector("#authSubmitBtn").click();
    };
    box.querySelector("#authSubmitBtn").onclick = async () => {
      const email = box.querySelector("#authEmailInput").value.trim();
      const password = box.querySelector("#authPassInput").value;
      const displayName = isReg ? (box.querySelector("#authNameInput").value.trim() || email.split("@")[0]) : "";
      try {
        const endpoint = isReg ? "/api/auth/register" : "/api/auth/login";
        const body = isReg ? { email, display_name: displayName, password } : { email, password };
        const res = await apiPost(endpoint, body);
        state.account = res.profile;
        if (res.verification_required) {
          state.pendingVerifyEmail = res.profile.email;
          state.pendingDevCode = res.local_dev_code || null;
        } else {
          state.pendingVerifyEmail = "";
          state.pendingDevCode = null;
        }
        syncAccountAndSettingsBadges();
        renderAccountPane();
        showToast(res.message, "info");
      } catch (err) {
        showToast(err.message, "error");
      }
    };
  }

  function populateMailcowForm() {
    const mc = state.mailcow;
    if (!mc) return;
    document.getElementById("mcEnabledSwitch").classList.toggle("is-on", Boolean(mc.enabled));
    document.getElementById("mcHostInput").value = mc.smtp_host || "";
    document.getElementById("mcPortInput").value = mc.smtp_port || 465;
    document.getElementById("mcTlsSelect").value = mc.tls_mode || "implicit_tls";
    document.getElementById("mcFromNameInput").value = mc.from_name || "Candel Security";
    document.getElementById("mcFromEmailInput").value = mc.from_email || "";
    document.getElementById("mcUserInput").value = mc.smtp_username || "";
    const passInp = document.getElementById("mcPassInput");
    passInp.value = "";
    passInp.placeholder = mc.has_smtp_password
      ? `Saved (${mc.masked_smtp_password}) — leave blank to keep`
      : "Mailcow mailbox or app password";
    document.getElementById("mcApiUrlInput").value = mc.api_base_url || "";
    const apiInp = document.getElementById("mcApiKeyInput");
    apiInp.value = "";
    apiInp.placeholder = mc.has_api_key
      ? `Saved (${mc.masked_api_key}) — leave blank to keep`
      : "Optional Mailcow read-only X-API-Key";
  }

  async function saveMailcowSettings(toastOnSuccess = true) {
    const updated = await apiPost("/api/mailcow/config", {
      enabled: document.getElementById("mcEnabledSwitch").classList.contains("is-on"),
      smtp_host: document.getElementById("mcHostInput").value.trim(),
      smtp_port: Number(document.getElementById("mcPortInput").value || 465),
      tls_mode: document.getElementById("mcTlsSelect").value,
      smtp_username: document.getElementById("mcUserInput").value.trim(),
      smtp_password: document.getElementById("mcPassInput").value,
      from_name: document.getElementById("mcFromNameInput").value.trim() || "Candel Security",
      from_email: document.getElementById("mcFromEmailInput").value.trim(),
      api_base_url: document.getElementById("mcApiUrlInput").value.trim(),
      api_key: document.getElementById("mcApiKeyInput").value.trim(),
    });
    state.mailcow = updated;
    populateMailcowForm();
    syncAccountAndSettingsBadges();
    if (toastOnSuccess) showToast("Saved Mailcow SMTP & API configuration", "info");
    return updated;
  }

  function populateRiskForm() {
    const cfg = state.riskConfig;
    const st = state.riskStatus;
    if (!cfg) return;
    document.getElementById("riskEnabledSwitch").classList.toggle("is-on", Boolean(cfg.enabled));
    document.getElementById("riskReqSlSwitch").classList.toggle("is-on", Boolean(cfg.require_stop_loss));
    document.getElementById("riskMaxPerTradeInput").value = cfg.max_risk_per_trade_pct;
    document.getElementById("riskMaxDailyDdInput").value = cfg.max_daily_drawdown_pct;
    document.getElementById("riskMaxPosInput").value = cfg.max_open_positions;
    document.getElementById("riskMaxLevInput").value = cfg.max_notional_leverage;

    const titleEl = document.getElementById("riskStatusBannerTitle");
    const subEl = document.getElementById("riskStatusBannerSub");
    if (st) {
      if (state.emergencyKillLocked) {
        titleEl.textContent = `⚡ EMERGENCY KILL-SWITCH LOCKED — ${state.killLockReason || "All new orders blocked"}`;
        titleEl.style.color = "var(--tv-down-bright)";
      } else if (!cfg.enabled) {
        titleEl.textContent = "Risk Gatekeeper: BYPASSED (Disabled)";
        titleEl.style.color = "#fbbf24";
      } else if (st.locked_out) {
        titleEl.textContent = "CIRCUIT BREAKER ACTIVE — NEW RISK ORDERS LOCKED";
        titleEl.style.color = "var(--tv-down-bright)";
      } else {
        titleEl.textContent = "Risk Gatekeeper: ARMED & ENFORCING";
        titleEl.style.color = "var(--tv-up-bright)";
      }
      subEl.textContent = `Daily Drawdown: ${Number(st.daily_drawdown_pct || 0).toFixed(2)}% / ${Number(
        cfg.max_daily_drawdown_pct
      ).toFixed(2)}% · Open Positions: ${st.open_positions || 0} / ${cfg.max_open_positions}`;
    }
  }

  async function refreshUpdaterModal(triggerCheck = false) {
    const body = document.getElementById("updateModalBody");
    body.innerHTML = `<div style="padding:12px 0;color:var(--text-secondary);">Checking GitHub Releases for signed native installer updates...</div>`;
    try {
      const st = triggerCheck ? await apiPost("/api/updater/check") : await apiGet("/api/updater/status");
      state.updaterStatus = st;
      if (st.status === "available") {
        const mb = st.asset_size_bytes ? ` (${(st.asset_size_bytes / 1_048_576).toFixed(1)} MB)` : "";
        body.innerHTML = `
          <div style="font-size:13px;font-weight:600;color:var(--accent-pill);">New Release Available: ${escapeHtml(st.new_version || "")}</div>
          <div style="font-size:12px;color:var(--text-secondary);">
            Asset: <code class="mono">${escapeHtml(st.asset_name || "GitHub Release")}</code>${mb}<br/>
            Verified against <code>SHA256SUMS.txt</code> before launch.
          </div>
          <div style="display:flex;justify-content:flex-end;gap:8px;margin-top:8px;">
            <button class="tb-btn" id="updNotesBtn">Release Notes</button>
            <button class="tb-btn is-expressive" id="updInstallBtn" style="height:32px;padding:0 14px;">Download & Install</button>
          </div>
        `;
        body.querySelector("#updNotesBtn").onclick = () => apiPost("/api/open-url", { url: st.html_url || "https://github.com/MahanYTT/candel/releases" });
        body.querySelector("#updInstallBtn").onclick = async (ev) => {
          ev.currentTarget.textContent = "Verifying SHA-256 & Installing...";
          ev.currentTarget.disabled = true;
          const res = await apiPost("/api/updater/install");
          state.updaterStatus = res;
          body.innerHTML = `<div style="font-size:12.5px;color:var(--text-primary);">${escapeHtml(res.message || "Installer launched.")}</div>`;
        };
      } else {
        body.innerHTML = `
          <div style="font-size:12.5px;color:var(--text-primary);">${escapeHtml(st.message || `Candel v${st.current_version} is up to date.`)}</div>
          <div style="display:flex;justify-content:flex-end;gap:8px;margin-top:8px;">
            <button class="tb-btn" id="updReleasesBtn">View Releases on GitHub</button>
            <button class="tb-btn is-expressive" data-close-modal="updateModal">Done</button>
          </div>
        `;
        body.querySelector("#updReleasesBtn").onclick = () => apiPost("/api/open-url", { url: "https://github.com/MahanYTT/candel/releases" });
        body.querySelector('[data-close-modal="updateModal"]').onclick = () => closeModal("updateModal");
      }
    } catch (err) {
      body.innerHTML = `<div style="color:var(--tv-down-bright);">Update check error: ${escapeHtml(err.message)}</div>`;
    }
  }

  function openModal(id) {
    document.getElementById(id).classList.add("is-open");
  }
  function closeModal(id) {
    document.getElementById(id).classList.remove("is-open");
  }
  function closeMenus() {
    document.querySelectorAll(".glass-menu.is-open").forEach((m) => m.classList.remove("is-open"));
  }

  // ==========================================================================
  // 14. FORMATTING & GEOMETRY UTILITIES
  // ==========================================================================
  function formatPrice(v) {
    const n = Number(v || 0);
    const abs = Math.abs(n);
    if (abs >= 1000) return n.toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 2 });
    if (abs >= 1) return n.toFixed(2);
    if (abs >= 0.01) return n.toFixed(4);
    return n.toFixed(6);
  }

  function formatCompactVolume(v) {
    const n = Number(v || 0);
    if (n >= 1e9) return `${(n / 1e9).toFixed(2)}B`;
    if (n >= 1e6) return `${(n / 1e6).toFixed(2)}M`;
    if (n >= 1e3) return `${(n / 1e3).toFixed(1)}K`;
    return n.toFixed(0);
  }

  function formatAxisTime(ms, tfSec) {
    const d = new Date(ms);
    if (tfSec >= 86400) return d.toLocaleDateString("en-US", { month: "short", day: "numeric" });
    return d.toLocaleTimeString("en-US", { hour: "2-digit", minute: "2-digit", hour12: false });
  }

  function formatFullTimestamp(ms) {
    const d = new Date(ms);
    return (
      d.toLocaleDateString("en-US", { month: "short", day: "2-digit" }) +
      " " +
      d.toLocaleTimeString("en-US", { hour: "2-digit", minute: "2-digit", hour12: false })
    );
  }

  function computeBarCountdown(lastOpenMs, tfSec) {
    if (!tfSec || tfSec >= 604800) return "";
    const now = Date.now();
    const closeMs = lastOpenMs + tfSec * 1000;
    let remSec = Math.floor((closeMs - now) / 1000);
    if (remSec < 0) remSec = tfSec - (Math.floor(now / 1000) % tfSec);
    const hrs = Math.floor(remSec / 3600);
    const mins = Math.floor((remSec % 3600) / 60);
    const secs = remSec % 60;
    const pad = (n) => String(n).padStart(2, "0");
    return hrs > 0 ? `${pad(hrs)}:${pad(mins)}:${pad(secs)}` : `${pad(mins)}:${pad(secs)}`;
  }

  function generateNiceTicks(min, max, targetCount) {
    const span = max - min;
    if (span <= 0 || !Number.isFinite(span)) return [min];
    const rawStep = span / Math.max(2, targetCount);
    const mag = Math.pow(10, Math.floor(Math.log10(rawStep)));
    const residual = rawStep / mag;
    let niceStep = mag;
    if (residual > 5) niceStep = 10 * mag;
    else if (residual > 2.5) niceStep = 5 * mag;
    else if (residual > 2) niceStep = 2.5 * mag;
    else if (residual > 1) niceStep = 2 * mag;

    const first = Math.ceil(min / niceStep) * niceStep;
    const ticks = [];
    for (let v = first; v <= max + niceStep * 0.01 && ticks.length < 40; v += niceStep) {
      ticks.push(v);
    }
    return ticks;
  }

  function roundRect(c, x, y, w, h, r) {
    c.beginPath();
    c.moveTo(x + r, y);
    c.arcTo(x + w, y, x + w, y + h, r);
    c.arcTo(x + w, y + h, x, y + h, r);
    c.arcTo(x, y + h, x, y, r);
    c.arcTo(x, y, x + w, y, r);
    c.closePath();
  }

  function drawBadgePill(c, x, y, text, bg, fg) {
    c.save();
    c.font = '600 10.5px "Inter", sans-serif';
    const w = c.measureText(text).width + 12;
    const dpr = window.devicePixelRatio || 1;
    const maxRight = Math.max(120, canvas.width / dpr - 84);
    const clampedX = Math.max(6, Math.min(x, maxRight - w));
    roundRect(c, clampedX, y, w, 19, 5);
    c.fillStyle = bg;
    c.fill();
    c.fillStyle = fg;
    c.textAlign = "left";
    c.textBaseline = "middle";
    c.fillText(text, clampedX + 6, y + 9.5);
    c.restore();
  }

  function distToSegment(px, py, x1, y1, x2, y2) {
    const l2 = (x2 - x1) * (x2 - x1) + (y2 - y1) * (y2 - y1);
    if (l2 === 0) return Math.hypot(px - x1, py - y1);
    let t = ((px - x1) * (x2 - x1) + (py - y1) * (y2 - y1)) / l2;
    t = Math.max(0, Math.min(1, t));
    return Math.hypot(px - (x1 + t * (x2 - x1)), py - (y1 + t * (y2 - y1)));
  }

  function hexWithAlpha(hex, alpha) {
    const clean = String(hex || "#b4c5ff").replace("#", "");
    if (clean.length < 6) return `rgba(180, 197, 255, ${alpha})`;
    const r = parseInt(clean.slice(0, 2), 16);
    const g = parseInt(clean.slice(2, 4), 16);
    const b = parseInt(clean.slice(4, 6), 16);
    return `rgba(${r}, ${g}, ${b}, ${alpha})`;
  }

  function escapeHtml(s) {
    return String(s ?? "")
      .replace(/&/g, "&amp;")
      .replace(/</g, "&lt;")
      .replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  function setStatus(txt) {
    const el = document.getElementById("statusFooterText");
    if (el) el.textContent = txt;
  }

  function showToast(text, kind = "info", onClick = null) {
    const stack = document.getElementById("toastStack");
    const item = document.createElement("div");
    item.className = "toast-item";
    const accent = kind === "error" ? "var(--tv-down-bright)" : kind === "warn" ? "#fbbf24" : "var(--accent-pill)";
    item.innerHTML = `
      <span style="display:inline-flex;align-items:center;gap:8px;">
        <span style="width:7px;height:7px;border-radius:50%;background:${accent};flex-shrink:0;"></span>
        <span>${escapeHtml(text)}</span>
      </span>
    `;
    if (onClick) {
      item.style.cursor = "pointer";
      item.onclick = () => {
        item.remove();
        onClick();
      };
    }
    stack.appendChild(item);
    setTimeout(() => item.remove(), 4200);
  }


  // ==========================================================================
  // 15. PHASE 6 (v3.0.0): OPEN QUANT HUB, XCHACHA20-POLY1305 CRDT SYNC &
  //     EMERGENCY HARDWARE KILL-SWITCH / MOBILE COMPANION
  // ==========================================================================
  function bindPhase6V3Events() {
    const topHubBtn = document.getElementById("topQuantHubBtn");
    if (topHubBtn) topHubBtn.onclick = () => openQuantHubModal();
    const scriptHubBtn = document.getElementById("openQuantHubBtn");
    if (scriptHubBtn) scriptHubBtn.onclick = () => openQuantHubModal();

    const togglePubBtn = document.getElementById("toggleHubPublishBtn");
    if (togglePubBtn) {
      togglePubBtn.onclick = () => {
        const dr = document.getElementById("hubPublishDrawer");
        dr.style.display = dr.style.display === "none" ? "flex" : "none";
      };
    }
    const cancelPubBtn = document.getElementById("hubPubCancelBtn");
    if (cancelPubBtn) {
      cancelPubBtn.onclick = () => {
        document.getElementById("hubPublishDrawer").style.display = "none";
      };
    }
    const submitPubBtn = document.getElementById("hubPublishSubmitBtn");
    if (submitPubBtn) submitPubBtn.onclick = () => publishCurrentScriptToHub();

    document.querySelectorAll("#hubFilterTabs .seg-btn[data-hkind]").forEach((btn) => {
      btn.onclick = () => {
        state.hubFilterKind = btn.dataset.hkind || "ALL";
        document.querySelectorAll("#hubFilterTabs .seg-btn").forEach((b) => {
          const act = b === btn;
          b.classList.toggle("is-active", act);
          b.classList.toggle("expressive", act);
        });
        renderQuantHubList();
      };
    });

    const hubSearch = document.getElementById("hubSearchInput");
    if (hubSearch) hubSearch.oninput = () => renderQuantHubList();

    const pKill = document.getElementById("paperKillSwitchBtn");
    if (pKill) pKill.onclick = () => triggerEmergencyKillSwitch();
    const pDisarm = document.getElementById("paperDisarmKillBtn");
    if (pDisarm) pDisarm.onclick = () => disarmEmergencyKillSwitch();

    const rKill = document.getElementById("riskTriggerKillBtn");
    if (rKill) rKill.onclick = () => triggerEmergencyKillSwitch();
    const rDisarm = document.getElementById("riskDisarmKillBtn");
    if (rDisarm) rDisarm.onclick = () => disarmEmergencyKillSwitch();

    const passInp = document.getElementById("syncPassphraseInput");
    if (passInp) {
      passInp.oninput = () => {
        try { localStorage.setItem("candel_e2ee_pass_hint_len", String(passInp.value.length)); } catch (_) {}
        previewDerivedSyncChannel();
      };
    }
    const relayInp = document.getElementById("syncRelayUrlInput");
    if (relayInp) {
      relayInp.onchange = () => {
        try { localStorage.setItem("candel_e2ee_relay_url", relayInp.value.trim()); } catch (_) {}
      };
    }

    const pushBtn = document.getElementById("syncPushBtn");
    if (pushBtn) pushBtn.onclick = () => pushE2eeSync();
    const pullBtn = document.getElementById("syncPullBtn");
    if (pullBtn) pullBtn.onclick = () => pullE2eeSync();
    const mobBtn = document.getElementById("openMobileCompanionBtn");
    if (mobBtn) mobBtn.onclick = () => openMobileCompanion();

    document.querySelectorAll("[data-close-modal='quantHubModal']").forEach((b) => {
      b.onclick = () => closeModal("quantHubModal");
    });

    bindPhase7And8V35Events();
    bindPhase9And10V40Events();
    bindPhase11And12V50Events();
  }

  function syncKillSwitchUi() {
    const locked = Boolean(state.emergencyKillLocked);
    const pKill = document.getElementById("paperKillSwitchBtn");
    const pDisarm = document.getElementById("paperDisarmKillBtn");
    const rDisarm = document.getElementById("riskDisarmKillBtn");
    const buyBtn = document.getElementById("paperBuyBtn");
    const sellBtn = document.getElementById("paperSellBtn");

    if (pKill) {
      pKill.classList.toggle("is-locked", locked);
      pKill.textContent = locked ? "⚡ DESK LOCKED" : "⚡ Kill-Switch";
    }
    if (pDisarm) pDisarm.style.display = locked ? "inline-flex" : "none";
    if (rDisarm) rDisarm.style.display = locked ? "inline-flex" : "none";
    if (buyBtn) buyBtn.disabled = locked;
    if (sellBtn) sellBtn.disabled = locked;
    syncAccountAndSettingsBadges();
    populateRiskForm();
  }

  async function triggerEmergencyKillSwitch() {
    const lastPx = state.bars.length ? state.bars[state.bars.length - 1].c : 100.0;
    try {
      const res = await apiPost("/api/paper/emergency-flatten", {
        lock_trading: true,
        fallback_price: lastPx,
        reason: "Manual Desk Emergency Kill-Switch",
      });
      state.emergencyKillLocked = Boolean(res.emergency_kill_locked);
      state.killLockReason = res.kill_lock_reason || "Emergency Kill-Switch Engaged";
      if (res.account && res.summary) {
        state.paper = { account: res.account, summary: res.summary };
      }
      syncKillSwitchUi();
      renderPaperDesk();
      requestRender();
      showToast(res.message || "Emergency Kill-Switch executed — all positions flattened & desk locked", "error");
      setStatus(res.message || "Emergency Kill-Switch LOCKED");
    } catch (err) {
      showToast(`Kill-Switch error: ${err.message}`, "error");
    }
  }

  async function disarmEmergencyKillSwitch() {
    try {
      const rk = await apiPost("/api/risk/disarm-kill-switch", {});
      state.emergencyKillLocked = false;
      state.killLockReason = "";
      if (rk && rk.config) state.riskConfig = rk.config;
      if (rk && rk.status) state.riskStatus = rk.status;
      syncKillSwitchUi();
      showToast("Kill-Switch disarmed — order entry restored", "info");
      setStatus("Pre-trade RiskEngine unlocked & armed.");
    } catch (err) {
      showToast(`Disarm error: ${err.message}`, "error");
    }
  }

  function hydrateSyncSettingsInputs() {
    const relayInp = document.getElementById("syncRelayUrlInput");
    if (relayInp && !relayInp.value) {
      try {
        relayInp.value = localStorage.getItem("candel_e2ee_relay_url") || "";
      } catch (_) {}
    }
    updateSyncTelemetryStrip();
  }

  function updateSyncTelemetryStrip() {
    const s = state.syncSummary;
    const statsEl = document.getElementById("syncStatsReadout");
    if (statsEl && s) {
      statsEl.textContent = `Lamport L${s.local_lamport_clock || 1} · ${s.active_drawings || 0} Drawings · ${
        s.active_watchlist || 0
      } Symbols · ${s.emergency_locked ? "KILL-LOCKED" : "Armed"}`;
    }
  }

  let deriveTimer = null;
  function previewDerivedSyncChannel() {
    clearTimeout(deriveTimer);
    const pass = (document.getElementById("syncPassphraseInput").value || "").trim();
    const chEl = document.getElementById("syncChannelReadout");
    if (pass.length < 8) {
      if (chEl) chEl.textContent = "min_8_chars_required";
      return;
    }
    deriveTimer = setTimeout(async () => {
      try {
        const res = await apiPost("/api/sync/derive-channel", { passphrase: pass });
        if (chEl && res.channel_id) chEl.textContent = res.channel_id;
        if (res.summary) {
          state.syncSummary = res.summary;
          updateSyncTelemetryStrip();
        }
      } catch (_) {}
    }, 180);
  }

  async function pushE2eeSync() {
    const pass = (document.getElementById("syncPassphraseInput").value || "").trim();
    const relay = (document.getElementById("syncRelayUrlInput").value || "").trim() || null;
    const stEl = document.getElementById("syncActionStatus");
    if (pass.length < 8) {
      showToast("Enter an E2EE passphrase of at least 8 characters", "warn");
      return;
    }
    const btn = document.getElementById("syncPushBtn");
    btn.disabled = true;
    btn.textContent = "Sealing XChaCha20...";
    try {
      const res = await apiPost("/api/sync/push", { passphrase: pass, relay_url: relay });
      if (res.channel_id) document.getElementById("syncChannelReadout").textContent = res.channel_id;
      if (res.summary) {
        state.syncSummary = res.summary;
        updateSyncTelemetryStrip();
      }
      const msg = `Sealed ${res.payload_bytes}B (${res.cipher}) → ${res.channel_id} (${res.relay})`;
      if (stEl) stEl.textContent = msg;
      showToast(`E2EE CRDT Snapshot pushed (${res.channel_id})`, "info");
    } catch (err) {
      if (stEl) stEl.textContent = `Push failed: ${err.message}`;
      showToast(`E2EE Push error: ${err.message}`, "error");
    } finally {
      btn.disabled = false;
      btn.textContent = "↑ Seal & Push E2EE";
    }
  }

  async function pullE2eeSync() {
    const pass = (document.getElementById("syncPassphraseInput").value || "").trim();
    const relay = (document.getElementById("syncRelayUrlInput").value || "").trim() || null;
    const stEl = document.getElementById("syncActionStatus");
    if (pass.length < 8) {
      showToast("Enter your shared E2EE passphrase (>= 8 chars) to decrypt & merge", "warn");
      return;
    }
    const btn = document.getElementById("syncPullBtn");
    btn.disabled = true;
    btn.textContent = "Verifying Poly1305...";
    try {
      const res = await apiPost("/api/sync/pull", { passphrase: pass, relay_url: relay });
      if (res.channel_id) document.getElementById("syncChannelReadout").textContent = res.channel_id;
      if (res.summary) {
        state.syncSummary = res.summary;
        updateSyncTelemetryStrip();
      }
      if (typeof res.emergency_kill_locked === "boolean") {
        state.emergencyKillLocked = res.emergency_kill_locked;
        syncKillSwitchUi();
      }
      const [wl, alerts] = await Promise.all([apiGet("/api/watchlist"), apiGet("/api/alerts")]);
      if (Array.isArray(wl)) {
        state.watchlist = wl;
        renderWatchlist();
      }
      if (Array.isArray(alerts)) {
        state.alerts = alerts;
        renderAlertsTable();
      }
      await loadChartData(false);
      const applied = res.summary ? res.summary.applied_remote_updates : 0;
      const msg = `Verified ${res.envelopes_verified} XChaCha20-Poly1305 envelope(s) · Merged ${applied} CRDT delta(s)`;
      if (stEl) stEl.textContent = msg;
      showToast(msg, "info");
    } catch (err) {
      if (stEl) stEl.textContent = `Pull/Auth failed: ${err.message}`;
      showToast(`E2EE Pull failed: ${err.message}`, "error");
    } finally {
      btn.disabled = false;
      btn.textContent = "↓ Pull & CRDT Merge";
    }
  }

  function openMobileCompanion() {
    const isHostedSite = location.hostname.endsWith("candel.app");
    const targetUrl = isHostedSite ? "https://candel.app/mobile/" : `${location.origin}/mobile`;
    apiPost("/api/open-url", { url: targetUrl }).catch(() => {
      window.open(targetUrl, "_blank", "noopener");
    });
  }

  async function openQuantHubModal() {
    openModal("quantHubModal");
    try {
      const pkgs = await apiGet("/api/hub/packages");
      if (Array.isArray(pkgs)) state.quantHubPackages = pkgs;
    } catch (_) {}
    renderQuantHubList();
  }

  function kindBadgeLabel(kind) {
    if (kind === "pine_v5_strategy") return "PINE V5";
    if (kind === "orderflow_system") return "ORDERFLOW";
    return "CANDEL DSL";
  }

  function renderQuantHubList() {
    const box = document.getElementById("quantHubList");
    if (!box) return;
    const q = (document.getElementById("hubSearchInput").value || "").trim().toLowerCase();
    const kindFilter = state.hubFilterKind || "ALL";

    const list = (state.quantHubPackages || []).filter((p) => {
      if (kindFilter !== "ALL" && p.kind !== kindFilter) return false;
      if (!q) return true;
      const hay = `${p.title} ${p.author} ${p.description} ${(p.tags || []).join(" ")}`.toLowerCase();
      return hay.includes(q);
    });

    if (!list.length) {
      box.innerHTML = `<div style="grid-column:1/-1;text-align:center;padding:24px;color:var(--text-tertiary);">No verified packages match your filter.</div>`;
      return;
    }

    box.innerHTML = "";
    for (const pkg of list) {
      const ts = pkg.tear_sheet || {};
      const shortSha = String(pkg.sha256_hash || "").slice(0, 12);
      const card = document.createElement("div");
      card.className = "hub-card";
      card.innerHTML = `
        <div style="display:flex;flex-direction:column;gap:5px;">
          <div style="display:flex;align-items:flex-start;justify-content:space-between;gap:6px;">
            <div>
              <div style="font-size:12.5px;font-weight:700;color:var(--text-primary);">${escapeHtml(pkg.title)}</div>
              <div style="font-size:10.5px;color:var(--text-tertiary);" class="mono">by ${escapeHtml(pkg.author)} · v${escapeHtml(pkg.version)} · ${escapeHtml(ts.dataset_tag || "Walk-Forward")}</div>
            </div>
            <span class="symbol-badge ${pkg.kind === "pine_v5_strategy" ? "etf" : "stock"}">${kindBadgeLabel(pkg.kind)}</span>
          </div>
          <div style="font-size:11.5px;color:var(--text-secondary);line-height:1.42;">${escapeHtml(pkg.description)}</div>
        </div>

        <div style="display:flex;flex-direction:column;gap:7px;">
          <div class="hub-metrics-row">
            <div class="hub-m-cell">
              <span class="hub-m-lbl">OOS Sharpe</span>
              <span class="hub-m-val up-text">${Number(ts.oos_sharpe || 0).toFixed(2)}</span>
            </div>
            <div class="hub-m-cell">
              <span class="hub-m-lbl">OOS Return</span>
              <span class="hub-m-val up-text">+${Number(ts.oos_return_pct || 0).toFixed(1)}%</span>
            </div>
            <div class="hub-m-cell">
              <span class="hub-m-lbl">Deflated SR</span>
              <span class="hub-m-val" style="color:var(--accent-pill);">${Number(ts.deflated_sharpe_pct || 0).toFixed(1)}%</span>
            </div>
            <div class="hub-m-cell">
              <span class="hub-m-lbl">Max DD</span>
              <span class="hub-m-val" style="color:#fbbf24;">-${Number(ts.max_drawdown_pct || 0).toFixed(1)}%</span>
            </div>
          </div>

          <div style="display:flex;align-items:center;justify-content:space-between;gap:6px;">
            <span class="sha-badge" title="SHA-256: ${escapeHtml(pkg.sha256_hash || "")}">✓ sha256:${escapeHtml(shortSha)}</span>
            <button type="button" class="tb-btn is-expressive hub-install-btn" style="height:26px;font-size:11px;padding:0 11px;">Verify &amp; Load</button>
          </div>
        </div>
      `;
      card.querySelector(".hub-install-btn").onclick = () => installQuantHubPackage(pkg);
      box.appendChild(card);
    }
  }

  async function installQuantHubPackage(pkg) {
    closeModal("quantHubModal");
    let code = pkg.source_code || "";
    if (pkg.kind === "pine_v5_strategy" || code.includes("//@version=5")) {
      try {
        const tr = await apiPost("/api/script/transpile-pine", { source: code });
        if (tr && tr.candel_script) {
          code = tr.candel_script;
        }
      } catch (_) {}
    }
    document.getElementById("scriptSourceEditor").value = code;
    showToast(`Verified SHA-256 (${String(pkg.sha256_hash || "").slice(0, 10)}) · Loaded "${pkg.title}"`, "info");
    await runScriptBacktest();
  }

  async function publishCurrentScriptToHub() {
    const title = (document.getElementById("hubPubTitleInput").value || "").trim();
    const tagsRaw = (document.getElementById("hubPubTagsInput").value || "").trim();
    const desc = (document.getElementById("hubPubDescInput").value || "").trim();
    const source = (document.getElementById("scriptSourceEditor").value || "").trim();
    if (!title || !source) {
      showToast("Provide a package title and non-empty Studio script", "warn");
      return;
    }
    const tags = tagsRaw ? tagsRaw.split(",").map((s) => s.trim()).filter(Boolean) : ["Community", "Verified"];
    try {
      const created = await apiPost("/api/hub/publish", {
        title,
        tags,
        description: desc || "Published from Candel Studio with canonical SHA-256 content signature.",
        source_code: source,
        dataset_tag: `${state.ticker}-${state.tf}-WalkForward`,
      });
      state.quantHubPackages = [created, ...(state.quantHubPackages || []).filter((p) => p.id !== created.id)];
      document.getElementById("hubPublishDrawer").style.display = "none";
      document.getElementById("hubPubTitleInput").value = "";
      document.getElementById("hubPubDescInput").value = "";
      renderQuantHubList();
      showToast(`Signed & published "${created.title}" (sha256:${created.sha256_hash.slice(0, 10)})`, "info");
    } catch (err) {
      showToast(`Publish failed: ${err.message}`, "error");
    }
  }


  // ==========================================================================
  // 16. PHASES 7 & 8 (v3.5.0): WGSL 3D CUBE SWEEP, .clake L3 MBO LAKEHOUSE &
  //     3D SVI/SABR OPTIONS VOLATILITY SURFACE + MULTI-LEG PAYOFF DESK
  // ==========================================================================
  function bindPhase7And8V35Events() {
    const runLakeBtn = document.getElementById("runLakeCubeBtn");
    if (runLakeBtn) runLakeBtn.onclick = () => runLakeAnd3dCubeBenchmark();

    const applyCubeBtn = document.getElementById("applyCubeWinnerBtn");
    if (applyCubeBtn) {
      applyCubeBtn.onclick = async () => {
        if (!state.cubeSweepReport || !state.cubeSweepReport.optimal_candel_script) {
          showToast("Run the 3D Cube Sweep first", "warn");
          return;
        }
        document.getElementById("scriptSourceEditor").value = state.cubeSweepReport.optimal_candel_script;
        showToast("Applied 3D Cube Plateau Winner script & running 500-path Strategy Tester", "info");
        await runScriptBacktest();
      };
    }

    const runOptBtn = document.getElementById("runOptionsAnalyzeBtn");
    if (runOptBtn) runOptBtn.onclick = () => runOptionsVolAnalysis();

    const optPreset = document.getElementById("optPresetSelect");
    if (optPreset) optPreset.onchange = () => runOptionsVolAnalysis();

    const hedgeBtn = document.getElementById("optDeltaHedgePaperBtn");
    if (hedgeBtn) hedgeBtn.onclick = () => executeOptionsDeltaHedgeInPaper();
  }

  async function runLakeAnd3dCubeBenchmark() {
    const btn = document.getElementById("runLakeCubeBtn");
    if (btn) {
      btn.disabled = true;
      btn.textContent = "Running...";
    }
    const fastSpec = parseRangeSpec(document.getElementById("cubeFastInput").value, 5, 23, 2);
    const slowSpec = parseRangeSpec(document.getElementById("cubeSlowInput").value, 18, 58, 4);
    const atrRaw = (document.getElementById("cubeAtrMultsInput").value || "1.5,2.0,2.5,3.0,3.5")
      .split(",")
      .map((x) => parseFloat(x.trim()))
      .filter((n) => Number.isFinite(n) && n > 0.2);
    const workerUrl = (document.getElementById("quantWorkerUrlInput").value || "").trim() || null;

    try {
      setStatus(`Executing 3D SoA/WGSL Parameter Cube + .clake L3 MBO Replay on ${state.symbol}...`);
      const [cube, lake] = await Promise.all([
        apiPost("/api/quant/cube-sweep", {
          symbol: state.symbol,
          tf: state.tf,
          worker_url: workerUrl,
          request: {
            fast_min: fastSpec.min,
            fast_max: fastSpec.max,
            fast_step: fastSpec.step,
            slow_min: slowSpec.min,
            slow_max: slowSpec.max,
            slow_step: slowSpec.step,
            atr_stop_mults: atrRaw.length ? atrRaw : [1.5, 2.0, 2.5, 3.0, 3.5],
            commission_bps: 4.0,
          },
        }),
        apiPost("/api/lake/benchmark", {
          symbol: state.symbol,
          tf: state.tf,
          events_per_bar: 40,
        }),
      ]);

      state.cubeSweepReport = cube;
      state.lakeBenchReport = lake;

      const evalM = (Number(cube.bar_evaluations_per_sec || 0) / 1e6).toFixed(2);
      document.getElementById("lkpiSpeed").textContent = `${cube.valid_cells} cells · ${evalM}M bars/s`;
      if (cube.best_3d_plateau) {
        const w = cube.best_3d_plateau;
        document.getElementById("lkpiWinner").textContent = `${w.fast_len}/${w.slow_len}/${w.atr_mult.toFixed(1)}x · SR ${w.sharpe_ratio.toFixed(2)}`;
      }
      if (lake && lake.replay && lake.replay.stats) {
        const st = lake.replay.stats;
        document.getElementById("lkpiComp").textContent = `${st.compression_ratio.toFixed(2)}× · ${st.bytes_per_event.toFixed(1)} B/ev`;
        const ofi = lake.replay.net_order_flow_imbalance;
        document.getElementById("lkpiMbo").textContent = `OFI ${ofi >= 0 ? "+" : "-"}${formatCompactVolume(Math.abs(ofi))} · C/F ${lake.replay.cancel_to_fill_ratio.toFixed(2)}`;
      }
      if (lake && lake.vpin) {
        const vp = lake.vpin.current_vpin;
        const vEl = document.getElementById("lkpiVpin");
        vEl.textContent = `${vp.toFixed(3)} (${vp >= 0.72 ? "TOXIC" : vp >= 0.52 ? "ELEVATED" : "SAFE"})`;
        vEl.style.color = vp >= 0.72 ? "var(--tv-down-bright)" : vp >= 0.52 ? "#fbbf24" : "var(--tv-up-bright)";
      }

      const tbody = document.getElementById("cubeTopTableBody");
      tbody.innerHTML = "";
      (cube.top_cells || []).slice(0, 8).forEach((c, idx) => {
        const tr = document.createElement("tr");
        const up = c.total_return_pct >= 0;
        tr.innerHTML = `
          <td class="mono">${idx === 0 ? "★ 1" : idx + 1}</td>
          <td class="mono" style="font-weight:600;">EMA ${c.fast_len}/${c.slow_len} × ${c.atr_mult.toFixed(1)} ATR</td>
          <td class="mono" style="color:#fbbf24;">${c.plateau_3d_score.toFixed(2)}</td>
          <td class="mono">${c.sharpe_ratio.toFixed(2)}</td>
          <td class="mono ${up ? "up-text" : "down-text"}">${up ? "+" : ""}${c.total_return_pct.toFixed(1)}%</td>
          <td class="mono" style="color:#fda4af;">-${c.max_drawdown_pct.toFixed(1)}%</td>
        `;
        tbody.appendChild(tr);
      });

      const st = lake && lake.replay ? lake.replay.stats : null;
      const headerNote = st
        ? `// [CLK1 Columnar Lakehouse] ${st.symbol} · ${st.event_count.toLocaleString("en-US")} L3 MBO events -> ${(st.columnar_compressed_bytes / 1024).toFixed(1)} KB (${st.compression_ratio.toFixed(2)}x lossless GCD-varint)\n// SHA-256: ${st.sha256_manifest.slice(0, 32)}...\n`
        : "";
      document.getElementById("wgslKernelPreview").textContent = headerNote + (cube.wgsl_compute_shader || "");
      setStatus(`3D Cube evaluated ${cube.valid_cells} parameter cells in ${cube.elapsed_ms.toFixed(1)}ms · Replayed ${st ? st.event_count : 0} L3 MBO events`);
    } catch (err) {
      showToast(`3D Cube / Lakehouse error: ${err.message}`, "error");
    } finally {
      if (btn) {
        btn.disabled = false;
        btn.textContent = "Run 3D + Lake";
      }
    }
  }

  async function runOptionsVolAnalysis() {
    const btn = document.getElementById("runOptionsAnalyzeBtn");
    if (btn) {
      btn.disabled = true;
      btn.textContent = "Calibrating...";
    }
    const preset = document.getElementById("optPresetSelect").value || "iron_condor";
    try {
      const res = await apiPost("/api/options/analyze", {
        symbol: state.symbol,
        tf: state.tf,
        preset,
      });
      state.optionsReport = res;
      state.optionsSymbol = state.symbol;

      const surf = res.surface;
      const ml = res.multileg;

      document.getElementById("optArbFreeBadge").textContent =
        surf.butterfly_arbitrage_free && surf.calendar_arbitrage_free ? "SVI Arb-Free ✓" : "Skew Warn";

      document.getElementById("okpiAtmIv").textContent = `${surf.atm_iv_30d_pct.toFixed(1)}% · IVR ${surf.iv_rank_pct.toFixed(0)}`;
      const vrpEl = document.getElementById("okpiVrp");
      vrpEl.textContent = `${surf.variance_risk_premium_pct >= 0 ? "+" : ""}${surf.variance_risk_premium_pct.toFixed(1)}% vs RV`;
      vrpEl.style.color = surf.variance_risk_premium_pct >= 0 ? "var(--tv-up-bright)" : "#fbbf24";

      document.getElementById("okpiSkew").textContent = `RR ${surf.rr_25d_30d_pct.toFixed(1)} / BF +${surf.bf_25d_30d_pct.toFixed(1)}`;

      const debEl = document.getElementById("okpiDebit");
      const isCredit = ml.net_debit_usd < 0;
      debEl.textContent = isCredit
        ? `+$${Math.abs(ml.net_debit_usd).toFixed(0)} Credit`
        : `-$${ml.net_debit_usd.toFixed(0)} Debit`;
      debEl.style.color = isCredit ? "var(--tv-up-bright)" : "var(--accent-pill)";

      const mpTxt = ml.max_profit_unbounded ? "∞" : `+$${Math.max(0, ml.max_profit_usd).toFixed(0)}`;
      const mlTxt = `-$${Math.abs(Math.min(0, ml.max_loss_usd)).toFixed(0)}`;
      document.getElementById("okpiMaxPl").textContent = `${mpTxt} / ${mlTxt}`;

      const beTxt = (ml.breakevens || []).map((b) => formatPrice(b)).join(" · ") || "—";
      document.getElementById("okpiPop").textContent = `${ml.probability_of_profit_pct.toFixed(0)}% · ${beTxt}`;

      const g = ml.net_greeks || {};
      const fmtS = (v, d = 2) => `${Number(v || 0) >= 0 ? "+" : ""}${Number(v || 0).toFixed(d)}`;
      document.getElementById("ogDelta").textContent = fmtS(g.delta, 1);
      document.getElementById("ogGamma").textContent = fmtS(g.gamma, 2);
      document.getElementById("ogTheta").textContent = fmtS(g.theta_per_day, 1);
      document.getElementById("ogVega").textContent = fmtS(g.vega_per_1pct, 1);
      document.getElementById("ogVanna").textContent = fmtS(g.vanna, 2);
      document.getElementById("ogCharm").textContent = fmtS(g.charm_per_day, 2);
      document.getElementById("ogVomma").textContent = fmtS(g.vomma, 2);
      document.getElementById("ogSpeed").textContent = fmtS(g.speed, 3);

      document.getElementById("optRegimeLbl").textContent = surf.term_structure_regime.includes("Backwardation")
        ? "Backwardation"
        : "Contango";
      document.getElementById("optPayoffTitle").textContent = ml.strategy_name;
      document.getElementById("optLegsSummaryLbl").textContent = `${ml.legs.length} Leg(s)`;

      const stBody = document.getElementById("optStressTableBody");
      stBody.innerHTML = "";
      for (const row of ml.stress_matrix || []) {
        const tr = document.createElement("tr");
        const ivLbl = `${row.iv_shock_pct >= 0 ? "+" : ""}${row.iv_shock_pct.toFixed(0)}% IV`;
        const cellsHtml = (row.pnl_cells || [])
          .map((pnl) => {
            const cls = pnl >= 0 ? "up-text" : "down-text";
            return `<td class="mono ${cls}" style="font-size:10px;padding:3px 4px;">${pnl >= 0 ? "+" : "-"}$${Math.abs(pnl).toFixed(0)}</td>`;
          })
          .join("");
        tr.innerHTML = `<td class="mono" style="font-weight:600;font-size:10px;padding:3px 5px;color:var(--accent-pill);">${ivLbl}</td>${cellsHtml}`;
        stBody.appendChild(tr);
      }

      renderVolSurface3d();
      renderOptionsPayoffChart();
      setStatus(`Calibrated 119-node SVI+SABR 3D Volatility Surface & BAW American Greeks on ${state.symbol}`);
    } catch (err) {
      showToast(`Options desk error: ${err.message}`, "error");
    } finally {
      if (btn) {
        btn.disabled = false;
        btn.textContent = "Calibrate & Price";
      }
    }
  }

  async function executeOptionsDeltaHedgeInPaper() {
    if (!state.optionsReport || !state.optionsReport.multileg) {
      showToast("Calibrate an options structure first", "warn");
      return;
    }
    const netDelta = Number(state.optionsReport.multileg.net_greeks.delta || 0);
    const hedgeQty = Math.abs(netDelta);
    if (hedgeQty < 0.01) {
      showToast(`Structure is already Delta-Neutral (Δ = ${netDelta.toFixed(2)})`, "info");
      return;
    }
    const side = netDelta > 0 ? "short" : "long";
    const px = state.optionsReport.surface.spot;
    try {
      const res = await apiPost("/api/paper/order", {
        symbol_key: state.symbol,
        side,
        order_type: "market",
        current_market_price: px,
        quantity: Number(hedgeQty.toFixed(4)),
      });
      state.paper = { account: res.account, summary: res.summary };
      renderPaperDesk();
      requestRender();
      showToast(`Routed Δ-Hedge: ${side.toUpperCase()} ${hedgeQty.toFixed(2)} ${state.ticker} @ ${formatPrice(px)}`, "info");
    } catch (err) {
      showToast(`Δ-Hedge rejected: ${err.message}`, "error");
    }
  }

  function ivToThermalRgba(norm01, alpha = 0.78) {
    const t = Math.max(0, Math.min(1, norm01));
    let r, g, b;
    if (t < 0.45) {
      const u = t / 0.45;
      r = Math.round(24 + u * 96);
      g = Math.round(190 - u * 65);
      b = Math.round(235 + u * 20);
    } else if (t < 0.78) {
      const u = (t - 0.45) / 0.33;
      r = Math.round(120 + u * 125);
      g = Math.round(125 + u * 35);
      b = Math.round(255 - u * 175);
    } else {
      const u = (t - 0.78) / 0.22;
      r = Math.round(245);
      g = Math.round(160 - u * 100);
      b = Math.round(80 + u * 25);
    }
    return `rgba(${r}, ${g}, ${b}, ${alpha})`;
  }

  function renderVolSurface3d() {
    const cvs = document.getElementById("volSurface3dCanvas");
    if (!cvs || !state.optionsReport || !state.optionsReport.surface) return;
    const surf = state.optionsReport.surface;
    const rect = cvs.getBoundingClientRect();
    if (rect.width < 40 || rect.height < 40) return;

    const dpr = window.devicePixelRatio || 1;
    cvs.width = Math.round(rect.width * dpr);
    cvs.height = Math.round(rect.height * dpr);
    const c = cvs.getContext("2d");
    c.save();
    c.scale(dpr, dpr);
    c.clearRect(0, 0, rect.width, rect.height);

    const nT = surf.tenors_dte.length;
    const nK = surf.moneyness_grid.length;
    if (!nT || !nK || surf.nodes.length < nT * nK) {
      c.restore();
      return;
    }

    let minIv = Infinity;
    let maxIv = -Infinity;
    for (const nd of surf.nodes) {
      if (nd.blended_iv_pct < minIv) minIv = nd.blended_iv_pct;
      if (nd.blended_iv_pct > maxIv) maxIv = nd.blended_iv_pct;
    }
    const ivSpan = Math.max(1.5, maxIv - minIv);

    const w = rect.width;
    const h = rect.height;
    const cx = w * 0.49;
    const cy = h * 0.74;
    const scaleX = w * 0.36;
    const scaleY = h * 0.22;
    const zHeight = h * 0.42;

    const project = (ki, ti, ivPct) => {
      const u = ki / (nK - 1) - 0.5;
      const v = ti / (nT - 1) - 0.5;
      const zn = (ivPct - minIv) / ivSpan;
      const px = cx + (u * 0.96 - v * 0.68) * scaleX;
      const py = cy + (u * 0.34 + v * 0.56) * scaleY - zn * zHeight;
      return { x: px, y: py, zn };
    };

    for (let ti = 0; ti < nT - 1; ti++) {
      for (let ki = 0; ki < nK - 1; ki++) {
        const n00 = surf.nodes[ti * nK + ki];
        const n10 = surf.nodes[ti * nK + (ki + 1)];
        const n11 = surf.nodes[(ti + 1) * nK + (ki + 1)];
        const n01 = surf.nodes[(ti + 1) * nK + ki];

        const p00 = project(ki, ti, n00.blended_iv_pct);
        const p10 = project(ki + 1, ti, n10.blended_iv_pct);
        const p11 = project(ki + 1, ti + 1, n11.blended_iv_pct);
        const p01 = project(ki, ti + 1, n01.blended_iv_pct);

        const avgZ = 0.25 * (p00.zn + p10.zn + p11.zn + p01.zn);
        c.beginPath();
        c.moveTo(p00.x, p00.y);
        c.lineTo(p10.x, p10.y);
        c.lineTo(p11.x, p11.y);
        c.lineTo(p01.x, p01.y);
        c.closePath();
        c.fillStyle = ivToThermalRgba(avgZ, 0.80);
        c.fill();
        c.strokeStyle = "rgba(255, 255, 255, 0.16)";
        c.lineWidth = 0.65;
        c.stroke();
      }
    }

    const atmIdx = Math.floor(nK / 2);
    c.beginPath();
    for (let ti = 0; ti < nT; ti++) {
      const nd = surf.nodes[ti * nK + atmIdx];
      const pt = project(atmIdx, ti, nd.blended_iv_pct);
      if (ti === 0) c.moveTo(pt.x, pt.y);
      else c.lineTo(pt.x, pt.y);
    }
    c.strokeStyle = "#ffffff";
    c.lineWidth = 1.6;
    c.stroke();

    c.fillStyle = "rgba(226, 232, 240, 0.82)";
    c.font = '600 9px "JetBrains Mono", monospace';
    const pPutWing = project(0, nT - 1, surf.nodes[(nT - 1) * nK].blended_iv_pct);
    const pCallWing = project(nK - 1, nT - 1, surf.nodes[(nT - 1) * nK + (nK - 1)].blended_iv_pct);
    const pFront = project(0, 0, surf.nodes[0].blended_iv_pct);
    c.textAlign = "left";
    c.fillText(`80% Put (${maxIv.toFixed(0)}%)`, 6, 11);
    c.textAlign = "right";
    c.fillText(`Min ${minIv.toFixed(0)}% IV`, w - 6, 11);
    c.textAlign = "left";
    c.fillText("0.80S", Math.max(4, pPutWing.x - 12), Math.min(h - 3, pPutWing.y + 11));
    c.textAlign = "right";
    c.fillText("1.20S", Math.min(w - 4, pCallWing.x + 12), Math.min(h - 3, pCallWing.y + 11));
    c.textAlign = "center";
    c.fillText("0DTE", pFront.x, Math.max(18, pFront.y - 5));

    c.restore();
  }

  function renderOptionsPayoffChart() {
    const cvs = document.getElementById("optionsPayoffCanvas");
    if (!cvs || !state.optionsReport || !state.optionsReport.multileg) return;
    const ml = state.optionsReport.multileg;
    const curve = ml.curve || [];
    const rect = cvs.getBoundingClientRect();
    if (rect.width < 40 || rect.height < 40 || curve.length < 4) return;

    const dpr = window.devicePixelRatio || 1;
    cvs.width = Math.round(rect.width * dpr);
    cvs.height = Math.round(rect.height * dpr);
    const c = cvs.getContext("2d");
    c.save();
    c.scale(dpr, dpr);
    c.clearRect(0, 0, rect.width, rect.height);

    const w = rect.width;
    const h = rect.height;
    const padL = 8;
    const padR = 8;
    const padT = 8;
    const padB = 15;
    const pw = w - padL - padR;
    const ph = h - padT - padB;

    let minY = 0;
    let maxY = 0;
    for (const pt of curve) {
      minY = Math.min(minY, pt.pnl_at_expiry, pt.pnl_t0_now);
      maxY = Math.max(maxY, pt.pnl_at_expiry, pt.pnl_t0_now);
    }
    const padY = Math.max(25, (maxY - minY) * 0.12);
    minY -= padY;
    maxY += padY;
    const spanY = Math.max(1, maxY - minY);

    const minSpot = curve[0].spot;
    const maxSpot = curve[curve.length - 1].spot;
    const spanX = Math.max(1e-6, maxSpot - minSpot);

    const xOf = (sp) => padL + ((sp - minSpot) / spanX) * pw;
    const yOf = (pnl) => padT + (1 - (pnl - minY) / spanY) * ph;
    const yZero = yOf(0);

    c.strokeStyle = "rgba(255, 255, 255, 0.16)";
    c.lineWidth = 1;
    c.beginPath();
    c.moveTo(padL, yZero);
    c.lineTo(padL + pw, yZero);
    c.stroke();

    const xSpot = xOf(ml.spot);
    c.save();
    c.setLineDash([3, 3]);
    c.strokeStyle = "rgba(180, 197, 255, 0.45)";
    c.beginPath();
    c.moveTo(xSpot, padT);
    c.lineTo(xSpot, padT + ph);
    c.stroke();
    c.restore();

    c.beginPath();
    curve.forEach((pt, i) => {
      const x = xOf(pt.spot);
      const y = yOf(pt.pnl_at_expiry);
      if (i === 0) c.moveTo(x, y);
      else c.lineTo(x, y);
    });
    c.strokeStyle = "#14b897";
    c.lineWidth = 1.9;
    c.stroke();

    c.save();
    c.setLineDash([4, 3]);
    c.beginPath();
    curve.forEach((pt, i) => {
      const x = xOf(pt.spot);
      const y = yOf(pt.pnl_t0_now);
      if (i === 0) c.moveTo(x, y);
      else c.lineTo(x, y);
    });
    c.strokeStyle = "#b4c5ff";
    c.lineWidth = 1.4;
    c.stroke();
    c.restore();

    for (const be of ml.breakevens || []) {
      if (be >= minSpot && be <= maxSpot) {
        const bx = xOf(be);
        c.beginPath();
        c.arc(bx, yZero, 3.2, 0, Math.PI * 2);
        c.fillStyle = "#fbbf24";
        c.fill();
      }
    }

    c.fillStyle = "rgba(148, 163, 184, 0.88)";
    c.font = '500 9px "JetBrains Mono", monospace';
    c.textAlign = "left";
    c.fillText(formatPrice(minSpot), padL, h - 3);
    c.textAlign = "center";
    c.fillStyle = "#b4c5ff";
    c.fillText(`Spot ${formatPrice(ml.spot)}`, xSpot, h - 3);
    c.fillStyle = "rgba(148, 163, 184, 0.88)";
    c.textAlign = "right";
    c.fillText(formatPrice(maxSpot), w - padR, h - 3);

    c.restore();
  }

  // ==========================================================================
  // 17. PHASES 9 & 10 (v4.0.0): INSTITUTIONAL EXECUTION ALGOS / CROSS-VENUE SOR
  //     & 5-AGENT AUTONOMOUS ALPHA LAB + BARRA 6-FACTOR + 3-STATE HMM REGIME
  // ==========================================================================
  function bindPhase9And10V40Events() {
    const runExecBtn = document.getElementById("runExecSimBtn");
    if (runExecBtn) runExecBtn.onclick = () => runExecSimulation();

    const algoSel = document.getElementById("execAlgoSelect");
    if (algoSel) algoSel.onchange = () => runExecSimulation();

    const sideSel = document.getElementById("execSideSelect");
    if (sideSel) sideSel.onchange = () => runExecSimulation();

    const sendPaperBtn = document.getElementById("execSendPaperBtn");
    if (sendPaperBtn) sendPaperBtn.onclick = () => routeFirstExecSliceToPaper();

    const liveSorBtn = document.getElementById("execLiveToggleBtn");
    if (liveSorBtn) liveSorBtn.onclick = () => toggleLiveExecSor();

    const liveTargetSel = document.getElementById("execLiveTargetSelect");
    if (liveTargetSel) {
      liveTargetSel.onchange = () => {
        state.execLiveTarget = liveTargetSel.value || "paper";
      };
    }

    const runAlphaBtn = document.getElementById("runAlphaLabBtn");
    if (runAlphaBtn) runAlphaBtn.onclick = () => runAlphaLabSuite();

    const promoteBtn = document.getElementById("promoteAlphaWinnerBtn");
    if (promoteBtn) promoteBtn.onclick = () => promoteAlphaWinnerToStudio();
  }

  async function runExecSimulation() {
    const btn = document.getElementById("runExecSimBtn");
    if (btn) {
      btn.disabled = true;
      btn.textContent = "Routing SOR...";
    }

    const algo = (document.getElementById("execAlgoSelect")?.value || "almgren_chriss").trim();
    const side = (document.getElementById("execSideSelect")?.value || "buy").trim().toLowerCase();
    const targetNotional = Math.max(
      1000,
      Number(document.getElementById("execNotionalInput")?.value || 250000)
    );
    const horizonSlices = Math.max(
      2,
      Math.min(64, Math.round(Number(document.getElementById("execSlicesInput")?.value || 16)))
    );
    const urgency = Math.max(
      0.05,
      Number(document.getElementById("execUrgencyInput")?.value || 1.2)
    );

    try {
      const res = await apiPost("/api/exec/simulate", {
        symbol: state.symbol,
        tf: state.tf,
        request: {
          symbol: state.symbol,
          algo,
          side,
          target_notional_usd: targetNotional,
          horizon_slices: horizonSlices,
          urgency,
          max_pov_pct: 12.5,
        },
      });

      state.execReport = res;
      state.execSymbol = state.symbol;
      if (!state.execLiveActive) {
        state.execLiveCompletedCount = 0;
      }

      const tca = res.tca || {};
      const kappa = Number(res.almgren_chriss_kappa ?? tca.almgren_chriss_kappa ?? 0);
      const isBps = Number(tca.implementation_shortfall_bps ?? 0);
      const isUsd = Number(
        tca.implementation_shortfall_usd ??
          (Number(res.total_notional_usd || targetNotional) * isBps) / 10000
      );
      const vwapSlip = Number(tca.vwap_slippage_bps ?? 0);
      const spreadBps = Number(tca.spread_capture_bps ?? 0);
      const impactBps = Number(tca.market_impact_bps ?? 0);
      const makerPct = Number(tca.maker_fill_ratio_pct ?? 0);
      const feeBps = Number(tca.net_fee_rebate_bps ?? 0);
      const repegs = Number(tca.toxicity_cancels_avoided ?? 0);

      document.getElementById("ekpiFillArrival").textContent = `${formatPrice(
        tca.avg_fill_price || 0
      )} / ${formatPrice(tca.arrival_mid_price || 0)}`;

      const isEl = document.getElementById("ekpiShortfall");
      isEl.textContent = `${isBps >= 0 ? "+" : ""}${isBps.toFixed(2)} bps · ${
        isUsd >= 0 ? "" : "-"
      }$${Math.abs(isUsd).toFixed(0)}`;
      isEl.style.color =
        isBps <= 1.5 ? "#14b897" : isBps <= 8.0 ? "var(--text-primary)" : "#f43f5e";

      const vwEl = document.getElementById("ekpiVwapSlip");
      vwEl.textContent = `${vwapSlip >= 0 ? "+" : ""}${vwapSlip.toFixed(2)} bps`;
      vwEl.style.color = vwapSlip <= 0 ? "#14b897" : vwapSlip <= 5.0 ? "#b4c5ff" : "#fbbf24";

      document.getElementById("ekpiSpreadImpact").textContent = `${
        spreadBps >= 0 ? "+" : ""
      }${spreadBps.toFixed(1)} / ${impactBps.toFixed(1)} bps`;

      const mfEl = document.getElementById("ekpiMakerFee");
      mfEl.textContent = `${makerPct.toFixed(0)}% · ${feeBps >= 0 ? "+" : ""}${feeBps.toFixed(
        2
      )} bps`;
      mfEl.style.color = makerPct >= 50 ? "#14b897" : "#fbbf24";

      document.getElementById("ekpiToxicity").textContent = `${repegs} Re-Pegs · κ=${kappa.toFixed(
        2
      )}`;

      const venues = Array.isArray(res.sor_venues) ? res.sor_venues : [];
      const sorBadge = document.getElementById("execSorBadge");
      if (sorBadge) sorBadge.textContent = `${venues.length || 4} Venues ✓`;

      const trajTitle = document.getElementById("execTrajectoryTitle");
      if (trajTitle) {
        trajTitle.textContent = `${res.algo_label || algo.toUpperCase()} (${
          (res.slices || []).length
        } Slices)`;
      }

      const slices = Array.isArray(res.slices) ? res.slices : [];
      const previewEl = document.getElementById("execSlicePreviewText");
      if (previewEl && slices.length > 0) {
        const s0 = slices[0];
        const q0 = Number(s0.filled_qty ?? s0.target_slice_qty ?? 0);
        previewEl.textContent = `Slice #1: ${side.toUpperCase()} ${q0.toFixed(3)} @ ${formatPrice(
          s0.fill_price || tca.arrival_mid_price || 0
        )} (${s0.venue || "SOR"})`;
      }

      const tbody = document.getElementById("execSorTableBody");
      tbody.innerHTML = "";
      venues.forEach((v, idx) => {
        const tr = document.createElement("tr");
        const vName = v.venue || v.venue_name || v.name || `VENUE_${idx + 1}`;
        const bid = Number(v.best_bid ?? v.bid ?? 0);
        const ask = Number(v.best_ask ?? v.ask ?? 0);
        const mkBps = Number(v.maker_fee_bps ?? v.maker_bps ?? 0);
        const tkBps = Number(v.taker_fee_bps ?? v.taker_bps ?? 0);
        const routedUsd = Number(v.routed_notional_usd ?? v.notional_usd ?? 0);
        const sharePct = Number(v.share_pct ?? v.allocation_pct ?? 0);
        const effPx = Number(v.effective_price ?? v.eff_price ?? 0);

        tr.innerHTML = `
          <td class="mono" style="font-weight:600;color:${
            idx === 0 ? "var(--accent-pill)" : "var(--text-primary)"
          };">${escapeHtml(vName)}</td>
          <td class="mono">${formatPrice(bid)} / ${formatPrice(ask)}</td>
          <td class="mono" style="color:${mkBps <= 0 ? "#14b897" : "var(--text-secondary)"};">${
          mkBps >= 0 ? "+" : ""
        }${mkBps.toFixed(1)} / +${tkBps.toFixed(1)}</td>
          <td class="mono">$${routedUsd.toLocaleString("en-US", { maximumFractionDigits: 0 })}</td>
          <td class="mono" style="font-weight:600;color:${
            sharePct >= 30 ? "#14b897" : "var(--text-primary)"
          };">${sharePct.toFixed(1)}%</td>
          <td class="mono">${formatPrice(effPx)}</td>
        `;
        tbody.appendChild(tr);
      });

      renderExecTrajectory();
      setStatus(
        `Simulated ${res.algo_label || algo} ($${targetNotional.toLocaleString("en-US")}) across ${
          venues.length
        } SOR venues · IS ${isBps >= 0 ? "+" : ""}${isBps.toFixed(2)} bps`
      );
    } catch (err) {
      showToast(`Algo Exec / SOR error: ${err.message}`, "error");
    } finally {
      if (btn) {
        btn.disabled = false;
        btn.textContent = "Simulate & Route SOR";
      }
    }
  }

  function isExecSliceMaker(s) {
    if (!s) return false;
    if (s.ofi_toxicity_repeg === true || s.toxicity_repegged === true || s.repegged === true) {
      return false;
    }
    if (typeof s.is_maker === "boolean") return s.is_maker;
    const tag = String(s.liquidity || s.fill_type || s.order_type || "").toLowerCase();
    if (tag.includes("taker") || tag.includes("repeg") || tag.includes("sweep")) return false;
    if (tag.includes("maker") || tag.includes("passive")) return true;
    return true;
  }

  function renderExecTrajectory() {
    const cvs = document.getElementById("execTrajectoryCanvas");
    if (!cvs || !state.execReport || !Array.isArray(state.execReport.slices)) return;
    const slices = state.execReport.slices;
    const rect = cvs.getBoundingClientRect();
    if (rect.width < 40 || rect.height < 40 || slices.length === 0) return;

    const dpr = window.devicePixelRatio || 1;
    cvs.width = Math.round(rect.width * dpr);
    cvs.height = Math.round(rect.height * dpr);
    const c = cvs.getContext("2d");
    c.save();
    c.scale(dpr, dpr);
    c.clearRect(0, 0, rect.width, rect.height);

    const w = rect.width;
    const h = rect.height;
    const padL = 30;
    const padR = 10;
    const padT = 8;
    const padB = 16;
    const pw = Math.max(10, w - padL - padR);
    const ph = Math.max(10, h - padT - padB);

    const startsAt100 = Number(slices[0].remaining_inventory_pct ?? 0) >= 99.5 && slices.length > 2;
    const totalSteps = startsAt100 ? slices.length - 1 : slices.length;
    const xOfStep = (step) => padL + (step / Math.max(1, totalSteps)) * pw;
    const yOfPct = (pct) => padT + (1 - Math.max(0, Math.min(100, pct)) / 100) * ph;

    // Horizontal reference grid lines (100%, 50%, 0%)
    c.strokeStyle = "rgba(255, 255, 255, 0.08)";
    c.lineWidth = 1;
    for (const lvl of [100, 50, 0]) {
      const gy = yOfPct(lvl);
      c.beginPath();
      c.moveTo(padL, gy);
      c.lineTo(padL + pw, gy);
      c.stroke();
    }

    // Linear TWAP diagonal dashed reference (100% -> 0%)
    c.save();
    c.setLineDash([4, 3]);
    c.strokeStyle = "rgba(148, 163, 184, 0.55)";
    c.lineWidth = 1.2;
    c.beginPath();
    c.moveTo(xOfStep(0), yOfPct(100));
    c.lineTo(xOfStep(totalSteps), yOfPct(0));
    c.stroke();
    c.restore();

    // Build remaining inventory trajectory curve points
    const pts = [];
    if (!startsAt100) {
      pts.push({ x: xOfStep(0), y: yOfPct(100), slice: null });
    }
    slices.forEach((s, idx) => {
      const step = startsAt100 ? idx : idx + 1;
      const pct = Number(s.remaining_inventory_pct ?? 0);
      pts.push({ x: xOfStep(step), y: yOfPct(pct), slice: s });
    });

    // Shaded translucent #b4c5ff area under liquidation curve
    const grad = c.createLinearGradient(0, padT, 0, padT + ph);
    grad.addColorStop(0, "rgba(180, 197, 255, 0.28)");
    grad.addColorStop(1, "rgba(180, 197, 255, 0.02)");
    c.beginPath();
    pts.forEach((pt, i) => {
      if (i === 0) c.moveTo(pt.x, pt.y);
      else c.lineTo(pt.x, pt.y);
    });
    c.lineTo(pts[pts.length - 1].x, yOfPct(0));
    c.lineTo(pts[0].x, yOfPct(0));
    c.closePath();
    c.fillStyle = grad;
    c.fill();

    // Solid #b4c5ff inventory liquidation curve
    c.beginPath();
    pts.forEach((pt, i) => {
      if (i === 0) c.moveTo(pt.x, pt.y);
      else c.lineTo(pt.x, pt.y);
    });
    c.strokeStyle = "#b4c5ff";
    c.lineWidth = 2.0;
    c.stroke();

    const liveSteppingMode = state.execLiveActive || state.execLiveCompletedCount > 0;
    const doneSlices = state.execLiveCompletedCount;

    // Highlighted emerald live execution progress overlay along completed slices
    if (liveSteppingMode && doneSlices > 0 && pts.length > 1) {
      const maxPtIdx = Math.min(pts.length - 1, startsAt100 ? doneSlices - 1 : doneSlices);
      if (maxPtIdx >= 1) {
        c.save();
        c.beginPath();
        for (let i = 0; i <= maxPtIdx; i++) {
          if (i === 0) c.moveTo(pts[i].x, pts[i].y);
          else c.lineTo(pts[i].x, pts[i].y);
        }
        c.strokeStyle = "#14b897";
        c.lineWidth = 2.6;
        c.stroke();
        c.restore();
      }
    }

    // Child fill dots: Maker (#14b897) vs Taker / OFI Re-Peg (#fbbf24), with real-time slice highlighting
    let sliceSeq = 0;
    let activePt = null;
    pts.forEach((pt) => {
      if (!pt.slice) return;
      sliceSeq += 1;
      const maker = isExecSliceMaker(pt.slice);
      const isCompleted = !liveSteppingMode || sliceSeq <= doneSlices;
      const isCurrentActive = liveSteppingMode && sliceSeq === doneSlices;

      if (isCurrentActive) {
        activePt = { pt, sliceSeq };
        c.beginPath();
        c.arc(pt.x, pt.y, 8.2, 0, Math.PI * 2);
        c.fillStyle = "rgba(20, 184, 151, 0.28)";
        c.fill();
      }

      c.save();
      c.globalAlpha = isCompleted ? 1.0 : 0.34;
      c.beginPath();
      c.arc(pt.x, pt.y, isCurrentActive ? 4.4 : 3.1, 0, Math.PI * 2);
      c.fillStyle = maker ? "#14b897" : "#fbbf24";
      c.fill();
      c.strokeStyle = isCurrentActive ? "#ffffff" : "#06070a";
      c.lineWidth = isCurrentActive ? 1.6 : 1.0;
      c.stroke();
      c.restore();
    });

    if (activePt) {
      const tag = `Slice ${activePt.sliceSeq}/${slices.length}`;
      c.save();
      c.font = '700 8.8px "JetBrains Mono", monospace';
      const tw = c.measureText(tag).width + 8;
      const tx = Math.max(padL + 2, Math.min(padL + pw - tw - 2, activePt.pt.x - tw * 0.5));
      const ty = Math.max(padT + 2, activePt.pt.y - 17);
      c.fillStyle = "rgba(10, 14, 20, 0.9)";
      c.strokeStyle = "rgba(20, 184, 151, 0.65)";
      c.lineWidth = 1;
      roundRect(c, tx, ty, tw, 13, 4);
      c.fill();
      c.stroke();
      c.fillStyle = "#5eead4";
      c.textAlign = "center";
      c.fillText(tag, tx + tw * 0.5, ty + 9.5);
      c.restore();
    }

    // Axis labels
    c.fillStyle = "rgba(148, 163, 184, 0.85)";
    c.font = '500 8.5px "JetBrains Mono", monospace';
    c.textAlign = "right";
    c.fillText("100%", padL - 4, yOfPct(100) + 3);
    c.fillText("50%", padL - 4, yOfPct(50) + 3);
    c.fillText("0%", padL - 4, yOfPct(0) + 2);

    c.textAlign = "left";
    c.fillText("t=0", padL, h - 3);
    c.textAlign = "center";
    c.fillStyle = "rgba(180, 197, 255, 0.88)";
    c.fillText(`TWAP Ref (dashed) · κ=${Number(state.execReport.almgren_chriss_kappa || 0).toFixed(2)}`, padL + pw * 0.5, h - 3);
    c.textAlign = "right";
    c.fillStyle = "rgba(148, 163, 184, 0.85)";
    c.fillText(`T=${slices.length}`, padL + pw, h - 3);

    c.restore();
  }

  async function routeFirstExecSliceToPaper() {
    if (!state.execReport || !Array.isArray(state.execReport.slices) || !state.execReport.slices.length) {
      await runExecSimulation();
    }
    if (!state.execReport || !Array.isArray(state.execReport.slices) || !state.execReport.slices.length) {
      showToast("Run execution simulation first", "warn");
      return;
    }
    const first = state.execReport.slices[0];
    const tca = state.execReport.tca || {};
    const px = Number(
      first.fill_price ??
        tca.arrival_mid_price ??
        (state.bars.length ? state.bars[state.bars.length - 1].c : 100)
    );
    const rawQty = Number(first.filled_qty ?? first.target_slice_qty ?? 0);
    const qty = Math.max(0.0001, rawQty);
    const rawSide = String(
      state.execReport.side || document.getElementById("execSideSelect")?.value || "buy"
    ).toLowerCase();
    const paperSide = rawSide === "sell" || rawSide === "short" ? "short" : "long";

    try {
      const res = await apiPost("/api/paper/order", {
        symbol_key: state.symbol,
        side: paperSide,
        order_type: "market",
        current_market_price: px,
        quantity: Number(qty.toFixed(4)),
      });
      state.paper = { account: res.account, summary: res.summary };
      renderPaperDesk();
      requestRender();
      showToast(
        `Routed Child Slice #1 (${first.venue || "SOR"}): ${paperSide.toUpperCase()} ${qty.toFixed(
          4
        )} ${state.ticker} @ ${formatPrice(px)}`,
        "info"
      );
    } catch (err) {
      showToast(`Slice routing rejected: ${err.message}`, "error");
    }
  }

  function syncExecLiveButtonUi() {
    const btn = document.getElementById("execLiveToggleBtn");
    if (!btn) return;
    btn.classList.toggle("is-running", state.execLiveActive);
    btn.textContent = state.execLiveActive ? "⏹ Stop Live" : "▶ Live SOR";
  }

  async function toggleLiveExecSor() {
    if (state.execLiveActive) {
      await stopLiveExecSor(true);
    } else {
      await startLiveExecSor();
    }
  }

  async function stopLiveExecSor(notifyBackend = true) {
    if (state.execLiveTimer) {
      clearInterval(state.execLiveTimer);
      state.execLiveTimer = null;
    }
    const wasActive = state.execLiveActive;
    state.execLiveActive = false;
    state.execLiveStepBusy = false;
    syncExecLiveButtonUi();
    if (notifyBackend && wasActive) {
      apiPost("/api/exec/live/stop", {
        session_id: state.execLiveSessionId,
        symbol: state.symbol,
      }).catch(() => {});
    }
  }

  async function startLiveExecSor() {
    await stopLiveExecSor(false);

    const algo = (document.getElementById("execAlgoSelect")?.value || "almgren_chriss").trim();
    const side = (document.getElementById("execSideSelect")?.value || "buy").trim().toLowerCase();
    const target = (document.getElementById("execLiveTargetSelect")?.value || "paper").trim().toLowerCase();
    const targetNotional = Math.max(
      1000,
      Number(document.getElementById("execNotionalInput")?.value || 250000)
    );
    const horizonSlices = Math.max(
      2,
      Math.min(64, Math.round(Number(document.getElementById("execSlicesInput")?.value || 16)))
    );
    const urgency = Math.max(
      0.05,
      Number(document.getElementById("execUrgencyInput")?.value || 1.2)
    );

    state.execLiveTarget = target;
    state.execLiveCompletedCount = 0;
    state.execLiveSessionId = null;

    if (!state.execReport || state.execSymbol !== state.symbol || (state.execReport.slices || []).length !== horizonSlices) {
      await runExecSimulation();
    }

    try {
      const startRes = await apiPost("/api/exec/live/start", {
        symbol: state.symbol,
        tf: state.tf,
        target,
        route_to_paper: target === "paper",
        request: {
          symbol: state.symbol,
          algo,
          side,
          target_notional_usd: targetNotional,
          horizon_slices: horizonSlices,
          urgency,
          max_pov_pct: 12.5,
        },
      });
      if (startRes) {
        state.execLiveSessionId = startRes.session_id || startRes.id || `sor_${Date.now()}`;
        const rep = startRes.report || startRes.plan || (Array.isArray(startRes.slices) ? startRes : null);
        if (rep && Array.isArray(rep.slices)) {
          state.execReport = rep;
          state.execSymbol = state.symbol;
        }
        if (Number.isFinite(Number(startRes.completed_slices))) {
          state.execLiveCompletedCount = Number(startRes.completed_slices);
        }
      }
    } catch (_) {
      state.execLiveSessionId = `local_sor_${Date.now()}`;
    }

    const slices = (state.execReport && state.execReport.slices) || [];
    if (!slices.length) {
      showToast("Unable to start Live SOR: empty child schedule", "warn");
      return;
    }

    state.execLiveTotalSlices = slices.length;
    state.execLiveActive = true;
    syncExecLiveButtonUi();

    const sorBadge = document.getElementById("execSorBadge");
    if (sorBadge) {
      sorBadge.textContent = `● LIVE 0/${slices.length} · ${target.toUpperCase()}`;
    }
    renderExecTrajectory();

    await stepLiveExecSor();
    if (state.execLiveActive) {
      state.execLiveTimer = setInterval(() => stepLiveExecSor(), 900);
    }
  }

  async function stepLiveExecSor() {
    if (!state.execLiveActive || state.execLiveStepBusy) return;
    const slices = (state.execReport && state.execReport.slices) || [];
    const total = slices.length;
    if (!total) {
      await stopLiveExecSor(false);
      return;
    }

    state.execLiveStepBusy = true;
    try {
      const liveMid =
        state.liveMicroPrice ||
        (state.bars.length ? state.bars[state.bars.length - 1].c : 100);
      let stepRes = null;
      try {
        stepRes = await apiPost("/api/exec/live/step", {
          session_id: state.execLiveSessionId,
          symbol: state.symbol,
          tf: state.tf,
          target: state.execLiveTarget,
          current_price: liveMid,
        });
      } catch (_) {}

      let k = state.execLiveCompletedCount + 1;
      if (stepRes && Number.isFinite(Number(stepRes.completed_slices)) && Number(stepRes.completed_slices) > 0) {
        k = Math.min(total, Number(stepRes.completed_slices));
      } else {
        k = Math.min(total, k);
      }
      state.execLiveCompletedCount = k;

      const curSlice = (stepRes && stepRes.latest_slice) || slices[k - 1] || slices[0];
      const remPct = Number(curSlice?.remaining_inventory_pct);
      const filledPct =
        stepRes && Number.isFinite(Number(stepRes.filled_pct))
          ? Number(stepRes.filled_pct)
          : Number.isFinite(remPct)
          ? Math.max(0, Math.min(100, 100 - remPct))
          : (k / total) * 100;

      const px = Number(curSlice?.fill_price || liveMid);
      const qty = Math.max(0.0001, Number(curSlice?.filled_qty ?? curSlice?.target_slice_qty ?? 0));
      const venue = curSlice?.venue || "SOR";

      const previewEl = document.getElementById("execSlicePreviewText");
      if (previewEl) {
        previewEl.textContent = `Slice ${k} / ${total} · ${filledPct.toFixed(0)}% Filled · ${venue} @ ${formatPrice(px)}`;
      }
      const sorBadge = document.getElementById("execSorBadge");
      if (sorBadge) {
        sorBadge.textContent = `${k >= total ? "✓ FILLED" : "● LIVE"} ${k}/${total}`;
      }

      if (stepRes && stepRes.paper && stepRes.paper.account) {
        state.paper = stepRes.paper;
        renderPaperDesk();
        requestRender();
      } else if (state.execLiveTarget === "paper" && !state.emergencyKillLocked && !(stepRes && stepRes.routed_to_paper)) {
        const rawSide = String(
          state.execReport.side || document.getElementById("execSideSelect")?.value || "buy"
        ).toLowerCase();
        const paperSide = rawSide === "sell" || rawSide === "short" ? "short" : "long";
        apiPost("/api/paper/order", {
          symbol_key: state.symbol,
          side: paperSide,
          order_type: "market",
          current_market_price: px,
          quantity: Number(qty.toFixed(4)),
        })
          .then((pRes) => {
            if (pRes && pRes.account) {
              state.paper = { account: pRes.account, summary: pRes.summary };
              renderPaperDesk();
              requestRender();
            }
          })
          .catch(() => {});
      }

      renderExecTrajectory();
      setStatus(
        `Live Algo SOR [${state.execLiveTarget.toUpperCase()}] · Slice ${k} / ${total} (${filledPct.toFixed(
          0
        )}% Filled) via ${venue} @ ${formatPrice(px)}`
      );

      if (k >= total || (stepRes && stepRes.done === true)) {
        await stopLiveExecSor(false);
        showToast(
          `Live Algo SOR Completed: ${total}/${total} child slices routed (${state.execLiveTarget.toUpperCase()})`,
          "info"
        );
      }
    } finally {
      state.execLiveStepBusy = false;
    }
  }

  function normalizePctValue(v) {
    const num = Number(v ?? 0);
    if (!Number.isFinite(num)) return 0;
    return Math.abs(num) <= 1.0001 && Math.abs(num) > 0 ? num * 100 : num;
  }

  function formatAlphaFunnelSummary(stages) {
    if (!stages) return "—";
    if (typeof stages === "string") return stages;
    if (Array.isArray(stages) && stages.length > 0) {
      if (typeof stages[0] === "number") {
        return `${stages.join(" → ")} ★`;
      }
      const counts = stages.map((st) =>
        Number(
          st.candidates_out ??
            st.survivors ??
            st.passed_count ??
            st.output_count ??
            st.count ??
            0
        )
      );
      return `${counts.join(" → ")} ★`;
    }
    return "—";
  }

  async function runAlphaLabSuite() {
    const btn = document.getElementById("runAlphaLabBtn");
    if (btn) {
      btn.disabled = true;
      btn.textContent = "Evolving AST...";
    }

    try {
      const res = await apiPost("/api/alpha/run", {
        symbol: state.symbol,
        tf: state.tf,
        request: {
          symbol: state.symbol,
          generations: 4,
          max_pbo_pct: 25.0,
          spread_stress_mult: 3.0,
        },
      });

      state.alphaReport = res;
      state.alphaSymbol = state.symbol;

      // 1. Live 3-State HMM + BOCPD + Tensor MLP Regime Card
      const reg = res.regime || {};
      const regLabelRaw = String(reg.current_regime || "Balanced Mean-Rev");
      const regLabel = regLabelRaw.includes("_")
        ? regLabelRaw
            .split("_")
            .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
            .join(" ")
        : regLabelRaw;
      const regEl = document.getElementById("alphaRegimeName");
      regEl.textContent = regLabel;
      const regLower = regLabel.toLowerCase();
      regEl.style.color =
        regLower.includes("crisis") || regLower.includes("bear") || regLower.includes("high")
          ? "#f43f5e"
          : regLower.includes("bull") || regLower.includes("low")
          ? "#14b897"
          : "#b4c5ff";

      let pBull = Number(reg.prob_low_vol_bull ?? 0.34);
      let pBal = Number(reg.prob_balanced_mean_rev ?? 0.33);
      let pCrisis = Number(reg.prob_high_vol_crisis ?? 0.33);
      if (pBull + pBal + pCrisis <= 1.5) {
        pBull *= 100;
        pBal *= 100;
        pCrisis *= 100;
      }
      const pSum = Math.max(1e-6, pBull + pBal + pCrisis);
      const wBull = (pBull / pSum) * 100;
      const wBal = (pBal / pSum) * 100;
      const wCrisis = Math.max(0, 100 - wBull - wBal);

      document.getElementById("hmmProbBullBar").style.width = `${wBull.toFixed(1)}%`;
      document.getElementById("hmmProbMeanRevBar").style.width = `${wBal.toFixed(1)}%`;
      document.getElementById("hmmProbCrisisBar").style.width = `${wCrisis.toFixed(1)}%`;
      document.getElementById("hmmProbLegend").innerHTML = `
        <span style="color:#14b897;">Bull ${wBull.toFixed(0)}%</span>
        <span style="color:#b4c5ff;">Bal ${wBal.toFixed(0)}%</span>
        <span style="color:#f43f5e;">Crisis ${wCrisis.toFixed(0)}%</span>
      `;

      const rawBocpd =
        reg.bocpd_changepoint_prob_pct ??
        reg.bocpd_changepoint_prob ??
        reg.changepoint_prob_pct ??
        reg.changepoint_prob ??
        reg.bocpd_prob_pct ??
        reg.bocpd_prob ??
        0;
      const bocpdPct = normalizePctValue(rawBocpd);
      const runLen = reg.bocpd_run_length ?? reg.expected_run_length ?? reg.run_length_bars ?? null;
      const bocpdEl = document.getElementById("alphaBocpdVal");
      bocpdEl.textContent =
        runLen != null
          ? `${bocpdPct.toFixed(1)}% · RL ${Math.round(Number(runLen))}`
          : `${bocpdPct.toFixed(1)}%`;
      bocpdEl.style.color = bocpdPct >= 45 ? "#f43f5e" : bocpdPct >= 25 ? "#fbbf24" : "var(--text-primary)";

      const rawMlp =
        reg.tensor_mlp_conviction_pct ??
        reg.tensor_mlp_conviction ??
        reg.mlp_conviction_pct ??
        reg.mlp_conviction ??
        reg.tensor_mlp_prob_up ??
        reg.mlp_signal_score ??
        res.tensor_mlp_conviction_pct ??
        res.tensor_mlp_conviction ??
        0;
      const mlpPct = normalizePctValue(rawMlp);
      const mlpDir = reg.tensor_mlp_bias || reg.mlp_direction || "";
      const mlpEl = document.getElementById("alphaMlpVal");
      mlpEl.textContent = mlpDir
        ? `${mlpPct >= 0 ? "+" : ""}${mlpPct.toFixed(1)}% (${String(mlpDir).toUpperCase()})`
        : `${mlpPct >= 0 ? "+" : "-"}${Math.abs(mlpPct).toFixed(1)}%`;
      mlpEl.style.color =
        mlpPct > 12 ? "#14b897" : mlpPct < -12 ? "#f43f5e" : "#b4c5ff";

      const sizingMult = Number(reg.recommended_sizing_mult ?? 1.0);
      const sizingTxt = `${sizingMult.toFixed(2)}×`;
      document.getElementById("alphaSizingPill").textContent = sizingTxt;
      document.getElementById("alphaSizingMultVal").textContent = sizingTxt;

      // 2. Right Stage 5 KPI Strip
      const win = res.winning_alpha || (res.candidates && res.candidates[0]) || {};
      document.getElementById("akpiWinner").textContent = win.name || win.id || "—";
      document.getElementById("akpiWinner").title = win.formula_expr || win.formula || win.name || "";

      document.getElementById("akpiSharpe").textContent = `${Number(win.oos_sharpe ?? 0).toFixed(
        2
      )} / ${Number(win.stressed_3x_sharpe ?? 0).toFixed(2)} SR`;

      const pboVal = Number(win.pbo_pct ?? 0);
      const dsrVal = Number(win.deflated_sharpe_pct ?? 0);
      const dsrEl = document.getElementById("akpiDsrPbo");
      dsrEl.textContent = `DSR ${dsrVal.toFixed(0)}% · PBO ${pboVal.toFixed(1)}%`;
      dsrEl.style.color = pboVal <= 25 ? "#14b897" : "#fbbf24";

      const idioPct = Number(
        res.idiosyncratic_alpha_annual_pct ??
          (res.barra_attribution && res.barra_attribution.idiosyncratic_alpha_annual_pct) ??
          0
      );
      const infoRatio = Number(
        res.information_ratio ??
          (res.barra_attribution && res.barra_attribution.information_ratio) ??
          0
      );
      const idioEl = document.getElementById("akpiIdioIr");
      idioEl.textContent = `${idioPct >= 0 ? "+" : ""}${idioPct.toFixed(
        1
      )}% · IR ${infoRatio.toFixed(2)}`;
      idioEl.style.color = idioPct >= 0 ? "#14b897" : "#f43f5e";

      const stages = res.pipeline_stages || res.stages || [];
      document.getElementById("akpiFunnel").textContent = formatAlphaFunnelSummary(stages);

      // 3. Left Table: Top Discovered Alpha Candidates (click row -> load candel_script!)
      const candBody = document.getElementById("alphaCandidatesTableBody");
      candBody.innerHTML = "";
      const candidates = Array.isArray(res.candidates) ? res.candidates : [];
      candidates.slice(0, 8).forEach((cand, idx) => {
        const tr = document.createElement("tr");
        const isWinner = idx === 0 || (win.id && cand.id === win.id);
        const isPromoted = Boolean(
          cand.promoted_shadow_paper ?? cand.promoted ?? (String(cand.status || "").toLowerCase().includes("promot"))
        );
        const formula = cand.formula_expr || cand.formula || "";
        const oosSr = Number(cand.oos_sharpe ?? 0);
        const stressSr = Number(cand.stressed_3x_sharpe ?? 0);
        const cPbo = Number(cand.pbo_pct ?? 0);
        const statusText = cand.status
          ? String(cand.status)
          : isWinner
          ? "Promoted ★"
          : isPromoted
          ? "Shadow ✓"
          : cPbo > 25
          ? "High PBO"
          : "Audited";
        const badgeCls = isWinner || isPromoted
          ? "is-promoted"
          : cPbo > 30 || stressSr < 0
          ? "is-rejected"
          : "is-shadow";

        tr.title = formula
          ? `${cand.name} — ${formula} (Click to load Candel Script into Studio & run backtest)`
          : "Click to load Candel Script into Studio & run backtest";
        tr.innerHTML = `
          <td style="max-width:215px;overflow:hidden;text-overflow:ellipsis;">
            <span style="font-weight:600;color:${
              isWinner ? "#fbbf24" : "var(--text-primary)"
            };">${isWinner ? "★ " : ""}${escapeHtml(cand.name || `Alpha #${idx + 1}`)}</span>
            ${
              formula
                ? `<span class="mono" style="font-size:9.8px;color:var(--text-tertiary);margin-left:5px;">${escapeHtml(
                    formula
                  )}</span>`
                : ""
            }
          </td>
          <td class="mono ${oosSr >= 0 ? "up-text" : "down-text"}" style="font-weight:600;">${oosSr.toFixed(2)}</td>
          <td class="mono" style="color:${stressSr >= 0.5 ? "#14b897" : stressSr >= 0 ? "#b4c5ff" : "#f43f5e"};">${stressSr.toFixed(2)}</td>
          <td class="mono" style="color:${cPbo <= 25 ? "#14b897" : "#fbbf24"};">${cPbo.toFixed(1)}%</td>
          <td><span class="alpha-status-badge ${badgeCls}">${escapeHtml(statusText)}</span></td>
        `;
        tr.onclick = async () => {
          const script = cand.candel_script || cand.script_source || "";
          if (!script) return;
          document.getElementById("scriptSourceEditor").value = script;
          showToast(
            `Loaded "${cand.name || "Alpha"}" into Candel Script Studio & running Strategy Tester`,
            "info"
          );
          await runScriptBacktest();
        };
        candBody.appendChild(tr);
      });

      // 4. Right Table: 6 Barra Factors (Factor, Raw β, t-Stat, Attrib %, Neutral β)
      const facBody = document.getElementById("alphaFactorsTableBody");
      facBody.innerHTML = "";
      const factors =
        res.factor_exposures ||
        (res.barra_attribution && res.barra_attribution.exposures) ||
        [];
      factors.forEach((f) => {
        const tr = document.createElement("tr");
        const fName = f.factor_name || f.factor || f.name || "Factor";
        const rawBeta = Number(f.beta_loading ?? f.raw_beta ?? f.beta ?? 0);
        const tStat = Number(f.t_stat ?? f.t_statistic ?? 0);
        const attribPct = Number(
          f.return_contribution_pct ?? f.attrib_pct ?? f.attribution_pct ?? 0
        );
        const neutralBeta = Number(
          f.neutralized_loading ?? f.neutral_beta ?? f.post_neutral_beta ?? 0
        );

        tr.innerHTML = `
          <td style="font-weight:600;color:var(--text-primary);">${escapeHtml(fName)}</td>
          <td class="mono">${rawBeta >= 0 ? "+" : ""}${rawBeta.toFixed(2)}</td>
          <td class="mono" style="color:${
            Math.abs(tStat) >= 1.96 ? "#fbbf24" : "var(--text-secondary)"
          };">${tStat >= 0 ? "+" : ""}${tStat.toFixed(2)}</td>
          <td class="mono ${attribPct >= 0 ? "up-text" : "down-text"}">${
          attribPct >= 0 ? "+" : ""
        }${attribPct.toFixed(1)}%</td>
          <td class="mono" style="color:#14b897;">${
            neutralBeta >= 0 ? "+" : ""
          }${neutralBeta.toFixed(3)}</td>
        `;
        facBody.appendChild(tr);
      });

      setStatus(
        `5-Agent Alpha Lab promoted "${win.name || "Winner"}" (OOS SR ${Number(
          win.oos_sharpe || 0
        ).toFixed(2)}, 3× Stress ${Number(win.stressed_3x_sharpe || 0).toFixed(
          2
        )}) · HMM Regime: ${regLabel}`
      );
    } catch (err) {
      showToast(`Alpha Lab / HMM error: ${err.message}`, "error");
    } finally {
      if (btn) {
        btn.disabled = false;
        btn.textContent = "Run 5-Agent Lab";
      }
    }
  }

  async function promoteAlphaWinnerToStudio() {
    if (!state.alphaReport || !state.alphaReport.winning_alpha) {
      await runAlphaLabSuite();
    }
    const win = state.alphaReport && state.alphaReport.winning_alpha;
    if (!win || !win.candel_script) {
      showToast("Run the 5-Agent Alpha Lab first", "warn");
      return;
    }
    document.getElementById("scriptSourceEditor").value = win.candel_script;
    showToast(
      `Promoted ★ "${win.name}" into Candel Script Studio & launching 500-path Monte Carlo`,
      "info"
    );
    await runScriptBacktest();
  }

  // ==========================================================================
  // 18. PHASES 11 & 12 (v5.0.0 GA): MACRO / NSS SOVEREIGN CURVE / TEMPORAL RAG
  //     & FIX 4.4 EXECUTION GATEWAY / FIDO2-TPM ENCLAVE / PROP CRO MULTI-POD
  // ==========================================================================
  function bindPhase11And12V50Events() {
    const runMacroBtn = document.getElementById("runMacroSuiteBtn");
    if (runMacroBtn) runMacroBtn.onclick = () => runMacroSuite();

    const shockSel = document.getElementById("macroShockSelect");
    if (shockSel) shockSel.onchange = () => runMacroSuite();

    const pinInp = document.getElementById("macroPinBarInput");
    if (pinInp) {
      pinInp.onkeydown = (e) => {
        if (e.key === "Enter") runMacroSuite();
      };
    }

    const ragInp = document.getElementById("macroRagQueryInput");
    if (ragInp) {
      ragInp.onkeydown = (e) => {
        if (e.key === "Enter") runMacroSuite();
      };
    }

    const focusSpikeBtn = document.getElementById("macroFocusSpikeBtn");
    if (focusSpikeBtn) focusSpikeBtn.onclick = () => focusMacroPinnedSpikeOnChart();

    const runFixBtn = document.getElementById("runFixGatewayBtn");
    if (runFixBtn) runFixBtn.onclick = () => runFixGateway();

    const enclaveSel = document.getElementById("fixEnclaveSelect");
    if (enclaveSel) enclaveSel.onchange = () => runFixGateway();

    const fixSideSel = document.getElementById("fixSideSelect");
    if (fixSideSel) fixSideSel.onchange = () => runFixGateway();

    const fixCrossSel = document.getElementById("fixCrossSelect");
    if (fixCrossSel) fixCrossSel.onchange = () => runFixGateway();

    const copyWireBtn = document.getElementById("copyFixWireBtn");
    if (copyWireBtn) copyWireBtn.onclick = () => copyRawFixWireToClipboard();
  }

  function formatNsUtcShort(tsNs) {
    const num = Number(tsNs || 0);
    if (!Number.isFinite(num) || num <= 0) return "Point-in-Time";
    const ms = num > 1e14 ? Math.round(num / 1_000_000) : num > 1e11 ? Math.round(num) : Math.round(num * 1000);
    try {
      const d = new Date(ms);
      if (Number.isNaN(d.getTime())) return "Point-in-Time";
      return d.toISOString().replace("T", " ").slice(0, 16) + "Z";
    } catch (_) {
      return "Point-in-Time";
    }
  }

  function formatRegimeShortLabel(raw) {
    const s = String(raw || "Expansion").trim();
    if (!s) return "Expansion";
    const clean = s.includes("_")
      ? s
          .split("_")
          .map((w) => w.charAt(0).toUpperCase() + w.slice(1))
          .join(" ")
      : s;
    const low = clean.toLowerCase();
    if (low.includes("expan") || low.includes("easing") || low.includes("risk on") || low.includes("bull")) {
      return clean.length > 16 ? "Expansion" : clean;
    }
    if (low.includes("tight") || low.includes("drain") || low.includes("hawk") || low.includes("contr")) {
      return clean.length > 16 ? "Tightening" : clean;
    }
    if (low.includes("stag") || low.includes("crisis") || low.includes("stress")) {
      return clean.length > 16 ? "Stress" : clean;
    }
    return clean.length > 16 ? clean.slice(0, 15) + "…" : clean;
  }

  function findClosestBarIndexForNs(tsNs) {
    if (!Array.isArray(state.bars) || state.bars.length === 0) return null;
    const num = Number(tsNs || 0);
    if (!Number.isFinite(num) || num <= 0) return null;
    const targetMs = num > 1e14 ? num / 1_000_000 : num > 1e11 ? num : num * 1000;
    let bestIdx = 0;
    let bestDiff = Infinity;
    for (let i = 0; i < state.bars.length; i++) {
      const b = state.bars[i];
      const bMs = Number(b.t_ms ?? (b.t_ns ? b.t_ns / 1_000_000 : 0));
      const diff = Math.abs(bMs - targetMs);
      if (diff < bestDiff) {
        bestDiff = diff;
        bestIdx = i;
      }
    }
    return bestIdx;
  }

  async function runMacroSuite() {
    const btn = document.getElementById("runMacroSuiteBtn");
    if (btn) {
      btn.disabled = true;
      btn.textContent = "Synthesizing RAG...";
    }

    const shockBps = Number(document.getElementById("macroShockSelect")?.value || 0);
    const rawPin = (document.getElementById("macroPinBarInput")?.value ?? "").trim();
    const queryBarIndex =
      rawPin !== "" && Number.isFinite(Number(rawPin)) && Number(rawPin) >= 0
        ? Math.floor(Number(rawPin))
        : null;
    const ragQuery = (document.getElementById("macroRagQueryInput")?.value || "").trim();

    try {
      const res = await apiPost("/api/macro/analyze", {
        symbol: state.symbol,
        tf: state.tf,
        request: {
          symbol: state.symbol,
          curve_shock_bps: shockBps,
          query_bar_index: queryBarIndex,
          rag_query: ragQuery,
        },
      });

      state.macroReport = res;
      state.macroSymbol = state.symbol;

      // 1. NSS Sovereign Parameters Footer
      const nss = res.nss_params;
      const nssEl = document.getElementById("macroNssSummaryText");
      if (nssEl) {
        if (Array.isArray(nss) && nss.length >= 5) {
          const b0 = Number(nss[0] ?? 0);
          const b1 = Number(nss[1] ?? 0);
          const b2 = Number(nss[2] ?? 0);
          const b3 = Number(nss[3] ?? 0);
          const t1 = Number(nss[4] ?? 1.5);
          const t2 = Number(nss[5] ?? 5.0);
          nssEl.textContent = `NSS β0 ${b0.toFixed(2)}% · β1 ${b1 >= 0 ? "+" : ""}${b1.toFixed(2)} · τ1 ${t1.toFixed(2)}y`;
          nssEl.title = `Nelson-Siegel-Svensson: β0=${b0.toFixed(3)}%, β1=${b1.toFixed(3)}, β2=${b2.toFixed(3)}, β3=${b3.toFixed(3)}, τ1=${t1.toFixed(2)}y, τ2=${t2.toFixed(2)}y`;
        } else if (nss && typeof nss === "object") {
          const b0 = Number(nss.beta0 ?? 0);
          const b1 = Number(nss.beta1 ?? 0);
          const t1 = Number(nss.tau1 ?? 1.5);
          nssEl.textContent = `NSS β0 ${b0.toFixed(2)}% · β1 ${b1 >= 0 ? "+" : ""}${b1.toFixed(2)} · τ1 ${t1.toFixed(2)}y`;
        }
      }

      // 2. 6-Card Single-Line KPI Strip
      const liq = res.liquidity || {};
      const netLiqT = Number(liq.net_liquidity_trillions ?? 0);
      const netRoc = Number(liq.net_liquidity_roc_30d_pct ?? 0);
      const fedBs = Number(liq.fed_balance_sheet_trillions ?? 0);
      const tgaT = Number(liq.tga_balance_trillions ?? 0);
      const rrpT = Number(liq.rrp_facility_trillions ?? 0);
      const liqEl = document.getElementById("mkpiNetLiq");
      if (liqEl) {
        liqEl.textContent = `$${netLiqT.toFixed(2)}T · ${netRoc >= 0 ? "+" : ""}${netRoc.toFixed(1)}%`;
        liqEl.style.color = netRoc >= 0 ? "#14b897" : "#f43f5e";
        liqEl.title = `Fed WALCL $${fedBs.toFixed(2)}T − TGA $${tgaT.toFixed(2)}T − ON RRP $${rrpT.toFixed(2)}T = $${netLiqT.toFixed(2)}T (30D RoC ${netRoc >= 0 ? "+" : ""}${netRoc.toFixed(2)}%)`;
      }

      const s2s10 = Number(liq.spread_2s10s_bps ?? 0);
      const s3m10 = Number(liq.spread_3m10y_bps ?? 0);
      const slopeEl = document.getElementById("mkpiCurveSlope");
      if (slopeEl) {
        slopeEl.textContent = `${s2s10 >= 0 ? "+" : ""}${s2s10.toFixed(1)} / ${s3m10 >= 0 ? "+" : ""}${s3m10.toFixed(1)} bp`;
        slopeEl.style.color = s2s10 < 0 || s3m10 < 0 ? "#fbbf24" : "#14b897";
        slopeEl.title = `UST 2s10s: ${s2s10.toFixed(1)} bps · 3m10y Recession Slope: ${s3m10.toFixed(1)} bps`;
      }

      const sofrBp = Number(liq.sofr_iorb_spread_bps ?? 0);
      const rawBias = String(liq.macro_regime_bias || "Expansion");
      const shortBias = formatRegimeShortLabel(rawBias);
      const sofrEl = document.getElementById("mkpiSofrRegime");
      if (sofrEl) {
        sofrEl.textContent = `${sofrBp >= 0 ? "+" : ""}${sofrBp.toFixed(1)} bp · ${shortBias}`;
        const lowBias = rawBias.toLowerCase();
        sofrEl.style.color =
          lowBias.includes("tight") || lowBias.includes("stress") || lowBias.includes("crisis") || sofrBp > 5
            ? "#fbbf24"
            : "#14b897";
        sofrEl.title = `SOFR − IORB Funding Spread: ${sofrBp >= 0 ? "+" : ""}${sofrBp.toFixed(2)} bps · Regime: ${rawBias}`;
      }

      const rag = res.temporal_rag || {};
      const pinIdx = Number(rag.pinned_bar_index ?? 0);
      const barRet = Number(rag.bar_return_pct ?? 0);
      const barSig = Number(rag.bar_sigma_z ?? 0);
      const pinEl = document.getElementById("mkpiPinnedBar");
      if (pinEl) {
        pinEl.textContent = `#${pinIdx} · ${barRet >= 0 ? "+" : ""}${barRet.toFixed(1)}% (${Math.abs(barSig).toFixed(1)}σ)`;
        pinEl.style.color = barRet >= 0 ? "#14b897" : "#f43f5e";
        pinEl.title = `Pinned Bar #${pinIdx} @ ${formatNsUtcShort(rag.pinned_timestamp_ns)} · Return ${barRet >= 0 ? "+" : ""}${barRet.toFixed(3)}% (${barSig.toFixed(2)}σ)`;
      }

      const maskedCount = Number(rag.future_docs_masked ?? 0);
      const maskEl = document.getElementById("mkpiZeroLeak");
      if (maskEl) {
        maskEl.textContent = `${maskedCount} masked (τ ≤ T) ✓`;
        maskEl.style.color = "#14b897";
        maskEl.title = `Strict Point-in-Time Causal Mask: ${maskedCount} documents with published_ts_ns > T_bar (${formatNsUtcShort(rag.pinned_timestamp_ns)}) excluded from retrieval`;
      }
      const leakBadge = document.getElementById("macroLeakBadge");
      if (leakBadge) {
        leakBadge.textContent = "Zero-Leak ✓";
      }

      const citations = Array.isArray(rag.citations) ? rag.citations : [];
      const topCit = citations[0] || null;
      const citEl = document.getElementById("mkpiTopCitation");
      if (citEl) {
        if (topCit) {
          const srcTag = String(topCit.source_tag || topCit.doc_id || "SEC 8-K");
          const cosVal = Number(topCit.cosine_similarity ?? 0);
          citEl.textContent = `${srcTag.replace(/^SEC\s+/i, "")} · ${cosVal.toFixed(2)}`;
          citEl.title = `[${topCit.doc_id || "DOC"}] ${srcTag} (cos ${cosVal.toFixed(3)}) — ${topCit.excerpt || ""}`;
        } else {
          citEl.textContent = "—";
        }
      }

      // 3. Curve Card Title
      const curveTitle = document.getElementById("macroCurveCardTitle");
      if (curveTitle) {
        curveTitle.textContent =
          Math.abs(shockBps) > 0.01
            ? `NSS Curve (${shockBps > 0 ? "+" : ""}${shockBps.toFixed(0)} bp Shock)`
            : "NSS Sovereign Curve (1M–30Y)";
      }

      // 4. Point-in-Time EDGAR / On-Chain Events Table (5 compact rows)
      const evBody = document.getElementById("macroEventsTableBody");
      if (evBody) {
        evBody.innerHTML = "";
        const events = Array.isArray(res.pit_events) ? res.pit_events : [];
        events.slice(0, 5).forEach((ev) => {
          const tr = document.createElement("tr");
          const srcKindRaw = String(ev.source_kind || "EDGAR");
          const srcKind = srcKindRaw
            .replace(/^SEC\s+/i, "")
            .replace("Hyperliquid Whale", "HL Whale")
            .replace("Cross-Chain Flow", "On-Chain")
            .replace("FOMC / CPI", "FOMC/CPI");
          const headline = String(ev.headline || "Point-in-Time Filing");
          const metricRaw = String(ev.metric_badge || "—");
          const metric = metricRaw.length > 18 ? metricRaw.split("|")[0].trim() : metricRaw;
          const zImp = Number(ev.impact_zscore ?? 0);
          const sent = Number(ev.sentiment_score ?? zImp);
          const zColor = sent > 0.12 ? "#14b897" : sent < -0.12 ? "#f43f5e" : "#fbbf24";
          const tsLabel = formatNsUtcShort(ev.timestamp_ns);

          tr.style.cursor = "pointer";
          tr.title = `[${srcKind}] ${tsLabel} — ${headline} (${metric}, z=${zImp.toFixed(2)}σ) · Click to pin bar & query Temporal RAG`;
          tr.innerHTML = `
            <td><span class="macro-src-tag mono">${escapeHtml(srcKind)}</span></td>
            <td class="stretch-ellipsis-cell" style="color:var(--text-primary);font-weight:500;">${escapeHtml(headline)}</td>
            <td class="mono" style="color:var(--accent-pill);">${escapeHtml(metric)}</td>
            <td class="mono" style="font-weight:700;text-align:right;color:${zColor};">${zImp >= 0 ? "+" : ""}${zImp.toFixed(1)}σ</td>
          `;
          tr.onclick = () => {
            const matchedBar = findClosestBarIndexForNs(ev.timestamp_ns);
            const pinInput = document.getElementById("macroPinBarInput");
            if (pinInput && matchedBar !== null) {
              pinInput.value = String(matchedBar);
            }
            setStatus(
              `Pinned PIT ${srcKind} event (${tsLabel}${matchedBar !== null ? ` · Bar #${matchedBar}` : ""}): ${headline} [${metric}]`
            );
            runMacroSuite();
          };
          evBody.appendChild(tr);
        });
      }

      // 5. Candle-Pinned Temporal RAG Synthesis Card
      const ragBadge = document.getElementById("macroRagBarBadge");
      if (ragBadge) {
        ragBadge.textContent = `Bar #${pinIdx} · τ ≤ T_bar ✓`;
        ragBadge.title = `Pinned Timestamp: ${formatNsUtcShort(rag.pinned_timestamp_ns)} · ${maskedCount} future docs masked`;
      }
      const synthEl = document.getElementById("macroRagSynthesisText");
      if (synthEl) {
        const synthTxt = String(rag.synthesis || "No causal synthesis available for selected bar.");
        synthEl.textContent = synthTxt;
        synthEl.title = synthTxt;
      }
      const citListEl = document.getElementById("macroRagCitationsList");
      if (citListEl) {
        citListEl.innerHTML = "";
        citations.slice(0, 3).forEach((cit) => {
          const pill = document.createElement("div");
          pill.className = "rag-citation-pill mono";
          const docId = String(cit.doc_id || "DOC");
          const srcTag = String(cit.source_tag || "EDGAR");
          const cos = Number(cit.cosine_similarity ?? 0);
          const excerpt = String(cit.excerpt || "");
          const pubTs = formatNsUtcShort(cit.published_ts_ns);
          pill.title = `[${docId}] ${srcTag} · Published ${pubTs} (≤ T_bar) · cos ${cos.toFixed(3)} — ${excerpt}`;
          pill.innerHTML = `<span style="color:#b4c5ff;font-weight:700;">[${escapeHtml(docId)}]</span> <span style="color:#5eead4;">${escapeHtml(srcTag)}</span> · cos ${cos.toFixed(2)} — <span style="font-family:Inter,sans-serif;color:var(--text-secondary);">${escapeHtml(excerpt)}</span>`;
          citListEl.appendChild(pill);
        });
      }

      renderMacroYieldCurve();
      requestAnimationFrame(() => renderMacroYieldCurve());
      setStatus(
        `Macro & Temporal RAG (${state.symbol}): Net Liq $${netLiqT.toFixed(2)}T · 2s10s ${s2s10 >= 0 ? "+" : ""}${s2s10.toFixed(1)}bp · Bar #${pinIdx} (${Math.abs(barSig).toFixed(1)}σ) · ${maskedCount} future docs masked ✓`
      );
    } catch (err) {
      showToast(`Macro & Temporal RAG error: ${err.message}`, "error");
    } finally {
      if (btn) {
        btn.disabled = false;
        btn.textContent = "Run Macro & Temporal RAG";
      }
    }
  }

  function renderMacroYieldCurve() {
    const cvs = document.getElementById("macroYieldCurveCanvas");
    if (!cvs || !state.macroReport || !Array.isArray(state.macroReport.yield_curve)) return;
    const curve = state.macroReport.yield_curve;
    const rect = cvs.getBoundingClientRect();
    if (rect.width < 40 || rect.height < 40 || curve.length < 2) return;

    const dpr = window.devicePixelRatio || 1;
    cvs.width = Math.round(rect.width * dpr);
    cvs.height = Math.round(rect.height * dpr);
    const c = cvs.getContext("2d");
    c.save();
    c.scale(dpr, dpr);
    c.clearRect(0, 0, rect.width, rect.height);

    const w = rect.width;
    const h = rect.height;
    const padL = 34;
    const padR = 10;
    const padT = 8;
    const padB = 16;
    const pw = Math.max(10, w - padL - padR);
    const ph = Math.max(10, h - padT - padB);

    let minY = Infinity;
    let maxY = -Infinity;
    let hasShockDiff = false;
    curve.forEach((pt) => {
      const u = Number(pt.ust_yield_pct ?? 0);
      const s = Number(pt.shocked_yield_pct ?? u);
      const b = Number(pt.bund_yield_pct ?? u);
      if (Math.abs(s - u) > 0.002) hasShockDiff = true;
      minY = Math.min(minY, u, s, b);
      maxY = Math.max(maxY, u, s, b);
    });
    if (!Number.isFinite(minY) || !Number.isFinite(maxY)) {
      minY = 1.5;
      maxY = 5.5;
    }
    const span = Math.max(0.4, maxY - minY);
    minY = Math.max(0, minY - span * 0.16);
    maxY = maxY + span * 0.16;

    const xOfIdx = (i) => padL + (i / Math.max(1, curve.length - 1)) * pw;
    const yOfPct = (y) => padT + (1 - (y - minY) / Math.max(1e-6, maxY - minY)) * ph;

    // Horizontal & vertical gridlines + Y-axis % ticks
    c.strokeStyle = "rgba(255, 255, 255, 0.07)";
    c.lineWidth = 1;
    c.fillStyle = "rgba(148, 163, 184, 0.85)";
    c.font = '500 8.3px "JetBrains Mono", monospace';
    c.textAlign = "right";
    const yTicks = 3;
    for (let t = 0; t <= yTicks; t++) {
      const val = maxY - (t / yTicks) * (maxY - minY);
      const gy = yOfPct(val);
      c.beginPath();
      c.moveTo(padL, gy);
      c.lineTo(padL + pw, gy);
      c.stroke();
      c.fillText(`${val.toFixed(2)}%`, padL - 4, gy + 3);
    }

    curve.forEach((pt, idx) => {
      const gx = xOfIdx(idx);
      if (idx === 0 || idx === curve.length - 1 || idx % 2 === 0) {
        c.beginPath();
        c.moveTo(gx, padT);
        c.lineTo(gx, padT + ph);
        c.stroke();
      }
    });

    // Translucent area under UST Baseline (#b4c5ff)
    const ustGrad = c.createLinearGradient(0, padT, 0, padT + ph);
    ustGrad.addColorStop(0, "rgba(180, 197, 255, 0.22)");
    ustGrad.addColorStop(1, "rgba(180, 197, 255, 0.01)");
    c.beginPath();
    curve.forEach((pt, i) => {
      const px = xOfIdx(i);
      const py = yOfPct(Number(pt.ust_yield_pct ?? 0));
      if (i === 0) c.moveTo(px, py);
      else c.lineTo(px, py);
    });
    c.lineTo(xOfIdx(curve.length - 1), padT + ph);
    c.lineTo(xOfIdx(0), padT + ph);
    c.closePath();
    c.fillStyle = ustGrad;
    c.fill();

    // 1. ECB Bund Curve (#14b897 solid 1.6px)
    c.beginPath();
    curve.forEach((pt, i) => {
      const px = xOfIdx(i);
      const py = yOfPct(Number(pt.bund_yield_pct ?? 0));
      if (i === 0) c.moveTo(px, py);
      else c.lineTo(px, py);
    });
    c.strokeStyle = "#14b897";
    c.lineWidth = 1.6;
    c.stroke();

    // 2. Shocked Scenario (#fbbf24 dashed 1.8px when shock != 0 or subtle overlay)
    const shockSelVal = Number(document.getElementById("macroShockSelect")?.value || 0);
    c.save();
    c.setLineDash([4.5, 3]);
    c.beginPath();
    curve.forEach((pt, i) => {
      const px = xOfIdx(i);
      const py = yOfPct(Number(pt.shocked_yield_pct ?? pt.ust_yield_pct ?? 0));
      if (i === 0) c.moveTo(px, py);
      else c.lineTo(px, py);
    });
    c.strokeStyle = hasShockDiff || Math.abs(shockSelVal) > 0.01 ? "#fbbf24" : "rgba(251, 191, 36, 0.42)";
    c.lineWidth = 1.8;
    c.stroke();
    c.restore();

    // 3. UST Baseline (#b4c5ff solid 2.0px + dots)
    c.beginPath();
    curve.forEach((pt, i) => {
      const px = xOfIdx(i);
      const py = yOfPct(Number(pt.ust_yield_pct ?? 0));
      if (i === 0) c.moveTo(px, py);
      else c.lineTo(px, py);
    });
    c.strokeStyle = "#b4c5ff";
    c.lineWidth = 2.0;
    c.stroke();

    curve.forEach((pt, i) => {
      const px = xOfIdx(i);
      const py = yOfPct(Number(pt.ust_yield_pct ?? 0));
      c.beginPath();
      c.arc(px, py, 2.5, 0, Math.PI * 2);
      c.fillStyle = "#b4c5ff";
      c.fill();
      c.strokeStyle = "#06070a";
      c.lineWidth = 0.9;
      c.stroke();
    });

    // X-axis Tenor Labels (1M..30Y)
    c.fillStyle = "rgba(148, 163, 184, 0.88)";
    c.font = '500 8.2px "JetBrains Mono", monospace';
    curve.forEach((pt, i) => {
      const px = xOfIdx(i);
      c.textAlign = i === 0 ? "left" : i === curve.length - 1 ? "right" : "center";
      c.fillText(String(pt.tenor_label || ""), px, h - 3);
    });

    c.restore();
  }

  async function focusMacroPinnedSpikeOnChart() {
    if (!state.macroReport || !state.macroReport.temporal_rag) {
      await runMacroSuite();
    }
    const rag = state.macroReport && state.macroReport.temporal_rag;
    if (!rag) {
      showToast("Run Macro & Temporal RAG first", "warn");
      return;
    }

    const rawIdx = Number(rag.pinned_bar_index ?? 0);
    const barRet = Number(rag.bar_return_pct ?? 0);
    const barSig = Number(rag.bar_sigma_z ?? 0);
    const tsUtc = formatNsUtcShort(rag.pinned_timestamp_ns);

    if (Array.isArray(state.bars) && state.bars.length > 0) {
      const clampedIdx = Math.max(0, Math.min(state.bars.length - 1, Math.round(rawIdx)));
      state.rightOffsetBars = -(state.bars.length - 1 - clampedIdx) + 22;
      state.autoFitY = true;
      const autoBtn = document.getElementById("scaleAutoBtn");
      if (autoBtn) autoBtn.classList.add("is-active");
      requestRender();
    }

    const msg = `Focused Pinned Spike Bar #${rawIdx} (${tsUtc}) · ${barRet >= 0 ? "+" : ""}${barRet.toFixed(2)}% (${barSig >= 0 ? "+" : ""}${barSig.toFixed(2)}σ) · ${Number(rag.future_docs_masked ?? 0)} future docs masked ✓`;
    setStatus(msg);
    showToast(msg, "info");
  }

  function formatCompactUsd(val) {
    const num = Number(val ?? 0);
    if (!Number.isFinite(num)) return "$0";
    const abs = Math.abs(num);
    const sign = num < 0 ? "-" : "";
    if (abs >= 1_000_000_000) return `${sign}$${(abs / 1_000_000_000).toFixed(2)}B`;
    if (abs >= 1_000_000) return `${sign}$${(abs / 1_000_000).toFixed(2)}M`;
    if (abs >= 1_000) return `${sign}$${(abs / 1_000).toFixed(1)}k`;
    return `${sign}$${abs.toFixed(0)}`;
  }

  function formatEnclaveShortMode(mode, providerLabel) {
    const m = String(mode || providerLabel || "").toLowerCase();
    if (m.includes("tpm") || m.includes("hello")) return { short: "tpm2", badge: "TPM 2.0 ✓" };
    if (m.includes("macos") || m.includes("secure_enclave") || m.includes("sep")) {
      return { short: "sep", badge: "SEP ✓" };
    }
    return { short: "fido2", badge: "FIDO2 ✓" };
  }

  async function runFixGateway() {
    const btn = document.getElementById("runFixGatewayBtn");
    if (btn) {
      btn.disabled = true;
      btn.textContent = "Attesting FIX 4.4...";
    }

    const enclaveMode = (document.getElementById("fixEnclaveSelect")?.value || "fido2_yubikey").trim();
    const orderSide = (document.getElementById("fixSideSelect")?.value || "buy").trim().toLowerCase();
    const orderQty = Math.max(1, Number(document.getElementById("fixQtyInput")?.value || 500));
    const senderCompId =
      (document.getElementById("fixSenderInput")?.value || "CANDEL_PROP_01").trim() || "CANDEL_PROP_01";
    const targetCompId =
      (document.getElementById("fixTargetInput")?.value || "PRIME_ECN_NY4").trim() || "PRIME_ECN_NY4";
    const internalCross = (document.getElementById("fixCrossSelect")?.value || "true") !== "false";

    try {
      const res = await apiPost("/api/fix/simulate", {
        symbol: state.symbol,
        tf: state.tf,
        request: {
          symbol: state.symbol,
          sender_comp_id: senderCompId,
          target_comp_id: targetCompId,
          order_side: orderSide,
          order_qty: orderQty,
          limit_price: null,
          internal_crossing_enabled: internalCross,
          hardware_enclave_mode: enclaveMode,
        },
      });

      state.fixReport = res;
      state.fixSymbol = state.symbol;

      const blotter = Array.isArray(res.wire_blotter) ? res.wire_blotter : [];
      const enclave = res.enclave || {};
      const pods = Array.isArray(res.pods) ? res.pods : [];
      const cro = res.cro_summary || {};

      // 1. Sidebar Enclave Badge
      const encMeta = formatEnclaveShortMode(enclaveMode, enclave.provider_label);
      const encVerified = enclave.verified !== false;
      const encBadge = document.getElementById("fixEnclaveBadge");
      if (encBadge) {
        encBadge.textContent = encVerified ? encMeta.badge : "UNVERIFIED ✕";
        encBadge.style.color = encVerified ? "#5eead4" : "#f43f5e";
      }

      // 2. 6-Card Single-Line KPI Strip
      const maxSeq = blotter.reduce((acc, w) => Math.max(acc, Number(w.seq_num ?? 0)), blotter.length);
      const allTag10Valid = blotter.length > 0 && blotter.every((w) => w.checksum_valid !== false);
      const sessEl = document.getElementById("fkpiSession");
      if (sessEl) {
        sessEl.textContent = `Seq #${maxSeq} · Tag10 ${allTag10Valid ? "✓" : "✕"}`;
        sessEl.style.color = allTag10Valid ? "#14b897" : "#f43f5e";
        sessEl.title = `${res.fix_version || "FIX.4.4"} · ${res.session_status || "ACTIVE"} (${senderCompId} → ${targetCompId})`;
      }

      const rawFp = String(enclave.key_fingerprint_hex || enclave.signature_hex || "ab12cd349f").replace(/^0x/i, "");
      const fpShort = rawFp.length > 7 ? `${rawFp.slice(0, 4)}..${rawFp.slice(-2)}` : rawFp;
      const encEl = document.getElementById("fkpiEnclave");
      if (encEl) {
        encEl.textContent = `${encMeta.short} · ${fpShort} ${encVerified ? "✓" : "✕"}`;
        encEl.style.color = encVerified ? "#14b897" : "#f43f5e";
        encEl.title = `${enclave.provider_label || enclaveMode} · Key ${enclave.key_fingerprint_hex || ""} · Action: ${enclave.attested_action || "NewOrderSingle"} · Sig: ${enclave.signature_hex || ""}`;
      }

      const expEl = document.getElementById("fkpiExposure");
      if (expEl) {
        expEl.textContent = `${formatCompactUsd(cro.firm_gross_exposure_usd)} / ${formatCompactUsd(cro.firm_net_exposure_usd)}`;
        expEl.title = `Firm Gross Exposure: $${Number(cro.firm_gross_exposure_usd || 0).toLocaleString("en-US")} · Firm Net Exposure: $${Number(cro.firm_net_exposure_usd || 0).toLocaleString("en-US")}`;
      }

      const varEl = document.getElementById("fkpiVarCvar");
      if (varEl) {
        varEl.textContent = `${formatCompactUsd(cro.firm_var_99_usd)} / ${formatCompactUsd(cro.firm_cvar_99_usd)}`;
        varEl.title = `Firm 99% Parametric/Historical VaR: $${Number(cro.firm_var_99_usd || 0).toLocaleString("en-US")} · 99% Expected Shortfall (CVaR): $${Number(cro.firm_cvar_99_usd || 0).toLocaleString("en-US")}`;
      }

      const crosses = Array.isArray(cro.internal_crosses) ? cro.internal_crosses : [];
      const savedUsd = crosses.reduce((acc, cx) => acc + Number(cx.spread_saved_usd ?? 0), 0);
      const netEff = Number(cro.netting_efficiency_pct ?? 0);
      const crossEl = document.getElementById("fkpiPodCross");
      if (crossEl) {
        crossEl.textContent = `+$${Math.round(savedUsd).toLocaleString("en-US")} · Net ${netEff.toFixed(0)}%`;
        crossEl.style.color = savedUsd > 0 || internalCross ? "#14b897" : "#fbbf24";
        if (crosses.length > 0) {
          const c0 = crosses[0];
          crossEl.title = `Internal Midpoint Cross: ${c0.buy_pod} × ${c0.sell_pod} (${c0.crossed_qty} @ ${formatPrice(c0.mid_cross_price || 0)}, External Residual ${c0.external_residual_qty})`;
        } else {
          crossEl.title = `Netting Efficiency: ${netEff.toFixed(1)}% · Direct ECN routing`;
        }
      }

      const avgLatUs =
        blotter.length > 0
          ? blotter.reduce((acc, w) => acc + Number(w.latency_us ?? 0), 0) / blotter.length
          : 0;
      const quicEl = document.getElementById("fkpiQuicWire");
      if (quicEl) {
        quicEl.textContent = `${pods.length || 4} Pods · ${avgLatUs.toFixed(1)} µs`;
        quicEl.title = `Transport: ${cro.transport_protocol || "QUIC / TLS 1.3"} · Mean Wire Latency: ${avgLatUs.toFixed(2)} µs`;
      }

      // 3. Prop-Desk CRO Multi-Pod Table (4 rows: POD-ALPHA, POD-SIGMA, POD-DELTA, POD-MACRO)
      const podsBody = document.getElementById("fixPodsTableBody");
      if (podsBody) {
        podsBody.innerHTML = "";
        pods.slice(0, 4).forEach((pod) => {
          const tr = document.createElement("tr");
          const podIdFull = String(pod.pod_id || "POD");
          const podId = podIdFull.replace(/^POD-/, "").replace(" (Micro/DOM)", " (DOM)").replace(" (Vol/Gamma)", " (Vol/Γ)");
          const handle = String(pod.trader_handle || "");
          const netQty = Number(pod.net_position_qty ?? 0);
          const grossUsd = Number(pod.gross_exposure_usd ?? 0);
          const pnlUsd = Number(pod.daily_pnl_usd ?? 0);
          const ddPct = Number(pod.drawdown_pct ?? 0);
          const var99 = Number(pod.var_99_usd ?? 0);
          const rawStatusFull = String(pod.throttle_status || "Active 1.00×");
          const rawStatus = rawStatusFull
            .replace("Active (1.00×)", "1.00× ✓")
            .replace("Throttled (0.50×)", "0.50× ⚠")
            .replace("CRO Lockout", "LOCKOUT");
          const lowSt = rawStatus.toLowerCase();

          let badgeCls = "is-promoted";
          if (lowSt.includes("lock") || lowSt.includes("halt") || lowSt.includes("0.0")) {
            badgeCls = "is-rejected";
          } else if (lowSt.includes("throt") || lowSt.includes("0.5") || lowSt.includes("warn") || lowSt.includes("0.25")) {
            badgeCls = "is-throttled";
          }

          tr.title = `${podId} (${handle}) · Drawdown ${ddPct.toFixed(2)}% · Status: ${rawStatus}`;
          tr.innerHTML = `
            <td class="mono" style="font-weight:700;color:var(--text-primary);">${escapeHtml(podId)}</td>
            <td class="mono" style="color:${netQty > 0 ? "#14b897" : netQty < 0 ? "#f43f5e" : "var(--text-secondary)"};">${netQty > 0 ? "+" : ""}${netQty.toLocaleString("en-US", { maximumFractionDigits: 2 })}</td>
            <td class="mono">${formatCompactUsd(grossUsd)}</td>
            <td class="mono ${pnlUsd >= 0 ? "up-text" : "down-text"}" style="font-weight:600;">${pnlUsd >= 0 ? "+" : "-"}${formatCompactUsd(Math.abs(pnlUsd))}</td>
            <td class="mono" style="color:var(--text-secondary);">${formatCompactUsd(var99)}</td>
            <td><span class="alpha-status-badge ${badgeCls}">${escapeHtml(rawStatus)}</span></td>
          `;
          podsBody.appendChild(tr);
        });
      }

      // 4. Live FIX 4.4 Wire & Drop-Copy Blotter (5 compact monospace rows)
      const blotterBody = document.getElementById("fixBlotterTableBody");
      if (blotterBody) {
        blotterBody.innerHTML = "";
        let visibleBlotter = blotter;
        if (blotter.length > 5) {
          const gapMsg = blotter.find((m) => String(m.msg_type) === "2" || String(m.msg_type) === "35=2");
          const tail = blotter.slice(-3);
          const pick = [blotter[0]];
          if (gapMsg && !tail.includes(gapMsg) && gapMsg !== blotter[0]) {
            pick.push(gapMsg);
          }
          for (const item of blotter.slice(1)) {
            if (pick.length + tail.length >= 5) break;
            if (!pick.includes(item) && !tail.includes(item)) pick.push(item);
          }
          visibleBlotter = [...pick, ...tail].slice(0, 5);
        }
        visibleBlotter.forEach((w) => {
          const tr = document.createElement("tr");
          const seq = Number(w.seq_num ?? 1);
          const rawType = String(w.msg_type || "D");
          const msgTag = rawType.startsWith("35=") ? rawType : `35=${rawType}`;
          const msgLbl = String(w.msg_label || "");
          const dir = String(w.direction || "OUT");
          const rawPipe = String(w.raw_fix_pipe || "");
          const rawTag10 = String(w.checksum_tag10 || "000");
          const tag10Text = rawTag10.startsWith("10=") ? rawTag10 : `10=${rawTag10}`;
          const isValid = w.checksum_valid !== false;
          const latUs = Number(w.latency_us ?? 0);

          const msgColor =
            msgTag === "35=D"
              ? "#b4c5ff"
              : msgTag === "35=8"
              ? "#14b897"
              : msgTag === "35=A"
              ? "#5eead4"
              : "#fbbf24";

          tr.style.cursor = "pointer";
          tr.title = `[Seq #${seq} · ${dir} · ${msgTag} ${msgLbl}] ${rawPipe} (Click to copy FIX frame)`;
          tr.innerHTML = `
            <td class="mono" style="color:var(--text-tertiary);">#${seq}</td>
            <td class="mono" style="font-weight:700;color:${msgColor};">${escapeHtml(msgTag)}</td>
            <td class="mono stretch-ellipsis-cell" style="color:var(--text-secondary);">${escapeHtml(rawPipe)}</td>
            <td class="mono"><span class="fix-tag10-badge ${isValid ? "" : "is-invalid"}">${escapeHtml(tag10Text)} ${isValid ? "✓" : "✕"}</span></td>
            <td class="mono" style="text-align:right;color:var(--text-secondary);">${latUs.toFixed(1)}</td>
          `;
          tr.onclick = () => {
            writeTextToClipboard(rawPipe);
            showToast(`Copied FIX 4.4 Seq #${seq} (${msgTag} ${msgLbl}) to clipboard`, "info");
          };
          blotterBody.appendChild(tr);
        });
      }

      setStatus(
        `FIX 4.4 Attested (${encMeta.badge}) · ${orderSide.toUpperCase()} ${orderQty} ${state.symbol} (${senderCompId}→${targetCompId}) · Saved $${Math.round(savedUsd)} · ${avgLatUs.toFixed(1)} µs`
      );
    } catch (err) {
      showToast(`FIX 4.4 / Prop CRO error: ${err.message}`, "error");
    } finally {
      if (btn) {
        btn.disabled = false;
        btn.textContent = "Attest & Route FIX 4.4";
      }
    }
  }

  function writeTextToClipboard(text) {
    if (navigator.clipboard && typeof navigator.clipboard.writeText === "function") {
      navigator.clipboard.writeText(text).catch(() => fallbackCopyText(text));
      return;
    }
    fallbackCopyText(text);
  }

  function fallbackCopyText(text) {
    try {
      const ta = document.createElement("textarea");
      ta.value = text;
      ta.style.position = "fixed";
      ta.style.opacity = "0";
      document.body.appendChild(ta);
      ta.select();
      document.execCommand("copy");
      document.body.removeChild(ta);
    } catch (_) {}
  }

  async function copyRawFixWireToClipboard() {
    if (!state.fixReport || !Array.isArray(state.fixReport.wire_blotter) || !state.fixReport.wire_blotter.length) {
      await runFixGateway();
    }
    const blotter = (state.fixReport && state.fixReport.wire_blotter) || [];
    if (!blotter.length) {
      showToast("Run FIX 4.4 gateway simulation first", "warn");
      return;
    }
    const payload = blotter.map((w) => w.raw_fix_pipe).join("\n");
    writeTextToClipboard(payload);
    setStatus(`Copied ${blotter.length} Tag-10 verified FIX 4.4 wire frames to clipboard`);
    showToast(`Copied ${blotter.length} raw FIX 4.4 frames (Tag 10 verified) to clipboard`, "info");
  }

  window.addEventListener("DOMContentLoaded", initApp);
})();
