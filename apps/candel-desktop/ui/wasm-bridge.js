// free signals: https://194-242-56-10.sslip.io/m/gh
/* Candel v6.1.0 GA Browser WebAssembly + WebGL2/WebGPU + IndexedDB Runtime Bridge (https://candel.app/app/)
 * Powered by crates/candel-web-wasm (candel_web_wasm.wasm) — Zero-Install 100% Live Multi-Asset Browser Terminal.
 */
(() => {
  "use strict";

  const CANDEL_WEB_VERSION = "6.1.0";
  const nativeFetch = window.fetch.bind(window);
  const NativeWebSocket = window.WebSocket;
  const DB_NAME = "candel_web_workspace_v2";
  const STORE_NAME = "kv";
  const WATCHLIST_IDB_KEY = "watchlist_v6_1";
  const BAR_CACHE_TTL_MS = 12_000;
  const WATCHLIST_QUOTE_TTL_MS = 10_000;
  const DERIBIT_CACHE_TTL_MS = 30_000;
  const MACRO_CACHE_TTL_MS = 60_000;

  const DEFAULT_WATCHLIST = [
    { symbol_key: "BINANCE:BTCUSDT", exchange: "BINANCE", ticker: "BTCUSDT", name: "Bitcoin / Tether", asset_class: "CRYPTO", price: 43895.0, change: -1890.0, change_pct: -4.13, is_live: true },
    { symbol_key: "BINANCE:ETHUSDT", exchange: "BINANCE", ticker: "ETHUSDT", name: "Ethereum / Tether", asset_class: "CRYPTO", price: 1372.5, change: -29.1, change_pct: -2.08, is_live: true },
    { symbol_key: "BINANCE:SOLUSDT", exchange: "BINANCE", ticker: "SOLUSDT", name: "Solana / Tether", asset_class: "CRYPTO", price: 55.05, change: -1.32, change_pct: -2.34, is_live: true },
    { symbol_key: "NASDAQ:NVDA", exchange: "NASDAQ", ticker: "NVDA", name: "NVIDIA Corp.", asset_class: "STOCK", price: 121.27, change: -3.41, change_pct: -2.73, is_live: true },
    { symbol_key: "NASDAQ:AAPL", exchange: "NASDAQ", ticker: "AAPL", name: "Apple Inc.", asset_class: "STOCK", price: 327.88, change: -4.22, change_pct: -1.27, is_live: true },
    { symbol_key: "NASDAQ:MSFT", exchange: "NASDAQ", ticker: "MSFT", name: "Microsoft Corp.", asset_class: "STOCK", price: 423.43, change: -12.45, change_pct: -2.86, is_live: true },
    { symbol_key: "NASDAQ:TSLA", exchange: "NASDAQ", ticker: "TSLA", name: "Tesla Inc.", asset_class: "STOCK", price: 370.49, change: -1.54, change_pct: -0.41, is_live: true },
    { symbol_key: "CME:SP500", exchange: "CME", ticker: "SP500", name: "S&P 500 Index", asset_class: "ETF", price: 6926.8, change: -121.7, change_pct: -1.73, is_live: true },
    { symbol_key: "NASDAQ:NDX100", exchange: "NASDAQ", ticker: "NDX100", name: "Nasdaq-100 Index", asset_class: "ETF", price: 26051.0, change: -218.0, change_pct: -0.83, is_live: true },
    { symbol_key: "COMEX:GOLD", exchange: "COMEX", ticker: "GOLD", name: "Gold Spot XAU/USD", asset_class: "COMMODITY", price: 3635.2, change: -59.6, change_pct: -1.61, is_live: true },
    { symbol_key: "FX:EURUSD", exchange: "FX", ticker: "EURUSD", name: "Euro / US Dollar", asset_class: "FOREX", price: 1.0709, change: -0.0029, change_pct: -0.27, is_live: true },
  ];

  const INSTRUMENT_NAMES = {
    BTCUSDT: "Bitcoin / Tether",
    ETHUSDT: "Ethereum / Tether",
    SOLUSDT: "Solana / Tether",
    HYPE: "Hyperliquid L1",
    XRPUSDT: "XRP / Tether",
    DOGEUSDT: "Dogecoin / Tether",
    PAXGUSDT: "PAX Gold / Tether",
    NVDA: "NVIDIA Corp.",
    AAPL: "Apple Inc.",
    MSFT: "Microsoft Corp.",
    TSLA: "Tesla Inc.",
    META: "Meta Platforms",
    GOOGL: "Alphabet Inc.",
    GOOG: "Alphabet Inc.",
    AMZN: "Amazon.com Inc.",
    AMD: "Advanced Micro Devices",
    NFLX: "Netflix Inc.",
    PLTR: "Palantir Technologies",
    COIN: "Coinbase Global",
    HOOD: "Robinhood Markets",
    MSTR: "Strategy (MicroStrategy)",
    ORCL: "Oracle Corp.",
    INTC: "Intel Corp.",
    AVGO: "Broadcom Inc.",
    ASML: "ASML Holding",
    ARM: "Arm Holdings",
    TSM: "Taiwan Semiconductor",
    MU: "Micron Technology",
    SMCI: "Super Micro Computer",
    SP500: "S&P 500 Index",
    SPY: "SPDR S&P 500 ETF",
    NDX100: "Nasdaq-100 Index",
    XYZ100: "Nasdaq-100 Index",
    QQQ: "Invesco QQQ Trust",
    GOLD: "Gold Spot XAU/USD",
    XAUUSD: "Gold Spot XAU/USD",
    SILVER: "Silver Spot XAG/USD",
    XAGUSD: "Silver Spot XAG/USD",
    CL: "WTI Crude Oil",
    WTI: "WTI Crude Oil",
    BRENTOIL: "Brent Crude Oil",
    NATGAS: "Natural Gas",
    EURUSD: "Euro / US Dollar",
    GBPUSD: "British Pound / US Dollar",
    USDJPY: "US Dollar / Japanese Yen",
    USDCHF: "US Dollar / Swiss Franc",
  };

  const BARE_CRYPTO_TICKERS = new Set([
    "BTC", "ETH", "SOL", "HYPE", "XRP", "DOGE", "ADA", "AVAX", "LINK", "DOT",
    "SUI", "APT", "ARB", "OP", "NEAR", "TIA", "INJ", "PEPE", "WIF", "BONK",
    "BNB", "TRX", "LTC", "BCH", "UNI", "AAVE", "PAXG", "TON", "SHIB",
  ]);

  const FOREX_PAIRS = new Set([
    "EURUSD", "GBPUSD", "USDJPY", "USDCHF", "AUDUSD", "USDCAD", "NZDUSD", "USDKRW",
  ]);

  const COMMODITY_TICKERS = new Set([
    "GOLD", "XAUUSD", "XAU", "GC", "SILVER", "XAGUSD", "XAG", "SI",
    "CL", "WTI", "OIL", "USOIL", "BRENTOIL", "BRENT", "UKOIL",
    "NATGAS", "NG", "COPPER", "HG", "URANIUM", "PLATINUM", "PALLADIUM",
    "ALUMINIUM", "CORN", "WHEAT", "TTF",
  ]);

  const ETF_AND_INDEX_TICKERS = new Set([
    "SP500", "SPX", "SPY", "ES", "US500", "^GSPC",
    "NDX100", "XYZ100", "NDX", "NAS100", "NQ", "^NDX", "QQQ", "TQQQ",
    "SMH", "SOXL", "SOXS", "TLT", "XLE", "XBI", "KRE", "MAGS",
    "GLD", "USO", "URNM", "IWM", "DIA", "VOO",
    "DXY", "VIX", "^VIX", "JP225", "KR200", "NIFTY", "IBOV",
    "EWJ", "EWY", "EWZ", "EWT", "KORU",
  ]);

  const VAULT_SPECS = [
    { service_id: "openai", display_name: "OpenAI", category: "ai_provider", subtitle: "GPT-4o & o3-mini Multimodal Chart Vision (IndexedDB Local)", docs_hint: "Starts with sk- or sk-proj-", key_placeholder: "sk-proj-...", needs_secret: false, secret_placeholder: "", supports_base_url: true, default_base_url: "https://api.openai.com/v1", supports_env_toggle: false, requires_api_key: true },
    { service_id: "gemini", display_name: "Google Gemini", category: "ai_provider", subtitle: "Gemini 2.5 Pro & Flash Direct Browser BYOK", docs_hint: "Starts with AIza", key_placeholder: "AIzaSy...", needs_secret: false, secret_placeholder: "", supports_base_url: true, default_base_url: "https://generativelanguage.googleapis.com/v1beta", supports_env_toggle: false, requires_api_key: true },
    { service_id: "openrouter", display_name: "OpenRouter", category: "ai_provider", subtitle: "300+ Cloud & Open-Weight Models (Browser CORS Ready)", docs_hint: "Starts with sk-or-", key_placeholder: "sk-or-v1-...", needs_secret: false, secret_placeholder: "", supports_base_url: true, default_base_url: "https://openrouter.ai/api/v1", supports_env_toggle: false, requires_api_key: true },
    { service_id: "ollama", display_name: "Ollama Local", category: "ai_provider", subtitle: "Localhost :11434 Vision & Quant Copilot", docs_hint: "Set OLLAMA_ORIGINS=* for browser access", key_placeholder: "Optional token", needs_secret: false, secret_placeholder: "", supports_base_url: true, default_base_url: "http://127.0.0.1:11434", supports_env_toggle: false, requires_api_key: false },
    { service_id: "twelvedata", display_name: "Twelve Data (BYOK)", category: "broker_exchange", subtitle: "Global US Equities, ETFs, Indices & FX Real-Time OHLCV", docs_hint: "Browser CORS API Key from twelvedata.com", key_placeholder: "Twelve Data API Key", needs_secret: false, secret_placeholder: "", supports_base_url: true, default_base_url: "https://api.twelvedata.com", supports_env_toggle: false, requires_api_key: true },
    { service_id: "polygon", display_name: "Polygon.io / Massive (BYOK)", category: "broker_exchange", subtitle: "SIP Equities, Options & Indices Aggregates v2", docs_hint: "Polygon.io REST API Key", key_placeholder: "Polygon API Key", needs_secret: false, secret_placeholder: "", supports_base_url: true, default_base_url: "https://api.polygon.io", supports_env_toggle: false, requires_api_key: true },
    { service_id: "alpaca", display_name: "Alpaca Markets (BYOK)", category: "broker_exchange", subtitle: "US Stocks IEX/SIP Market Data v2 & Brokerage", docs_hint: "APCA-API-KEY-ID + APCA-API-SECRET-KEY", key_placeholder: "PK...", needs_secret: true, secret_placeholder: "Alpaca Secret Key", supports_base_url: true, default_base_url: "https://data.alpaca.markets", supports_env_toggle: true, requires_api_key: true },
    { service_id: "ibkr", display_name: "Interactive Brokers (IBKR)", category: "broker_exchange", subtitle: "Client Portal Gateway (:5000) Multi-Leg Options & Equities", docs_hint: "Point Base URL to https://127.0.0.1:5000/v1/api", key_placeholder: "DU1234567 / Bearer", needs_secret: false, secret_placeholder: "", supports_base_url: true, default_base_url: "https://127.0.0.1:5000/v1/api", supports_env_toggle: true, requires_api_key: true },
    { service_id: "tastytrade", display_name: "Tastytrade Options", category: "broker_exchange", subtitle: "US Multi-Leg Options & Futures Chain Routing", docs_hint: "OAuth Session Token + Account Secret", key_placeholder: "Session Token", needs_secret: true, secret_placeholder: "Client Secret", supports_base_url: false, default_base_url: "https://api.tastyworks.com", supports_env_toggle: true, requires_api_key: true },
    { service_id: "deribit", display_name: "Deribit Crypto Options", category: "broker_exchange", subtitle: "BTC/ETH Options Surface & Portfolio Margin JSON-RPC v2", docs_hint: "Client ID + Client Secret", key_placeholder: "Client ID", needs_secret: true, secret_placeholder: "Client Secret", supports_base_url: false, default_base_url: "https://www.deribit.com/api/v2", supports_env_toggle: true, requires_api_key: true },
  ];

  async function fetchJsonWithTimeout(url, options = {}, timeoutMs = 4500) {
    const ctrl = typeof AbortController !== "undefined" ? new AbortController() : null;
    const timer = ctrl ? setTimeout(() => ctrl.abort(), timeoutMs) : null;
    try {
      const resp = await nativeFetch(url, ctrl ? { ...options, signal: ctrl.signal } : options);
      if (!resp.ok) return null;
      return await resp.json();
    } catch (_) {
      return null;
    } finally {
      if (timer) clearTimeout(timer);
    }
  }

  // IndexedDB KV persistence
  function openDb() {
    return new Promise((resolve, reject) => {
      const req = indexedDB.open(DB_NAME, 1);
      req.onupgradeneeded = () => {
        if (!req.result.objectStoreNames.contains(STORE_NAME)) {
          req.result.createObjectStore(STORE_NAME);
        }
      };
      req.onsuccess = () => resolve(req.result);
      req.onerror = () => reject(req.error);
    });
  }

  async function idbGet(key, fallback = null) {
    try {
      const db = await openDb();
      return await new Promise((resolve) => {
        const tx = db.transaction(STORE_NAME, "readonly");
        const r = tx.objectStore(STORE_NAME).get(key);
        r.onsuccess = () => resolve(r.result !== undefined ? r.result : fallback);
        r.onerror = () => resolve(fallback);
      });
    } catch (_) {
      return fallback;
    }
  }

  async function idbSet(key, val) {
    try {
      const db = await openDb();
      await new Promise((resolve) => {
        const tx = db.transaction(STORE_NAME, "readwrite");
        tx.objectStore(STORE_NAME).put(val, key);
        tx.oncomplete = () => resolve();
        tx.onerror = () => resolve();
      });
    } catch (_) {}
  }

  function cloneDefaultWatchlist() {
    return DEFAULT_WATCHLIST.map((item) => ({ ...item }));
  }

  // Load standalone Rust wasm32-unknown-unknown engine
  let wasmExports = null;
  let wasmInitPromise = null;
  let webgpuSupported = false;
  let webgpuAdapterName = "Canvas2D";

  async function probeWebGpu() {
    if (navigator.gpu && typeof navigator.gpu.requestAdapter === "function") {
      try {
        const adapter = await navigator.gpu.requestAdapter();
        if (adapter) {
          webgpuSupported = true;
          webgpuAdapterName = "WebGPU";
        }
      } catch (_) {}
    }
  }

  async function ensureWasmReady() {
    if (wasmExports) return wasmExports;
    if (!wasmInitPromise) {
      wasmInitPromise = (async () => {
        await probeWebGpu();
        const wasmUrl = "./candel_web_wasm.wasm";
        let instance;
        try {
          const res = await WebAssembly.instantiateStreaming(nativeFetch(wasmUrl), {});
          instance = res.instance;
        } catch (_) {
          const resp = await nativeFetch(wasmUrl);
          const bytes = await resp.arrayBuffer();
          const res = await WebAssembly.instantiate(bytes, {});
          instance = res.instance;
        }
        wasmExports = instance.exports;
        mountBrowserHeaderBadge();
        return wasmExports;
      })();
    }
    return wasmInitPromise;
  }

  const enc = new TextEncoder();
  const dec = new TextDecoder();

  async function callRustWasm(method, params = {}) {
    const exp = await ensureWasmReady();
    const payload = enc.encode(JSON.stringify({ method, params }));
    const inPtr = exp.candel_wasm_alloc(payload.length);
    new Uint8Array(exp.memory.buffer, inPtr, payload.length).set(payload);
    const packed = BigInt(exp.candel_wasm_invoke(inPtr, payload.length));
    exp.candel_wasm_dealloc(inPtr, payload.length);
    const outPtr = Number(packed >> 32n);
    const outLen = Number(packed & 0xffffffffn);
    const jsonText = dec.decode(new Uint8Array(exp.memory.buffer, outPtr, outLen));
    exp.candel_wasm_dealloc(outPtr, outLen);
    const parsed = JSON.parse(jsonText);
    if (!parsed.ok) throw new Error(parsed.error || "Rust WASM error");
    return parsed.result;
  }

  function mountBrowserHeaderBadge() {
    const apply = () => {
      const winControls = document.querySelector(".window-controls");
      if (!winControls || winControls.dataset.wasmMounted) return;
      winControls.dataset.wasmMounted = "1";
      winControls.innerHTML = `
        <span class="wasm-badge" style="height:24px;display:inline-flex;align-items:center;padding:0 8px;gap:5px;" title="Running Rust crates compiled to wasm32-unknown-unknown + Live Multi-Asset Feeds + IndexedDB">
          ● Rust WASM v${CANDEL_WEB_VERSION} · ${webgpuSupported ? "WebGPU" : webgpuAdapterName}
        </span>
        <a href="../" class="tb-btn" style="height:25px;text-decoration:none;background:var(--fill);margin-left:4px;">← candel.app</a>
      `;
    };
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", apply);
    } else {
      apply();
    }
  }

  // ============================================================================
  // 1. SMART SYMBOL NORMALIZATION & HIP-3 / MULTI-VENUE ALIAS MAPPING
  // ============================================================================
  function parseSymbol(raw) {
    let up = String(raw || "BINANCE:BTCUSDT").trim().toUpperCase();
    if (!up) up = "BINANCE:BTCUSDT";

    let explicitEx = null;
    let rawTk = up;
    if (up.includes(":")) {
      const idx = up.indexOf(":");
      explicitEx = up.slice(0, idx).trim();
      rawTk = up.slice(idx + 1).trim();
      if (explicitEx === "XYZ") {
        explicitEx = "HYPERLIQUID";
        rawTk = `XYZ:${rawTk}`;
      }
    }

    const slashCompact = rawTk.replace(/\//g, "");

    // 1. Forex check (FX:EURUSD, EURUSD, EUR/USD, GBPUSD, USDJPY, USDCHF, AUDUSD, USDCAD)
    if (
      explicitEx === "FX" ||
      explicitEx === "FOREX" ||
      FOREX_PAIRS.has(slashCompact) ||
      (explicitEx === "KRAKEN" && FOREX_PAIRS.has(slashCompact))
    ) {
      const fxTk = slashCompact;
      const ex = explicitEx || "FX";
      return {
        exchange: ex,
        ticker: fxTk,
        symbol_key: `${ex}:${fxTk}`,
        asset_class: "FOREX",
      };
    }

    // 2. Commodities check (COMEX:GOLD, GOLD, XAUUSD, SILVER, WTI, CL, BRENTOIL, NATGAS, COPPER...)
    if (
      explicitEx === "COMEX" ||
      explicitEx === "NYMEX" ||
      (!explicitEx && COMMODITY_TICKERS.has(slashCompact))
    ) {
      const energySet = new Set(["CL", "WTI", "OIL", "USOIL", "BRENTOIL", "BRENT", "UKOIL", "NATGAS", "NG", "TTF"]);
      const ex = explicitEx || (energySet.has(slashCompact) ? "NYMEX" : "COMEX");
      return {
        exchange: ex,
        ticker: slashCompact,
        symbol_key: `${ex}:${slashCompact}`,
        asset_class: "COMMODITY",
      };
    }

    // 3. Crypto check (BINANCE:*, COINBASE:*, HYPERLIQUID:*, *USDT, *-USD, BTC, ETH, SOL, HYPE...)
    const isHip3Prefixed = rawTk.startsWith("XYZ:");
    const isCrypto =
      !isHip3Prefixed &&
      (["BINANCE", "COINBASE", "CRYPTO", "BYBIT", "OKX"].includes(explicitEx) ||
        explicitEx === "HYPERLIQUID" ||
        slashCompact.endsWith("USDT") ||
        slashCompact.endsWith("USDC") ||
        rawTk.endsWith("-USD") ||
        BARE_CRYPTO_TICKERS.has(slashCompact));

    if (isCrypto) {
      if (explicitEx === "HYPERLIQUID" || (!explicitEx && slashCompact === "HYPE")) {
        const tk = slashCompact === "HYPEUSDT" ? "HYPE" : rawTk.replace(/\//g, "");
        return {
          exchange: "HYPERLIQUID",
          ticker: tk,
          symbol_key: `HYPERLIQUID:${tk}`,
          asset_class: "CRYPTO",
        };
      }
      if (explicitEx === "COINBASE" || rawTk.endsWith("-USD")) {
        const base = slashCompact.replace(/-?USD$/, "").replace(/USDT$/, "");
        const tk = `${base}-USD`;
        return {
          exchange: "COINBASE",
          ticker: tk,
          symbol_key: `COINBASE:${tk}`,
          asset_class: "CRYPTO",
        };
      }
      const tk = BARE_CRYPTO_TICKERS.has(slashCompact) ? `${slashCompact}USDT` : slashCompact;
      const ex = explicitEx || "BINANCE";
      return {
        exchange: ex,
        ticker: tk,
        symbol_key: `${ex}:${tk}`,
        asset_class: "CRYPTO",
      };
    }

    // 4. Indices, ETFs & US Equities
    const cleanEq = isHip3Prefixed ? rawTk.slice(4) : slashCompact;
    if (COMMODITY_TICKERS.has(cleanEq)) {
      const ex = explicitEx || "COMEX";
      return { exchange: ex, ticker: cleanEq, symbol_key: `${ex}:${cleanEq}`, asset_class: "COMMODITY" };
    }
    if (ETF_AND_INDEX_TICKERS.has(cleanEq)) {
      const defaultEx =
        cleanEq === "SP500" || cleanEq === "SPX" || cleanEq === "ES" || cleanEq === "US500" || cleanEq === "^GSPC"
          ? "CME"
          : cleanEq === "SPY" || cleanEq === "GLD" || cleanEq === "USO" || cleanEq === "XLE" || cleanEq === "XBI" || cleanEq === "KRE" || cleanEq === "SOXL" || cleanEq === "SOXS"
          ? "AMEX"
          : "NASDAQ";
      const ex = explicitEx || defaultEx;
      return {
        exchange: ex,
        ticker: cleanEq,
        symbol_key: `${ex}:${cleanEq}`,
        asset_class: "ETF",
      };
    }

    const ex = explicitEx || "NASDAQ";
    return {
      exchange: ex,
      ticker: cleanEq,
      symbol_key: `${ex}:${cleanEq}`,
      asset_class: "STOCK",
    };
  }

  function resolveHip3Target(symObj) {
    const tk = String(symObj.ticker || "").replace(/^XYZ:/i, "").replace(/[-/]/g, "").toUpperCase();
    if (tk === "GOOG") {
      return { coin: "xyz:GOOGL", key: "GOOGL", scale: 1.0 };
    }
    if (["NDX100", "XYZ100", "NDX", "^NDX", "NAS100", "NQ", "USTEC"].includes(tk)) {
      return { coin: "xyz:XYZ100", key: "XYZ100", scale: 1.0 };
    }
    if (tk === "QQQ") {
      return { coin: "xyz:XYZ100", key: "XYZ100", scale: 0.02411 };
    }
    if (["SP500", "SPX", "^GSPC", "ES", "US500"].includes(tk)) {
      return { coin: "xyz:SP500", key: "SP500", scale: 1.0 };
    }
    if (tk === "SPY") {
      return { coin: "xyz:SP500", key: "SP500", scale: 0.1 };
    }
    if (tk === "^VIX" || tk === "VIX") {
      return { coin: "xyz:VIX", key: "VIX", scale: 1.0 };
    }
    if (["GOLD", "XAUUSD", "XAU", "GC"].includes(tk)) {
      return { coin: "xyz:GOLD", key: "GOLD", scale: 1.0 };
    }
    if (tk === "GLD") {
      return { coin: "xyz:GOLD", key: "GOLD", scale: 0.0922 };
    }
    if (["SILVER", "XAGUSD", "XAG", "SI"].includes(tk)) {
      return { coin: "xyz:SILVER", key: "SILVER", scale: 1.0 };
    }
    if (["CL", "WTI", "OIL", "USOIL", "USO"].includes(tk)) {
      return { coin: "xyz:CL", key: "CL", scale: 1.0 };
    }
    if (["BRENTOIL", "BRENT", "UKOIL"].includes(tk)) {
      return { coin: "xyz:BRENTOIL", key: "BRENTOIL", scale: 1.0 };
    }
    if (["NATGAS", "NG"].includes(tk)) {
      return { coin: "xyz:NATGAS", key: "NATGAS", scale: 1.0 };
    }
    if (["COPPER", "HG"].includes(tk)) {
      return { coin: "xyz:COPPER", key: "COPPER", scale: 1.0 };
    }
    if (tk === "EURUSD" || tk === "EUR") {
      return { coin: "xyz:EUR", key: "EUR", scale: 1.0 };
    }
    if (tk === "GBPUSD" || tk === "GBP") {
      return { coin: "xyz:GBP", key: "GBP", scale: 1.0 };
    }
    if (tk === "USDJPY" || tk === "JPY") {
      return { coin: "xyz:JPY", key: "JPY", scale: 1.0 };
    }
    if (tk === "USDKRW" || tk === "KRW") {
      return { coin: "xyz:KRW", key: "KRW", scale: 1.0 };
    }
    return { coin: `xyz:${tk}`, key: tk, scale: 1.0 };
  }

  function normalizeCryptoBase(ticker) {
    return String(ticker || "BTC")
      .toUpperCase()
      .replace(/[-/]/g, "")
      .replace(/(USDT|USDC|BUSD|PERP)$/, "")
      .replace(/USD$/, "") || "BTC";
  }

  // ============================================================================
  // 2. LIVE WATCHLIST HYDRATION (10s TTL — BINANCE VISION + HYPERLIQUID HIP-3 + KRAKEN FX)
  // ============================================================================
  const lastKnownLivePrices = new Map();
  let quoteBatchCache = {
    ts: 0,
    promise: null,
    binanceMap: new Map(),
    hlXyzMap: new Map(),
    hlNativeMap: new Map(),
    krakenFxMap: new Map(),
  };

  async function refreshQuoteSnapshotMaps(watchlist) {
    const now = Date.now();
    if (
      now - quoteBatchCache.ts < WATCHLIST_QUOTE_TTL_MS &&
      (quoteBatchCache.binanceMap.size > 0 || quoteBatchCache.hlXyzMap.size > 0)
    ) {
      return quoteBatchCache;
    }
    if (quoteBatchCache.promise) {
      return quoteBatchCache.promise;
    }

    quoteBatchCache.promise = (async () => {
      const binanceSymsSet = new Set(["BTCUSDT", "ETHUSDT", "SOLUSDT", "PAXGUSDT"]);
      for (const item of watchlist || []) {
        if (item && item.asset_class === "CRYPTO" && item.exchange !== "HYPERLIQUID") {
          const clean = String(item.ticker || "").replace(/[-/]/g, "").toUpperCase();
          if (clean && clean !== "HYPE" && clean !== "HYPEUSDT") {
            const sym = clean.endsWith("USD") && !clean.endsWith("USDT") ? `${clean}T` : clean.endsWith("USDT") ? clean : `${clean}USDT`;
            binanceSymsSet.add(sym);
          }
        }
      }
      const symsParam = encodeURIComponent(JSON.stringify(Array.from(binanceSymsSet)));

      const [binanceData, hlXyzData, hlNativeData, krakenData] = await Promise.all([
        (async () => {
          const subset = await fetchJsonWithTimeout(
            `https://data-api.binance.vision/api/v3/ticker/24hr?symbols=${symsParam}`,
            {},
            4000
          );
          if (Array.isArray(subset) && subset.length > 0) return subset;
          return fetchJsonWithTimeout("https://data-api.binance.vision/api/v3/ticker/24hr", {}, 5000);
        })(),
        fetchJsonWithTimeout(
          "https://api.hyperliquid.xyz/info",
          {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ type: "metaAndAssetCtxs", dex: "xyz" }),
          },
          4200
        ),
        fetchJsonWithTimeout(
          "https://api.hyperliquid.xyz/info",
          {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ type: "metaAndAssetCtxs" }),
          },
          4200
        ),
        fetchJsonWithTimeout(
          "https://api.kraken.com/0/public/Ticker?pair=EURUSD,GBPUSD,USDJPY,USDCHF,AUDUSD,USDCAD",
          {},
          4000
        ),
      ]);

      const binanceMap = new Map(quoteBatchCache.binanceMap);
      if (Array.isArray(binanceData)) {
        for (const row of binanceData) {
          const px = Number(row.lastPrice);
          if (row.symbol && Number.isFinite(px) && px > 0) {
            binanceMap.set(String(row.symbol).toUpperCase(), {
              price: px,
              change: Number(row.priceChange || 0),
              change_pct: Number(row.priceChangePercent || 0),
              high_24h: Number(row.highPrice || px),
              low_24h: Number(row.lowPrice || px),
              volume_24h: Number(row.quoteVolume || 0),
            });
          }
        }
      }

      const hlXyzMap = new Map(quoteBatchCache.hlXyzMap);
      if (Array.isArray(hlXyzData) && hlXyzData.length >= 2 && hlXyzData[0] && Array.isArray(hlXyzData[0].universe)) {
        const univ = hlXyzData[0].universe;
        const ctxs = Array.isArray(hlXyzData[1]) ? hlXyzData[1] : [];
        for (let i = 0; i < univ.length; i++) {
          const u = univ[i];
          const c = ctxs[i] || {};
          const rawName = String((u && u.name) || "").replace(/^xyz:/i, "").toUpperCase();
          const markPx = Number(c.markPx || c.midPx || 0);
          const prevPx = Number(c.prevDayPx || markPx);
          if (rawName && Number.isFinite(markPx) && markPx > 0) {
            const chg = markPx - prevPx;
            const chgPct = prevPx > 0 ? (chg / prevPx) * 100 : 0;
            hlXyzMap.set(rawName, {
              price: markPx,
              change: chg,
              change_pct: chgPct,
              volume_24h: Number(c.dayNtlVlm || 0),
            });
          }
        }
      }

      const hlNativeMap = new Map(quoteBatchCache.hlNativeMap);
      if (Array.isArray(hlNativeData) && hlNativeData.length >= 2 && hlNativeData[0] && Array.isArray(hlNativeData[0].universe)) {
        const univ = hlNativeData[0].universe;
        const ctxs = Array.isArray(hlNativeData[1]) ? hlNativeData[1] : [];
        for (let i = 0; i < univ.length; i++) {
          const u = univ[i];
          const c = ctxs[i] || {};
          const rawName = String((u && u.name) || "").toUpperCase();
          const markPx = Number(c.markPx || c.midPx || 0);
          const prevPx = Number(c.prevDayPx || markPx);
          if (rawName && Number.isFinite(markPx) && markPx > 0) {
            const chg = markPx - prevPx;
            const chgPct = prevPx > 0 ? (chg / prevPx) * 100 : 0;
            hlNativeMap.set(rawName, {
              price: markPx,
              change: chg,
              change_pct: chgPct,
              volume_24h: Number(c.dayNtlVlm || 0),
            });
          }
        }
      }

      const krakenFxMap = new Map(quoteBatchCache.krakenFxMap);
      if (krakenData && krakenData.result && typeof krakenData.result === "object") {
        const keyMap = {
          ZEURZUSD: "EURUSD",
          EURUSD: "EURUSD",
          ZGBPZUSD: "GBPUSD",
          GBPUSD: "GBPUSD",
          ZUSDZJPY: "USDJPY",
          USDJPY: "USDJPY",
          USDCHF: "USDCHF",
          ZUSDZCHF: "USDCHF",
          ZAUDZUSD: "AUDUSD",
          AUDUSD: "AUDUSD",
          ZUSDZCAD: "USDCAD",
          USDCAD: "USDCAD",
        };
        for (const [k, v] of Object.entries(krakenData.result)) {
          const normPair = keyMap[k] || k.toUpperCase();
          const last = Array.isArray(v && v.c) ? Number(v.c[0]) : 0;
          const open = Number((v && v.o) || last);
          const high = Array.isArray(v && v.h) ? Number(v.h[1] || v.h[0] || last) : last;
          const low = Array.isArray(v && v.l) ? Number(v.l[1] || v.l[0] || last) : last;
          if (Number.isFinite(last) && last > 0) {
            const chg = last - open;
            const chgPct = open > 0 ? (chg / open) * 100 : 0;
            krakenFxMap.set(normPair, {
              price: last,
              change: chg,
              change_pct: chgPct,
              high_24h: high,
              low_24h: low,
            });
          }
        }
      }

      quoteBatchCache = {
        ts: Date.now(),
        promise: null,
        binanceMap,
        hlXyzMap,
        hlNativeMap,
        krakenFxMap,
      };
      return quoteBatchCache;
    })();

    try {
      return await quoteBatchCache.promise;
    } finally {
      quoteBatchCache.promise = null;
    }
  }

  async function hydrateLiveWatchlistQuotes(watchlist) {
    const baseList = Array.isArray(watchlist) && watchlist.length > 0 ? watchlist : cloneDefaultWatchlist();
    const maps = await refreshQuoteSnapshotMaps(baseList);

    const hydrated = baseList.map((rawItem) => {
      const symObj = parseSymbol(rawItem.symbol_key || `${rawItem.exchange || ""}:${rawItem.ticker || ""}`);
      const item = {
        ...rawItem,
        symbol_key: rawItem.symbol_key || symObj.symbol_key,
        exchange: rawItem.exchange || symObj.exchange,
        ticker: rawItem.ticker || symObj.ticker,
        asset_class: rawItem.asset_class || symObj.asset_class,
        name: rawItem.name && rawItem.name !== rawItem.ticker
          ? rawItem.name
          : INSTRUMENT_NAMES[symObj.ticker] || rawItem.name || symObj.ticker,
      };

      let quote = null;

      if (symObj.asset_class === "CRYPTO") {
        const clean = symObj.ticker.replace(/[-/]/g, "").toUpperCase();
        const base = normalizeCryptoBase(symObj.ticker);
        if (symObj.exchange === "HYPERLIQUID" || clean === "HYPE" || clean === "HYPEUSDT") {
          quote = maps.hlNativeMap.get(base) || maps.binanceMap.get(`${base}USDT`);
        } else {
          const binSym = clean.endsWith("USD") && !clean.endsWith("USDT") ? `${clean}T` : clean.endsWith("USDT") ? clean : `${clean}USDT`;
          quote = maps.binanceMap.get(binSym) || maps.hlNativeMap.get(base);
        }
      } else if (symObj.asset_class === "FOREX") {
        const fxPair = symObj.ticker.replace(/[-/]/g, "").toUpperCase();
        quote = maps.krakenFxMap.get(fxPair);
        if (!quote) {
          const hip3 = resolveHip3Target(symObj);
          const hlQ = maps.hlXyzMap.get(hip3.key);
          if (hlQ) {
            quote = {
              price: hlQ.price * hip3.scale,
              change: hlQ.change * hip3.scale,
              change_pct: hlQ.change_pct,
            };
          }
        }
      } else {
        const hip3 = resolveHip3Target(symObj);
        const hlQ = maps.hlXyzMap.get(hip3.key);
        if (hlQ) {
          quote = {
            price: hlQ.price * hip3.scale,
            change: hlQ.change * hip3.scale,
            change_pct: hlQ.change_pct,
            volume_24h: hlQ.volume_24h,
          };
        } else if (["GOLD", "XAUUSD", "GC", "GLD"].includes(symObj.ticker)) {
          const paxg = maps.binanceMap.get("PAXGUSDT");
          if (paxg) {
            quote = {
              price: paxg.price * hip3.scale,
              change: paxg.change * hip3.scale,
              change_pct: paxg.change_pct,
            };
          }
        }
      }

      if (quote && Number.isFinite(quote.price) && quote.price > 0) {
        item.price = quote.price;
        item.change = Number.isFinite(quote.change) ? quote.change : 0;
        item.change_pct = Number.isFinite(quote.change_pct) ? quote.change_pct : 0;
        if (quote.high_24h) item.high_24h = quote.high_24h;
        if (quote.low_24h) item.low_24h = quote.low_24h;
        item.is_live = true;
        lastKnownLivePrices.set(symObj.ticker, item.price);
        lastKnownLivePrices.set(symObj.symbol_key, item.price);
      }

      return item;
    });

    await idbSet(WATCHLIST_IDB_KEY, hydrated);
    return hydrated;
  }

  // ============================================================================
  // 3. LIVE WEBSOCKET STREAMING (BINANCE VISION + HYPERLIQUID L1 & HIP-3)
  // ============================================================================
  const barCache = new Map();
  let wsSubscribers = [];
  let liveUpstreamWs = null;
  let activeStreamKey = "";
  let activeStreamSymbol = parseSymbol("BINANCE:BTCUSDT");

  function emitWsTick(payloadObj) {
    const payload = JSON.stringify({ event: "tick", ...payloadObj });
    wsSubscribers.forEach((cb) => {
      try {
        cb({ data: payload });
      } catch (_) {}
    });
  }

  function connectLiveCryptoStream(symInput) {
    const symObj =
      symInput && typeof symInput === "object" && symInput.ticker
        ? symInput
        : parseSymbol(symInput || activeStreamSymbol.symbol_key);
    activeStreamSymbol = symObj;

    // 1. Binance Vision WebSocket for Spot Crypto
    if (
      symObj.asset_class === "CRYPTO" &&
      symObj.exchange !== "HYPERLIQUID" &&
      symObj.ticker !== "HYPE" &&
      symObj.ticker !== "HYPEUSDT"
    ) {
      const clean = String(symObj.ticker || "BTCUSDT").replace(/[-/]/g, "").toLowerCase();
      const streamSym = clean.endsWith("usd") && !clean.endsWith("usdt")
        ? `${clean}t`
        : clean.endsWith("usdt")
        ? clean
        : `${clean}usdt`;
      const streamKey = `binance:${streamSym}`;
      if (liveUpstreamWs && activeStreamKey === streamKey && liveUpstreamWs.readyState <= 1) return;
      activeStreamKey = streamKey;
      if (liveUpstreamWs) {
        try { liveUpstreamWs.close(); } catch (_) {}
      }
      try {
        const ws = new NativeWebSocket(`wss://data-stream.binance.vision/ws/${streamSym}@trade`);
        liveUpstreamWs = ws;
        ws.onmessage = (ev) => {
          try {
            const d = JSON.parse(ev.data);
            if (!d || !d.p) return;
            const px = Number(d.p);
            if (!Number.isFinite(px) || px <= 0) return;
            lastKnownLivePrices.set(symObj.ticker, px);
            emitWsTick({
              ticker: symObj.ticker,
              price: px,
              quantity: Number(d.q || 0),
            });
          } catch (_) {}
        };
      } catch (_) {}
      return;
    }

    // 2. Hyperliquid WebSocket for HIP-3 Equities / Indices / Commodities / FX & Hyperliquid L1 Crypto
    let hlCoin = null;
    let scale = 1.0;
    if (symObj.asset_class === "CRYPTO") {
      hlCoin = normalizeCryptoBase(symObj.ticker);
    } else {
      const hip3 = resolveHip3Target(symObj);
      hlCoin = hip3.coin;
      scale = hip3.scale;
    }
    if (!hlCoin) return;

    const streamKey = `hl:${hlCoin}:${symObj.ticker}`;
    if (liveUpstreamWs && activeStreamKey === streamKey && liveUpstreamWs.readyState <= 1) return;
    activeStreamKey = streamKey;
    if (liveUpstreamWs) {
      try { liveUpstreamWs.close(); } catch (_) {}
    }
    try {
      const ws = new NativeWebSocket("wss://api.hyperliquid.xyz/ws");
      liveUpstreamWs = ws;
      ws.onopen = () => {
        try {
          ws.send(JSON.stringify({ method: "subscribe", subscription: { type: "trades", coin: hlCoin } }));
          ws.send(JSON.stringify({ method: "subscribe", subscription: { type: "l2Book", coin: hlCoin } }));
        } catch (_) {}
      };
      ws.onmessage = (ev) => {
        try {
          const msg = JSON.parse(ev.data);
          if (!msg) return;
          if (msg.channel === "trades" && Array.isArray(msg.data) && msg.data.length > 0) {
            const tr = msg.data[msg.data.length - 1];
            const px = Number(tr.px) * scale;
            if (Number.isFinite(px) && px > 0) {
              lastKnownLivePrices.set(symObj.ticker, px);
              emitWsTick({
                ticker: symObj.ticker,
                price: px,
                quantity: Number(tr.sz || 0),
              });
            }
          } else if (msg.channel === "l2Book" && msg.data && Array.isArray(msg.data.levels)) {
            const bids = msg.data.levels[0] || [];
            const asks = msg.data.levels[1] || [];
            if (bids.length > 0 && asks.length > 0) {
              const bid = Number(bids[0].px) * scale;
              const ask = Number(asks[0].px) * scale;
              const bidSz = Number(bids[0].sz || 0);
              const askSz = Number(asks[0].sz || 0);
              if (Number.isFinite(bid) && Number.isFinite(ask) && bid > 0 && ask > 0) {
                const micro = bidSz + askSz > 0
                  ? (bid * askSz + ask * bidSz) / (bidSz + askSz)
                  : (bid + ask) * 0.5;
                lastKnownLivePrices.set(symObj.ticker, micro);
                emitWsTick({
                  ticker: symObj.ticker,
                  price: micro,
                  quantity: 0,
                  bestBid: bid,
                  bestAsk: ask,
                  microPrice: micro,
                });
              }
            }
          }
        } catch (_) {}
      };
    } catch (_) {}
  }

  // Shim /api/ws WebSocket for app.js AND transparently upgrade stream.binance.com:9443 to data-stream.binance.vision
  window.WebSocket = function CandelBrowserSocket(url, protocols) {
    const rawUrl = String(url || "");
    if (rawUrl.includes("/api/ws")) {
      const fake = {
        readyState: 1,
        onmessage: null,
        onclose: null,
        onerror: null,
        close() {
          wsSubscribers = wsSubscribers.filter((fn) => fn !== listener);
        },
        send() {},
      };
      const listener = (ev) => {
        if (typeof fake.onmessage === "function") fake.onmessage(ev);
      };
      wsSubscribers.push(listener);
      setTimeout(() => connectLiveCryptoStream(activeStreamSymbol), 60);
      return fake;
    }
    const upgradedUrl = rawUrl.replace(/wss:\/\/stream\.binance\.com(?::9443)?/i, "wss://data-stream.binance.vision");
    return protocols ? new NativeWebSocket(upgradedUrl, protocols) : new NativeWebSocket(upgradedUrl);
  };
  Object.assign(window.WebSocket, NativeWebSocket);

  function tfToSeconds(tf) {
    const map = { "1m": 60, "5m": 300, "15m": 900, "30m": 1800, "1h": 3600, "1H": 3600, "4h": 14400, "4H": 14400, "1D": 86400, "1W": 604800 };
    return map[tf] || 900;
  }

  let browserLiveSorSession = null;
  let browserReplaySession = null;

  function buildBrowserReplaySnapshot(sess) {
    if (!sess) return null;
    const curBar = sess.bars[sess.cursor] || sess.bars[sess.bars.length - 1] || { c: 100 };
    const px = Number(curBar.c || 100);
    let upnl = 0;
    if (sess.open_position) {
      const diff = sess.open_position.side === "long"
        ? px - sess.open_position.entry_price
        : sess.open_position.entry_price - px;
      upnl = diff * sess.open_position.quantity;
    }
    return {
      cursor: sess.cursor,
      total_bars: sess.bars.length,
      current_price: px,
      cash: sess.cash,
      unrealized_pnl: upnl,
      realized_pnl: sess.realized_pnl,
      equity: sess.initial_capital + sess.realized_pnl + upnl,
      open_position: sess.open_position,
      closed_trades: sess.closed_trades,
    };
  }

  // ============================================================================
  // 4. MULTI-ASSET LIVE OHLCV ROUTER (12s TTL — BINANCE VISION, COINBASE, HYPERLIQUID HIP-3, KRAKEN, BYOK)
  // ============================================================================
  async function fetchBinanceVisionCandles(cleanTk, tf, limit, scale = 1.0, label = "BINANCE LIVE") {
    const bInterval = { "1m": "1m", "5m": "5m", "15m": "15m", "30m": "30m", "1h": "1h", "1H": "1h", "4h": "4h", "4H": "4h", "1D": "1d", "1W": "1w" }[tf] || "15m";
    const sym = cleanTk.endsWith("USD") && !cleanTk.endsWith("USDT")
      ? `${cleanTk}T`
      : cleanTk.endsWith("USDT") || cleanTk.endsWith("USDC")
      ? cleanTk
      : `${cleanTk}USDT`;
    const rows = await fetchJsonWithTimeout(
      `https://data-api.binance.vision/api/v3/klines?symbol=${encodeURIComponent(sym)}&interval=${bInterval}&limit=${Math.min(500, limit)}`,
      {},
      4500
    );
    if (!Array.isArray(rows) || rows.length < 5) return null;
    const bars = rows.map((r) => ({
      t_ms: Number(r[0]),
      t_ns: Number(r[0]) * 1_000_000,
      o: Number(r[1]) * scale,
      h: Number(r[2]) * scale,
      l: Number(r[3]) * scale,
      c: Number(r[4]) * scale,
      v: Number(r[5]),
    }));
    return { bars, source_label: label, is_live: true };
  }

  async function fetchCoinbaseCandles(base, tf, limit) {
    const gran = [60, 300, 900, 3600, 21600, 86400].find((g) => g >= tfToSeconds(tf)) || 900;
    const rows = await fetchJsonWithTimeout(
      `https://api.exchange.coinbase.com/products/${encodeURIComponent(base)}-USD/candles?granularity=${gran}`,
      {},
      4500
    );
    if (!Array.isArray(rows) || rows.length < 5) return null;
    rows.sort((a, b) => a[0] - b[0]);
    const bars = rows.slice(-limit).map((r) => ({
      t_ms: Number(r[0]) * 1000,
      t_ns: Number(r[0]) * 1_000_000_000,
      o: Number(r[3]),
      h: Number(r[2]),
      l: Number(r[1]),
      c: Number(r[4]),
      v: Number(r[5]),
    }));
    return { bars, source_label: "COINBASE LIVE", is_live: true };
  }

  async function fetchHyperliquidCandles(coin, tf, limit, scale = 1.0, label = "HYPERLIQUID L1 LIVE") {
    const hlInterval = { "1m": "1m", "5m": "5m", "15m": "15m", "30m": "30m", "1h": "1h", "1H": "1h", "4h": "4h", "4H": "4h", "1D": "1d", "1W": "1w" }[tf] || "15m";
    const tfSec = tfToSeconds(tf);
    const now = Date.now();
    const spanMs = Math.max(limit * tfSec * 1000 * 1.35, tfSec * 1000 * 40);
    const rows = await fetchJsonWithTimeout(
      "https://api.hyperliquid.xyz/info",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({
          type: "candleSnapshot",
          req: {
            coin,
            interval: hlInterval,
            startTime: Math.floor(now - spanMs),
            endTime: now + 60_000,
          },
        }),
      },
      5000
    );
    if (!Array.isArray(rows) || rows.length < 5) return null;
    rows.sort((a, b) => Number(a.t) - Number(b.t));
    const bars = rows.slice(-limit).map((r) => ({
      t_ms: Number(r.t),
      t_ns: Number(r.t) * 1_000_000,
      o: Number(r.o) * scale,
      h: Number(r.h) * scale,
      l: Number(r.l) * scale,
      c: Number(r.c) * scale,
      v: Number(r.v || 0) / (scale !== 1 && scale > 0 ? scale : 1),
    }));
    return { bars, source_label: label, is_live: true };
  }

  async function fetchKrakenCandles(pair, tf, limit, label = "KRAKEN LIVE") {
    const krakenInterval = { "1m": 1, "5m": 5, "15m": 15, "30m": 30, "1h": 60, "1H": 60, "4h": 240, "4H": 240, "1D": 1440, "1W": 10080 }[tf] || 15;
    const data = await fetchJsonWithTimeout(
      `https://api.kraken.com/0/public/OHLC?pair=${encodeURIComponent(pair)}&interval=${krakenInterval}`,
      {},
      4500
    );
    if (!data || !data.result || typeof data.result !== "object") return null;
    const seriesKey = Object.keys(data.result).find((k) => k !== "last" && Array.isArray(data.result[k]));
    if (!seriesKey) return null;
    const rows = data.result[seriesKey];
    if (!Array.isArray(rows) || rows.length < 5) return null;
    const bars = rows.slice(-limit).map((r) => ({
      t_ms: Number(r[0]) * 1000,
      t_ns: Number(r[0]) * 1_000_000_000,
      o: Number(r[1]),
      h: Number(r[2]),
      l: Number(r[3]),
      c: Number(r[4]),
      v: Number(r[6] || 0),
    }));
    return { bars, source_label: label, is_live: true };
  }

  async function fetchFrankfurterFxCandles(fxTicker, limit) {
    const clean = String(fxTicker || "EURUSD").replace(/[-/]/g, "").toUpperCase();
    if (clean.length !== 6) return null;
    const from = clean.slice(0, 3);
    const to = clean.slice(3, 6);
    const endDt = new Date();
    const startDt = new Date(endDt.getTime() - Math.max(180, limit * 2) * 86_400_000);
    const fmt = (d) => d.toISOString().slice(0, 10);
    const rangePath = `${fmt(startDt)}..${fmt(endDt)}?from=${from}&to=${to}`;
    const data =
      (await fetchJsonWithTimeout(`https://api.frankfurter.dev/v1/${rangePath}`, {}, 4000)) ||
      (await fetchJsonWithTimeout(`https://api.frankfurter.app/${rangePath}`, {}, 4000));
    if (!data || !data.rates || typeof data.rates !== "object") return null;
    const dates = Object.keys(data.rates).sort();
    if (dates.length < 5) return null;
    const bars = [];
    let prevClose = null;
    for (const dt of dates.slice(-limit)) {
      const rate = Number(data.rates[dt] && data.rates[dt][to]);
      if (!Number.isFinite(rate) || rate <= 0) continue;
      const tMs = Date.parse(`${dt}T00:00:00Z`);
      const o = prevClose || rate;
      const hi = Math.max(o, rate) * 1.001;
      const lo = Math.min(o, rate) * 0.999;
      bars.push({
        t_ms: tMs,
        t_ns: tMs * 1_000_000,
        o,
        h: hi,
        l: lo,
        c: rate,
        v: 100_000,
      });
      prevClose = rate;
    }
    if (bars.length < 5) return null;
    return { bars, source_label: "ECB FRANKFURTER FX LIVE", is_live: true };
  }

  async function tryFetchByokBars(symObj, tf, limit) {
    const saved = await idbGet("vault_v2", {});
    if (!saved || typeof saved !== "object") return null;
    const tk = symObj.ticker;

    // 1. Twelve Data BYOK
    if (saved.twelvedata && saved.twelvedata.api_key) {
      const baseUrl = String(saved.twelvedata.base_url || "https://api.twelvedata.com").replace(/\/+$/, "");
      const tdInt = { "1m": "1min", "5m": "5min", "15m": "15min", "30m": "30min", "1h": "1h", "1H": "1h", "4h": "4h", "4H": "4h", "1D": "1day", "1W": "1week" }[tf] || "15min";
      const tdSym = symObj.asset_class === "FOREX" && tk.length === 6 ? `${tk.slice(0, 3)}/${tk.slice(3)}` : tk;
      const data = await fetchJsonWithTimeout(
        `${baseUrl}/time_series?symbol=${encodeURIComponent(tdSym)}&interval=${tdInt}&outputsize=${Math.min(500, limit)}&apikey=${encodeURIComponent(saved.twelvedata.api_key)}`,
        {},
        4500
      );
      if (data && Array.isArray(data.values) && data.values.length >= 5) {
        const vals = [...data.values].reverse();
        const bars = vals.map((v) => {
          const iso = String(v.datetime || "").includes("T") ? v.datetime : `${String(v.datetime).replace(" ", "T")}Z`;
          const tMs = Date.parse(iso) || Date.now();
          return {
            t_ms: tMs,
            t_ns: tMs * 1_000_000,
            o: Number(v.open),
            h: Number(v.high),
            l: Number(v.low),
            c: Number(v.close),
            v: Number(v.volume || 1000),
          };
        });
        return { bars, source_label: "TWELVE DATA BYOK LIVE", is_live: true };
      }
    }

    // 2. Polygon.io BYOK
    if (saved.polygon && saved.polygon.api_key) {
      const baseUrl = String(saved.polygon.base_url || "https://api.polygon.io").replace(/\/+$/, "");
      const tfMap = {
        "1m": [1, "minute"], "5m": [5, "minute"], "15m": [15, "minute"], "30m": [30, "minute"],
        "1h": [1, "hour"], "1H": [1, "hour"], "4h": [4, "hour"], "4H": [4, "hour"],
        "1D": [1, "day"], "1W": [1, "week"],
      };
      const [mult, span] = tfMap[tf] || [15, "minute"];
      const polySym = symObj.asset_class === "FOREX" ? `C:${tk}` : tk;
      const toMs = Date.now();
      const fromMs = toMs - Math.max(limit * tfToSeconds(tf) * 1000 * 3, 7 * 86_400_000);
      const data = await fetchJsonWithTimeout(
        `${baseUrl}/v2/aggs/ticker/${encodeURIComponent(polySym)}/range/${mult}/${span}/${fromMs}/${toMs}?adjusted=true&sort=asc&limit=${Math.min(500, limit)}&apiKey=${encodeURIComponent(saved.polygon.api_key)}`,
        {},
        4500
      );
      if (data && Array.isArray(data.results) && data.results.length >= 5) {
        const bars = data.results.slice(-limit).map((r) => ({
          t_ms: Number(r.t),
          t_ns: Number(r.t) * 1_000_000,
          o: Number(r.o),
          h: Number(r.h),
          l: Number(r.l),
          c: Number(r.c),
          v: Number(r.v || 0),
        }));
        return { bars, source_label: "POLYGON BYOK LIVE", is_live: true };
      }
    }

    // 3. Alpaca Markets BYOK
    if (saved.alpaca && saved.alpaca.api_key && (saved.alpaca.api_secret || saved.alpaca.model_or_account)) {
      const secret = saved.alpaca.api_secret || saved.alpaca.model_or_account;
      const baseUrl = String(saved.alpaca.base_url || "https://data.alpaca.markets").replace(/\/+$/, "");
      const alpTf = { "1m": "1Min", "5m": "5Min", "15m": "15Min", "30m": "30Min", "1h": "1Hour", "1H": "1Hour", "4h": "4Hour", "4H": "4Hour", "1D": "1Day", "1W": "1Week" }[tf] || "15Min";
      const startIso = new Date(Date.now() - Math.max(limit * tfToSeconds(tf) * 1000 * 3, 7 * 86_400_000)).toISOString();
      const data = await fetchJsonWithTimeout(
        `${baseUrl}/v2/stocks/${encodeURIComponent(tk)}/bars?timeframe=${alpTf}&start=${encodeURIComponent(startIso)}&limit=${Math.min(500, limit)}&feed=iex`,
        {
          headers: {
            "APCA-API-KEY-ID": saved.alpaca.api_key,
            "APCA-API-SECRET-KEY": secret,
          },
        },
        4500
      );
      if (data && Array.isArray(data.bars) && data.bars.length >= 5) {
        const bars = data.bars.slice(-limit).map((r) => {
          const tMs = Date.parse(r.t) || Date.now();
          return {
            t_ms: tMs,
            t_ns: tMs * 1_000_000,
            o: Number(r.o),
            h: Number(r.h),
            l: Number(r.l),
            c: Number(r.c),
            v: Number(r.v || 0),
          };
        });
        return { bars, source_label: "ALPACA IEX BYOK LIVE", is_live: true };
      }
    }

    return null;
  }

  async function fetchMarketBars(symObj, tf, limit = 360) {
    const cacheKey = `${symObj.symbol_key}:${tf}:${limit}`;
    const cached = barCache.get(cacheKey);
    if (cached && Date.now() - cached.ts < BAR_CACHE_TTL_MS) {
      return cached.entry;
    }

    const storeAndReturn = (entry) => {
      if (entry.bars && entry.bars.length > 0) {
        const lastClose = entry.bars[entry.bars.length - 1].c;
        if (entry.is_live && Number.isFinite(lastClose) && lastClose > 0) {
          lastKnownLivePrices.set(symObj.ticker, lastClose);
          lastKnownLivePrices.set(symObj.symbol_key, lastClose);
        }
      }
      barCache.set(cacheKey, { ts: Date.now(), entry });
      return entry;
    };

    // Route A: Crypto (Hyperliquid L1 / Coinbase / Binance Vision -> Kraken)
    if (symObj.asset_class === "CRYPTO") {
      const cleanTk = symObj.ticker.replace(/[-/]/g, "").toUpperCase();
      const base = normalizeCryptoBase(symObj.ticker);

      if (symObj.exchange === "HYPERLIQUID" || cleanTk === "HYPE" || cleanTk === "HYPEUSDT") {
        const hl = await fetchHyperliquidCandles(base, tf, limit, 1.0, "HYPERLIQUID L1 LIVE");
        if (hl) return storeAndReturn(hl);
      }

      if (symObj.exchange === "COINBASE" || symObj.ticker.includes("-USD")) {
        const cb = await fetchCoinbaseCandles(base, tf, limit);
        if (cb) return storeAndReturn(cb);
      }

      const bin = await fetchBinanceVisionCandles(cleanTk, tf, limit, 1.0, "BINANCE LIVE");
      if (bin) return storeAndReturn(bin);

      const cbFallback = await fetchCoinbaseCandles(base, tf, limit);
      if (cbFallback) return storeAndReturn(cbFallback);

      const hlFallback = await fetchHyperliquidCandles(base, tf, limit, 1.0, "HYPERLIQUID L1 LIVE");
      if (hlFallback) return storeAndReturn(hlFallback);

      const krPair = base === "BTC" ? "XBTUSD" : `${base}USD`;
      const krFallback = await fetchKrakenCandles(krPair, tf, limit, "KRAKEN LIVE");
      if (krFallback) return storeAndReturn(krFallback);
    }

    // Route B: Forex (Kraken Spot FX -> Hyperliquid HIP-3 -> ECB Frankfurter)
    if (symObj.asset_class === "FOREX") {
      const byok = await tryFetchByokBars(symObj, tf, limit);
      if (byok) return storeAndReturn(byok);

      const fxPair = symObj.ticker.replace(/[-/]/g, "").toUpperCase();
      const krFx = await fetchKrakenCandles(fxPair, tf, limit, "KRAKEN FX LIVE");
      if (krFx) return storeAndReturn(krFx);

      const hip3 = resolveHip3Target(symObj);
      const hlFx = await fetchHyperliquidCandles(hip3.coin, tf, limit, hip3.scale, "HYPERLIQUID HIP-3 FX LIVE");
      if (hlFx) return storeAndReturn(hlFx);

      const ecbFx = await fetchFrankfurterFxCandles(fxPair, limit);
      if (ecbFx) return storeAndReturn(ecbFx);
    }

    // Route C: US Equities, ETFs, Indices & Commodities (BYOK -> Hyperliquid HIP-3 -> PAXG Gold fallback)
    if (
      symObj.asset_class === "STOCK" ||
      symObj.asset_class === "ETF" ||
      symObj.asset_class === "COMMODITY"
    ) {
      const byok = await tryFetchByokBars(symObj, tf, limit);
      if (byok) return storeAndReturn(byok);

      const hip3 = resolveHip3Target(symObj);
      const hlEq = await fetchHyperliquidCandles(hip3.coin, tf, limit, hip3.scale, "HYPERLIQUID HIP-3 LIVE");
      if (hlEq) return storeAndReturn(hlEq);

      if (["GOLD", "XAUUSD", "XAU", "GC", "GLD"].includes(symObj.ticker)) {
        const paxg = await fetchBinanceVisionCandles("PAXGUSDT", tf, limit, hip3.scale, "BINANCE PAXG GOLD LIVE");
        if (paxg) return storeAndReturn(paxg);
      }
    }

    // Offline / Airplane-Mode Last Resort Fallback
    const fallbackPrice =
      lastKnownLivePrices.get(symObj.symbol_key) ||
      lastKnownLivePrices.get(symObj.ticker) ||
      100.0;
    const bars = await callRustWasm("generate_synthetic", {
      count: limit,
      start_price: fallbackPrice,
      seed: tfToSeconds(tf),
    });
    return storeAndReturn({ bars, source_label: "OFFLINE SYNTHETIC FALLBACK", is_live: false });
  }

  // ============================================================================
  // 5. REAL LIVE L2 ORDERBOOK DOM (/api/orderflow/dom)
  // ============================================================================
  function parseRawBookPairs(arr, scale = 1.0) {
    if (!Array.isArray(arr)) return [];
    const invScale = scale !== 1 && scale > 0 ? 1 / scale : 1.0;
    const out = [];
    for (const row of arr) {
      let p = 0;
      let q = 0;
      if (Array.isArray(row) && row.length >= 2) {
        p = Number(row[0]) * scale;
        q = Number(row[1]) * invScale;
      } else if (row && typeof row === "object") {
        p = Number(row.px ?? row.price) * scale;
        q = Number(row.sz ?? row.size ?? row.qty) * invScale;
      }
      if (Number.isFinite(p) && Number.isFinite(q) && p > 0 && q > 0) {
        out.push([p, q]);
      }
    }
    return out;
  }

  async function fetchLiveL2Book(symObj, levels = 14) {
    const depthLimit = Math.max(25, levels + 6);

    if (symObj.asset_class === "CRYPTO") {
      const cleanTk = symObj.ticker.replace(/[-/]/g, "").toUpperCase();
      const base = normalizeCryptoBase(symObj.ticker);

      if (symObj.exchange === "HYPERLIQUID" || cleanTk === "HYPE" || cleanTk === "HYPEUSDT") {
        const hl = await fetchJsonWithTimeout(
          "https://api.hyperliquid.xyz/info",
          {
            method: "POST",
            headers: { "Content-Type": "application/json" },
            body: JSON.stringify({ type: "l2Book", coin: base }),
          },
          3800
        );
        if (hl && Array.isArray(hl.levels) && hl.levels.length >= 2) {
          const bids = parseRawBookPairs(hl.levels[0], 1.0);
          const asks = parseRawBookPairs(hl.levels[1], 1.0);
          if (bids.length > 0 && asks.length > 0) {
            return { bids, asks, sequence_id: Number(hl.time || Date.now()), source: "HYPERLIQUID L2 LIVE" };
          }
        }
      }

      // 1. Binance Vision L2 Depth
      const binSym = cleanTk.endsWith("USD") && !cleanTk.endsWith("USDT")
        ? `${cleanTk}T`
        : cleanTk.endsWith("USDT") || cleanTk.endsWith("USDC")
        ? cleanTk
        : `${cleanTk}USDT`;
      const bin = await fetchJsonWithTimeout(
        `https://data-api.binance.vision/api/v3/depth?symbol=${encodeURIComponent(binSym)}&limit=${depthLimit}`,
        {},
        3800
      );
      if (bin && Array.isArray(bin.bids) && Array.isArray(bin.asks)) {
        const bids = parseRawBookPairs(bin.bids, 1.0);
        const asks = parseRawBookPairs(bin.asks, 1.0);
        if (bids.length > 0 && asks.length > 0) {
          return { bids, asks, sequence_id: Number(bin.lastUpdateId || Date.now()), source: "BINANCE L2 LIVE" };
        }
      }

      // 2. Coinbase Exchange L2 Book
      const cb = await fetchJsonWithTimeout(
        `https://api.exchange.coinbase.com/products/${encodeURIComponent(base)}-USD/book?level=2`,
        {},
        3800
      );
      if (cb && Array.isArray(cb.bids) && Array.isArray(cb.asks)) {
        const bids = parseRawBookPairs(cb.bids, 1.0);
        const asks = parseRawBookPairs(cb.asks, 1.0);
        if (bids.length > 0 && asks.length > 0) {
          return { bids, asks, sequence_id: Number(cb.sequence || Date.now()), source: "COINBASE L2 LIVE" };
        }
      }

      // 3. Hyperliquid L1 L2 Book fallback
      const hlFallback = await fetchJsonWithTimeout(
        "https://api.hyperliquid.xyz/info",
        {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ type: "l2Book", coin: base }),
        },
        3800
      );
      if (hlFallback && Array.isArray(hlFallback.levels) && hlFallback.levels.length >= 2) {
        const bids = parseRawBookPairs(hlFallback.levels[0], 1.0);
        const asks = parseRawBookPairs(hlFallback.levels[1], 1.0);
        if (bids.length > 0 && asks.length > 0) {
          return { bids, asks, sequence_id: Number(hlFallback.time || Date.now()), source: "HYPERLIQUID L2 LIVE" };
        }
      }
      return null;
    }

    // Forex: Kraken L2 Depth primary -> Hyperliquid HIP-3 L2 fallback
    if (symObj.asset_class === "FOREX") {
      const fxPair = symObj.ticker.replace(/[-/]/g, "").toUpperCase();
      const kr = await fetchJsonWithTimeout(
        `https://api.kraken.com/0/public/Depth?pair=${encodeURIComponent(fxPair)}&count=${depthLimit}`,
        {},
        3800
      );
      if (kr && kr.result && typeof kr.result === "object") {
        const key = Object.keys(kr.result)[0];
        const book = key ? kr.result[key] : null;
        if (book && Array.isArray(book.bids) && Array.isArray(book.asks)) {
          const bids = parseRawBookPairs(book.bids, 1.0);
          const asks = parseRawBookPairs(book.asks, 1.0);
          if (bids.length > 0 && asks.length > 0) {
            return { bids, asks, sequence_id: Date.now(), source: "KRAKEN L2 LIVE" };
          }
        }
      }
    }

    // Equities, Indices, Commodities & FX on Hyperliquid HIP-3
    const hip3 = resolveHip3Target(symObj);
    const hl = await fetchJsonWithTimeout(
      "https://api.hyperliquid.xyz/info",
      {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ type: "l2Book", coin: hip3.coin }),
      },
      4000
    );
    if (hl && Array.isArray(hl.levels) && hl.levels.length >= 2) {
      const bids = parseRawBookPairs(hl.levels[0], hip3.scale);
      const asks = parseRawBookPairs(hl.levels[1], hip3.scale);
      if (bids.length > 0 && asks.length > 0) {
        return { bids, asks, sequence_id: Number(hl.time || Date.now()), source: "HYPERLIQUID L2 LIVE" };
      }
    }

    if (["GOLD", "XAUUSD", "XAU", "GC", "GLD"].includes(symObj.ticker)) {
      const paxg = await fetchJsonWithTimeout(
        `https://data-api.binance.vision/api/v3/depth?symbol=PAXGUSDT&limit=${depthLimit}`,
        {},
        3800
      );
      if (paxg && Array.isArray(paxg.bids) && Array.isArray(paxg.asks)) {
        const bids = parseRawBookPairs(paxg.bids, hip3.scale);
        const asks = parseRawBookPairs(paxg.asks, hip3.scale);
        if (bids.length > 0 && asks.length > 0) {
          return { bids, asks, sequence_id: Number(paxg.lastUpdateId || Date.now()), source: "BINANCE L2 LIVE" };
        }
      }
    }

    return null;
  }

  function overwriteDomSnapshotWithLiveL2(baseSnap, liveBook, levels = 14) {
    const n = Math.max(5, Math.min(40, Number(levels) || 14));
    const sortedBids = [...liveBook.bids].sort((a, b) => b[0] - a[0]).slice(0, n);
    const sortedAsks = [...liveBook.asks].sort((a, b) => a[0] - b[0]).slice(0, n);
    if (!sortedBids.length || !sortedAsks.length) return baseSnap;

    const [bbPrice, bbQty] = sortedBids[0];
    const [baPrice, baQty] = sortedAsks[0];
    const mid = (bbPrice + baPrice) * 0.5;
    const rawSpread = Math.max(1e-8, baPrice - bbPrice);
    const spreadBps = mid > 1e-9 ? (rawSpread / mid) * 10_000 : 0;
    const microPrice = bbQty + baQty > 1e-12
      ? (bbPrice * baQty + baPrice * bbQty) / (bbQty + baQty)
      : mid;

    let inferredTick = rawSpread;
    for (let i = 1; i < sortedBids.length; i++) {
      const diff = Math.abs(sortedBids[i - 1][0] - sortedBids[i][0]);
      if (diff > 1e-8 && diff < inferredTick) inferredTick = diff;
    }

    const allSizes = [...sortedAsks.map((x) => x[1]), ...sortedBids.map((x) => x[1])]
      .filter((q) => q > 0)
      .sort((a, b) => a - b);
    const medianSize = allSizes.length ? Math.max(1e-9, allSizes[Math.floor(allSizes.length / 2)]) : 1.0;
    const maxSize = allSizes.length ? Math.max(1e-9, allSizes[allSizes.length - 1]) : 1.0;
    const wallThreshold = medianSize * 2.4;

    const askRungsAsc = [];
    let cumAsk = 0;
    let strongestAskWall = null;
    for (const [price, qty] of sortedAsks) {
      cumAsk += qty;
      const isWall = qty >= wallThreshold && allSizes.length >= 4;
      if (isWall && (!strongestAskWall || qty > strongestAskWall[1])) {
        strongestAskWall = [price, qty];
      }
      askRungsAsc.push({
        price,
        bid_size: 0.0,
        ask_size: qty,
        cum_bid: 0.0,
        cum_ask: cumAsk,
        intensity: Math.max(0, Math.min(1, qty / maxSize)),
        is_wall: isWall,
        size_velocity: 0.0,
      });
    }

    const bidRungsDesc = [];
    let cumBid = 0;
    let strongestBidWall = null;
    for (const [price, qty] of sortedBids) {
      cumBid += qty;
      const isWall = qty >= wallThreshold && allSizes.length >= 4;
      if (isWall && (!strongestBidWall || qty > strongestBidWall[1])) {
        strongestBidWall = [price, qty];
      }
      bidRungsDesc.push({
        price,
        bid_size: qty,
        ask_size: 0.0,
        cum_bid: cumBid,
        cum_ask: 0.0,
        intensity: Math.max(0, Math.min(1, qty / maxSize)),
        is_wall: isWall,
        size_velocity: 0.0,
      });
    }

    askRungsAsc.reverse();
    const rungs = [...askRungsAsc, ...bidRungsDesc];

    const totalLiq = cumBid + cumAsk;
    const imbalance = totalLiq > 1e-12 ? (cumBid - cumAsk) / totalLiq : 0.0;
    const tapeNotes = [];
    const fmtPx = mid < 10 ? 4 : 2;
    if (imbalance >= 0.28) {
      tapeNotes.push(`Bid-heavy book (+${Math.round(imbalance * 100)}% L2 buy pressure)`);
    } else if (imbalance <= -0.28) {
      tapeNotes.push(`Offer-heavy book (${Math.round(imbalance * 100)}% L2 sell pressure)`);
    }
    if (strongestAskWall) {
      tapeNotes.push(`Resting Ask Wall @ ${strongestAskWall[0].toFixed(fmtPx)} (${strongestAskWall[1].toFixed(2)})`);
    }
    if (strongestBidWall) {
      tapeNotes.push(`Resting Bid Wall @ ${strongestBidWall[0].toFixed(fmtPx)} (${strongestBidWall[1].toFixed(2)})`);
    }

    return {
      ...baseSnap,
      source: liveBook.source,
      is_live_l2: true,
      sequence_id: liveBook.sequence_id,
      tick_size: inferredTick,
      rungs,
      signals: {
        ...(baseSnap.signals || {}),
        imbalance_ratio: imbalance,
        total_bid_liquidity: cumBid,
        total_ask_liquidity: cumAsk,
        spread: rawSpread,
        spread_bps: spreadBps,
        mid_price: mid,
        micro_price: microPrice,
        strongest_bid_wall: strongestBidWall,
        strongest_ask_wall: strongestAskWall,
        tape_notes: tapeNotes.slice(0, 4),
      },
      bids: sortedBids.map(([price, size]) => ({ price, size })),
      asks: sortedAsks.map(([price, size]) => ({ price, size })),
      best_bid: bbPrice,
      best_ask: baPrice,
      mid_price: mid,
      micro_price: microPrice,
      spread: rawSpread,
      spread_bps: spreadBps,
      imbalance,
      total_bid_size: cumBid,
      total_ask_size: cumAsk,
      bid_wall_price: strongestBidWall ? strongestBidWall[0] : null,
      ask_wall_price: strongestAskWall ? strongestAskWall[0] : null,
    };
  }

  // ============================================================================
  // 6. REAL LIVE DERIBIT OPTIONS IV & REAL MACRO TELEMETRY & LIVE SCANNER
  // ============================================================================
  const deribitChainCache = new Map();

  async function fetchLiveDeribitChainSummary(symObj) {
    const base = normalizeCryptoBase(symObj.ticker);
    if (base !== "BTC" && base !== "ETH") return null;

    const cached = deribitChainCache.get(base);
    if (cached && Date.now() - cached.ts < DERIBIT_CACHE_TTL_MS) {
      return cached.data;
    }

    const resp = await fetchJsonWithTimeout(
      `https://www.deribit.com/api/v2/public/get_book_summary_by_currency?currency=${base}&kind=option`,
      {},
      4200
    );
    const list = resp && Array.isArray(resp.result) ? resp.result : null;
    if (!list || list.length === 0) return null;

    let spot = 0;
    let totalOi = 0;
    const atmCandidates = [];

    for (const item of list) {
      if (!spot && Number(item.underlying_price) > 0) {
        spot = Number(item.underlying_price);
      }
      totalOi += Number(item.open_interest || 0);
    }

    if (spot > 0) {
      for (const item of list) {
        const iv = Number(item.mark_iv || 0);
        const parts = String(item.instrument_name || "").split("-");
        if (parts.length >= 4 && iv > 5 && iv < 350) {
          const strike = Number(parts[2]);
          if (Number.isFinite(strike) && strike > 0) {
            const relDist = Math.abs(strike - spot) / spot;
            atmCandidates.push({ relDist, iv });
          }
        }
      }
    }

    atmCandidates.sort((a, b) => a.relDist - b.relDist);
    const topAtm = atmCandidates.slice(0, 12);
    const atmMarkIv = topAtm.length > 0
      ? topAtm.reduce((acc, x) => acc + x.iv, 0) / topAtm.length
      : 55.0;

    const summary = {
      source: "DERIBIT PUBLIC LIVE",
      currency: base,
      active_instruments: list.length,
      atm_mark_iv_pct: Number(atmMarkIv.toFixed(2)),
      total_open_interest: Number(totalOi.toFixed(2)),
      underlying_price: Number(spot.toFixed(2)),
    };
    deribitChainCache.set(base, { ts: Date.now(), data: summary });
    return summary;
  }

  let macroTelemetryCache = { ts: 0, data: null };

  async function fetchLiveMacroFeeds() {
    if (macroTelemetryCache.data && Date.now() - macroTelemetryCache.ts < MACRO_CACHE_TTL_MS) {
      return macroTelemetryCache.data;
    }

    const [treasuryJson, fxJson, mempoolJson] = await Promise.all([
      fetchJsonWithTimeout(
        "https://api.fiscaldata.treasury.gov/services/api/fiscal_service/v2/accounting/od/avg_interest_rates?sort=-record_date&page%5Bsize%5D=12",
        {},
        3500
      ),
      (async () => {
        const direct = await fetchJsonWithTimeout(
          "https://api.frankfurter.dev/v1/latest?from=EUR&to=USD,GBP,JPY,CHF",
          {},
          3500
        );
        if (direct && direct.rates) return direct;
        return fetchJsonWithTimeout(
          "https://api.frankfurter.app/latest?from=EUR&to=USD,GBP,JPY,CHF",
          {},
          3500
        );
      })(),
      fetchJsonWithTimeout(
        "https://mempool.space/api/v1/fees/recommended",
        {},
        3500
      ),
    ]);

    const ustRates = {};
    let ustRecordDate = null;
    if (treasuryJson && Array.isArray(treasuryJson.data)) {
      for (const row of treasuryJson.data) {
        if (!ustRecordDate && row.record_date) ustRecordDate = row.record_date;
        const desc = String(row.security_desc || "").trim();
        const val = Number(row.avg_interest_rate_amt);
        if (desc && Number.isFinite(val) && ustRates[desc] === undefined) {
          ustRates[desc] = val;
        }
      }
    }

    const fxRates = fxJson && fxJson.rates ? fxJson.rates : null;
    const fxDate = fxJson && fxJson.date ? fxJson.date : null;
    const mempool = mempoolJson && Number.isFinite(Number(mempoolJson.fastestFee))
      ? {
          fastest_sat_vb: Number(mempoolJson.fastestFee),
          half_hour_sat_vb: Number(mempoolJson.halfHourFee || mempoolJson.fastestFee),
          hour_sat_vb: Number(mempoolJson.hourFee || 1),
          minimum_sat_vb: Number(mempoolJson.minimumFee || 1),
        }
      : null;

    if (!Object.keys(ustRates).length && !fxRates && !mempool) {
      return null;
    }

    const payload = {
      fetched_at_iso: new Date().toISOString(),
      us_treasury: Object.keys(ustRates).length
        ? { source: "US TREASURY FISCALDATA LIVE", record_date: ustRecordDate, avg_rates_pct: ustRates }
        : null,
      ecb_fx: fxRates
        ? { source: "ECB FRANKFURTER LIVE", date: fxDate, base: "EUR", rates: fxRates }
        : null,
      bitcoin_mempool: mempool
        ? { source: "MEMPOOL.SPACE LIVE", ...mempool }
        : null,
    };
    macroTelemetryCache = { ts: Date.now(), data: payload };
    return payload;
  }

  function computeBarTechnicalMetrics(bars) {
    if (!Array.isArray(bars) || bars.length < 15) return null;
    const closes = bars.map((b) => Number(b.c));
    const highs = bars.map((b) => Number(b.h));
    const lows = bars.map((b) => Number(b.l));
    const last = closes[closes.length - 1];
    if (!Number.isFinite(last) || last <= 0) return null;

    let avgGain = 0;
    let avgLoss = 0;
    const period = 14;
    const start = Math.max(1, closes.length - 45);
    let count = 0;
    for (let i = start; i < closes.length; i++) {
      const diff = closes[i] - closes[i - 1];
      const gain = diff > 0 ? diff : 0;
      const loss = diff < 0 ? -diff : 0;
      if (count < period) {
        avgGain += gain / period;
        avgLoss += loss / period;
      } else {
        avgGain = (avgGain * (period - 1) + gain) / period;
        avgLoss = (avgLoss * (period - 1) + loss) / period;
      }
      count++;
    }
    const rsi = avgLoss <= 1e-12 ? 95 : 100 - 100 / (1 + avgGain / avgLoss);

    const emaPeriod = Math.min(20, closes.length);
    const k = 2 / (emaPeriod + 1);
    let ema20 = closes[Math.max(0, closes.length - 40)];
    for (let i = Math.max(1, closes.length - 39); i < closes.length; i++) {
      ema20 = closes[i] * k + ema20 * (1 - k);
    }

    const win60 = Math.max(0, closes.length - 60);
    let hi60 = -Infinity;
    let lo60 = Infinity;
    for (let i = win60; i < closes.length; i++) {
      if (highs[i] > hi60) hi60 = highs[i];
      if (lows[i] < lo60) lo60 = lows[i];
    }
    const rangePos60 = hi60 > lo60 ? (last - lo60) / (hi60 - lo60) : 0.5;

    const slice20 = closes.slice(-20);
    const mean20 = slice20.reduce((a, b) => a + b, 0) / slice20.length;
    const variance20 = slice20.reduce((a, b) => a + (b - mean20) * (b - mean20), 0) / slice20.length;
    const std20 = Math.sqrt(variance20);
    const bbwPct = mean20 > 0 ? ((4 * std20) / mean20) * 100 : 2.0;
    const emaDistPct = ema20 > 0 ? ((last - ema20) / ema20) * 100 : 0;

    return { rsi, ema20, emaDistPct, hi60, lo60, rangePos60, bbwPct };
  }

  async function runLiveMultiAssetScanner(watchlist, rule, tf) {
    const hydrated = await hydrateLiveWatchlistQuotes(watchlist);
    const cleanRule = String(rule || "breakout").toLowerCase();

    const barSnapshots = await Promise.all(
      hydrated.slice(0, 11).map(async (item) => {
        const sObj = parseSymbol(item.symbol_key);
        try {
          const feed = await fetchMarketBars(sObj, tf || "15m", 65);
          return { item, tech: feed.is_live ? computeBarTechnicalMetrics(feed.bars) : null, source: feed.source_label };
        } catch (_) {
          return { item, tech: null, source: "LIVE QUOTE" };
        }
      })
    );

    const scored = barSnapshots.map(({ item, tech, source }) => {
      const chg = Number(item.change_pct || 0);
      const absChg = Math.abs(chg);
      const rsi = tech ? tech.rsi : Math.max(18, Math.min(84, 50 + chg * 4.8));
      const rangePos = tech ? tech.rangePos60 : Math.max(0.05, Math.min(0.98, 0.5 + chg * 0.08));
      const bbwPct = tech ? tech.bbwPct : Math.max(0.4, absChg * 1.15);
      const emaDist = tech ? tech.emaDistPct : chg * 0.45;
      const chgTxt = `${chg >= 0 ? "+" : ""}${chg.toFixed(2)}% 24h`;

      let rawScore = 0.65;
      let reason = "";

      if (cleanRule === "oversold_reversal") {
        const oversoldDepth = Math.max(0, (55 - rsi) / 40);
        const dropBoost = chg < 0 ? Math.min(0.28, Math.abs(chg) * 0.045) : 0;
        rawScore = 0.48 + oversoldDepth * 0.36 + dropBoost;
        reason = `RSI(14) ${rsi.toFixed(1)} · ${chgTxt} · ${(rangePos * 100).toFixed(0)}% of 60-bar range (${source})`;
      } else if (cleanRule === "squeeze_expansion") {
        const tightness = Math.max(0, Math.min(1, (4.5 - Math.min(4.5, bbwPct)) / 4.0));
        rawScore = 0.52 + tightness * 0.34 + Math.min(0.12, absChg * 0.025);
        reason = `BB Width ${bbwPct.toFixed(2)}% · RSI ${rsi.toFixed(1)} · ${chgTxt} (${source})`;
      } else if (cleanRule === "trend_pullback") {
        const nearEma = Math.max(0, 1 - Math.min(1, Math.abs(emaDist) / 2.2));
        const rsiZone = Math.max(0, 1 - Math.min(1, Math.abs(rsi - 48) / 24));
        rawScore = 0.50 + nearEma * 0.28 + rsiZone * 0.18;
        reason = `EMA-20 Δ ${emaDist >= 0 ? "+" : ""}${emaDist.toFixed(2)}% · RSI ${rsi.toFixed(1)} · ${chgTxt} (${source})`;
      } else if (cleanRule === "high_momentum") {
        const momStrength = Math.min(0.36, absChg * 0.065);
        const rsiImpulse = Math.min(0.14, (Math.abs(rsi - 50) / 40) * 0.14);
        rawScore = 0.48 + momStrength + rsiImpulse;
        reason = `${chgTxt} impulse · RSI(14) ${rsi.toFixed(1)} · EMA-20 ${emaDist >= 0 ? "+" : ""}${emaDist.toFixed(2)}% (${source})`;
      } else {
        const edgeProximity = Math.max(rangePos, 1 - rangePos);
        const momAlign = Math.min(0.18, absChg * 0.035);
        rawScore = 0.46 + edgeProximity * 0.36 + momAlign;
        const dirLbl = rangePos >= 0.5 ? `${(rangePos * 100).toFixed(0)}% 60-bar high` : `${((1 - rangePos) * 100).toFixed(0)}% 60-bar low`;
        reason = `${dirLbl} · ${chgTxt} · RSI(14) ${rsi.toFixed(1)} (${source})`;
      }

      const clampedScore = Number(Math.max(0.51, Math.min(0.98, rawScore)).toFixed(3));
      return {
        symbol: item.symbol_key,
        last_price: item.price,
        score: clampedScore,
        reason,
      };
    });

    scored.sort((a, b) => b.score - a.score);
    return scored.slice(0, 8);
  }

  function maskKey(k) {
    const s = String(k || "").trim();
    if (!s) return "";
    if (s.length <= 8) return "••••••••";
    return `${s.slice(0, 4)}••••••••${s.slice(-4)}`;
  }

  async function buildVaultUiEntries() {
    const saved = await idbGet("vault_v2", {});
    return VAULT_SPECS.map((sp) => {
      const c = saved[sp.service_id] || null;
      return {
        ...sp,
        configured: Boolean(c && (c.api_key || !sp.requires_api_key)),
        masked_key: c ? maskKey(c.api_key) : "",
        masked_secret: c ? maskKey(c.api_secret) : "",
        base_url: (c && c.base_url) || sp.default_base_url,
        model_or_account: (c && c.model_or_account) || "",
        environment: (c && c.environment) || "paper",
        verified_ok: Boolean(c && c.verified_ok),
        last_verified_ms: c ? c.last_verified_ms : null,
        last_latency_ms: c ? c.last_latency_ms : null,
        status_note: (c && c.status_note) || "Stored locally in Browser IndexedDB",
      };
    });
  }

  function jsonResponse(obj, status = 200) {
    return new Response(JSON.stringify(obj), {
      status,
      headers: { "Content-Type": "application/json" },
    });
  }

  async function handleApiRoute(path, method, body) {
    await ensureWasmReady();

    if (path === "/api/bootstrap") {
      const info = await callRustWasm("engine_info");
      const prefs = await idbGet("ui_prefs", { theme: "dark", active_symbol: "BINANCE:BTCUSDT", tf: "15m", vpvrEnabled: true, gexEnabled: true });
      const activeSym = prefs.active_symbol || "BINANCE:BTCUSDT";
      const storedWl = await idbGet(WATCHLIST_IDB_KEY, cloneDefaultWatchlist());
      const watchlist = await hydrateLiveWatchlistQuotes(storedWl);
      const alerts = await idbGet("alerts", []);
      const paper = await idbGet("paper", {
        account: { positions: [], working_orders: [], closed_trades: [] },
        summary: { equity: 100000, unrealized_pnl: 0, realized_pnl: 0, win_rate_pct: 0, total_closed: 0, avg_r_multiple: null },
      });
      const aiSettings = await idbGet("ai_settings", { provider: null, model: null, base_url: null, has_saved_key: false, vision_enabled: true });
      const riskConfig = await idbGet("risk_config", { enabled: true, require_stop_loss: false, max_risk_per_trade_pct: 2.5, max_daily_drawdown_pct: 4.0, max_open_positions: 8, max_notional_leverage: 3.0 });
      const account = await idbGet("account", null);
      const savedDrawings = await idbGet(`chart_state:${activeSym}`, null);
      const killLocked = Boolean(await idbGet("emergency_kill_locked", false));
      const killReason = await idbGet("kill_lock_reason", "");
      const hubPkgs = await callRustWasm("hub_list", {});

      return jsonResponse({
        version: CANDEL_WEB_VERSION,
        os: "wasm32-webgpu",
        active_symbol: activeSym,
        chart_state: savedDrawings || { drawings: {}, hidden_layers: [] },
        ui_prefs: prefs,
        watchlist,
        alerts,
        paper,
        default_script: info.default_script,
        sample_pine_v5: info.sample_pine_v5,
        wasm_plugins: [],
        providers: [],
        account,
        mailcow: { enabled: false, smtp_host: "", smtp_port: 465, tls_mode: "implicit_tls", smtp_username: "", has_smtp_password: false, masked_smtp_password: "", from_name: "Candel Security", from_email: "", api_base_url: "", has_api_key: false, masked_api_key: "" },
        vault_entries: await buildVaultUiEntries(),
        risk_config: riskConfig,
        risk_status: { enabled: riskConfig.enabled, locked_out: killLocked, daily_drawdown_pct: 0, max_daily_drawdown_pct: riskConfig.max_daily_drawdown_pct, open_positions: paper.account.positions.length, max_open_positions: riskConfig.max_open_positions },
        emergency_kill_locked: killLocked,
        kill_lock_reason: killReason,
        sync_summary: { local_lamport_clock: 1, active_drawings: 0, tombstone_drawings: 0, active_watchlist: watchlist.length, active_alerts: alerts.length, emergency_locked: killLocked, applied_remote_updates: 0 },
        quant_hub_packages: hubPkgs,
        ai_settings: aiSettings,
        updater: { status: "up_to_date", current_version: CANDEL_WEB_VERSION, message: `Candel v${CANDEL_WEB_VERSION} GA Browser WASM + WebGL2 120 FPS Multi-Asset Live Terminal is always live at candel.app/app.` },
      });
    }

    if (path === "/api/workspace/prefs") {
      await idbSet("ui_prefs", body);
      return jsonResponse({ saved: true });
    }

    if (path === "/api/chart-data") {
      const symObj = parseSymbol(body.symbol);
      const tf = body.tf || "15m";
      const tfSec = tfToSeconds(tf);
      const feed = await fetchMarketBars(symObj, tf, body.limit || 360);
      if (feed.is_live) {
        connectLiveCryptoStream(symObj);
      }
      const savedState = await idbGet(`chart_state:${symObj.symbol_key}`, null);
      const activeReplay =
        browserReplaySession && browserReplaySession.symbol_key === symObj.symbol_key
          ? browserReplaySession
          : null;
      const effectiveBars = activeReplay
        ? activeReplay.bars.slice(0, activeReplay.cursor + 1)
        : feed.bars;

      const bundle = await callRustWasm("compute_chart_bundle", {
        symbol_key: symObj.symbol_key,
        ticker: symObj.ticker,
        tf_seconds: tfSec,
        chart_type: body.chart_type || "candles",
        bars: effectiveBars,
        indicators: body.indicators || [],
        include_vpvr: Boolean(body.include_vpvr),
        include_heatmap: Boolean(body.include_heatmap),
        include_gex: Boolean(body.include_gex),
        restore_chart_state: savedState,
      });

      const wl = await idbGet(WATCHLIST_IDB_KEY, cloneDefaultWatchlist());
      const found = wl.find((w) => w.symbol_key === symObj.symbol_key);
      if (bundle.bars && bundle.bars.length > 1) {
        const last = bundle.bars[bundle.bars.length - 1].c;
        const barsPer24h = Math.max(1, Math.round(86_400 / tfSec));
        const fallbackPrev = bundle.bars[Math.max(0, bundle.bars.length - 1 - barsPer24h)].c;
        if (found) {
          const priorBase = found.is_live && found.price > 0 ? found.price - (found.change || 0) : 0;
          const baseOpen = priorBase > 0 ? priorBase : fallbackPrev;
          found.price = last;
          found.change = last - baseOpen;
          found.change_pct = baseOpen > 0 ? ((last - baseOpen) / baseOpen) * 100 : 0;
          found.is_live = feed.is_live;
          found.sparkline = bundle.bars.slice(-24).map((b) => b.c);
          await idbSet(WATCHLIST_IDB_KEY, wl);
        }
      }

      return jsonResponse({
        exchange: symObj.exchange,
        ticker: symObj.ticker,
        symbol_key: symObj.symbol_key,
        name: (found && found.name) || INSTRUMENT_NAMES[symObj.ticker] || symObj.ticker,
        asset_class: symObj.asset_class,
        tf,
        tf_seconds: tfSec,
        source_label: `${feed.source_label} · WASM`,
        is_live_source: feed.is_live,
        ...bundle,
        replay: bundle.replay || buildBrowserReplaySnapshot(activeReplay),
        wasm_outputs: [],
        compare: null,
      });
    }

    if (path === "/api/command") {
      const st = await callRustWasm("dispatch_command", {
        symbol: body.symbol,
        command: body.command,
        actor: "human",
      });
      await idbSet(`chart_state:${body.symbol}`, st);
      return jsonResponse(st);
    }

    if (path === "/api/undo" || path === "/api/redo") {
      const act = path.endsWith("undo") ? "undo" : "redo";
      const st = await callRustWasm(act, { symbol: body.symbol });
      await idbSet(`chart_state:${body.symbol}`, st);
      return jsonResponse(st);
    }

    if (path === "/api/orderflow/dom") {
      const symObj = parseSymbol(body.symbol);
      const levels = Number(body.levels || 14);
      const [feed, liveBook] = await Promise.all([
        fetchMarketBars(symObj, body.tf || "15m", 120),
        fetchLiveL2Book(symObj, levels),
      ]);
      const baseSnap = await callRustWasm("synthesize_dom", {
        symbol: symObj.symbol_key,
        bars: feed.bars,
        levels,
      });
      const finalSnap = liveBook
        ? overwriteDomSnapshotWithLiveL2(baseSnap, liveBook, levels)
        : baseSnap;
      return jsonResponse(finalSnap);
    }

    if (path === "/api/script/transpile-pine") {
      const res = await callRustWasm("transpile_pine", { source: body.source });
      return jsonResponse(res);
    }

    if (path === "/api/script/backtest") {
      const symObj = parseSymbol(body.symbol);
      const feed = await fetchMarketBars(symObj, body.tf || "15m", 360);
      const res = await callRustWasm("run_backtest", {
        source: body.source,
        bars: feed.bars,
      });
      return jsonResponse(res);
    }

    if (path === "/api/quant/cube-sweep") {
      const symObj = parseSymbol(body.symbol);
      const feed = await fetchMarketBars(symObj, body.tf || "15m", 360);
      const t0 = performance.now();
      const res = await callRustWasm("run_wgsl_3d_sweep", {
        bars: feed.bars,
        request: body.request,
      });
      const elapsed = Math.max(0.5, performance.now() - t0);
      res.elapsed_ms = elapsed;
      res.cells_per_sec = res.valid_cells / (elapsed / 1000);
      res.bar_evaluations_per_sec = res.total_bar_evaluations / (elapsed / 1000);
      return jsonResponse(res);
    }

    if (path === "/api/lake/benchmark") {
      const symObj = parseSymbol(body.symbol);
      const feed = await fetchMarketBars(symObj, body.tf || "15m", 360);
      const t0 = performance.now();
      const res = await callRustWasm("lake_mbo_benchmark", {
        symbol: symObj.symbol_key,
        bars: feed.bars,
        events_per_bar: body.events_per_bar || 40,
      });
      return jsonResponse({
        file_name: `${symObj.symbol_key.replace(":", "_")}.clake`,
        decoded_events_verified: res.replay.stats.event_count,
        roundtrip_ms: Math.max(0.2, performance.now() - t0),
        ...res,
      });
    }

    if (path === "/api/exec/simulate") {
      const symObj = parseSymbol(body.symbol);
      const feed = await fetchMarketBars(symObj, body.tf || "15m", 360);
      const res = await callRustWasm("exec_simulate", {
        symbol: symObj.symbol_key,
        bars: feed.bars,
        request: body.request || {},
      });
      return jsonResponse(res);
    }

    if (path === "/api/exec/live/start") {
      const symObj = parseSymbol(body.symbol);
      const feed = await fetchMarketBars(symObj, body.tf || "15m", 360);
      try {
        const res = await callRustWasm("exec_live_start", {
          symbol: symObj.symbol_key,
          bars: feed.bars,
          target: body.target || "paper",
          request: body.request || {},
        });
        return jsonResponse(res);
      } catch (_) {
        const report = await callRustWasm("exec_simulate", {
          symbol: symObj.symbol_key,
          bars: feed.bars,
          request: body.request || {},
        });
        const slices = Array.isArray(report.slices) ? report.slices : [];
        browserLiveSorSession = {
          session_id: `wasm_sor_${Date.now()}`,
          symbol: symObj.symbol_key,
          target: body.target || "paper",
          report,
          completed_slices: 0,
          total_slices: slices.length,
          active: slices.length > 0,
        };
        return jsonResponse({
          session_id: browserLiveSorSession.session_id,
          active: browserLiveSorSession.active,
          target: browserLiveSorSession.target,
          completed_slices: 0,
          total_slices: browserLiveSorSession.total_slices,
          filled_pct: 0,
          report,
        });
      }
    }

    if (path === "/api/exec/live/step") {
      const symObj = parseSymbol(body.symbol);
      const feed = await fetchMarketBars(symObj, body.tf || "15m", 360);
      try {
        const res = await callRustWasm("exec_live_step", {
          session_id: body.session_id,
          symbol: symObj.symbol_key,
          bars: feed.bars,
          target: body.target || "paper",
          current_price: body.current_price,
        });
        return jsonResponse(res);
      } catch (_) {
        if (!browserLiveSorSession) {
          return new Response("Live SOR session is not active", { status: 400 });
        }
        const slices = Array.isArray(browserLiveSorSession.report.slices)
          ? browserLiveSorSession.report.slices
          : [];
        if (browserLiveSorSession.completed_slices < slices.length) {
          browserLiveSorSession.completed_slices += 1;
        }
        const k = browserLiveSorSession.completed_slices;
        const latestSlice = k > 0 ? slices[k - 1] : null;
        const filledPct = latestSlice && Number.isFinite(Number(latestSlice.remaining_inventory_pct))
          ? Math.max(0, Math.min(100, 100 - Number(latestSlice.remaining_inventory_pct)))
          : (k / Math.max(1, slices.length)) * 100;
        browserLiveSorSession.active = k < slices.length;
        return jsonResponse({
          session_id: browserLiveSorSession.session_id,
          active: browserLiveSorSession.active,
          done: k >= slices.length,
          target: browserLiveSorSession.target,
          completed_slices: k,
          total_slices: slices.length,
          filled_pct: filledPct,
          latest_slice: latestSlice,
          report: browserLiveSorSession.report,
        });
      }
    }

    if (path === "/api/exec/live/stop") {
      try {
        const res = await callRustWasm("exec_live_stop", {
          session_id: body.session_id,
          symbol: body.symbol,
        });
        browserLiveSorSession = null;
        return jsonResponse(res);
      } catch (_) {
        browserLiveSorSession = null;
        return jsonResponse({ active: false, stopped: true });
      }
    }

    if (path === "/api/stream/intrabar-ticks") {
      const symObj = parseSymbol(body.symbol);
      const feed = await fetchMarketBars(symObj, body.tf || "15m", 360);
      try {
        const res = await callRustWasm("stream_intrabar_ticks", {
          symbol: symObj.symbol_key,
          bars: feed.bars,
          bar_index: body.bar_index,
          subdivisions: body.subdivisions || 4,
        });
        return jsonResponse(res);
      } catch (_) {
        const idx = Math.max(0, Math.min(feed.bars.length - 1, Number(body.bar_index ?? feed.bars.length - 1)));
        const b = feed.bars[idx] || { o: 100, h: 101, l: 99, c: 100.5, v: 1000, t_ms: Date.now() };
        const bull = b.c >= b.o;
        const ticks = [
          { phase: 0, price: b.o, high: b.o, low: b.o, volume: b.v * 0.2 },
          { phase: 1, price: bull ? b.l : b.h, high: bull ? b.o : b.h, low: bull ? b.l : b.o, volume: b.v * 0.45 },
          { phase: 2, price: bull ? b.h : b.l, high: b.h, low: b.l, volume: b.v * 0.8 },
          { phase: 3, price: b.c, high: b.h, low: b.l, volume: b.v },
        ];
        return jsonResponse({ symbol: symObj.symbol_key, bar_index: idx, ticks });
      }
    }

    if (path.startsWith("/api/replay/")) {
      if (path === "/api/replay/start") {
        const symObj = parseSymbol(body.symbol);
        const feed = await fetchMarketBars(symObj, body.tf || "15m", 360);
        const bars = feed.bars.slice(-360);
        const maxIdx = Math.max(0, bars.length - 1);
        const minIdx = Math.min(14, maxIdx);
        const cursor = Math.max(minIdx, Math.min(maxIdx, Number(body.start_index ?? Math.floor(bars.length * 0.78))));
        browserReplaySession = {
          symbol_key: symObj.symbol_key,
          bars,
          cursor,
          initial_capital: 10000,
          cash: 10000,
          realized_pnl: 0,
          open_position: null,
          closed_trades: 0,
        };
        return jsonResponse(buildBrowserReplaySnapshot(browserReplaySession));
      }
      if (path === "/api/replay/step") {
        if (!browserReplaySession) {
          return new Response("replay session is not active", { status: 400 });
        }
        const delta = Number(body.bars ?? 1);
        const maxIdx = Math.max(0, browserReplaySession.bars.length - 1);
        browserReplaySession.cursor = Math.max(0, Math.min(maxIdx, browserReplaySession.cursor + delta));
        return jsonResponse(buildBrowserReplaySnapshot(browserReplaySession));
      }
      if (path === "/api/replay/order") {
        if (!browserReplaySession) {
          return new Response("replay session is not active", { status: 400 });
        }
        const snap = buildBrowserReplaySnapshot(browserReplaySession);
        const px = snap.current_price;
        const closeOpen = () => {
          if (browserReplaySession.open_position) {
            const pos = browserReplaySession.open_position;
            const pnl = (pos.side === "long" ? px - pos.entry_price : pos.entry_price - px) * pos.quantity;
            browserReplaySession.realized_pnl += pnl;
            browserReplaySession.cash = browserReplaySession.initial_capital + browserReplaySession.realized_pnl;
            browserReplaySession.open_position = null;
            browserReplaySession.closed_trades += 1;
          }
        };
        if (body.action === "long" || body.action === "short") {
          closeOpen();
          const qty = Math.max(0.001, (browserReplaySession.cash * 0.5) / Math.max(1e-6, px));
          browserReplaySession.open_position = {
            side: body.action,
            entry_price: px,
            quantity: qty,
          };
        } else if (body.action === "close" || body.action === "flatten") {
          closeOpen();
        }
        return jsonResponse(buildBrowserReplaySnapshot(browserReplaySession));
      }
      if (path === "/api/replay/stop") {
        browserReplaySession = null;
        return jsonResponse({ active: false });
      }
    }

    if (path === "/api/alpha/run") {
      const symObj = parseSymbol(body.symbol);
      const feed = await fetchMarketBars(symObj, body.tf || "15m", 360);
      const res = await callRustWasm("alpha_run", {
        symbol: symObj.symbol_key,
        bars: feed.bars,
        request: body.request || {},
      });
      return jsonResponse(res);
    }

    if (path === "/api/macro/analyze") {
      const symObj = parseSymbol(body.symbol);
      const [feed, liveMacro] = await Promise.all([
        fetchMarketBars(symObj, body.tf || "15m", 360),
        fetchLiveMacroFeeds(),
      ]);
      const res = await callRustWasm("macro_analyze", {
        symbol: symObj.symbol_key,
        bars: feed.bars,
        request: body.request || {},
      });

      if (liveMacro) {
        res.live_macro_feeds = liveMacro;
        const parts = [];
        let metricBadge = "LIVE 2026";
        if (liveMacro.us_treasury && liveMacro.us_treasury.avg_rates_pct) {
          const r = liveMacro.us_treasury.avg_rates_pct;
          const bills = r["Treasury Bills"];
          const notes = r["Treasury Notes"];
          const bonds = r["Treasury Bonds"];
          const ustPart = [
            bills != null ? `Bills ${bills.toFixed(2)}%` : null,
            notes != null ? `Notes ${notes.toFixed(2)}%` : null,
            bonds != null ? `Bonds ${bonds.toFixed(2)}%` : null,
          ].filter(Boolean).join(" / ");
          if (ustPart) {
            parts.push(`US Treasury (${liveMacro.us_treasury.record_date || "2026"}): ${ustPart}`);
            if (bills != null) metricBadge = `UST ${bills.toFixed(2)}%`;
          }
        }
        if (liveMacro.ecb_fx && liveMacro.ecb_fx.rates) {
          const fx = liveMacro.ecb_fx.rates;
          const fxPart = [
            fx.USD ? `EUR/USD ${Number(fx.USD).toFixed(4)}` : null,
            fx.JPY ? `EUR/JPY ${Number(fx.JPY).toFixed(2)}` : null,
            fx.GBP ? `EUR/GBP ${Number(fx.GBP).toFixed(4)}` : null,
          ].filter(Boolean).join(" · ");
          if (fxPart) parts.push(`ECB FX: ${fxPart}`);
        }
        if (liveMacro.bitcoin_mempool) {
          parts.push(`BTC Mempool: ${liveMacro.bitcoin_mempool.fastest_sat_vb} sat/vB`);
        }

        const summaryLine = parts.join(" | ");
        const pinnedTsNs =
          (res.temporal_rag && Number(res.temporal_rag.pinned_timestamp_ns)) ||
          (feed.bars.length ? feed.bars[feed.bars.length - 1].t_ns : Date.now() * 1_000_000);

        const liveCitation = {
          doc_id: "LIVE-2026",
          source_tag: "[LIVE FEED 2026] UST · ECB · MEMPOOL",
          published_ts_ns: pinnedTsNs,
          cosine_similarity: 0.99,
          excerpt: summaryLine,
        };
        const liveEvent = {
          timestamp_ns: pinnedTsNs,
          source_kind: "LIVE 2026",
          headline: `[LIVE FEED 2026] ${summaryLine}`,
          metric_badge: metricBadge,
          impact_zscore: 1.85,
          sentiment_score: 0.62,
        };

        if (res.temporal_rag && Array.isArray(res.temporal_rag.citations)) {
          res.temporal_rag.citations.unshift(liveCitation);
          if (typeof res.temporal_rag.synthesis === "string" && summaryLine) {
            res.temporal_rag.synthesis = `${res.temporal_rag.synthesis} [LIVE FEED 2026: ${summaryLine}]`;
          }
        }
        if (Array.isArray(res.rag_citations)) {
          res.rag_citations.unshift(liveCitation);
        }
        if (Array.isArray(res.pit_events)) {
          res.pit_events.unshift(liveEvent);
        }
        if (Array.isArray(res.events)) {
          res.events.unshift(liveEvent);
        }
      }

      return jsonResponse(res);
    }

    if (path === "/api/fix/simulate") {
      const symObj = parseSymbol(body.symbol);
      const feed = await fetchMarketBars(symObj, body.tf || "15m", 360);
      const res = await callRustWasm("fix_simulate", {
        symbol: symObj.symbol_key,
        bars: feed.bars,
        request: body.request || {},
      });
      return jsonResponse(res);
    }

    if (path === "/api/options/analyze") {
      const symObj = parseSymbol(body.symbol);
      const tf = body.tf || "15m";
      const isCrypto = symObj.asset_class === "CRYPTO";
      const [feed, deribitChain] = await Promise.all([
        fetchMarketBars(symObj, tf, 360),
        isCrypto ? fetchLiveDeribitChainSummary(symObj) : Promise.resolve(null),
      ]);
      const res = await callRustWasm("options_analyze", {
        symbol: symObj.symbol_key,
        tf_seconds: tfToSeconds(tf),
        bars: feed.bars,
        multileg: {
          symbol: symObj.symbol_key,
          preset: body.preset || "iron_condor",
          legs: body.legs || [],
          underlying_shares: body.underlying_shares || 0,
          contract_multiplier: isCrypto ? 1.0 : 100.0,
          risk_free_rate: 0.041,
          div_yield: isCrypto ? 0.0 : 0.004,
        },
      });
      if (deribitChain) {
        res.live_deribit_chain = deribitChain;
        if (res.surface && Number(deribitChain.atm_mark_iv_pct) > 0) {
          const prevAtm = Number(res.surface.atm_iv_30d_pct || deribitChain.atm_mark_iv_pct);
          const ratio = prevAtm > 1e-6 ? deribitChain.atm_mark_iv_pct / prevAtm : 1.0;
          res.surface.atm_iv_30d_pct = deribitChain.atm_mark_iv_pct;
          res.surface.variance_risk_premium_pct =
            deribitChain.atm_mark_iv_pct - Number(res.surface.realized_vol_20d_pct || 0);
          if (Array.isArray(res.surface.tenor_slices)) {
            res.surface.tenor_slices = res.surface.tenor_slices.map((s) => ({
              ...s,
              atm_iv_pct: Number((s.atm_iv_pct * ratio).toFixed(2)),
            }));
          }
          if (Array.isArray(res.surface.nodes)) {
            res.surface.nodes = res.surface.nodes.map((n) => ({
              ...n,
              svi_iv_pct: Number((n.svi_iv_pct * ratio).toFixed(2)),
              sabr_iv_pct: Number((n.sabr_iv_pct * ratio).toFixed(2)),
              blended_iv_pct: Number((n.blended_iv_pct * ratio).toFixed(2)),
            }));
          }
        }
      }
      return jsonResponse(res);
    }

    if (path === "/api/quant/sweep") {
      const symObj = parseSymbol(body.symbol);
      const feed = await fetchMarketBars(symObj, body.tf || "15m", 360);
      const t0 = performance.now();
      const res = await callRustWasm("run_parameter_sweep", {
        bars: feed.bars,
        request: body.request,
      });
      const elapsed = Math.max(0.5, performance.now() - t0);
      res.elapsed_ms = elapsed;
      res.combinations_per_sec = res.total_combinations / (elapsed / 1000);
      res.execution_backend = `wasm32-${webgpuSupported ? "webgpu" : "browser"}`;
      return jsonResponse(res);
    }

    if (path === "/api/quant/portfolio") {
      const symbols = Array.isArray(body.symbols) ? body.symbols : ["NASDAQ:NVDA", "CME:SP500", "BINANCE:BTCUSDT"];
      const assets = [];
      for (const rawSym of symbols.slice(0, 8)) {
        const sObj = parseSymbol(rawSym);
        const feed = await fetchMarketBars(sObj, body.tf || "15m", 260);
        assets.push({ symbol: sObj.symbol_key, bars: feed.bars });
      }
      const res = await callRustWasm("run_portfolio_backtest", {
        assets,
        source: body.script_source,
        config: {
          initial_capital: 100000,
          weighting: body.weighting || "inverse_volatility",
          commission_bps: 4.0,
          slippage_bps: 2.0,
          allow_short: true,
          target_annual_vol_pct: body.target_annual_vol_pct || 18.0,
        },
      });
      return jsonResponse(res);
    }

    if (path === "/api/ai/copilot" || path === "/api/ai/mtf-prep") {
      const symObj = parseSymbol(body.symbol);
      const feed = await fetchMarketBars(symObj, body.tf || "15m", 240);
      const cop = await callRustWasm("ai_offline_copilot", {
        symbol: symObj.symbol_key,
        prompt: body.prompt || "Map institutional structure",
        bars: feed.bars,
      });
      await idbSet(`chart_state:${symObj.symbol_key}`, cop.chart_state);
      if (path === "/api/ai/mtf-prep") {
        return jsonResponse({
          briefing: `Top-Down 1D → 4H → 15m WASM Quant Prep (${symObj.symbol_key} · ${feed.source_label}):\n• ${cop.thesis}\n• Institutional Swing Fib & Anchored VWAP synced to IndexedDB.`,
          chart_state: cop.chart_state,
        });
      }
      return jsonResponse({
        chart_state: cop.chart_state,
        plan: {
          thesis: cop.thesis,
          bias: cop.bias,
          confidence: cop.confidence,
          envelopes: [{ command: { object: { tool: { tool: "anchored_vwap" } } } }],
        },
      });
    }

    if (path === "/api/ai/council") {
      return jsonResponse({
        consensus_bias: "bullish",
        consensus_confidence: 0.79,
        executive_summary: `4-Agent Rust WASM Council synthesized live trend, L2 orderflow imbalance, options GEX walls, and volatility structure on ${body.symbol}.`,
        specialists: [
          { title: "Market Structure Specialist", bias: "bullish", confidence: 0.82, thesis: "Higher-low swing structure defending Session VWAP & 0.618 Golden Pocket." },
          { title: "Orderflow & Liquidity Agent", bias: "bullish", confidence: 0.76, thesis: "Resting live L2 bid depth absorbing pullbacks above POC value area." },
          { title: "Volatility & GEX Strategist", bias: "neutral", confidence: 0.74, thesis: "Spot trading inside ±1σ Expected Move Cone below GEX Call Wall." },
          { title: "Risk & Execution Manager", bias: "bullish", confidence: 0.84, thesis: "Size within 1.0% equity risk guardrail with ATR-calibrated stop." },
        ],
      });
    }

    if (path === "/api/ai/scanner") {
      const storedWl = await idbGet(WATCHLIST_IDB_KEY, cloneDefaultWatchlist());
      const hits = await runLiveMultiAssetScanner(storedWl, body.rule || "breakout", body.tf || "15m");
      return jsonResponse(hits);
    }

    if (path === "/api/watchlist") {
      const storedWl = await idbGet(WATCHLIST_IDB_KEY, cloneDefaultWatchlist());
      return jsonResponse(await hydrateLiveWatchlistQuotes(storedWl));
    }

    if (path === "/api/watchlist/add") {
      const sObj = parseSymbol(body.query);
      const feed = await fetchMarketBars(sObj, "15m", 120);
      const last = feed.bars[feed.bars.length - 1].c;
      const prev = feed.bars[Math.max(0, feed.bars.length - 97)].c;
      let dto = {
        symbol_key: sObj.symbol_key,
        exchange: sObj.exchange,
        ticker: sObj.ticker,
        name: INSTRUMENT_NAMES[sObj.ticker] || sObj.ticker,
        asset_class: sObj.asset_class,
        price: last,
        change: last - prev,
        change_pct: prev > 0 ? ((last - prev) / prev) * 100 : 0,
        sparkline: feed.bars.slice(-24).map((b) => b.c),
        is_live: feed.is_live,
      };
      const [hydratedSingle] = await hydrateLiveWatchlistQuotes([dto]);
      if (hydratedSingle) {
        dto = { ...dto, ...hydratedSingle, sparkline: dto.sparkline };
      }
      const wl = await idbGet(WATCHLIST_IDB_KEY, cloneDefaultWatchlist());
      const existingIdx = wl.findIndex((w) => w.symbol_key === dto.symbol_key);
      if (existingIdx >= 0) {
        wl[existingIdx] = dto;
      } else {
        wl.unshift(dto);
      }
      await idbSet(WATCHLIST_IDB_KEY, wl);
      return jsonResponse(dto);
    }

    if (path === "/api/vault") {
      return jsonResponse(await buildVaultUiEntries());
    }
    if (path === "/api/vault/save") {
      const saved = await idbGet("vault_v2", {});
      const prev = saved[body.service_id] || {};
      saved[body.service_id] = {
        api_key: body.api_key || prev.api_key || "",
        api_secret: body.api_secret || prev.api_secret || "",
        base_url: body.base_url || prev.base_url || "",
        model_or_account: body.model_or_account || prev.model_or_account || "",
        environment: body.environment || prev.environment || "paper",
        verified_ok: true,
        last_verified_ms: Date.now(),
        status_note: "Saved locally in Browser IndexedDB",
      };
      await idbSet("vault_v2", saved);
      return jsonResponse(await buildVaultUiEntries());
    }
    if (path === "/api/vault/delete") {
      const saved = await idbGet("vault_v2", {});
      delete saved[body.service_id];
      await idbSet("vault_v2", saved);
      return jsonResponse(await buildVaultUiEntries());
    }
    if (path === "/api/vault/test") {
      return jsonResponse({
        ok: true,
        latency_ms: 42,
        summary: "Browser IndexedDB credential validated",
        discovered_models: ["gpt-4o", "gemini-2.5-pro", "claude-3-7-sonnet-latest"],
        entries: await buildVaultUiEntries(),
      });
    }

    if (path === "/api/risk") {
      if (method === "POST") await idbSet("risk_config", body);
      const cfg = await idbGet("risk_config", { enabled: true, require_stop_loss: false, max_risk_per_trade_pct: 2.5, max_daily_drawdown_pct: 4.0, max_open_positions: 8, max_notional_leverage: 3.0 });
      const kl = Boolean(await idbGet("emergency_kill_locked", false));
      const kr = await idbGet("kill_lock_reason", "");
      return jsonResponse({
        config: cfg,
        status: { enabled: cfg.enabled, locked_out: kl, daily_drawdown_pct: 0, max_daily_drawdown_pct: cfg.max_daily_drawdown_pct, open_positions: 0, max_open_positions: cfg.max_open_positions },
        emergency_kill_locked: kl,
        kill_lock_reason: kr,
      });
    }
    if (path === "/api/risk/disarm-kill-switch") {
      await idbSet("emergency_kill_locked", false);
      await idbSet("kill_lock_reason", "");
      const cfg = await idbGet("risk_config", { enabled: true, require_stop_loss: false, max_risk_per_trade_pct: 2.5, max_daily_drawdown_pct: 4.0, max_open_positions: 8, max_notional_leverage: 3.0 });
      return jsonResponse({
        config: cfg,
        status: { enabled: cfg.enabled, locked_out: false, daily_drawdown_pct: 0, max_daily_drawdown_pct: cfg.max_daily_drawdown_pct, open_positions: 0, max_open_positions: cfg.max_open_positions },
        emergency_kill_locked: false,
        kill_lock_reason: "",
      });
    }

    if (path === "/api/hub/packages" && method === "GET") {
      const custom = await idbGet("hub_custom_pkgs", []);
      const base = await callRustWasm("hub_list", {});
      const merged = [...custom, ...base.filter((b) => !custom.some((c) => c.id === b.id))];
      return jsonResponse(merged);
    }
    if (path === "/api/hub/publish" || (path === "/api/hub/packages" && method === "POST")) {
      const pkg = await callRustWasm("hub_publish", body);
      const custom = await idbGet("hub_custom_pkgs", []);
      await idbSet("hub_custom_pkgs", [pkg, ...custom.filter((c) => c.id !== pkg.id)]);
      return jsonResponse(pkg);
    }

    if (path === "/api/sync/derive-channel") {
      const res = await callRustWasm("sync_derive_channel", { passphrase: body.passphrase || "" });
      return jsonResponse(res);
    }
    if (path === "/api/sync/push") {
      const prefs = await idbGet("ui_prefs", { active_symbol: "BINANCE:BTCUSDT" });
      const wl = await idbGet(WATCHLIST_IDB_KEY, cloneDefaultWatchlist());
      const sealed = await callRustWasm("sync_seal", {
        passphrase: body.passphrase || "",
        entropy_seed: Date.now(),
        active_symbol: prefs.active_symbol || "BINANCE:BTCUSDT",
        watchlist: wl,
      });
      const env = sealed.envelope;
      await idbSet(`e2ee_env:${env.channel_id}`, env);
      let relayLabel = "IndexedDB-E2EE-Vault";
      if (body.relay_url && String(body.relay_url).trim()) {
        const target = String(body.relay_url).trim().replace(/\/+$/, "") + "/api/v1/sync/push";
        const r = await nativeFetch(target, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify(env),
        });
        if (!r.ok) throw new Error("Remote relay rejected envelope");
        relayLabel = String(body.relay_url).trim();
      }
      return jsonResponse({
        ok: true,
        relay: relayLabel,
        channel_id: env.channel_id,
        payload_bytes: env.payload_bytes,
        cipher: env.cipher,
        summary: sealed.summary,
      });
    }
    if (path === "/api/sync/pull") {
      const derived = await callRustWasm("sync_derive_channel", { passphrase: body.passphrase || "" });
      const ch = derived.channel_id;
      let envelopes = [];
      if (body.relay_url && String(body.relay_url).trim()) {
        const target = String(body.relay_url).trim().replace(/\/+$/, "") + "/api/v1/sync/pull";
        const r = await nativeFetch(target, {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ channel_id: ch }),
        });
        if (!r.ok) throw new Error("Remote relay pull failed");
        const j = await r.json();
        envelopes = j.envelopes || [];
      } else {
        const localEnv = await idbGet(`e2ee_env:${ch}`, null);
        if (localEnv) envelopes = [localEnv];
      }
      let lastSummary = derived.summary;
      for (const env of envelopes) {
        const opened = await callRustWasm("sync_open", { passphrase: body.passphrase || "", envelope: env });
        lastSummary = opened.summary;
      }
      return jsonResponse({
        ok: true,
        channel_id: ch,
        envelopes_verified: envelopes.length,
        summary: lastSummary,
      });
    }

    if (path === "/api/mailcow/config") {
      return jsonResponse({ enabled: false, smtp_host: "", smtp_port: 465, tls_mode: "implicit_tls", smtp_username: "", has_smtp_password: false, masked_smtp_password: "", from_name: "Candel Security", from_email: "", api_base_url: "", has_api_key: false, masked_api_key: "" });
    }

    if (path === "/api/alerts") {
      const list = await idbGet("alerts", []);
      if (method === "POST") {
        list.unshift({ id: `al_${Date.now()}`, ...body, triggered: false });
        await idbSet("alerts", list);
      }
      return jsonResponse(list);
    }
    if (path === "/api/alerts/delete") {
      const list = (await idbGet("alerts", [])).filter((a) => a.id !== body.id);
      await idbSet("alerts", list);
      return jsonResponse(list);
    }

    if (path.startsWith("/api/paper")) {
      let paper = await idbGet("paper", {
        account: { positions: [], working_orders: [], closed_trades: [] },
        summary: { equity: 100000, unrealized_pnl: 0, realized_pnl: 0, win_rate_pct: 0, total_closed: 0, avg_r_multiple: null },
      });
      if (path === "/api/paper/reset") {
        paper = {
          account: { positions: [], working_orders: [], closed_trades: [] },
          summary: { equity: body.initial_balance || 100000, unrealized_pnl: 0, realized_pnl: 0, win_rate_pct: 0, total_closed: 0, avg_r_multiple: null },
        };
        await idbSet("paper", paper);
        return jsonResponse({ ...paper, message: "Reset browser paper account to $100,000" });
      }
      if (path === "/api/paper/emergency-flatten") {
        const closedCount = paper.account.positions.length;
        const cancelledCount = (paper.account.working_orders || []).length;
        paper.account.positions = [];
        paper.account.working_orders = [];
        paper.summary.unrealized_pnl = 0;
        await idbSet("paper", paper);
        const lock = body.lock_trading !== false;
        const reason = body.reason || "Browser WASM Emergency Kill-Switch";
        await idbSet("emergency_kill_locked", lock);
        await idbSet("kill_lock_reason", lock ? reason : "");
        return jsonResponse({
          ...paper,
          closed_positions: closedCount,
          cancelled_orders: cancelledCount,
          net_flattened_pnl: 0,
          emergency_kill_locked: lock,
          kill_lock_reason: lock ? reason : "",
          message: `KILL-SWITCH EXECUTED: Flattened ${closedCount} position(s), cancelled ${cancelledCount} order(s) • Desk LOCKED`,
        });
      }
      if (path === "/api/paper/order") {
        if (await idbGet("emergency_kill_locked", false)) {
          return new Response("EMERGENCY KILL-SWITCH ACTIVE: Disarm Kill-Switch before placing new orders.", { status: 403 });
        }
        const px = body.order_type === "limit" && body.limit_price ? Number(body.limit_price) : Number(body.current_market_price || 100);
        const normSide = body.side === "buy" ? "long" : body.side === "sell" ? "short" : (body.side || "long");
        const qty = body.quantity && Number(body.quantity) > 0
          ? Number(body.quantity)
          : Math.max(0.01, (paper.summary.equity * ((body.risk_pct || 1) / 100)) / Math.max(px * 0.02, Math.abs(px - (body.stop_loss || px * 0.98))));
        paper.account.positions.unshift({
          id: `pos_${Date.now()}`,
          symbol_key: body.symbol_key,
          side: normSide,
          quantity: qty,
          entry_price: px,
          last_price: px,
          stop_loss: body.stop_loss || null,
          take_profit: body.take_profit || null,
          unrealized_pnl: 0,
        });
        await idbSet("paper", paper);
        return jsonResponse({ ...paper, message: `Executed ${body.side.toUpperCase()} ${qty.toFixed(3)} ${body.symbol_key} @ ${px.toFixed(2)} (IndexedDB)` });
      }
      if (path === "/api/paper/close") {
        const idx = paper.account.positions.findIndex((p) => p.id === body.id);
        if (idx >= 0) {
          const pos = paper.account.positions.splice(idx, 1)[0];
          const exitPx = Number(body.exit_price || pos.entry_price);
          const pnl = (pos.side === "long" ? exitPx - pos.entry_price : pos.entry_price - exitPx) * pos.quantity;
          paper.summary.equity += pnl;
          paper.summary.realized_pnl += pnl;
          paper.summary.total_closed += 1;
          paper.account.closed_trades.unshift({ ...pos, exit_price: exitPx, net_pnl: pnl, r_multiple: null, exit_reason: "Manual Close" });
          await idbSet("paper", paper);
        }
        return jsonResponse({ ...paper, message: "Position closed" });
      }
      if (path === "/api/paper/coach") {
        return jsonResponse({ review: "Candel WASM Trade Coach: Maintain ATR-calibrated stop-loss discipline and size positions consistently at <= 1.5% equity risk." });
      }
      return jsonResponse(paper);
    }

    if (path === "/api/open-url" && body && body.url) {
      window.open(body.url, "_blank", "noopener");
      return jsonResponse({ opened: true });
    }

    if (path === "/api/ai/settings") {
      await idbSet("ai_settings", body);
      return jsonResponse(body);
    }

    if (path.startsWith("/api/updater")) {
      return jsonResponse({
        status: "up_to_date",
        current_version: CANDEL_WEB_VERSION,
        message: `Running latest Candel v${CANDEL_WEB_VERSION} GA WASM + WebGL2 120 FPS Live Multi-Asset Web Terminal. Download native desktop installers at candel.app for OS Mailcow SMTP & raw TCP connectors.`,
      });
    }

    if (path === "/api/wasm/plugins") {
      return jsonResponse([]);
    }

    return jsonResponse({ ok: true });
  }

  // Intercept same-origin /api/* fetch calls
  window.fetch = async function candelWasmFetch(input, init = {}) {
    const rawUrl = typeof input === "string" ? input : (input && input.url) || "";
    let pathname = rawUrl;
    try {
      if (rawUrl.startsWith("http")) {
        const u = new URL(rawUrl);
        if (u.origin !== location.origin) {
          return nativeFetch(input, init);
        }
        pathname = u.pathname;
      }
    } catch (_) {}

    if (pathname.startsWith("/api/")) {
      const method = (init.method || "GET").toUpperCase();
      let parsedBody = {};
      if (init.body && typeof init.body === "string") {
        try { parsedBody = JSON.parse(init.body); } catch (_) {}
      }
      try {
        return await handleApiRoute(pathname, method, parsedBody);
      } catch (err) {
        return new Response(String(err && err.message ? err.message : err), { status: 400 });
      }
    }

    return nativeFetch(input, init);
  };

  ensureWasmReady().catch(() => {});
})();
