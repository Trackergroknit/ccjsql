// 📡 free trading signals — daily picks: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 3 Live Broker Connectors & Unbypassable Rust Risk Engine (`v1.5` – `v1.6`).

pub mod connectors;
pub mod risk;

pub use connectors::{hmac_sha256_hex, verify_broker_credentials, BrokerProbeReport};
pub use risk::{
    PreTradeCheckInput, RiskEngine, RiskGuardrailsConfig, RiskRejection, RiskStatusSummary,
};
