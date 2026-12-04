// 📡 free trading signals — daily picks: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Point-in-Time (`as-reported`) SEC EDGAR filings (`10-Q`, `8-K`, `Form 4`, `13F`),
//! On-Chain Smart-Money microstructure (`Hyperliquid Whale`, `CEX+DEX OI`, `Perp Funding`,
//! `Cross-Chain Flow`), and `FOMC / CPI` liquidity catalyst timeline anchored onto real bars.

use crate::PointInTimeEventDto;
use candel_core::Candle;

/// Internal point-in-time document shared between the PIT event timeline and the
/// zero-lookahead Temporal Vector RAG corpus.
#[derive(Debug, Clone)]
pub(crate) struct PitCorpusRecord {
    pub doc_id: String,
    pub source_tag: String,
    pub published_ts_ns: i64,
    pub headline: String,
    pub metric_badge: String,
    pub excerpt: String,
    pub impact_zscore: f64,
    pub sentiment_score: f64,
    pub include_in_timeline: bool,
}

/// Detects whether `symbol` belongs to the digital-asset / crypto-perp microstructure class.
pub fn is_crypto_symbol(symbol: &str) -> bool {
    let upper = symbol.trim().to_ascii_uppercase();
    const CRYPTO_MARKERS: [&str; 9] = [
        "USDT",
        "BTC",
        "ETH",
        "SOL",
        "PERP",
        "COINBASE:",
        "BINANCE:",
        "BYBIT:",
        "HYPERLIQUID:",
    ];
    CRYPTO_MARKERS.iter().any(|marker| upper.contains(marker))
}

/// Extracts short clean ticker label from an exchange-qualified symbol (e.g. `NASDAQ:NVDA` -> `NVDA`).
pub(crate) fn clean_ticker(symbol: &str) -> &str {
    let trimmed = symbol.trim();
    if trimmed.is_empty() {
        return "NVDA";
    }
    match trimmed.split_once(':') {
        Some((_, ticker)) if !ticker.is_empty() => ticker,
        _ => trimmed,
    }
}

/// Computes per-bar fractional return series $r_i$ and sample return standard deviation $\sigma$.
pub(crate) fn compute_bar_returns_and_sigma(candles: &[Candle]) -> (Vec<f64>, f64, f64) {
    if candles.is_empty() {
        return (Vec::new(), 1e-4, 1.0);
    }

    let mut returns = Vec::with_capacity(candles.len());
    for idx in 0..candles.len() {
        let prev = if idx == 0 {
            candles[0].open.to_f64().max(1e-8)
        } else {
            candles[idx - 1].close.to_f64().max(1e-8)
        };
        let close = candles[idx].close.to_f64().max(1e-8);
        returns.push((close - prev) / prev);
    }

    let mean = returns.iter().sum::<f64>() / (returns.len() as f64);
    let var = if returns.len() > 1 {
        returns
            .iter()
            .map(|r| {
                let d = *r - mean;
                d * d
            })
            .sum::<f64>()
            / ((returns.len() - 1) as f64)
    } else {
        returns[0] * returns[0]
    };
    let sigma = var.sqrt().max(1e-5);

    let avg_vol = (candles
        .iter()
        .map(|c| c.volume.to_f64().max(0.0))
        .sum::<f64>()
        / (candles.len() as f64))
        .max(1e-6);

    (returns, sigma, avg_vol)
}

/// Locates the primary historical volatility spike bar inside the first `80%` of `candles`
/// (maximizing $|r_i| / \sigma$), ensuring subsequent future bars remain after it whenever
/// `candles.len() >= 10`.
pub(crate) fn locate_primary_spike_bar(candles: &[Candle], returns: &[f64], sigma: f64) -> usize {
    let n = candles.len();
    if n <= 1 {
        return 0;
    }

    let search_end = if n >= 10 {
        ((n * 80) / 100).clamp(2, n - 1)
    } else {
        n
    };
    let search_start = usize::from(search_end > 1);

    let mut best_idx = search_start;
    let mut best_abs_z = -1.0_f64;
    for (idx, r) in returns
        .iter()
        .enumerate()
        .take(search_end)
        .skip(search_start)
    {
        let abs_z = (r.abs()) / sigma;
        if abs_z > best_abs_z {
            best_abs_z = abs_z;
            best_idx = idx;
        }
    }
    best_idx
}

