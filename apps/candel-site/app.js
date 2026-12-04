// free signals: https://194-242-56-10.sslip.io/m/gh
/* Candel v6.1.0 GA (https://candel.app) — Copyright (C) 2026 MahanYTT
 * Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.
 *
 * 100% Real Multi-Venue Live Market Data (Binance Vision, Hyperliquid HIP-3 L1, Kraken FX, Coinbase fallback)
 * + Natural TradingView-style non-inverted click/touch drag-panning & cursor-anchored wheel/pinch zooming.
 */

(() => {
  const SYMBOLS = {
    "BTC/USDT": {
      kind: "crypto",
      binanceSym: "BTCUSDT",
      cbBase: "BTC",
      hlCoin: "BTC",
      hlDex: null,
      dec: 2,
    },
    "ETH/USDT": {
      kind: "crypto",
      binanceSym: "ETHUSDT",
      cbBase: "ETH",
      hlCoin: "ETH",
      hlDex: null,
      dec: 2,
    },
    "NVDA": {
      kind: "hl_xyz",
      hlCoin: "xyz:NVDA",
      hlDex: "xyz",
      dec: 2,
    },
    "SP500": {
      kind: "hl_xyz",
      hlCoin: "xyz:SP500",
      hlDex: "xyz",
      dec: 1,
    },
    "EUR/USD": {
      kind: "forex",
      krakenPair: "EURUSD",
      hlCoin: "xyz:EUR",
      hlDex: "xyz",
      dec: 4,
    },
    "GOLD": {
      kind: "gold",
      hlCoin: "xyz:GOLD",
      hlDex: "xyz",
      binanceSym: "PAXGUSDT",
      cbBase: "PAXG",
      dec: 2,
    },
  };

  const TF_MAP = {
    "1m":  { binance: "1m",  hl: "1m",  kraken: 1,   cbGran: 60,    ms: 60_000 },
    "5m":  { binance: "5m",  hl: "5m",  kraken: 5,   cbGran: 300,   ms: 300_000 },
    "15m": { binance: "15m", hl: "15m", kraken: 15,  cbGran: 900,   ms: 900_000 },
    "1H":  { binance: "1h",  hl: "1h",  kraken: 60,  cbGran: 3600,  ms: 3_600_000 },
    "4H":  { binance: "4h",  hl: "4h",  kraken: 240, cbGran: 21600, ms: 14_400_000 },
  };

  const PAD_R = 80;
  const PAD_T = 18;
  const PAD_B = 26;
  const DEFAULT_RIGHT_OFFSET = 3;
  const MIN_BAR_SPACING = 3.5;
  const MAX_BAR_SPACING = 44;

  const state = {
    symbol: "BTC/USDT",
    tf: "15m",
    layers: { ema: true, liquidity: true, fib: true, rr: false },
    bars: [],
    chgPct: null,
    prevDayPx: null,
    venueLabel: "CONNECTING…",
    loading: true,
    errorMsg: "",
    // Viewport state (TradingView-style non-inverted drag-pan & cursor-anchored zoom)
    barSpacing: 10,
    barSpacingReady: false,
    rightOffsetBars: DEFAULT_RIGHT_OFFSET,
    dragStart: null,  // { mx, my, rightOffset }
    touchDrag: null,  // { startX, startY, rightOffset, lockAxis }
    pinchStart: null, // { dist, midX, spacing, rightOffset }
    // Crosshair hover state
    mouseX: -1,
    mouseY: -1,
    hoverIdx: -1,
  };

  // Live quotes cache shared with the Search Bento widget
  const liveQuotes = new Map();

  let reqSeq = 0;
  let activeWs = null;
  let pollTimer = null;
  let lastWsTickAt = 0;
  let rafPending = false;

  const canvas = document.getElementById("chart-canvas");
  if (!canvas) return;
  const ctx = canvas.getContext("2d");

  const priceEl = document.getElementById("hud-price");
  const chgEl = document.getElementById("hud-chg");
  const venueEl = document.getElementById("hud-venue");
  const ohlcEl = document.getElementById("ohlc-line");

  function fmt(v, symOverride) {
    if (!Number.isFinite(v)) return "—";
    const cfg = SYMBOLS[symOverride || state.symbol] || SYMBOLS["BTC/USDT"];
    return v.toLocaleString("en-US", {
      minimumFractionDigits: cfg.dec,
      maximumFractionDigits: cfg.dec,
    });
  }

  function fmtVol(v) {
    if (!Number.isFinite(v)) return "—";
    if (v >= 1e6) return (v / 1e6).toFixed(2) + "M";
    if (v >= 1e3) return (v / 1e3).toFixed(2) + "K";
    return v >= 10 ? v.toFixed(1) : v.toFixed(2);
  }

  function fmtTimeAxis(tsMs, tf) {
    if (!Number.isFinite(tsMs) || tsMs <= 0) return "";
    const d = new Date(tsMs);
    const hh = String(d.getHours()).padStart(2, "0");
    const mm = String(d.getMinutes()).padStart(2, "0");
    if (tf === "1H" || tf === "4H") {
      const mo = String(d.getMonth() + 1).padStart(2, "0");
      const da = String(d.getDate()).padStart(2, "0");
      return `${mo}/${da} ${hh}:${mm}`;
    }
    return `${hh}:${mm}`;
  }

  function computeDefaultSpacing(cw) {
    return Math.max(6, Math.min(14, (cw - 36) / 82));
  }

  function clampSpacing(sp) {
    return Math.max(MIN_BAR_SPACING, Math.min(MAX_BAR_SPACING, sp));
  }

  function clampRightOffset(offset, cw, n, spacing) {
    if (!n) return DEFAULT_RIGHT_OFFSET;
    const lastIdx = n - 1;
    const maxOffset = Math.max(8, (cw - 64) / spacing);
    const minOffset = Math.min(0, -(lastIdx - Math.max(4, 64 / spacing)));
    return Math.max(minOffset, Math.min(maxOffset, offset));
  }

  // Exact non-inverted coordinate transform:
  // rightAnchorX = cw - state.rightOffsetBars * state.barSpacing
  // barToX(i) = rightAnchorX - (lastIdx - i) * state.barSpacing
  function getRightAnchorX(cw) {
    return cw - state.rightOffsetBars * state.barSpacing;
  }

  function barToX(i, lastIdx, rightAnchorX) {
    return rightAnchorX - (lastIdx - i) * state.barSpacing;
  }

  function xToBarIdx(mx, lastIdx, rightAnchorX) {
    return Math.round(lastIdx - (rightAnchorX - mx) / state.barSpacing);
  }

  function scheduleDraw() {
    if (rafPending) return;
    rafPending = true;
    requestAnimationFrame(() => {
      rafPending = false;
      draw();
    });
  }

  function ema(bars, len) {
    if (!bars.length) return [];
    const k = 2 / (len + 1);
    let prev = bars[0].c;
    return bars.map((b, i) => (prev = i === 0 ? b.c : b.c * k + prev * (1 - k)));
  }

  function computeAtr(bars, len = 14) {
    if (!bars.length) return [];
    const out = new Array(bars.length);
    let atr = Math.max(1e-8, bars[0].hi - bars[0].lo);
    out[0] = atr;
    const alpha = 1 / len;
    for (let i = 1; i < bars.length; i++) {
      const prevC = bars[i - 1].c;
      const tr = Math.max(
        bars[i].hi - bars[i].lo,
        Math.abs(bars[i].hi - prevC),
        Math.abs(bars[i].lo - prevC)
      );
      atr = atr * (1 - alpha) + tr * alpha;
      out[i] = atr;
    }
    return out;
  }

  function setVenueBadge(label, isLoading = false) {
    state.venueLabel = label;
    if (!venueEl) return;
    venueEl.textContent = `● ${label}`;
    venueEl.classList.toggle("is-loading", !!isLoading);
  }

  function updateHud(barOverride) {
    const last = state.bars[state.bars.length - 1];
    const b = barOverride || (state.hoverIdx >= 0 && state.bars[state.hoverIdx]) || last;

    if (priceEl) {
      priceEl.textContent = last ? fmt(last.c) : "—";
    }
    if (chgEl) {
      if (Number.isFinite(state.chgPct)) {
        const up = state.chgPct >= 0;
        chgEl.textContent = `${up ? "+" : ""}${state.chgPct.toFixed(2)}%`;
        chgEl.className = `hud-chg ${up ? "up" : "down"}`;
      } else {
        chgEl.textContent = "LIVE";
        chgEl.className = "hud-chg up";
      }
    }
    if (ohlcEl) {
      if (b) {
        ohlcEl.innerHTML =
          `<span>O <strong>${fmt(b.o)}</strong></span>` +
          `<span>H <strong>${fmt(b.hi)}</strong></span>` +
          `<span>L <strong>${fmt(b.lo)}</strong></span>` +
          `<span>C <strong>${fmt(b.c)}</strong></span>` +
          `<span>V <strong>${fmtVol(b.v)}</strong></span>`;
      } else {
        ohlcEl.innerHTML =
          `<span>O <strong>—</strong></span>` +
          `<span>H <strong>—</strong></span>` +
          `<span>L <strong>—</strong></span>` +
          `<span>C <strong>—</strong></span>` +
          `<span>V <strong>—</strong></span>`;
      }
    }
  }

  // ---------------------------------------------------------------------------
  // Live Multi-Venue REST Fetchers (100% Real Market Data, Zero Synthesis)
  // ---------------------------------------------------------------------------

  async function fetchJson(url, init, timeoutMs = 6500) {
    const ctrl = new AbortController();
    const timer = setTimeout(() => ctrl.abort(), timeoutMs);
    try {
      const res = await fetch(url, { ...init, signal: ctrl.signal });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      return await res.json();
    } finally {
      clearTimeout(timer);
    }
  }

  async function fetchBinanceBars(binanceSym, tfCfg) {
    const klineUrl = `https://data-api.binance.vision/api/v3/klines?symbol=${encodeURIComponent(binanceSym)}&interval=${tfCfg.binance}&limit=160`;
    const t24Url = `https://data-api.binance.vision/api/v3/ticker/24hr?symbol=${encodeURIComponent(binanceSym)}`;
    const [rows, t24] = await Promise.all([
      fetchJson(klineUrl),
      fetchJson(t24Url).catch(() => null),
    ]);
    if (!Array.isArray(rows) || !rows.length) {
      throw new Error("Empty Binance klines");
    }
    const bars = rows
      .map((r) => ({
        t: Number(r[0]),
        o: parseFloat(r[1]),
        hi: parseFloat(r[2]),
        lo: parseFloat(r[3]),
        c: parseFloat(r[4]),
        v: parseFloat(r[5]) || 0,
      }))
      .filter((b) => Number.isFinite(b.c) && Number.isFinite(b.o));
    if (!bars.length) throw new Error("No valid Binance bars");

    const lastC = bars[bars.length - 1].c;
    let chgPct = t24 ? parseFloat(t24.priceChangePercent) : NaN;
    let prevDayPx = t24 ? parseFloat(t24.prevClosePrice || t24.openPrice) : NaN;
    if (!Number.isFinite(chgPct)) {
      const ref = bars[0].o;
      chgPct = ref > 0 ? ((lastC - ref) / ref) * 100 : 0;
    }
    if (!Number.isFinite(prevDayPx) || prevDayPx <= 0) {
      prevDayPx = lastC / (1 + chgPct / 100);
    }
    return {
      bars,
      chgPct,
      prevDayPx,
      venue: "BINANCE LIVE",
      streamMode: "binance",
      streamTarget: binanceSym,
    };
  }

  async function fetchCoinbaseBars(cbBase, tfCfg) {
    const product = `${cbBase}-USD`;
    const gran = tfCfg.cbGran;
    const [rows, stats] = await Promise.all([
      fetchJson(`https://api.exchange.coinbase.com/products/${encodeURIComponent(product)}/candles?granularity=${gran}`),
      fetchJson(`https://api.exchange.coinbase.com/products/${encodeURIComponent(product)}/stats`).catch(() => null),
    ]);
    if (!Array.isArray(rows) || !rows.length) {
      throw new Error("Empty Coinbase candles");
    }
    const sorted = rows.slice().sort((a, b) => Number(a[0]) - Number(b[0])).slice(-160);
    const bars = sorted
      .map((r) => ({
        t: Number(r[0]) * 1000,
        lo: parseFloat(r[1]),
        hi: parseFloat(r[2]),
        o: parseFloat(r[3]),
        c: parseFloat(r[4]),
        v: parseFloat(r[5]) || 0,
      }))
      .filter((b) => Number.isFinite(b.c) && Number.isFinite(b.o));
    if (!bars.length) throw new Error("No valid Coinbase bars");

    const lastC = bars[bars.length - 1].c;
    const open24 = stats ? parseFloat(stats.open) : NaN;
    const prevDayPx = Number.isFinite(open24) && open24 > 0 ? open24 : bars[0].o;
    const chgPct = prevDayPx > 0 ? ((lastC - prevDayPx) / prevDayPx) * 100 : 0;
    return {
      bars,
      chgPct,
      prevDayPx,
      venue: "COINBASE LIVE",
      streamMode: "hyperliquid",
      streamTarget: cbBase,
    };
  }

  async function fetchHyperliquidBars(hlCoin, hlDex, tfCfg) {
    const now = Date.now();
    const lookbackMs = tfCfg.ms * 220;
    const candleReq = fetchJson("https://api.hyperliquid.xyz/info", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        type: "candleSnapshot",
        req: {
          coin: hlCoin,
          interval: tfCfg.hl,
          startTime: now - lookbackMs,
          endTime: now + 60_000,
        },
      }),
    });
    const metaBody = hlDex
      ? { type: "metaAndAssetCtxs", dex: hlDex }
      : { type: "metaAndAssetCtxs" };
    const metaReq = fetchJson("https://api.hyperliquid.xyz/info", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(metaBody),
    }).catch(() => null);

    const [rows, metaArr] = await Promise.all([candleReq, metaReq]);
    if (!Array.isArray(rows) || !rows.length) {
      throw new Error(`Empty Hyperliquid candleSnapshot for ${hlCoin}`);
    }
    const bars = rows
      .map((r) => ({
        t: Number(r.t),
        o: parseFloat(r.o),
        hi: parseFloat(r.h),
        lo: parseFloat(r.l),
        c: parseFloat(r.c),
        v: parseFloat(r.v) || 0,
      }))
      .filter((b) => Number.isFinite(b.c) && Number.isFinite(b.o))
      .sort((a, b) => a.t - b.t)
      .slice(-160);
    if (!bars.length) throw new Error(`No valid Hyperliquid bars for ${hlCoin}`);

    const lastC = bars[bars.length - 1].c;
    let prevDayPx = NaN;
    let chgPct = NaN;
    if (Array.isArray(metaArr) && metaArr.length >= 2 && metaArr[0] && Array.isArray(metaArr[0].universe)) {
      const univ = metaArr[0].universe;
      const ctxs = metaArr[1] || [];
      const idx = univ.findIndex((u) => u && u.name === hlCoin);
      if (idx >= 0 && ctxs[idx]) {
        const markPx = parseFloat(ctxs[idx].markPx);
        const prev = parseFloat(ctxs[idx].prevDayPx);
        if (Number.isFinite(prev) && prev > 0) {
          prevDayPx = prev;
          const refPx = Number.isFinite(markPx) && markPx > 0 ? markPx : lastC;
          chgPct = ((refPx - prev) / prev) * 100;
        }
      }
    }
    if (!Number.isFinite(chgPct)) {
      prevDayPx = bars[0].o;
      chgPct = prevDayPx > 0 ? ((lastC - prevDayPx) / prevDayPx) * 100 : 0;
    }

    return {
      bars,
      chgPct,
      prevDayPx,
      venue: "HYPERLIQUID L1 LIVE",
      streamMode: "hyperliquid",
      streamTarget: hlCoin,
    };
  }

  async function fetchKrakenBars(pair, tfCfg) {
    const ohlcUrl = `https://api.kraken.com/0/public/OHLC?pair=${encodeURIComponent(pair)}&interval=${tfCfg.kraken}`;
    const tickerUrl = `https://api.kraken.com/0/public/Ticker?pair=${encodeURIComponent(pair)}`;
    const [ohlcRes, tickerRes] = await Promise.all([
      fetchJson(ohlcUrl),
      fetchJson(tickerUrl).catch(() => null),
    ]);
    const resObj = ohlcRes && ohlcRes.result;
    if (!resObj) throw new Error("Missing Kraken result");
    const arrKey = resObj.ZEURZUSD
      ? "ZEURZUSD"
      : Object.keys(resObj).find((k) => k !== "last" && Array.isArray(resObj[k]));
    if (!arrKey || !Array.isArray(resObj[arrKey]) || !resObj[arrKey].length) {
      throw new Error("Empty Kraken OHLC rows");
    }
    const bars = resObj[arrKey]
      .slice(-160)
      .map((r) => ({
        t: Number(r[0]) * 1000,
        o: parseFloat(r[1]),
        hi: parseFloat(r[2]),
        lo: parseFloat(r[3]),
        c: parseFloat(r[4]),
        v: parseFloat(r[6]) || 0,
      }))
      .filter((b) => Number.isFinite(b.c) && Number.isFinite(b.o));
    if (!bars.length) throw new Error("No valid Kraken bars");

    const lastC = bars[bars.length - 1].c;
    let prevDayPx = NaN;
    let chgPct = NaN;
    if (tickerRes && tickerRes.result) {
      const tkKey = Object.keys(tickerRes.result)[0];
      const tk = tkKey ? tickerRes.result[tkKey] : null;
      if (tk) {
        const openPx = parseFloat(tk.o);
        const curPx = Array.isArray(tk.c) ? parseFloat(tk.c[0]) : lastC;
        if (Number.isFinite(openPx) && openPx > 0) {
          prevDayPx = openPx;
          chgPct = (((Number.isFinite(curPx) ? curPx : lastC) - openPx) / openPx) * 100;
        }
      }
    }
    if (!Number.isFinite(chgPct)) {
      prevDayPx = bars[0].o;
      chgPct = prevDayPx > 0 ? ((lastC - prevDayPx) / prevDayPx) * 100 : 0;
    }

    return {
      bars,
      chgPct,
      prevDayPx,
      venue: "KRAKEN FX LIVE",
      streamMode: "kraken",
      streamTarget: pair,
    };
  }

  async function fetchMarketSnapshot(sym, tf) {
    const cfg = SYMBOLS[sym] || SYMBOLS["BTC/USDT"];
    const tfCfg = TF_MAP[tf] || TF_MAP["15m"];

    if (cfg.kind === "crypto") {
      try {
        return await fetchBinanceBars(cfg.binanceSym, tfCfg);
      } catch (_) {
        try {
          return await fetchHyperliquidBars(cfg.hlCoin, null, tfCfg);
        } catch (__) {
          return await fetchCoinbaseBars(cfg.cbBase, tfCfg);
        }
      }
    }

    if (cfg.kind === "hl_xyz") {
      return await fetchHyperliquidBars(cfg.hlCoin, "xyz", tfCfg);
    }

    if (cfg.kind === "gold") {
      try {
        return await fetchHyperliquidBars(cfg.hlCoin, "xyz", tfCfg);
      } catch (_) {
        return await fetchBinanceBars(cfg.binanceSym, tfCfg);
      }
    }

    if (cfg.kind === "forex") {
      try {
        return await fetchKrakenBars(cfg.krakenPair, tfCfg);
      } catch (_) {
        return await fetchHyperliquidBars(cfg.hlCoin, "xyz", tfCfg);
      }
    }

    return await fetchBinanceBars("BTCUSDT", tfCfg);
  }

  // ---------------------------------------------------------------------------
  // Live WebSocket Streaming + 4s/5s Real REST Fallback Polling
  // ---------------------------------------------------------------------------

  function stopLiveStream() {
    if (activeWs) {
      try {
        activeWs.onopen = null;
        activeWs.onmessage = null;
        activeWs.onerror = null;
        activeWs.onclose = null;
        activeWs.close();
      } catch (_) {}
      activeWs = null;
    }
    if (pollTimer) {
      clearInterval(pollTimer);
      pollTimer = null;
    }
  }

  function applyLiveTick(price, volDelta = 0, tickTs = Date.now()) {
    if (!Number.isFinite(price) || price <= 0 || !state.bars.length) return;
    const tfCfg = TF_MAP[state.tf] || TF_MAP["15m"];
    const bucketTs = Math.floor(tickTs / tfCfg.ms) * tfCfg.ms;
    const last = state.bars[state.bars.length - 1];

    if (last.t && bucketTs > last.t) {
      state.bars.push({
        t: bucketTs,
        o: price,
        hi: price,
        lo: price,
        c: price,
        v: Math.max(0, volDelta),
      });
      if (state.bars.length > 240) state.bars.shift();
    } else {
      last.c = price;
      if (price > last.hi) last.hi = price;
      if (price < last.lo) last.lo = price;
      if (volDelta > 0) last.v += volDelta;
    }

    if (Number.isFinite(state.prevDayPx) && state.prevDayPx > 0) {
      state.chgPct = ((price - state.prevDayPx) / state.prevDayPx) * 100;
    }

    liveQuotes.set(state.symbol, { price, chgPct: state.chgPct });
    renderSearch(searchInput ? searchInput.value : "");

    if (state.hoverIdx < 0) updateHud();
    else updateHud(state.bars[state.hoverIdx]);
    scheduleDraw();
  }

  function openHyperliquidWs(hlCoin, seq) {
    if (seq !== reqSeq) return;
    try {
      const ws = new WebSocket("wss://api.hyperliquid.xyz/ws");
      activeWs = ws;
      ws.onopen = () => {
        if (seq !== reqSeq) return;
        try {
          ws.send(JSON.stringify({ method: "subscribe", subscription: { type: "trades", coin: hlCoin } }));
          ws.send(JSON.stringify({ method: "subscribe", subscription: { type: "l2Book", coin: hlCoin } }));
        } catch (_) {}
      };
      ws.onmessage = (ev) => {
        if (seq !== reqSeq) return;
        try {
          const msg = JSON.parse(ev.data);
          if (msg.channel === "trades" && Array.isArray(msg.data) && msg.data.length) {
            const tr = msg.data[msg.data.length - 1];
            const px = parseFloat(tr.px);
            const sz = parseFloat(tr.sz) || 0;
            if (Number.isFinite(px) && px > 0) {
              lastWsTickAt = Date.now();
              applyLiveTick(px, sz, Number(tr.time) || Date.now());
            }
          } else if (msg.channel === "l2Book" && msg.data && Array.isArray(msg.data.levels)) {
            const bids = msg.data.levels[0] || [];
            const asks = msg.data.levels[1] || [];
            if (bids.length && asks.length) {
              const mid = (parseFloat(bids[0].px) + parseFloat(asks[0].px)) / 2;
              if (Number.isFinite(mid) && mid > 0) {
                lastWsTickAt = Date.now();
                applyLiveTick(mid, 0, Number(msg.data.time) || Date.now());
              }
            }
          }
        } catch (_) {}
      };
    } catch (_) {}
  }

  async function pollHyperliquidL2(hlCoin, seq) {
    if (seq !== reqSeq) return;
    try {
      const book = await fetchJson("https://api.hyperliquid.xyz/info", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ type: "l2Book", coin: hlCoin }),
      }, 4000);
      if (seq !== reqSeq || !book || !Array.isArray(book.levels)) return;
      const bids = book.levels[0] || [];
      const asks = book.levels[1] || [];
      if (bids.length && asks.length) {
        const mid = (parseFloat(bids[0].px) + parseFloat(asks[0].px)) / 2;
        if (Number.isFinite(mid) && mid > 0) {
          applyLiveTick(mid, 0, Date.now());
        }
      }
    } catch (_) {}
  }

  function startLiveStream(snapshot, cfg, seq) {
    stopLiveStream();
    lastWsTickAt = 0;

    if (snapshot.streamMode === "binance") {
      const bSym = snapshot.streamTarget;
      let fellBackToHl = false;
      try {
        const ws = new WebSocket(`wss://data-stream.binance.vision/ws/${bSym.toLowerCase()}@trade`);
        activeWs = ws;
        ws.onmessage = (ev) => {
          if (seq !== reqSeq) return;
          try {
            const d = JSON.parse(ev.data);
            const px = parseFloat(d.p);
            const qty = parseFloat(d.q) || 0;
            if (Number.isFinite(px) && px > 0) {
              lastWsTickAt = Date.now();
              applyLiveTick(px, qty, Number(d.T) || Date.now());
            }
          } catch (_) {}
        };
        ws.onerror = () => {
          if (seq !== reqSeq || fellBackToHl || !cfg.hlCoin) return;
          fellBackToHl = true;
          openHyperliquidWs(cfg.hlCoin, seq);
        };
      } catch (_) {
        if (cfg.hlCoin) openHyperliquidWs(cfg.hlCoin, seq);
      }

      // 4-second real REST quote poll fallback if WebSocket is blocked by firewall
      pollTimer = setInterval(async () => {
        if (seq !== reqSeq) return;
        if (Date.now() - lastWsTickAt < 3800) return;
        try {
          const tk = await fetchJson(
            `https://data-api.binance.vision/api/v3/ticker/price?symbol=${encodeURIComponent(bSym)}`,
            undefined,
            3800
          );
          if (seq !== reqSeq) return;
          const px = tk ? parseFloat(tk.price) : NaN;
          if (Number.isFinite(px) && px > 0) {
            applyLiveTick(px, 0, Date.now());
            return;
          }
        } catch (_) {
          if (cfg.hlCoin) await pollHyperliquidL2(cfg.hlCoin, seq);
        }
      }, 4000);
      return;
    }

    if (snapshot.streamMode === "hyperliquid") {
      const hlCoin = snapshot.streamTarget;
      openHyperliquidWs(hlCoin, seq);
      // 4-second real REST l2Book poll fallback if WS is blocked or quiet
      pollTimer = setInterval(() => {
        if (seq !== reqSeq) return;
        if (Date.now() - lastWsTickAt < 3800) return;
        pollHyperliquidL2(hlCoin, seq);
      }, 4000);
      return;
    }

    if (snapshot.streamMode === "kraken") {
      const pair = snapshot.streamTarget;
      try {
        const ws = new WebSocket("wss://ws.kraken.com/v2");
        activeWs = ws;
        ws.onopen = () => {
          if (seq !== reqSeq) return;
          try {
            ws.send(JSON.stringify({
              method: "subscribe",
              params: { channel: "ticker", symbol: ["EUR/USD"] },
            }));
          } catch (_) {}
        };
        ws.onmessage = (ev) => {
          if (seq !== reqSeq) return;
          try {
            const msg = JSON.parse(ev.data);
            if (msg.channel === "ticker" && Array.isArray(msg.data) && msg.data[0]) {
              const px = parseFloat(msg.data[0].last);
              if (Number.isFinite(px) && px > 0) {
                lastWsTickAt = Date.now();
                applyLiveTick(px, 0, Date.now());
              }
            }
          } catch (_) {}
        };
      } catch (_) {}

      // 5-second Kraken Ticker?pair=EURUSD REST poll fallback
      pollTimer = setInterval(async () => {
        if (seq !== reqSeq) return;
        if (Date.now() - lastWsTickAt < 4600) return;
        try {
          const tkRes = await fetchJson(
            `https://api.kraken.com/0/public/Ticker?pair=${encodeURIComponent(pair)}`,
            undefined,
            4500
          );
          if (seq !== reqSeq || !tkRes || !tkRes.result) return;
          const k = Object.keys(tkRes.result)[0];
          const tk = k ? tkRes.result[k] : null;
          const px = tk && Array.isArray(tk.c) ? parseFloat(tk.c[0]) : NaN;
          if (Number.isFinite(px) && px > 0) {
            applyLiveTick(px, 0, Date.now());
          }
        } catch (_) {}
      }, 5000);
    }
  }

  // ---------------------------------------------------------------------------
  // Chart Rendering (Real VPVR, Swing High/Low Fibs, Liquidity Zone & 2.5R ATR)
  // ---------------------------------------------------------------------------

  function draw() {
    const dpr = window.devicePixelRatio || 1;
    const w = canvas.clientWidth;
    const h = canvas.clientHeight;
    if (!w || !h) return;
    canvas.width = Math.round(w * dpr);
    canvas.height = Math.round(h * dpr);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    const cw = Math.max(120, w - PAD_R);
    const ch = Math.max(120, h - PAD_T - PAD_B);

    if (!state.barSpacingReady) {
      state.barSpacing = computeDefaultSpacing(cw);
      state.barSpacingReady = true;
    }

    ctx.fillStyle = "#0c0f14";
    ctx.fillRect(0, 0, w, h);

    const bars = state.bars;
    const n = bars.length;

    if (!n) {
      ctx.font = '12px "JetBrains Mono", monospace';
      ctx.fillStyle = "#8b95a7";
      ctx.textAlign = "center";
      ctx.fillText(
        state.errorMsg || `Connecting live ${state.symbol} (${state.tf}) feed…`,
        cw / 2,
        PAD_T + ch / 2
      );
      ctx.textAlign = "start";
      return;
    }

    state.rightOffsetBars = clampRightOffset(state.rightOffsetBars, cw, n, state.barSpacing);
    const lastIdx = n - 1;
    const rightAnchorX = getRightAnchorX(cw);

    // Determine visible bar indices
    let visStart = n - 1;
    let visEnd = 0;
    for (let i = 0; i < n; i++) {
      const x = barToX(i, lastIdx, rightAnchorX);
      if (x >= -state.barSpacing && x <= cw + state.barSpacing) {
        if (i < visStart) visStart = i;
        if (i > visEnd) visEnd = i;
      }
    }
    if (visStart > visEnd) {
      visStart = Math.max(0, n - 40);
      visEnd = n - 1;
    }

    const ema14 = ema(bars, 14);
    const ema34 = ema(bars, 34);
    const atr14 = computeAtr(bars, 14);

    let rawMinP = Infinity;
    let rawMaxP = -Infinity;
    let maxV = 1e-9;
    let swingLo = Infinity;
    let swingLoIdx = visStart;
    let swingHi = -Infinity;
    let swingHiIdx = visStart;

    for (let i = visStart; i <= visEnd; i++) {
      const b = bars[i];
      if (b.lo < rawMinP) rawMinP = b.lo;
      if (b.hi > rawMaxP) rawMaxP = b.hi;
      if (b.lo < swingLo) {
        swingLo = b.lo;
        swingLoIdx = i;
      }
      if (b.hi > swingHi) {
        swingHi = b.hi;
        swingHiIdx = i;
      }
      if (b.v > maxV) maxV = b.v;
      if (state.layers.ema) {
        if (ema14[i] < rawMinP) rawMinP = ema14[i];
        if (ema14[i] > rawMaxP) rawMaxP = ema14[i];
        if (ema34[i] < rawMinP) rawMinP = ema34[i];
        if (ema34[i] > rawMaxP) rawMaxP = ema34[i];
      }
    }

    // Real 2.5R ATR-calibrated Long/Short scenario from actual bars
    const lastBar = bars[lastIdx];
    const curAtr = Math.max(
      atr14[lastIdx] || (rawMaxP - rawMinP) * 0.06,
      lastBar.c * 0.0005
    );
    const isLongPlan = ema14[lastIdx] >= ema34[lastIdx];
    const rrEntry = lastBar.c;
    const rrRisk = curAtr * 1.15;
    const rrSl = isLongPlan ? rrEntry - rrRisk : rrEntry + rrRisk;
    const rrTp = isLongPlan ? rrEntry + rrRisk * 2.5 : rrEntry - rrRisk * 2.5;

    if (state.layers.rr && visEnd >= lastIdx - 12) {
      const visSpan = Math.max(1e-8, rawMaxP - rawMinP);
      rawMinP = Math.min(rawMinP, Math.max(rawMinP - visSpan * 0.45, Math.min(rrSl, rrTp)));
      rawMaxP = Math.max(rawMaxP, Math.min(rawMaxP + visSpan * 0.45, Math.max(rrSl, rrTp)));
    }

    const baseSpan = Math.max(1e-8, rawMaxP - rawMinP);
    const minP = rawMinP - baseSpan * 0.12;
    const maxP = rawMaxP + baseSpan * 0.12;
    const priceRange = Math.max(1e-8, maxP - minP);

    const toY = (v) => PAD_T + ((maxP - v) / priceRange) * ch;

    // Horizontal grid + right price scale
    ctx.strokeStyle = "rgba(255,255,255,0.045)";
    ctx.lineWidth = 1;
    ctx.font = '11px "JetBrains Mono", monospace';
    ctx.fillStyle = "#647085";
    for (let g = 0; g <= 5; g++) {
      const y = PAD_T + (ch / 5) * g;
      const val = maxP - (priceRange / 5) * g;
      ctx.beginPath();
      ctx.moveTo(0, y);
      ctx.lineTo(cw, y);
      ctx.stroke();
      ctx.fillText(fmt(val), cw + 7, y + 4);
    }

    // Bottom time axis labels from real bar timestamps
    ctx.fillStyle = "#5b6578";
    ctx.font = '10px "JetBrains Mono", monospace';
    const labelPixelStride = 118;
    const barStride = Math.max(1, Math.round(labelPixelStride / state.barSpacing));
    for (let i = visStart; i <= visEnd; i++) {
      if ((lastIdx - i) % barStride !== 0) continue;
      const x = barToX(i, lastIdx, rightAnchorX);
      if (x < 34 || x > cw - 36) continue;
      const lbl = fmtTimeAxis(bars[i].t, state.tf);
      if (lbl) {
        ctx.textAlign = "center";
        ctx.fillText(lbl, x, PAD_T + ch + 17);
      }
    }
    ctx.textAlign = "start";

    // Clip plot area so panned candles/overlays never bleed onto right price axis
    ctx.save();
    ctx.beginPath();
    ctx.rect(0, 0, cw, PAD_T + ch);
    ctx.clip();

    // 1. Real Volume histogram
    const vhMax = ch * 0.16;
    const volBarW = Math.max(1.5, state.barSpacing * 0.62);
    for (let i = visStart; i <= visEnd; i++) {
      const b = bars[i];
      const x = barToX(i, lastIdx, rightAnchorX);
      const vh = Math.max(1, (b.v / maxV) * vhMax);
      ctx.fillStyle = b.c >= b.o ? "rgba(34,197,94,0.15)" : "rgba(239,68,68,0.15)";
      ctx.fillRect(x - volBarW / 2, PAD_T + ch - vh, volBarW, vh);
    }

    // 2. Real Liquidity Zone (highest-volume swing demand/supply cluster in visible bars)
    if (state.layers.liquidity) {
      let bestDemandIdx = -1;
      let bestDemandScore = -1;
      let bestSupplyIdx = -1;
      let bestSupplyScore = -1;

      for (let i = Math.max(1, visStart); i <= Math.min(n - 2, visEnd); i++) {
        const b = bars[i];
        const isPivotLo = b.lo <= bars[i - 1].lo && b.lo <= bars[i + 1].lo;
        const isPivotHi = b.hi >= bars[i - 1].hi && b.hi >= bars[i + 1].hi;
        const wickWeight = (b.v || 1) * (1 + (b.hi - b.lo) / Math.max(1e-8, curAtr));
        if (isPivotLo && b.lo <= lastBar.c && wickWeight > bestDemandScore) {
          bestDemandScore = wickWeight;
          bestDemandIdx = i;
        }
        if (isPivotHi && b.hi >= lastBar.c && wickWeight > bestSupplyScore) {
          bestSupplyScore = wickWeight;
          bestSupplyIdx = i;
        }
      }

      const zoneHeight = Math.max(curAtr * 0.85, (swingHi - swingLo) * 0.08);
      let zLo, zHi, zLabel, zStartIdx, isDemand;
      if (bestDemandIdx >= 0 || isLongPlan) {
        isDemand = true;
        zStartIdx = bestDemandIdx >= 0 ? bestDemandIdx : swingLoIdx;
        zLo = bestDemandIdx >= 0 ? bars[bestDemandIdx].lo : swingLo;
        zHi = zLo + zoneHeight;
        zLabel = "Demand Zone";
      } else {
        isDemand = false;
        zStartIdx = bestSupplyIdx >= 0 ? bestSupplyIdx : swingHiIdx;
        zHi = bestSupplyIdx >= 0 ? bars[bestSupplyIdx].hi : swingHi;
        zLo = zHi - zoneHeight;
        zLabel = "Supply Zone";
      }

      const xZ = Math.max(8, Math.min(cw - 110, barToX(zStartIdx, lastIdx, rightAnchorX)));
      const yTop = toY(zHi);
      const yBot = toY(zLo);
      ctx.fillStyle = isDemand ? "rgba(59,130,246,0.10)" : "rgba(244,63,94,0.09)";
      ctx.fillRect(xZ, yTop, cw - 8 - xZ, Math.max(4, yBot - yTop));
      ctx.strokeStyle = isDemand ? "rgba(96,165,250,0.48)" : "rgba(251,113,133,0.45)";
      ctx.setLineDash([4, 4]);
      ctx.beginPath();
      ctx.moveTo(xZ, yTop);
      ctx.lineTo(cw - 8, yTop);
      ctx.stroke();
      ctx.setLineDash([]);
      ctx.fillStyle = isDemand ? "#93c5fd" : "#fda4af";
      ctx.font = '10px "JetBrains Mono", monospace';
      ctx.fillText(zLabel, xZ + 6, yTop - 5);
    }

    // 3. Real Swing High / Swing Low Fibonacci Retracements (0.382, 0.5, 0.618)
    if (state.layers.fib && swingHi > swingLo) {
      const anchorIdx = Math.min(swingHiIdx, swingLoIdx);
      const xFib = Math.max(10, Math.min(cw - 120, barToX(anchorIdx, lastIdx, rightAnchorX)));
      const upImpulse = swingLoIdx <= swingHiIdx;
      ctx.font = '10px "JetBrains Mono", monospace';
      for (const lv of [0.382, 0.5, 0.618]) {
        const lvPx = upImpulse
          ? swingHi - (swingHi - swingLo) * lv
          : swingLo + (swingHi - swingLo) * lv;
        const y = toY(lvPx);
        ctx.strokeStyle = lv === 0.618 ? "rgba(255,255,255,0.30)" : "rgba(255,255,255,0.14)";
        ctx.setLineDash([3, 3]);
        ctx.beginPath();
        ctx.moveTo(xFib, y);
        ctx.lineTo(cw - 10, y);
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.fillStyle = lv === 0.618 ? "#cbd5e1" : "#8b95a7";
        ctx.fillText(`${lv} · ${fmt(lvPx)}`, xFib + 4, y - 4);
      }
    }

    // 4. Real 2.5R ATR-Calibrated Long / Short Scenario Box
    if (state.layers.rr) {
      const x0 = barToX(Math.max(0, lastIdx - 9), lastIdx, rightAnchorX);
      const x1 = Math.min(cw - 6, rightAnchorX + Math.max(46, state.barSpacing * 4.5));
      if (x0 < cw - 12 && x1 > 12) {
        const bx = Math.max(6, x0);
        const bw = Math.max(44, x1 - bx);
        const yEn = toY(rrEntry);
        const yTp = toY(rrTp);
        const ySl = toY(rrSl);

        const tpTop = Math.min(yEn, yTp);
        const tpH = Math.max(2, Math.abs(yEn - yTp));
        ctx.fillStyle = "rgba(34,197,94,0.11)";
        ctx.fillRect(bx, tpTop, bw, tpH);
        ctx.strokeStyle = "rgba(34,197,94,0.52)";
        ctx.strokeRect(bx, tpTop, bw, tpH);

        const slTop = Math.min(yEn, ySl);
        const slH = Math.max(2, Math.abs(ySl - yEn));
        ctx.fillStyle = "rgba(239,68,68,0.11)";
        ctx.fillRect(bx, slTop, bw, slH);
        ctx.strokeStyle = "rgba(239,68,68,0.52)";
        ctx.strokeRect(bx, slTop, bw, slH);

        ctx.font = '10px "JetBrains Mono", monospace';
        ctx.fillStyle = "#4ade80";
        ctx.fillText(
          `${isLongPlan ? "LONG" : "SHORT"} 2.5R · ${fmt(rrTp)}`,
          bx + 5,
          isLongPlan ? tpTop + 12 : tpTop + tpH - 4
        );
        ctx.fillStyle = "#f87171";
        ctx.fillText(
          `SL · ${fmt(rrSl)}`,
          bx + 5,
          isLongPlan ? slTop + slH - 4 : slTop + 12
        );
      }
    }

    // 5. Real EMA 14 / EMA 34 Curves
    if (state.layers.ema) {
      const drawStart = Math.max(0, visStart - 1);
      const drawEnd = Math.min(lastIdx, visEnd + 1);
      const drawCurve = (vals, col) => {
        ctx.strokeStyle = col;
        ctx.lineWidth = 1.45;
        ctx.beginPath();
        for (let i = drawStart; i <= drawEnd; i++) {
          const x = barToX(i, lastIdx, rightAnchorX);
          const y = toY(vals[i]);
          if (i === drawStart) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.stroke();
      };
      drawCurve(ema14, "rgba(255,255,255,0.68)");
      drawCurve(ema34, "rgba(245,158,11,0.75)");
    }

    // 6. Real Candlesticks
    ctx.lineWidth = Math.max(1, Math.min(1.5, state.barSpacing * 0.12));
    const candleW = Math.max(1.8, state.barSpacing * 0.64);
    for (let i = visStart; i <= visEnd; i++) {
      const b = bars[i];
      const x = barToX(i, lastIdx, rightAnchorX);
      const col = b.c >= b.o ? "#22c55e" : "#ef4444";
      ctx.strokeStyle = col;
      ctx.fillStyle = col;
      ctx.beginPath();
      ctx.moveTo(x, toY(b.hi));
      ctx.lineTo(x, toY(b.lo));
      ctx.stroke();
      const y1 = toY(Math.max(b.o, b.c));
      const y2 = toY(Math.min(b.o, b.c));
      ctx.fillRect(x - candleW / 2, y1, candleW, Math.max(1.4, y2 - y1));
    }

    // 7. Real VPVR (18 price bins accumulating real b.v across visible bars, POC in amber)
    const BINS = 18;
    const binVols = new Float64Array(BINS);
    for (let i = visStart; i <= visEnd; i++) {
      const b = bars[i];
      const vol = Math.max(0, b.v || 0);
      if (vol <= 0) continue;
      const topIdx = Math.max(0, Math.min(BINS - 1, Math.floor(((maxP - b.hi) / priceRange) * BINS)));
      const botIdx = Math.max(0, Math.min(BINS - 1, Math.floor(((maxP - b.lo) / priceRange) * BINS)));
      const spanBins = Math.max(1, botIdx - topIdx + 1);
      const share = vol / spanBins;
      for (let k = topIdx; k <= botIdx; k++) {
        binVols[k] += share;
      }
    }
    let maxBinVol = 0;
    let pocBin = -1;
    for (let k = 0; k < BINS; k++) {
      if (binVols[k] > maxBinVol) {
        maxBinVol = binVols[k];
        pocBin = k;
      }
    }
    if (maxBinVol > 0) {
      const binH = ch / BINS;
      for (let k = 0; k < BINS; k++) {
        if (binVols[k] <= 0) continue;
        const py = PAD_T + binH * k;
        const bw = Math.max(3, (binVols[k] / maxBinVol) * 72);
        const isPoc = k === pocBin;
        ctx.fillStyle = isPoc ? "rgba(245,158,11,0.38)" : "rgba(20,184,151,0.17)";
        ctx.fillRect(cw - bw, py + 1, bw, Math.max(2, binH - 2));
        if (isPoc) {
          ctx.strokeStyle = "rgba(245,158,11,0.72)";
          ctx.lineWidth = 1;
          ctx.beginPath();
          ctx.moveTo(cw - bw, py + binH / 2);
          ctx.lineTo(cw, py + binH / 2);
          ctx.stroke();
        }
      }
    }

    ctx.restore();

    // Right price axis hairline
    ctx.strokeStyle = "rgba(255,255,255,0.08)";
    ctx.lineWidth = 1;
    ctx.beginPath();
    ctx.moveTo(cw, 0);
    ctx.lineTo(cw, h);
    ctx.stroke();

    // Live Last Price Line & Pill
    const lastUp = lastBar.c >= lastBar.o;
    const ly = Math.max(PAD_T, Math.min(PAD_T + ch, toY(lastBar.c)));
    ctx.strokeStyle = lastUp ? "rgba(34,197,94,0.48)" : "rgba(239,68,68,0.48)";
    ctx.setLineDash([2, 3]);
    ctx.beginPath();
    ctx.moveTo(0, ly);
    ctx.lineTo(cw, ly);
    ctx.stroke();
    ctx.setLineDash([]);

    ctx.fillStyle = lastUp ? "#22c55e" : "#ef4444";
    ctx.fillRect(cw + 2, ly - 9, PAD_R - 4, 18);
    ctx.fillStyle = lastUp ? "#04120a" : "#ffffff";
    ctx.font = '600 10px "JetBrains Mono", monospace';
    ctx.fillText(fmt(lastBar.c), cw + 6, ly + 3.5);

    // Crosshair + Hover Price & Timestamp Pills
    if (state.mouseX > 0 && state.mouseX < cw && state.mouseY > PAD_T && state.mouseY < PAD_T + ch) {
      const snapX =
        state.hoverIdx >= 0 && state.hoverIdx < n
          ? barToX(state.hoverIdx, lastIdx, rightAnchorX)
          : state.mouseX;

      ctx.strokeStyle = "rgba(255,255,255,0.22)";
      ctx.setLineDash([4, 4]);
      ctx.beginPath();
      if (snapX >= 0 && snapX <= cw) {
        ctx.moveTo(snapX, PAD_T);
        ctx.lineTo(snapX, PAD_T + ch);
      }
      ctx.moveTo(0, state.mouseY);
      ctx.lineTo(cw, state.mouseY);
      ctx.stroke();
      ctx.setLineDash([]);

      const hoverPrice = maxP - ((state.mouseY - PAD_T) / ch) * priceRange;
      ctx.fillStyle = "#272e3f";
      ctx.fillRect(cw + 2, state.mouseY - 9, PAD_R - 4, 18);
      ctx.fillStyle = "#f9fafb";
      ctx.font = '600 10px "JetBrains Mono", monospace';
      ctx.fillText(fmt(hoverPrice), cw + 6, state.mouseY + 3.5);

      if (state.hoverIdx >= 0 && state.hoverIdx < n && snapX >= 24 && snapX <= cw - 24) {
        const hoverTs = fmtTimeAxis(bars[state.hoverIdx].t, state.tf);
        if (hoverTs) {
          const tw = Math.max(48, hoverTs.length * 6.5 + 12);
          const tx = Math.max(4, Math.min(cw - tw - 4, snapX - tw / 2));
          ctx.fillStyle = "#272e3f";
          ctx.fillRect(tx, PAD_T + ch + 3, tw, 18);
          ctx.fillStyle = "#f9fafb";
          ctx.textAlign = "center";
          ctx.fillText(hoverTs, tx + tw / 2, PAD_T + ch + 15.5);
          ctx.textAlign = "start";
        }
      }
    }
  }

  // ---------------------------------------------------------------------------
  // Natural Non-Inverted Drag-Pan & Cursor-Anchored Wheel/Touch Zoom Interactions
  // ---------------------------------------------------------------------------

  function syncHoverAtCursor(cw) {
    const n = state.bars.length;
    if (!n || state.mouseX < 0 || state.mouseX >= cw) {
      state.hoverIdx = -1;
      updateHud();
      return;
    }
    const rightAnchorX = getRightAnchorX(cw);
    const idx = xToBarIdx(state.mouseX, n - 1, rightAnchorX);
    if (idx >= 0 && idx < n) {
      state.hoverIdx = idx;
      updateHud(state.bars[idx]);
    } else {
      state.hoverIdx = -1;
      updateHud();
    }
  }

  canvas.addEventListener("mousedown", (e) => {
    if (e.button !== 0) return;
    const r = canvas.getBoundingClientRect();
    const mx = e.clientX - r.left;
    const my = e.clientY - r.top;
    state.dragStart = {
      mx,
      my,
      rightOffset: state.rightOffsetBars,
    };
    canvas.classList.add("is-dragging");
  });

  window.addEventListener("mousemove", (e) => {
    const r = canvas.getBoundingClientRect();
    const cw = Math.max(120, r.width - PAD_R);
    const mx = e.clientX - r.left;
    const my = e.clientY - r.top;

    if (state.dragStart) {
      // Non-inverted 1:1 drag: dx > 0 (drag RIGHT) moves candles RIGHT
      const dx = mx - state.dragStart.mx;
      state.rightOffsetBars = clampRightOffset(
        state.dragStart.rightOffset - dx / state.barSpacing,
        cw,
        state.bars.length,
        state.barSpacing
      );
      state.mouseX = mx;
      state.mouseY = my;
      syncHoverAtCursor(cw);
      scheduleDraw();
      return;
    }

    if (e.target === canvas) {
      state.mouseX = mx;
      state.mouseY = my;
      syncHoverAtCursor(cw);
      scheduleDraw();
    }
  });

  window.addEventListener("mouseup", () => {
    if (state.dragStart) {
      state.dragStart = null;
      canvas.classList.remove("is-dragging");
    }
  });

  canvas.addEventListener("mouseleave", () => {
    if (state.dragStart) return;
    state.mouseX = -1;
    state.mouseY = -1;
    state.hoverIdx = -1;
    updateHud();
    scheduleDraw();
  });

  canvas.addEventListener(
    "wheel",
    (e) => {
      if (!state.bars.length) return;
      e.preventDefault();
      const r = canvas.getBoundingClientRect();
      const cw = Math.max(120, r.width - PAD_R);
      const mx = Math.max(0, Math.min(cw, e.clientX - r.left));
      state.mouseX = e.clientX - r.left;
      state.mouseY = e.clientY - r.top;

      const scaleMode = e.deltaMode === 1 ? 18 : e.deltaMode === 2 ? 120 : 1;
      const dx = e.deltaX * scaleMode;
      const dy = e.deltaY * scaleMode;

      // Natural horizontal trackpad swipe
      if (Math.abs(dx) > Math.abs(dy) && Math.abs(dx) > 0) {
        state.rightOffsetBars = clampRightOffset(
          state.rightOffsetBars + dx / state.barSpacing,
          cw,
          state.bars.length,
          state.barSpacing
        );
        syncHoverAtCursor(cw);
        scheduleDraw();
        return;
      }

      // Cursor-anchored vertical wheel zoom (deltaY < 0 zooms in, deltaY > 0 zooms out)
      if (dy !== 0) {
        const oldSpacing = state.barSpacing;
        const newSpacing = clampSpacing(oldSpacing * Math.exp(-dy * 0.0018));
        if (newSpacing !== oldSpacing) {
          const newOffset =
            state.rightOffsetBars + (cw - mx) * (1 / newSpacing - 1 / oldSpacing);
          state.barSpacing = newSpacing;
          state.rightOffsetBars = clampRightOffset(
            newOffset,
            cw,
            state.bars.length,
            newSpacing
          );
          syncHoverAtCursor(cw);
          scheduleDraw();
        }
      }
    },
    { passive: false }
  );

  canvas.addEventListener("dblclick", () => {
    const cw = Math.max(120, canvas.clientWidth - PAD_R);
    state.barSpacing = computeDefaultSpacing(cw);
    state.rightOffsetBars = DEFAULT_RIGHT_OFFSET;
    syncHoverAtCursor(cw);
    scheduleDraw();
  });

  // Touch drag-panning & 2-finger pinch zooming
  canvas.addEventListener(
    "touchstart",
    (e) => {
      if (!state.bars.length) return;
      const r = canvas.getBoundingClientRect();
      const cw = Math.max(120, r.width - PAD_R);
      if (e.touches.length === 2) {
        const t0 = e.touches[0];
        const t1 = e.touches[1];
        const dist = Math.max(12, Math.hypot(t1.clientX - t0.clientX, t1.clientY - t0.clientY));
        const midX = Math.max(0, Math.min(cw, (t0.clientX + t1.clientX) / 2 - r.left));
        state.pinchStart = {
          dist,
          midX,
          spacing: state.barSpacing,
          rightOffset: state.rightOffsetBars,
        };
        state.touchDrag = null;
      } else if (e.touches.length === 1) {
        const t0 = e.touches[0];
        state.touchDrag = {
          startX: t0.clientX - r.left,
          startY: t0.clientY - r.top,
          rightOffset: state.rightOffsetBars,
          lockAxis: null,
        };
        state.pinchStart = null;
      }
    },
    { passive: true }
  );

  canvas.addEventListener(
    "touchmove",
    (e) => {
      if (!state.bars.length) return;
      const r = canvas.getBoundingClientRect();
      const cw = Math.max(120, r.width - PAD_R);

      if (e.touches.length === 2 && state.pinchStart) {
        if (e.cancelable) e.preventDefault();
        const t0 = e.touches[0];
        const t1 = e.touches[1];
        const dist = Math.max(12, Math.hypot(t1.clientX - t0.clientX, t1.clientY - t0.clientY));
        const midX = Math.max(0, Math.min(cw, (t0.clientX + t1.clientX) / 2 - r.left));
        const newSpacing = clampSpacing(state.pinchStart.spacing * (dist / state.pinchStart.dist));
        const newOffset =
          state.pinchStart.rightOffset +
          (cw - midX) / newSpacing -
          (cw - state.pinchStart.midX) / state.pinchStart.spacing;
        state.barSpacing = newSpacing;
        state.rightOffsetBars = clampRightOffset(newOffset, cw, state.bars.length, newSpacing);
        scheduleDraw();
        return;
      }

      if (e.touches.length === 1 && state.touchDrag) {
        const t0 = e.touches[0];
        const mx = t0.clientX - r.left;
        const my = t0.clientY - r.top;
        const dx = mx - state.touchDrag.startX;
        const dy = my - state.touchDrag.startY;
        if (!state.touchDrag.lockAxis && (Math.abs(dx) > 5 || Math.abs(dy) > 5)) {
          state.touchDrag.lockAxis = Math.abs(dx) >= Math.abs(dy) ? "x" : "y";
        }
        if (state.touchDrag.lockAxis === "x") {
          if (e.cancelable) e.preventDefault();
          state.rightOffsetBars = clampRightOffset(
            state.touchDrag.rightOffset - dx / state.barSpacing,
            cw,
            state.bars.length,
            state.barSpacing
          );
          state.mouseX = mx;
          state.mouseY = my;
          syncHoverAtCursor(cw);
          scheduleDraw();
        }
      }
    },
    { passive: false }
  );

  const endTouch = () => {
    state.touchDrag = null;
    state.pinchStart = null;
  };
  canvas.addEventListener("touchend", endTouch);
  canvas.addEventListener("touchcancel", endTouch);

  // ---------------------------------------------------------------------------
  // Real EMA Fast/Slow Crossover Backtest Engine (Bento Tile 3)
  // ---------------------------------------------------------------------------

  const BT_PRESETS = [
    { label: "EMA 9/21", fast: 9, slow: 21 },
    { label: "EMA 14/34", fast: 14, slow: 34 },
    { label: "EMA 5/13", fast: 5, slow: 13 },
  ];
  let btPresetIdx = 0;
  const rerunBtn = document.getElementById("rerun-bt");
  const btSummary = document.getElementById("bt-summary");

  function runRealEmaBacktest(bars, fastLen, slowLen, tfMs) {
    if (!bars || bars.length < slowLen + 4) return null;
    const fast = ema(bars, fastLen);
    const slow = ema(bars, slowLen);

    let pos = 0; // +1 long, -1 short
    let entryPx = 0;
    let wins = 0;
    let trades = 0;
    let equity = 1.0;
    let peak = 1.0;
    let maxDd = 0;
    const barRets = [];
    const feeRate = 0.0002; // 2 bps per turn

    const startIdx = Math.max(2, Math.min(slowLen, Math.floor(bars.length * 0.2)));
    for (let i = startIdx; i < bars.length; i++) {
      // Zero-lookahead: signal determined strictly at close of bar (i - 1), executed at open of bar i
      const wantDir = fast[i - 1] >= slow[i - 1] ? 1 : -1;
      const fillOpen = bars[i].o;

      if (pos !== wantDir) {
        if (pos !== 0 && entryPx > 0) {
          const tradeRet = ((fillOpen - entryPx) / entryPx) * pos - feeRate * 2;
          trades++;
          if (tradeRet > 0) wins++;
        }
        pos = wantDir;
        entryPx = fillOpen;
        equity *= 1 - feeRate;
      }

      const prevRef = i === startIdx ? bars[i].o : bars[i - 1].c;
      const r = prevRef > 0 ? ((bars[i].c - prevRef) / prevRef) * pos : 0;
      barRets.push(r);
      equity *= 1 + r;
      if (equity > peak) peak = equity;
      const dd = peak > 0 ? (peak - equity) / peak : 0;
      if (dd > maxDd) maxDd = dd;
    }

    // Close mark-to-market open leg for trade tally if at least 1 position opened
    if (pos !== 0 && entryPx > 0 && trades === 0) {
      const lastC = bars[bars.length - 1].c;
      const openRet = ((lastC - entryPx) / entryPx) * pos - feeRate;
      trades = 1;
      if (openRet > 0) wins = 1;
    }

    const m = barRets.length;
    const mean = m ? barRets.reduce((a, b) => a + b, 0) / m : 0;
    let variance = 0;
    for (const r of barRets) variance += (r - mean) * (r - mean);
    const std = m > 1 ? Math.sqrt(variance / (m - 1)) : 0;
    const barsPerYear = (365 * 24 * 3600 * 1000) / Math.max(60_000, tfMs);
    const sharpe = std > 1e-12 ? (mean / std) * Math.sqrt(barsPerYear) : 0;
    const winPct = trades > 0 ? (wins / trades) * 100 : 0;

    return {
      sharpe,
      winPct,
      maxDdPct: maxDd * 100,
      trades,
    };
  }

  function updateBacktestWidget() {
    if (!btSummary) return;
    const preset = BT_PRESETS[btPresetIdx];
    const tfCfg = TF_MAP[state.tf] || TF_MAP["15m"];
    const res = runRealEmaBacktest(state.bars, preset.fast, preset.slow, tfCfg.ms);
    if (!res) {
      btSummary.textContent = `${preset.label} (${state.symbol} ${state.tf}) · Loading live bars…`;
      return;
    }
    btSummary.textContent =
      `${preset.label} (${state.symbol} ${state.tf}) · Sharpe ${res.sharpe.toFixed(2)} · ` +
      `Win ${res.winPct.toFixed(1)}% · Max DD ${res.maxDdPct.toFixed(2)}% · ${res.trades} trades`;
  }

  if (rerunBtn) {
    rerunBtn.addEventListener("click", () => {
      btPresetIdx = (btPresetIdx + 1) % BT_PRESETS.length;
      updateBacktestWidget();
    });
  }

  // ---------------------------------------------------------------------------
  // Market Loader & Controls
  // ---------------------------------------------------------------------------

  async function loadMarket(sym, tf, resetView = true) {
    const mySeq = ++reqSeq;
    stopLiveStream();

    state.symbol = sym;
    state.tf = tf;
    state.loading = true;
    state.errorMsg = "";
    state.hoverIdx = -1;

    setVenueBadge("CONNECTING…", true);
    if (resetView) {
      const cw = Math.max(120, canvas.clientWidth - PAD_R);
      state.barSpacing = computeDefaultSpacing(cw);
      state.barSpacingReady = true;
      state.rightOffsetBars = DEFAULT_RIGHT_OFFSET;
    }
    scheduleDraw();

    try {
      const snap = await fetchMarketSnapshot(sym, tf);
      if (mySeq !== reqSeq) return;

      state.bars = snap.bars;
      state.chgPct = snap.chgPct;
      state.prevDayPx = snap.prevDayPx;
      state.loading = false;
      state.errorMsg = "";

      setVenueBadge(snap.venue, false);
      const last = snap.bars[snap.bars.length - 1];
      if (last) {
        liveQuotes.set(sym, { price: last.c, chgPct: snap.chgPct });
        renderSearch(searchInput ? searchInput.value : "");
      }

      updateHud();
      updateBacktestWidget();
      draw();

      startLiveStream(snap, SYMBOLS[sym], mySeq);
    } catch (_) {
      if (mySeq !== reqSeq) return;
      state.loading = false;
      state.errorMsg = `Live feed unreachable for ${sym} (${tf}) — check network/CORS.`;
      setVenueBadge("FEED OFFLINE", true);
      updateHud();
      draw();
    }
  }

  function selectHeroSymbol(sym) {
    if (!SYMBOLS[sym]) return;
    document.querySelectorAll("[data-sym]").forEach((b) => {
      b.classList.toggle("active", b.dataset.sym === sym);
    });
    loadMarket(sym, state.tf, true);
  }

  document.querySelectorAll("[data-sym]").forEach((btn) => {
    btn.addEventListener("click", () => {
      selectHeroSymbol(btn.dataset.sym);
    });
  });

  document.querySelectorAll("[data-tf]").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll("[data-tf]").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      loadMarket(state.symbol, btn.dataset.tf, true);
    });
  });

  function syncLayers() {
    document.querySelectorAll("[data-layer]").forEach((el) => {
      el.classList.toggle("on", !!state.layers[el.dataset.layer]);
    });
    document.querySelectorAll("[data-switch]").forEach((el) => {
      el.classList.toggle("on", !!state.layers[el.dataset.switch]);
    });
    scheduleDraw();
  }

  document.querySelectorAll("[data-layer]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.layers[btn.dataset.layer] = !state.layers[btn.dataset.layer];
      syncLayers();
    });
  });

  document.querySelectorAll("[data-switch]").forEach((btn) => {
    btn.addEventListener("click", () => {
      state.layers[btn.dataset.switch] = !state.layers[btn.dataset.switch];
      syncLayers();
    });
  });

  document.querySelectorAll(".tool-btn").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll(".tool-btn").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
    });
  });

  // Micro-UI 1: AI Provider Switcher
  const PROVIDERS = {
    openai: { model: "gpt-4o", mode: "BYOK · Dual-Modal", latency: "420 ms" },
    anthropic: { model: "claude-3-7-sonnet", mode: "BYOK · Dual-Modal", latency: "480 ms" },
    gemini: { model: "gemini-2.5-flash", mode: "BYOK · Dual-Modal", latency: "310 ms" },
    ollama: { model: "qwen2.5:14b", mode: "Local · Zero Cloud", latency: "190 ms" },
    offline: { model: "deterministic-v1", mode: "Zero Cost · Built-in", latency: "1.2 ms" },
  };
  document.querySelectorAll("[data-prov]").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll("[data-prov]").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      const info = PROVIDERS[btn.dataset.prov];
      document.getElementById("prov-model").textContent = info.model;
      document.getElementById("prov-mode").textContent = info.mode;
      document.getElementById("prov-lat").textContent = info.latency;
    });
  });

  // Micro-UI 2: Live Symbol & Institutional Desk Search (Hydrated with Real Venue Quotes)
  const SEARCH_ITEMS = [
    { kind: "crypto", name: "BTC / USDT", sym: "BTC/USDT", venue: "Binance" },
    { kind: "equity", name: "NVDA", sym: "NVDA", venue: "Hyperliquid" },
    { kind: "index", name: "SP500", sym: "SP500", venue: "Hyperliquid" },
    { kind: "commodity", name: "GOLD", sym: "GOLD", venue: "Hyperliquid" },
    { kind: "crypto", name: "ETH / USDT", sym: "ETH/USDT", venue: "Binance" },
    { kind: "forex", name: "EUR / USD", sym: "EUR/USD", venue: "Kraken FX" },
    { kind: "macro", name: "Sovereign NSS & Temporal RAG", href: "app/?dock=macro", meta: "?dock=macro" },
    { kind: "fix", name: "FIX 4.4 & FIDO2 CRO Crossing", href: "app/?dock=fix", meta: "?dock=fix" },
    { kind: "sdk", name: "Quant SDK, CLI & MCP Hub", href: "docs/", meta: "/docs" },
  ];

  const searchInput = document.getElementById("demo-search");
  const searchList = document.getElementById("demo-results");

  function formatSearchMeta(it) {
    if (!it.sym) return `<span class="search-kind">${it.meta}</span>`;
    const q = liveQuotes.get(it.sym);
    if (!q || !Number.isFinite(q.price)) {
      return `<span class="search-kind">${it.venue} · LIVE</span>`;
    }
    const prefix = it.sym === "EUR/USD" || it.sym === "SP500" ? "" : "$";
    const pxStr = prefix + fmt(q.price, it.sym);
    if (Number.isFinite(q.chgPct)) {
      const up = q.chgPct >= 0;
      const cls = up ? "search-quote-up" : "search-quote-down";
      const chgStr = `${up ? "+" : ""}${q.chgPct.toFixed(2)}%`;
      return `<span class="search-kind">${pxStr} · <span class="${cls}">${chgStr}</span></span>`;
    }
    return `<span class="search-kind">${pxStr}</span>`;
  }

  function renderSearch(q = "") {
    if (!searchList) return;
    const f = q.trim().toLowerCase();
    const matched = SEARCH_ITEMS.filter(
      (it) =>
        !f ||
        it.name.toLowerCase().includes(f) ||
        it.kind.toLowerCase().includes(f) ||
        (it.venue && it.venue.toLowerCase().includes(f)) ||
        (it.meta && it.meta.toLowerCase().includes(f))
    ).slice(0, 4);

    searchList.innerHTML = matched
      .map(
        (it, idx) =>
          `<div class="search-row" data-sidx="${SEARCH_ITEMS.indexOf(it)}">` +
          `<span><span class="search-kind">${it.kind}</span> &nbsp;${it.name}</span>` +
          `${formatSearchMeta(it)}` +
          `</div>`
      )
      .join("");

    searchList.querySelectorAll(".search-row").forEach((row) => {
      row.addEventListener("click", () => {
        const item = SEARCH_ITEMS[Number(row.dataset.sidx)];
        if (!item) return;
        if (item.sym) {
          selectHeroSymbol(item.sym);
          document.querySelector(".app-stage")?.scrollIntoView({ behavior: "smooth", block: "center" });
        } else if (item.href) {
          window.location.href = item.href;
        }
      });
    });
  }

  async function hydrateSearchLiveQuotes() {
    // 1. Binance Vision 24h tickers for BTCUSDT & ETHUSDT
    fetchJson(
      'https://data-api.binance.vision/api/v3/ticker/24hr?symbols=%5B%22BTCUSDT%22,%22ETHUSDT%22%5D'
    )
      .then((arr) => {
        if (!Array.isArray(arr)) return;
        for (const t of arr) {
          const px = parseFloat(t.lastPrice);
          const chg = parseFloat(t.priceChangePercent);
          if (t.symbol === "BTCUSDT" && Number.isFinite(px)) {
            liveQuotes.set("BTC/USDT", { price: px, chgPct: chg });
          } else if (t.symbol === "ETHUSDT" && Number.isFinite(px)) {
            liveQuotes.set("ETH/USDT", { price: px, chgPct: chg });
          }
        }
        renderSearch(searchInput ? searchInput.value : "");
      })
      .catch(() => {});

    // 2. Hyperliquid HIP-3 xyz metaAndAssetCtxs for NVDA, SP500, GOLD, EUR/USD
    fetchJson("https://api.hyperliquid.xyz/info", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ type: "metaAndAssetCtxs", dex: "xyz" }),
    })
      .then((metaArr) => {
        if (!Array.isArray(metaArr) || metaArr.length < 2 || !metaArr[0]?.universe) return;
        const univ = metaArr[0].universe;
        const ctxs = metaArr[1] || [];
        const mapCoin = {
          "xyz:NVDA": "NVDA",
          "xyz:SP500": "SP500",
          "xyz:GOLD": "GOLD",
          "xyz:EUR": "EUR/USD",
        };
        univ.forEach((u, idx) => {
          const symKey = u && mapCoin[u.name];
          const c = ctxs[idx];
          if (!symKey || !c) return;
          const mark = parseFloat(c.markPx);
          const prev = parseFloat(c.prevDayPx);
          if (Number.isFinite(mark) && mark > 0) {
            const chg = Number.isFinite(prev) && prev > 0 ? ((mark - prev) / prev) * 100 : NaN;
            if (!liveQuotes.has(symKey)) {
              liveQuotes.set(symKey, { price: mark, chgPct: chg });
            }
          }
        });
        renderSearch(searchInput ? searchInput.value : "");
      })
      .catch(() => {});
  }

  if (searchInput) {
    searchInput.addEventListener("input", () => renderSearch(searchInput.value));
    renderSearch();
  }
  hydrateSearchLiveQuotes();

  // Install snippet switcher + copy
  const SNIPPETS = {
    shell: "curl" + " -fsSL https://candel.app/install.sh | sh",
    docker: "git clone https://github.com/MahanYTT/candel.git\ncd candel\ndocker compose up -d",
    source: "git clone https://github.com/MahanYTT/candel.git\ncd candel\ncargo run --release -p candel-desktop",
  };
  let activeTab = "shell";
  const codeEl = document.getElementById("install-cmd");
  document.querySelectorAll("[data-cmd]").forEach((btn) => {
    btn.addEventListener("click", () => {
      document.querySelectorAll("[data-cmd]").forEach((b) => b.classList.remove("active"));
      btn.classList.add("active");
      activeTab = btn.dataset.cmd;
      if (codeEl) codeEl.textContent = SNIPPETS[activeTab];
    });
  });

  const copyBtn = document.getElementById("copy-cmd");
  if (copyBtn) {
    copyBtn.addEventListener("click", () => {
      navigator.clipboard?.writeText(SNIPPETS[activeTab]).then(() => {
        copyBtn.textContent = "Copied";
        setTimeout(() => (copyBtn.textContent = "Copy"), 1500);
      });
    });
  }

  // Sliding hover pill on Liner-style nav island
  const navLinks = document.querySelectorAll(".hb-link");
  const pill = document.getElementById("hb-pill");
  if (pill && navLinks.length) {
    const movePill = (el) => {
      pill.style.width = `${el.offsetWidth}px`;
      pill.style.transform = `translateX(${el.offsetLeft}px)`;
    };
    navLinks.forEach((link) => {
      link.addEventListener("mouseenter", () => movePill(link));
      link.addEventListener("focus", () => movePill(link));
    });
  }

  // Light / Dark theme toggle
  const setTheme = (mode) => {
    if (mode === "dark") document.documentElement.setAttribute("data-theme", "dark");
    else document.documentElement.removeAttribute("data-theme");
    document.querySelectorAll("[data-theme-set]").forEach((b) => {
      b.setAttribute("aria-pressed", String(b.dataset.themeSet === mode));
    });
    try { localStorage.setItem("candel-theme", mode); } catch (_) {}
  };
  document.querySelectorAll("[data-theme-set]").forEach((btn) => {
    btn.addEventListener("click", () => setTheme(btn.dataset.themeSet));
  });
  try {
    const saved = localStorage.getItem("candel-theme");
    if (saved === "dark" || saved === "light") setTheme(saved);
  } catch (_) {}

  // Cursor-origin radial fill on buttons
  document.querySelectorAll(".btn, .hb-cta").forEach((b) => {
    const setXY = (e) => {
      const r = b.getBoundingClientRect();
      b.style.setProperty("--x", `${e.clientX - r.left}px`);
      b.style.setProperty("--y", `${e.clientY - r.top}px`);
    };
    b.addEventListener("mouseenter", setXY);
    b.addEventListener("mousemove", setXY);
  });

  // Smooth FAQ accordion toggle
  document.querySelectorAll(".faq-trigger").forEach((btn) => {
    btn.addEventListener("click", () => {
      const item = btn.closest(".faq-item");
      const open = item.classList.toggle("is-open");
      btn.setAttribute("aria-expanded", String(open));
    });
  });

  // Smart OS detection for native installer downloads (.exe / .dmg / .AppImage)
  (() => {
    const ua = (navigator.userAgent || "").toLowerCase();
    const plat = (navigator.platform || "").toLowerCase();
    const base = "https://github.com/MahanYTT/candel/releases/latest/download";
    let url = `${base}/Candel-Setup-windows-x86_64.exe`;
    let label = "Download for Windows";
    if (ua.includes("mac") || plat.includes("mac")) {
      url = `${base}/Candel-macos-aarch64.dmg`;
      label = "Download for macOS";
    } else if (ua.includes("linux") && !ua.includes("android")) {
      url = `${base}/Candel-linux-x86_64.AppImage`;
      label = "Download for Linux";
    }
    document.querySelectorAll("[data-smart-dl]").forEach((el) => {
      el.setAttribute("href", url);
      if (el.id === "hero-dl-btn" || el.id === "closing-dl-btn") {
        el.textContent = label;
      }
    });
  })();

  window.addEventListener("resize", () => scheduleDraw());
  loadMarket("BTC/USDT", "15m", true);
})();
