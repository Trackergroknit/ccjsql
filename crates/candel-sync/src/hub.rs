// 📡 free trading signals — daily picks: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 6 (`v2.8`): Content-Addressed Open Quant Hub Registry (`QuantHubPackage`).
//! Every shared Candel Script strategy, Pine v5 script, and reproducible tear sheet
//! carries a canonical SHA-256 content hash over `(id, version, kind, source_code, dataset_tag)`
//! verified before installation.

use crate::xchacha20poly1305::hex_encode;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum QuantHubKind {
    CandelStrategy,
    PineV5Strategy,
    OrderflowSystem,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TearSheetBadge {
    pub oos_sharpe: f64,
    pub oos_return_pct: f64,
    pub max_drawdown_pct: f64,
    pub win_rate_pct: f64,
    pub deflated_sharpe_pct: f64,
    pub dataset_tag: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuantHubPackage {
    pub id: String,
    pub title: String,
    pub author: String,
    pub version: String,
    pub kind: QuantHubKind,
    pub description: String,
    pub tags: Vec<String>,
    pub source_code: String,
    pub tear_sheet: TearSheetBadge,
    pub sha256_hash: String,
    pub verified: bool,
}

impl QuantHubPackage {
    pub fn compute_canonical_sha256(
        id: &str,
        version: &str,
        kind: QuantHubKind,
        source_code: &str,
        dataset_tag: &str,
    ) -> String {
        let kind_str = match kind {
            QuantHubKind::CandelStrategy => "candel_strategy",
            QuantHubKind::PineV5Strategy => "pine_v5_strategy",
            QuantHubKind::OrderflowSystem => "orderflow_system",
        };
        let mut h = Sha256::new();
        h.update(b"candel-open-quant-hub-v3\n");
        h.update(id.trim().as_bytes());
        h.update(b"\n");
        h.update(version.trim().as_bytes());
        h.update(b"\n");
        h.update(kind_str.as_bytes());
        h.update(b"\n");
        h.update(dataset_tag.trim().as_bytes());
        h.update(b"\n");
        h.update(source_code.trim().as_bytes());
        hex_encode(&h.finalize())
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_signed(
        id: impl Into<String>,
        title: impl Into<String>,
        author: impl Into<String>,
        version: impl Into<String>,
        kind: QuantHubKind,
        description: impl Into<String>,
        tags: Vec<String>,
        source_code: impl Into<String>,
        tear_sheet: TearSheetBadge,
    ) -> Self {
        let id = id.into();
        let version = version.into();
        let source_code = source_code.into();
        let sha256_hash = Self::compute_canonical_sha256(
            &id,
            &version,
            kind,
            &source_code,
            &tear_sheet.dataset_tag,
        );
        Self {
            id,
            title: title.into(),
            author: author.into(),
            version,
            kind,
            description: description.into(),
            tags,
            source_code,
            tear_sheet,
            sha256_hash,
            verified: true,
        }
    }

    pub fn verify_integrity(&self) -> bool {
        let expected = Self::compute_canonical_sha256(
            &self.id,
            &self.version,
            self.kind,
            &self.source_code,
            &self.tear_sheet.dataset_tag,
        );
        expected.eq_ignore_ascii_case(&self.sha256_hash)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuantHubRegistry {
    packages: Vec<QuantHubPackage>,
}

impl Default for QuantHubRegistry {
    fn default() -> Self {
        Self::seeded()
    }
}

impl QuantHubRegistry {
    pub fn seeded() -> Self {
        let packages = vec![
            QuantHubPackage::new_signed(
                "kalman-vwap-regime-v3",
                "Kalman Trend + Session VWAP Institutional Breakout",
                "candel-quant-core",
                "3.0.0",
                QuantHubKind::CandelStrategy,
                "Combines fast/slow exponential smoothing with RSI momentum confirmation to ride high-ADX institutional session expansions.",
                vec!["Momentum".into(), "Equities".into(), "Crypto".into()],
                r##"// Open Quant Hub: Kalman-Inspired EMA 8/24 + RSI Regime Breakout
let fast = ema(close, 8)
let slow = ema(close, 24)
let mom = rsi(close, 14)

plot(fast, "Fast Regime 8", "#22d3ee")
plot(slow, "Anchor EMA 24", "#b4c5ff")

let bull = crossover(fast, slow) and mom > 48
let bear = crossunder(fast, slow) and mom < 52

signal_long(bull, "Hub: Bullish Regime Expansion")
signal_short(bear, "Hub: Bearish Regime Breakdown")"##,
                TearSheetBadge {
                    oos_sharpe: 1.92,
                    oos_return_pct: 34.8,
                    max_drawdown_pct: 5.4,
                    win_rate_pct: 61.5,
                    deflated_sharpe_pct: 89.4,
                    dataset_tag: "NVDA+BTC-15m-2025Q4..2026Q4".into(),
                },
            ),
            QuantHubPackage::new_signed(
                "ict-liquidity-sweep-fvg",
                "Liquidity Sweep & Mean-Reversion Absorption",
                "mahanytt-labs",
                "2.4.0",
                QuantHubKind::OrderflowSystem,
                "Fades 20-bar stop-hunt extremes when RSI compresses into exhaustion while defending the 50-bar institutional baseline.",
                vec!["Orderflow".into(), "Mean-Reversion".into()],
                r##"// Open Quant Hub: Stop-Hunt Sweep & Institutional Absorption
let r = rsi(close, 10)
let anchor = ema(close, 50)
let lo20 = lowest(low, 20)
let hi20 = highest(high, 20)

plot(anchor, "Institutional Baseline 50", "#14b897")
plot(hi20, "20-Bar Liquidity Pool High", "#f43f5e")
plot(lo20, "20-Bar Liquidity Pool Low", "#38bdf8")

signal_long(r < 33 and close > anchor * 0.965, "Hub: Bid Absorption Sweep Long")
signal_short(r > 67 and close < anchor * 1.035, "Hub: Ask Exhaustion Sweep Short")"##,
                TearSheetBadge {
                    oos_sharpe: 1.76,
                    oos_return_pct: 26.4,
                    max_drawdown_pct: 4.1,
                    win_rate_pct: 66.2,
                    deflated_sharpe_pct: 84.1,
                    dataset_tag: "SPY+ETH-15m-PurgedCPCV6".into(),
                },
            ),
            QuantHubPackage::new_signed(
                "pine-v5-bollinger-squeeze",
                "Pine v5 Volatility Squeeze & Band Reclaim",
                "open-pine-collective",
                "1.5.2",
                QuantHubKind::PineV5Strategy,
                "Native TradingView Pine Script v5 strategy ready for 1-click Candel transpilation and 500-path Monte Carlo validation.",
                vec!["Pine v5".into(), "Volatility".into()],
                r##"//@version=5
strategy("Open Quant Hub: Pine v5 Volatility Reclaim", overlay=true)
len = input.int(20, "Bollinger Length")
mult = input.float(2.0, "StdDev Multiplier")
[basis, upper, lower] = ta.bb(close, len, mult)
r = ta.rsi(close, 14)

plot(basis, title="Squeeze Basis", color=color.amber)
plot(upper, title="Upper 2SD", color=color.aqua)
plot(lower, title="Lower 2SD", color=color.purple)

if ta.crossover(close, lower) and r < 44
    strategy.entry("BB Reclaim Long", strategy.long)
if ta.crossunder(close, upper) and r > 56
    strategy.entry("BB Fade Short", strategy.short)"##,
                TearSheetBadge {
                    oos_sharpe: 1.64,
                    oos_return_pct: 21.9,
                    max_drawdown_pct: 4.8,
                    win_rate_pct: 59.8,
                    deflated_sharpe_pct: 79.6,
                    dataset_tag: "QQQ+SOL-1H-CPCV6".into(),
                },
            ),
            QuantHubPackage::new_signed(
                "asymmetric-turtle-donchian-20-10",
                "Asymmetric Turtle 20/10 Breakout Trend Follower",
                "candel-quant-core",
                "3.0.0",
                QuantHubKind::CandelStrategy,
                "Classic asymmetric 20-bar entry / 10-bar trailing channel breakout tuned for fat-tailed crypto and semiconductor trends.",
                vec!["Trend".into(), "Breakout".into(), "Portfolio".into()],
                r##"// Open Quant Hub: Asymmetric Donchian 20/10 Trend Engine
let entry_hi = highest(high, 20)
let exit_lo = lowest(low, 10)

plot(entry_hi, "Entry Channel 20", "#14b897")
plot(exit_lo, "Trailing Stop 10", "#f59e0b")

signal_long(close > entry_hi[1], "Hub: 20-Bar Asymmetric Breakout")
signal_short(close < exit_lo[1], "Hub: 10-Bar Trailing Exit / Flip")"##,
                TearSheetBadge {
                    oos_sharpe: 2.08,
                    oos_return_pct: 47.2,
                    max_drawdown_pct: 7.3,
                    win_rate_pct: 52.4,
                    deflated_sharpe_pct: 92.8,
                    dataset_tag: "BTC+SOL+NVDA-4H-WalkForward".into(),
                },
            ),
        ];
        Self { packages }
    }

    pub fn list(&self) -> Vec<QuantHubPackage> {
        self.packages
            .iter()
            .cloned()
            .map(|mut p| {
                p.verified = p.verify_integrity();
                p
            })
            .collect()
    }

    pub fn publish(&mut self, pkg: QuantHubPackage) -> Result<QuantHubPackage, String> {
        if !pkg.verify_integrity() {
            return Err("SHA-256 manifest verification failed".to_string());
        }
        self.packages.retain(|p| p.id != pkg.id);
        self.packages.insert(0, pkg.clone());
        Ok(pkg)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quant_hub_verifies_sha256_manifests_and_detects_tampered_scripts() {
        let mut reg = QuantHubRegistry::seeded();
        let list = reg.list();
        assert_eq!(list.len(), 4);
        assert!(list.iter().all(|p| p.verify_integrity() && p.verified));

        let mut tampered = list[0].clone();
        tampered.source_code.push_str("\n// injected");
        assert!(!tampered.verify_integrity());
        assert!(reg.publish(tampered).is_err());
    }
}