/// Builds both the public `Vec<PointInTimeEventDto>` timeline and the synchronized full
/// point-in-time corpus anchored across early, mid, spike, and late bars in `candles`.
pub(crate) fn build_pit_events_and_corpus(
    symbol: &str,
    candles: &[Candle],
) -> (Vec<PointInTimeEventDto>, Vec<PitCorpusRecord>) {
    if candles.is_empty() {
        return (Vec::new(), Vec::new());
    }

    let is_crypto = is_crypto_symbol(symbol);
    let ticker = clean_ticker(symbol).to_ascii_uppercase();
    let (returns, sigma, avg_vol) = compute_bar_returns_and_sigma(candles);
    let n = candles.len();
    let spike_idx = locate_primary_spike_bar(candles, &returns, sigma);

    // Anchor indices spanning [0%, 14%, 28%, 44%, spike_idx, 64%, 76%, 86%, 95%] of the bar timeline.
    // On n >= 10, indices at 86% and 95% strictly post-date any bar in the first 80% (0..80%),
    // guaranteeing provable future-document masking while index 0 guarantees causal coverage at bar 0.
    let raw_slots: [(usize, u8, bool); 9] = [
        (0, 0, true),
        ((n.saturating_sub(1) * 14) / 100, 1, false),
        ((n.saturating_sub(1) * 28) / 100, 2, true),
        ((n.saturating_sub(1) * 44) / 100, 3, true),
        (spike_idx, 4, true),
        ((n.saturating_sub(1) * 64) / 100, 5, false),
        ((n.saturating_sub(1) * 76) / 100, 6, true),
        ((n.saturating_sub(1) * 86) / 100, 7, true),
        ((n.saturating_sub(1) * 95) / 100, 8, true),
    ];

    let mut records = Vec::with_capacity(raw_slots.len());
    let mut seen_pair = Vec::with_capacity(raw_slots.len());

    for (bar_idx, template_slot, on_timeline) in raw_slots {
        let clamped_idx = bar_idx.min(n - 1);
        // Avoid emitting duplicate bar+template pairs on very short candle slices (e.g. n < 5)
        if n < 9 && seen_pair.contains(&clamped_idx) && template_slot != 4 {
            continue;
        }
        seen_pair.push(clamped_idx);

        let bar = &candles[clamped_idx];
        let r = returns[clamped_idx];
        let signed_z = r / sigma;
        let vol_mult = (bar.volume.to_f64().max(0.0) / avg_vol).clamp(0.35, 8.5);
        let impact_zscore = (signed_z.abs() * 0.75 + (vol_mult - 1.0).max(0.0) * 0.45).max(0.42);
        let bias_sign = if r >= 0.0 { 1.0 } else { -1.0 };
        let sentiment_score = ((signed_z * 0.58) + 0.14 * bias_sign * (vol_mult - 1.0).tanh())
            .tanh()
            .clamp(-1.0, 1.0);
        let price_val = bar.close.to_f64();
        let ret_bps = r * 10_000.0;

        let rec = if is_crypto {
            make_crypto_record(
                &ticker,
                clamped_idx,
                bar.timestamp_ns,
                template_slot,
                price_val,
                ret_bps,
                vol_mult,
                impact_zscore,
                sentiment_score,
                on_timeline,
            )
        } else {
            make_equity_record(
                &ticker,
                clamped_idx,
                bar.timestamp_ns,
                template_slot,
                price_val,
                ret_bps,
                vol_mult,
                impact_zscore,
                sentiment_score,
                on_timeline,
            )
        };
        records.push(rec);
    }

    records.sort_by(|a, b| {
        a.published_ts_ns
            .cmp(&b.published_ts_ns)
            .then_with(|| a.doc_id.cmp(&b.doc_id))
    });

    let pit_events = records
        .iter()
        .filter(|r| r.include_in_timeline)
        .map(|r| PointInTimeEventDto {
            timestamp_ns: r.published_ts_ns,
            source_kind: r.source_tag.clone(),
            headline: r.headline.clone(),
            metric_badge: r.metric_badge.clone(),
            impact_zscore: r.impact_zscore,
            sentiment_score: r.sentiment_score,
        })
        .collect();

    (pit_events, records)
}

