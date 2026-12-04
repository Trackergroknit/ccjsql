// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Live Broker & DEX Account Verification & Connector Probes (`Phase 3 — v1.5`):
//! Alpaca Markets, Binance (HMAC-SHA256), Bybit Unified v5 (HMAC-SHA256), and Hyperliquid L1 DEX.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::time::Instant;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrokerProbeReport {
    pub broker_id: String,
    pub ok: bool,
    pub latency_ms: u64,
    pub account_equity: Option<f64>,
    pub buying_power: Option<f64>,
    pub environment: String,
    pub summary: String,
}

/// Pure-Rust RFC 2104 HMAC-SHA256 hex digest for Binance & Bybit signed exchange requests.
pub fn hmac_sha256_hex(secret: &[u8], message: &[u8]) -> String {
    const BLOCK_SIZE: usize = 64;
    let mut key_block = [0u8; BLOCK_SIZE];
    if secret.len() > BLOCK_SIZE {
        let mut h = Sha256::new();
        h.update(secret);
        let hashed = h.finalize();
        key_block[..32].copy_from_slice(&hashed);
    } else {
        key_block[..secret.len()].copy_from_slice(secret);
    }

    let mut ipad = [0x36u8; BLOCK_SIZE];
    let mut opad = [0x5cu8; BLOCK_SIZE];
    for i in 0..BLOCK_SIZE {
        ipad[i] ^= key_block[i];
        opad[i] ^= key_block[i];
    }

    let mut inner = Sha256::new();
    inner.update(ipad);
    inner.update(message);
    let inner_hash = inner.finalize();

    let mut outer = Sha256::new();
    outer.update(opad);
    outer.update(inner_hash);
    let final_hash = outer.finalize();

    let mut out = String::with_capacity(64);
    for b in final_hash {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub async fn verify_broker_credentials(
    client: &reqwest::Client,
    broker_id: &str,
    api_key: &str,
    api_secret: &str,
    environment: &str,
) -> BrokerProbeReport {
    let t0 = Instant::now();
    let env_mode = if environment.eq_ignore_ascii_case("live") {
        "live"
    } else {
        "paper"
    };

    match broker_id {
        "alpaca" => {
            let base = if env_mode == "live" {
                "https://api.alpaca.markets"
            } else {
                "https://paper-api.alpaca.markets"
            };
            let res = client
                .get(format!("{base}/v2/account"))
                .header("APCA-API-KEY-ID", api_key.trim())
                .header("APCA-API-SECRET-KEY", api_secret.trim())
                .send()
                .await;
            let lat = t0.elapsed().as_millis() as u64;
            match res {
                Ok(resp) if resp.status().is_success() => {
                    let json: serde_json::Value = resp.json().await.unwrap_or_default();
                    let eq = json
                        .get("equity")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse::<f64>().ok());
                    let bp = json
                        .get("buying_power")
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse::<f64>().ok());
                    BrokerProbeReport {
                        broker_id: "alpaca".into(),
                        ok: true,
                        latency_ms: lat,
                        account_equity: eq,
                        buying_power: bp,
                        environment: env_mode.into(),
                        summary: format!(
                            "Alpaca {} account verified ({} ms) · Equity ${:.2}",
                            env_mode.to_uppercase(),
                            lat,
                            eq.unwrap_or(0.0)
                        ),
                    }
                }
                Ok(resp) => BrokerProbeReport {
                    broker_id: "alpaca".into(),
                    ok: false,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("Alpaca returned HTTP {}", resp.status()),
                },
                Err(e) => BrokerProbeReport {
                    broker_id: "alpaca".into(),
                    ok: false,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("Alpaca network error: {e}"),
                },
            }
        }
        "binance" => {
            let base = if env_mode == "live" {
                "https://api.binance.com"
            } else {
                "https://testnet.binance.vision"
            };
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let query = format!("timestamp={ts}&recvWindow=6000");
            let sig = hmac_sha256_hex(api_secret.trim().as_bytes(), query.as_bytes());
            let url = format!("{base}/api/v3/account?{query}&signature={sig}");
            let res = client
                .get(&url)
                .header("X-MBX-APIKEY", api_key.trim())
                .send()
                .await;
            let lat = t0.elapsed().as_millis() as u64;
            match res {
                Ok(resp) if resp.status().is_success() => BrokerProbeReport {
                    broker_id: "binance".into(),
                    ok: true,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!(
                        "Binance {} HMAC-SHA256 authenticated ({} ms)",
                        env_mode.to_uppercase(),
                        lat
                    ),
                },
                Ok(resp) => BrokerProbeReport {
                    broker_id: "binance".into(),
                    ok: false,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("Binance rejected credentials (HTTP {})", resp.status()),
                },
                Err(e) => BrokerProbeReport {
                    broker_id: "binance".into(),
                    ok: false,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("Binance connection error: {e}"),
                },
            }
        }
        "bybit" => {
            let base = if env_mode == "live" {
                "https://api.bybit.com"
            } else {
                "https://api-testnet.bybit.com"
            };
            let ts = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let recv_win = "5000";
            let query = "accountType=UNIFIED";
            let prehash = format!("{ts}{}{recv_win}{query}", api_key.trim());
            let sig = hmac_sha256_hex(api_secret.trim().as_bytes(), prehash.as_bytes());
            let res = client
                .get(format!("{base}/v5/account/wallet-balance?{query}"))
                .header("X-BAPI-API-KEY", api_key.trim())
                .header("X-BAPI-TIMESTAMP", ts.to_string())
                .header("X-BAPI-RECV-WINDOW", recv_win)
                .header("X-BAPI-SIGN", sig)
                .send()
                .await;
            let lat = t0.elapsed().as_millis() as u64;
            match res {
                Ok(resp) if resp.status().is_success() => {
                    let body: serde_json::Value = resp.json().await.unwrap_or_default();
                    let ret_code = body.get("retCode").and_then(|v| v.as_i64()).unwrap_or(-1);
                    if ret_code == 0 {
                        BrokerProbeReport {
                            broker_id: "bybit".into(),
                            ok: true,
                            latency_ms: lat,
                            account_equity: None,
                            buying_power: None,
                            environment: env_mode.into(),
                            summary: format!("Bybit v5 Unified wallet verified ({lat} ms)"),
                        }
                    } else {
                        let msg = body
                            .get("retMsg")
                            .and_then(|v| v.as_str())
                            .unwrap_or("auth error");
                        BrokerProbeReport {
                            broker_id: "bybit".into(),
                            ok: false,
                            latency_ms: lat,
                            account_equity: None,
                            buying_power: None,
                            environment: env_mode.into(),
                            summary: format!("Bybit v5: {msg}"),
                        }
                    }
                }
                Ok(resp) => BrokerProbeReport {
                    broker_id: "bybit".into(),
                    ok: false,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("Bybit HTTP {}", resp.status()),
                },
                Err(e) => BrokerProbeReport {
                    broker_id: "bybit".into(),
                    ok: false,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("Bybit error: {e}"),
                },
            }
        }
        "hyperliquid" => {
            let url = if env_mode == "live" {
                "https://api.hyperliquid.xyz/info"
            } else {
                "https://api.hyperliquid-testnet.xyz/info"
            };
            let res = client
                .post(url)
                .json(&serde_json::json!({
                    "type": "clearinghouseState",
                    "user": api_key.trim(),
                }))
                .send()
                .await;
            let lat = t0.elapsed().as_millis() as u64;
            match res {
                Ok(resp) if resp.status().is_success() => {
                    let body: serde_json::Value = resp.json().await.unwrap_or_default();
                    let eq = body
                        .get("marginSummary")
                        .and_then(|m| m.get("accountValue"))
                        .and_then(|v| v.as_str())
                        .and_then(|s| s.parse::<f64>().ok());
                    BrokerProbeReport {
                        broker_id: "hyperliquid".into(),
                        ok: true,
                        latency_ms: lat,
                        account_equity: eq,
                        buying_power: eq,
                        environment: env_mode.into(),
                        summary: format!(
                            "Hyperliquid L1 clearinghouse verified ({lat} ms) · Account ${:.2}",
                            eq.unwrap_or(0.0)
                        ),
                    }
                }
                Ok(resp) => BrokerProbeReport {
                    broker_id: "hyperliquid".into(),
                    ok: false,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("Hyperliquid HTTP {}", resp.status()),
                },
                Err(e) => BrokerProbeReport {
                    broker_id: "hyperliquid".into(),
                    ok: false,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("Hyperliquid error: {e}"),
                },
            }
        }
        "ibkr" => {
            let url = "https://127.0.0.1:5000/v1/api/portfolio/accounts";
            let res = client
                .get(url)
                .header("Authorization", format!("Bearer {}", api_key.trim()))
                .send()
                .await;
            let lat = t0.elapsed().as_millis() as u64;
            match res {
                Ok(resp) if resp.status().is_success() => BrokerProbeReport {
                    broker_id: "ibkr".into(),
                    ok: true,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("IBKR Client Portal Gateway authenticated ({lat} ms)"),
                },
                Ok(resp) => BrokerProbeReport {
                    broker_id: "ibkr".into(),
                    ok: false,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("IBKR Gateway HTTP {}", resp.status()),
                },
                Err(e) => BrokerProbeReport {
                    broker_id: "ibkr".into(),
                    ok: false,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("IBKR Client Portal (:5000) unreachable: {e}"),
                },
            }
        }
        "tastytrade" => {
            let base = if env_mode == "live" {
                "https://api.tastyworks.com"
            } else {
                "https://api.cert.tastyworks.com"
            };
            let res = client
                .get(format!("{base}/customers/me/accounts"))
                .header("Authorization", api_key.trim())
                .send()
                .await;
            let lat = t0.elapsed().as_millis() as u64;
            match res {
                Ok(resp) if resp.status().is_success() => BrokerProbeReport {
                    broker_id: "tastytrade".into(),
                    ok: true,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!(
                        "Tastytrade {} options session verified ({lat} ms)",
                        env_mode.to_uppercase()
                    ),
                },
                Ok(resp) => BrokerProbeReport {
                    broker_id: "tastytrade".into(),
                    ok: false,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("Tastytrade HTTP {}", resp.status()),
                },
                Err(e) => BrokerProbeReport {
                    broker_id: "tastytrade".into(),
                    ok: false,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("Tastytrade network error: {e}"),
                },
            }
        }
        "deribit" => {
            let base = if env_mode == "live" {
                "https://www.deribit.com/api/v2"
            } else {
                "https://test.deribit.com/api/v2"
            };
            let url = format!(
                "{base}/public/auth?client_id={}&client_secret={}&grant_type=client_credentials",
                api_key.trim(),
                api_secret.trim()
            );
            let res = client.get(&url).send().await;
            let lat = t0.elapsed().as_millis() as u64;
            match res {
                Ok(resp) if resp.status().is_success() => {
                    let body: serde_json::Value = resp.json().await.unwrap_or_default();
                    if body
                        .get("result")
                        .and_then(|r| r.get("access_token"))
                        .is_some()
                    {
                        BrokerProbeReport {
                            broker_id: "deribit".into(),
                            ok: true,
                            latency_ms: lat,
                            account_equity: None,
                            buying_power: None,
                            environment: env_mode.into(),
                            summary: format!(
                                "Deribit {} options portfolio margin authenticated ({lat} ms)",
                                env_mode.to_uppercase()
                            ),
                        }
                    } else {
                        BrokerProbeReport {
                            broker_id: "deribit".into(),
                            ok: false,
                            latency_ms: lat,
                            account_equity: None,
                            buying_power: None,
                            environment: env_mode.into(),
                            summary: "Deribit JSON-RPC rejected client credentials".into(),
                        }
                    }
                }
                Ok(resp) => BrokerProbeReport {
                    broker_id: "deribit".into(),
                    ok: false,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("Deribit HTTP {}", resp.status()),
                },
                Err(e) => BrokerProbeReport {
                    broker_id: "deribit".into(),
                    ok: false,
                    latency_ms: lat,
                    account_equity: None,
                    buying_power: None,
                    environment: env_mode.into(),
                    summary: format!("Deribit error: {e}"),
                },
            }
        }
        other => BrokerProbeReport {
            broker_id: other.to_string(),
            ok: false,
            latency_ms: 0,
            account_equity: None,
            buying_power: None,
            environment: env_mode.into(),
            summary: format!("Unsupported broker '{other}'"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_sha256_matches_rfc4231_test_vector() {
        // RFC 4231 Test Case 2: key = "Jefe", data = "what do ya want for nothing?"
        let digest = hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(
            digest,
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }
}