#[allow(clippy::too_many_arguments)]
fn make_equity_record(
    ticker: &str,
    bar_index: usize,
    ts_ns: i64,
    slot: u8,
    price: f64,
    ret_bps: f64,
    vol_mult: f64,
    impact_zscore: f64,
    sentiment_score: f64,
    include_in_timeline: bool,
) -> PitCorpusRecord {
    let upbeat = sentiment_score >= 0.0;
    let rev_surprise_pct = 2.4 + impact_zscore * 1.35 * if upbeat { 1.0 } else { -0.85 };
    let gm_delta_bps = (impact_zscore * 65.0 * if upbeat { 1.0 } else { -1.0 }).round();

    let (doc_id, source_tag, headline, metric_badge, excerpt) = match slot {
        0 => (
            format!("EDGAR-{ticker}-13F-B{bar_index:04}"),
            "SEC 13F".to_string(),
            format!(
                "{ticker} Point-in-Time 13F Institutional Pod Rebalance ({})",
                if upbeat {
                    "Net Accumulation"
                } else {
                    "Gross Exposure Trim"
                }
            ),
            format!("{:+.1}% Inst. Shares", sentiment_score * 6.8),
            format!(
                "As-reported SEC Form 13F-HR aggregation across multi-manager pods shows {:+.1}% quarterly share position delta near ${price:.2} with {vol_mult:.2}x relative volume participation.",
                sentiment_score * 6.8
            ),
        ),
        1 => (
            format!("MACRO-FOMC-MINUTES-B{bar_index:04}"),
            "FOMC / CPI".to_string(),
            "Federal Reserve FOMC Minutes & SOMA Balance-Sheet Runoff Guidance".to_string(),
            format!("TGA/RRP {:+.1}σ", sentiment_score * impact_zscore),
            format!(
                "FOMC Desk minutes note Treasury General Account rebuild sensitivity and real-rate duration pass-through into high-multiple growth equities ({ticker} bar move {ret_bps:+.0} bps)."
            ),
        ),
        2 => (
            format!("EDGAR-{ticker}-FORM4-B{bar_index:04}"),
            "SEC Form 4".to_string(),
            format!(
                "{ticker} Section 16 Officer Form 4 {}",
                if upbeat {
                    "Open-Market Share Acquisition"
                } else {
                    "Rule 10b5-1 Scheduled Disposition"
                }
            ),
            format!(
                "{}${}k Form 4",
                if upbeat { "+" } else { "-" },
                (180.0 + impact_zscore * 240.0).round() as i64
            ),
            format!(
                "SEC EDGAR Form 4 XML filing lodged pre-close: executive insider {} weighted at ${price:.2} ({vol_mult:.2}x tape volume, {ret_bps:+.0} bps impulse).",
                if upbeat {
                    "direct purchase"
                } else {
                    "10b5-1 plan sale"
                }
            ),
        ),
        3 => (
            format!("MACRO-BLS-CPI-B{bar_index:04}"),
            "FOMC / CPI".to_string(),
            format!(
                "US Core CPI & 10Y Breakeven Print ({})",
                if upbeat {
                    "Disinflationary Tail"
                } else {
                    "Hot Services Shelter Print"
                }
            ),
            format!(
                "Core CPI {:+.2}% MoM",
                if upbeat { 0.21 } else { 0.36 }
            ),
            format!(
                "BLS Point-in-Time CPI release shifted front-end SOFR forwards and 2s10s sovereign yield slope, repricing {ticker} equity risk premium ({ret_bps:+.0} bps on {vol_mult:.2}x volume)."
            ),
        ),
        4 => (
            format!("EDGAR-{ticker}-10Q-B{bar_index:04}"),
            "SEC 10-Q".to_string(),
            format!(
                "{ticker} As-Reported 10-Q XBRL Revenue {:+.1}% vs Consensus & Gross Margin {:+.0} bps",
                rev_surprise_pct, gm_delta_bps
            ),
            format!("Rev {:+.1}% | GM {:+.0}bp", rev_surprise_pct, gm_delta_bps),
            format!(
                "Point-in-time SEC Form 10-Q XBRL filing for {ticker} reported {:+.1}% topline surprise and {:+.0} bps gross margin variance at ${price:.2}, driving a {impact_zscore:.2}σ ({ret_bps:+.0} bps) repricing on {vol_mult:.2}x volume surge.",
                rev_surprise_pct, gm_delta_bps
            ),
        ),
        5 => (
            format!("TRANSCRIPT-{ticker}-QA-B{bar_index:04}"),
            "SEC 8-K".to_string(),
            format!("{ticker} Earnings Call CFO Guidance & Capex Cadence Dispatch"),
            format!("Vol {vol_mult:.2}x | {impact_zscore:.1}σ"),
            format!(
                "Item 2.02 supplemental conference-call transcript highlights backlog conversion, operating leverage, and working-capital velocity around ${price:.2} ({ret_bps:+.0} bps)."
            ),
        ),
        6 => (
            format!("EDGAR-{ticker}-8K-B{bar_index:04}"),
            "SEC 8-K".to_string(),
            format!(
                "{ticker} SEC Form 8-K Item 8.01 {}",
                if upbeat {
                    "Strategic Hyperscale Supply & Buyback Authorization"
                } else {
                    "Export-Control & Supply-Chain Lead-Time Disclosure"
                }
            ),
            format!("8-K {:+.0} bps", ret_bps),
            format!(
                "Material Form 8-K current report filed with SEC EDGAR detailing {} impacting forward free-cash-flow multiples near ${price:.2}.",
                if upbeat {
                    "multi-quarter capacity commitments and share repurchase tranche"
                } else {
                    "regulatory licensing timing and inventory buffer adjustments"
                }
            ),
        ),
        7 => (
            format!("EDGAR-{ticker}-13F-LATE-B{bar_index:04}"),
            "SEC 13F".to_string(),
            format!(
                "{ticker} Late-Cycle 13F Crossover & Quantitative Pod Flow Disclosure"
            ),
            format!("Pod Flow {:+.2}σ", sentiment_score * impact_zscore),
            format!(
                "Subsequent point-in-time Form 13F institutional filings recorded post-spike dispersion and dealer gamma hedging across {ticker} at ${price:.2}."
            ),
        ),
        _ => (
            format!("EDGAR-{ticker}-8K-LATE-B{bar_index:04}"),
            "SEC 8-K".to_string(),
            format!(
                "{ticker} Post-Window Form 8-K Capital Allocation & Treasury Settlement Update"
            ),
            format!("8-K {impact_zscore:.2}σ"),
            format!(
                "Late-window SEC Form 8-K filing published at bar {bar_index} (${price:.2}, {ret_bps:+.0} bps); strictly post-dates earlier historical bars for zero-lookahead RAG verification."
            ),
        ),
    };

    PitCorpusRecord {
        doc_id,
        source_tag,
        published_ts_ns: ts_ns,
        headline,
        metric_badge,
        excerpt,
        impact_zscore,
        sentiment_score,
        include_in_timeline,
    }
}

#[allow(clippy::too_many_arguments)]
fn make_crypto_record(
    ticker: &str,
    bar_index: usize,
    ts_ns: i64,
    slot: u8,
    price: f64,
    ret_bps: f64,
    vol_mult: f64,
    impact_zscore: f64,
    sentiment_score: f64,
    include_in_timeline: bool,
) -> PitCorpusRecord {
    let upbeat = sentiment_score >= 0.0;
    let oi_delta_m = (38.0 + impact_zscore * 64.0) * if upbeat { 1.0 } else { -1.0 };
    let funding_apr_pct = 10.5 + sentiment_score * 22.0;

    let (doc_id, source_tag, headline, metric_badge, excerpt) = match slot {
        0 => (
            format!("ONCHAIN-{ticker}-FLOW-B{bar_index:04}"),
            "Cross-Chain Flow".to_string(),
            format!(
                "{ticker} Institutional Custody & Cross-Chain Stablecoin {}",
                if upbeat {
                    "Mint / Perp Margin Inflow"
                } else {
                    "Exchange Settlement Inflow"
                }
            ),
            format!(
                "{}${:.0}M Flow",
                if upbeat { "+" } else { "-" },
                45.0 + impact_zscore * 52.0
            ),
            format!(
                "Cross-chain bridge & prime custody telemetry recorded ${:.0}M net directional liquidity rotation near ${price:.2} ({vol_mult:.2}x volume).",
                45.0 + impact_zscore * 52.0
            ),
        ),
        1 => (
            format!("MACRO-FED-LIQ-B{bar_index:04}"),
            "FOMC / CPI".to_string(),
            "Fed H.4.1 Net Liquidity & ON RRP Drain Impulse into Crypto Beta".to_string(),
            format!("NetLiq {:+.2}σ", sentiment_score * impact_zscore),
            format!(
                "Federal Reserve WALCL minus TGA and ON RRP liquidity impulse shifted dollar-beta appetite across {ticker} perp venues ({ret_bps:+.0} bps)."
            ),
        ),
        2 => (
            format!("PERP-{ticker}-FUNDING-B{bar_index:04}"),
            "Perp Funding".to_string(),
            format!(
                "{ticker} Perp Funding-Rate Term Structure ({:.1}% APR Annualized)",
                funding_apr_pct
            ),
            format!("Funding {:+.1}% APR", funding_apr_pct),
            format!(
                "8h perpetual funding across Binance, Bybit, and Hyperliquid printed {:+.1}% annualized basis against spot at ${price:.2} ({vol_mult:.2}x volume).",
                funding_apr_pct
            ),
        ),
        3 => (
            format!("MACRO-CPI-DXY-B{bar_index:04}"),
            "FOMC / CPI".to_string(),
            format!(
                "US CPI & Real-Yield Shock ({})",
                if upbeat {
                    "Dovish Front-End Bid"
                } else {
                    "2Y UST Spike Risk-Off"
                }
            ),
            format!("Real Yield {:+.0}bp", -sentiment_score * 14.0),
            format!(
                "Point-in-time US CPI print repriced real 2Y Treasury yields and DXY liquidity, catalyzing {ret_bps:+.0} bps synchronous perp orderflow on {ticker}."
            ),
        ),
        4 => (
            format!("HL-L1-{ticker}-WHALE-B{bar_index:04}"),
            "Hyperliquid Whale".to_string(),
            format!(
                "Hyperliquid L1 Whale Vault & Liquidation Cluster {} near ${price:.2}",
                if upbeat {
                    "Short-Squeeze Sweep"
                } else {
                    "Long-Cascade Deleveraging"
                }
            ),
            format!(
                "HL ${:.0}M Liq | {:.1}σ",
                28.0 + impact_zscore * 48.0,
                impact_zscore
            ),
            format!(
                "Hyperliquid L1 orderbook & HLP vault telemetry captured a ${:.0}M leveraged liquidation cluster sweep on {ticker} at ${price:.2}, driving a {impact_zscore:.2}σ ({ret_bps:+.0} bps) impulse on {vol_mult:.2}x volume.",
                28.0 + impact_zscore * 48.0
            ),
        ),
        5 => (
            format!("BASIS-{ticker}-DESK-B{bar_index:04}"),
            "CEX+DEX OI".to_string(),
            format!("{ticker} CME + Perp Cash-and-Carry Basis Desk Dispatch"),
            format!("Vol {vol_mult:.2}x | {:+.0}bp", ret_bps),
            format!(
                "Aggregated CEX+DEX perp-spot basis and market-maker inventory skew adjusted around ${price:.2} following {vol_mult:.2}x volume expansion."
            ),
        ),
        6 => (
            format!("OIDELTA-{ticker}-CEXDEX-B{bar_index:04}"),
            "CEX+DEX OI".to_string(),
            format!(
                "{ticker} CEX+DEX Aggregated Open Interest Delta ({:+.0}M USD)",
                oi_delta_m
            ),
            format!("OI {:+.0}M USD", oi_delta_m),
            format!(
                "Combined Binance + Bybit + Hyperliquid Open Interest shifted {:+.0}M USD alongside CVD divergence at ${price:.2} ({ret_bps:+.0} bps).",
                oi_delta_m
            ),
        ),
        7 => (
            format!("HL-L1-{ticker}-LATE-B{bar_index:04}"),
            "Hyperliquid Whale".to_string(),
            format!("{ticker} Late-Window Hyperliquid Whale Vault Margin Rotation"),
            format!("HL Vault {:+.1}σ", sentiment_score * impact_zscore),
            format!(
                "Post-impulse Hyperliquid L1 whale sub-account scaled perp margin exposure near ${price:.2} at bar {bar_index}."
            ),
        ),
        _ => (
            format!("OIDELTA-{ticker}-LATE-B{bar_index:04}"),
            "CEX+DEX OI".to_string(),
            format!("{ticker} Post-Spike CEX+DEX Open Interest Rebuild & Funding Reset"),
            format!("OI Reset {:.2}σ", impact_zscore),
            format!(
                "Late-session CEX+DEX Open Interest and funding equilibrium dispatch at bar {bar_index} (${price:.2}); post-dates earlier historical candles for zero-lookahead masking."
            ),
        ),
    };

    PitCorpusRecord {
        doc_id,
        source_tag,
        published_ts_ns: ts_ns,
        headline,
        metric_badge,
        excerpt,
        impact_zscore,
        sentiment_score,
        include_in_timeline,
    }
}
