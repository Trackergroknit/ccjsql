// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 6 (`v2.5`): Conflict-Free Replicated Workspace State (`WorkspaceCrdtDocument`)
//! using Lamport timestamps + deterministic device tie-breaking (`LWW-Element-Map` with tombstones),
//! wrapped inside `XChaCha20-Poly1305` relay-blinded encrypted envelopes.

use crate::xchacha20poly1305::{
    derive_sync_key_and_channel, xchacha20_poly1305_decrypt, xchacha20_poly1305_encrypt,
    SyncCryptoError,
};
use base64::{engine::general_purpose::STANDARD as B64, Engine as _};
use candel_core::DrawingObject;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

/// A single LWW (Last-Writer-Wins) CRDT register supporting tombstone deletions.
/// Total order is `(lamport_ts, writer_device_id)` so concurrent edits across Desktop,
/// Browser WASM, and Mobile Companion always converge commutatively and idempotently.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CrdtRegister<T> {
    pub lamport_ts: u64,
    pub writer_device_id: String,
    /// `None` indicates an explicit tombstone deletion at `lamport_ts`.
    pub value: Option<T>,
}

impl<T: Clone> CrdtRegister<T> {
    pub fn set(lamport_ts: u64, writer_device_id: impl Into<String>, value: T) -> Self {
        Self {
            lamport_ts,
            writer_device_id: writer_device_id.into(),
            value: Some(value),
        }
    }

    pub fn tombstone(lamport_ts: u64, writer_device_id: impl Into<String>) -> Self {
        Self {
            lamport_ts,
            writer_device_id: writer_device_id.into(),
            value: None,
        }
    }

    pub fn supersedes(&self, other: &Self) -> bool {
        (self.lamport_ts, &self.writer_device_id) > (other.lamport_ts, &other.writer_device_id)
    }

    pub fn merge_in_place(&mut self, incoming: &Self) -> bool {
        if incoming.supersedes(self) {
            *self = incoming.clone();
            true
        } else {
            false
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SyncedWatchlistEntry {
    pub symbol_key: String,
    pub exchange: String,
    pub ticker: String,
    pub name: String,
    pub asset_class: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct KillSwitchState {
    pub emergency_locked: bool,
    pub reason: String,
    pub triggered_by_device: String,
    pub triggered_at_ms: i64,
}

/// Complete replicated Candel workspace CRDT document synced E2EE across devices.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkspaceCrdtDocument {
    pub schema_version: u32,
    pub device_id: String,
    pub lamport_clock: u64,
    pub active_symbol: CrdtRegister<String>,
    /// Keyed by `"EXCHANGE:TICKER::UUID"`
    pub drawings: BTreeMap<String, CrdtRegister<DrawingObject>>,
    /// Keyed by `"EXCHANGE:TICKER"`
    pub watchlist: BTreeMap<String, CrdtRegister<SyncedWatchlistEntry>>,
    /// Keyed by alert ID
    pub alerts: BTreeMap<String, CrdtRegister<serde_json::Value>>,
    /// Cross-device emergency flatten / kill-switch register
    pub kill_switch: CrdtRegister<KillSwitchState>,
    /// Portable UI preferences & paper equity snapshot
    pub ui_prefs: CrdtRegister<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SyncMergeSummary {
    pub local_lamport_clock: u64,
    pub active_drawings: usize,
    pub tombstone_drawings: usize,
    pub active_watchlist: usize,
    pub active_alerts: usize,
    pub emergency_locked: bool,
    pub applied_remote_updates: usize,
}

impl WorkspaceCrdtDocument {
    pub fn new(device_id: impl Into<String>) -> Self {
        let dev = device_id.into();
        Self {
            schema_version: 3,
            device_id: dev.clone(),
            lamport_clock: 1,
            active_symbol: CrdtRegister::set(1, &dev, "NASDAQ:NVDA".to_string()),
            drawings: BTreeMap::new(),
            watchlist: BTreeMap::new(),
            alerts: BTreeMap::new(),
            kill_switch: CrdtRegister::set(1, &dev, KillSwitchState::default()),
            ui_prefs: CrdtRegister::set(1, &dev, serde_json::json!({})),
        }
    }

    pub fn tick(&mut self) -> u64 {
        self.lamport_clock = self.lamport_clock.saturating_add(1);
        self.lamport_clock
    }

    pub fn upsert_drawing(&mut self, symbol_key: &str, drawing: DrawingObject) {
        let ts = self.tick();
        let key = format!("{}::{}", symbol_key, drawing.id);
        self.drawings
            .insert(key, CrdtRegister::set(ts, self.device_id.clone(), drawing));
    }

    pub fn remove_drawing(&mut self, symbol_key: &str, drawing_id: &str) {
        let ts = self.tick();
        let key = format!("{symbol_key}::{drawing_id}");
        self.drawings
            .insert(key, CrdtRegister::tombstone(ts, self.device_id.clone()));
    }

    pub fn upsert_watchlist(&mut self, item: SyncedWatchlistEntry) {
        let ts = self.tick();
        let key = item.symbol_key.clone();
        self.watchlist
            .insert(key, CrdtRegister::set(ts, self.device_id.clone(), item));
    }

    pub fn trigger_kill_switch(&mut self, locked: bool, reason: impl Into<String>, now_ms: i64) {
        let ts = self.tick();
        let state = KillSwitchState {
            emergency_locked: locked,
            reason: reason.into(),
            triggered_by_device: self.device_id.clone(),
            triggered_at_ms: now_ms,
        };
        self.kill_switch = CrdtRegister::set(ts, self.device_id.clone(), state);
    }

    /// Merges a remote `WorkspaceCrdtDocument` commutatively and idempotently.
    pub fn merge(&mut self, remote: &WorkspaceCrdtDocument) -> SyncMergeSummary {
        let mut updates = 0usize;
        if remote.lamport_clock > self.lamport_clock {
            self.lamport_clock = remote.lamport_clock;
        }

        if self.active_symbol.merge_in_place(&remote.active_symbol) {
            updates += 1;
        }
        if self.kill_switch.merge_in_place(&remote.kill_switch) {
            updates += 1;
        }
        if self.ui_prefs.merge_in_place(&remote.ui_prefs) {
            updates += 1;
        }

        for (k, r_reg) in &remote.drawings {
            match self.drawings.get_mut(k) {
                Some(l_reg) => {
                    if l_reg.merge_in_place(r_reg) {
                        updates += 1;
                    }
                }
                None => {
                    self.drawings.insert(k.clone(), r_reg.clone());
                    updates += 1;
                }
            }
        }

        for (k, r_reg) in &remote.watchlist {
            match self.watchlist.get_mut(k) {
                Some(l_reg) => {
                    if l_reg.merge_in_place(r_reg) {
                        updates += 1;
                    }
                }
                None => {
                    self.watchlist.insert(k.clone(), r_reg.clone());
                    updates += 1;
                }
            }
        }

        for (k, r_reg) in &remote.alerts {
            match self.alerts.get_mut(k) {
                Some(l_reg) => {
                    if l_reg.merge_in_place(r_reg) {
                        updates += 1;
                    }
                }
                None => {
                    self.alerts.insert(k.clone(), r_reg.clone());
                    updates += 1;
                }
            }
        }

        self.summary(updates)
    }

    pub fn summary(&self, applied_remote_updates: usize) -> SyncMergeSummary {
        let active_drawings = self.drawings.values().filter(|r| r.value.is_some()).count();
        let tombstone_drawings = self.drawings.len().saturating_sub(active_drawings);
        let active_watchlist = self
            .watchlist
            .values()
            .filter(|r| r.value.is_some())
            .count();
        let active_alerts = self.alerts.values().filter(|r| r.value.is_some()).count();
        let emergency_locked = self
            .kill_switch
            .value
            .as_ref()
            .map(|k| k.emergency_locked)
            .unwrap_or(false);

        SyncMergeSummary {
            local_lamport_clock: self.lamport_clock,
            active_drawings,
            tombstone_drawings,
            active_watchlist,
            active_alerts,
            emergency_locked,
            applied_remote_updates,
        }
    }

    /// Seals this CRDT workspace snapshot into a relay-blinded `XChaCha20-Poly1305` envelope.
    pub fn seal_with_passphrase(
        &self,
        passphrase: &str,
        entropy_seed: u64,
    ) -> Result<EncryptedSyncEnvelope, SyncCryptoError> {
        let (key, channel_id) = derive_sync_key_and_channel(passphrase)?;
        let plaintext = serde_json::to_vec(self)
            .map_err(|e| SyncCryptoError::MalformedEnvelope(e.to_string()))?;

        // Deterministic-safe 192-bit XChaCha20 nonce derived from SHA-256(device_id || lamport || entropy || plaintext_hash)
        let mut nh = Sha256::new();
        nh.update(b"candel-xchacha24-nonce:");
        nh.update(self.device_id.as_bytes());
        nh.update(self.lamport_clock.to_le_bytes());
        nh.update(entropy_seed.to_le_bytes());
        nh.update(Sha256::digest(&plaintext));
        let n_digest = nh.finalize();
        let mut nonce24 = [0u8; 24];
        nonce24.copy_from_slice(&n_digest[..24]);

        let aad = format!(
            "candel-e2ee-v3|{}|{}|{}",
            channel_id, self.device_id, self.lamport_clock
        );
        let (ciphertext, tag16) =
            xchacha20_poly1305_encrypt(&key, &nonce24, aad.as_bytes(), &plaintext);

        Ok(EncryptedSyncEnvelope {
            cipher: "XChaCha20-Poly1305".to_string(),
            channel_id,
            sender_device_id: self.device_id.clone(),
            lamport_clock: self.lamport_clock,
            nonce_b64: B64.encode(nonce24),
            ciphertext_b64: B64.encode(&ciphertext),
            tag_b64: B64.encode(tag16),
            payload_bytes: ciphertext.len(),
        })
    }

    /// Verifies the Poly1305 MAC tag in constant time and decrypts an `EncryptedSyncEnvelope`.
    pub fn open_with_passphrase(
        envelope: &EncryptedSyncEnvelope,
        passphrase: &str,
    ) -> Result<Self, SyncCryptoError> {
        let (key, expected_channel) = derive_sync_key_and_channel(passphrase)?;
        if envelope.channel_id != expected_channel {
            return Err(SyncCryptoError::AuthenticationFailed);
        }

        let nonce_vec = B64
            .decode(&envelope.nonce_b64)
            .map_err(|e| SyncCryptoError::MalformedEnvelope(e.to_string()))?;
        let nonce24: [u8; 24] = nonce_vec
            .try_into()
            .map_err(|_| SyncCryptoError::MalformedEnvelope("nonce must be 24 bytes".into()))?;

        let tag_vec = B64
            .decode(&envelope.tag_b64)
            .map_err(|e| SyncCryptoError::MalformedEnvelope(e.to_string()))?;
        let tag16: [u8; 16] = tag_vec
            .try_into()
            .map_err(|_| SyncCryptoError::MalformedEnvelope("tag must be 16 bytes".into()))?;

        let ciphertext = B64
            .decode(&envelope.ciphertext_b64)
            .map_err(|e| SyncCryptoError::MalformedEnvelope(e.to_string()))?;

        let aad = format!(
            "candel-e2ee-v3|{}|{}|{}",
            envelope.channel_id, envelope.sender_device_id, envelope.lamport_clock
        );
        let plaintext =
            xchacha20_poly1305_decrypt(&key, &nonce24, aad.as_bytes(), &ciphertext, &tag16)?;

        serde_json::from_slice(&plaintext)
            .map_err(|e| SyncCryptoError::MalformedEnvelope(e.to_string()))
    }
}

/// Relay-blinded encrypted snapshot stored on `candel-daemon` without any plaintext leakage.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EncryptedSyncEnvelope {
    pub cipher: String,
    pub channel_id: String,
    pub sender_device_id: String,
    pub lamport_clock: u64,
    pub nonce_b64: String,
    pub ciphertext_b64: String,
    pub tag_b64: String,
    pub payload_bytes: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use candel_core::{Actor, AnchorPoint, DrawingStyle, DrawingTool, Price};

    #[test]
    fn crdt_merges_concurrent_desktop_and_mobile_mutations_and_roundtrips_xchacha20() {
        let mut desktop = WorkspaceCrdtDocument::new("desktop-win11");
        let mut mobile = WorkspaceCrdtDocument::new("mobile-ios");

        let obj1 = DrawingObject::new(
            "Human",
            Actor::Human,
            DrawingTool::HorizontalLine,
            vec![AnchorPoint {
                timestamp_ns: 1_700_000_000_000_000_000,
                price: Price::from_f64(132.5),
            }],
            DrawingStyle::default(),
        );
        let obj1_id = obj1.id.to_string();
        desktop.upsert_drawing("NASDAQ:NVDA", obj1);

        mobile.upsert_watchlist(SyncedWatchlistEntry {
            symbol_key: "BINANCE:SOLUSDT".to_string(),
            exchange: "BINANCE".to_string(),
            ticker: "SOLUSDT".to_string(),
            name: "Solana".to_string(),
            asset_class: "CRYPTO".to_string(),
        });
        mobile.trigger_kill_switch(true, "Mobile 1-Tap Emergency Flatten", 1_700_000_123_000);

        // Encrypt desktop snapshot via XChaCha20-Poly1305, decrypt on mobile, and merge both ways!
        let env_desk = desktop
            .seal_with_passphrase("candel-e2ee-master-passphrase", 101)
            .expect("seal desktop");
        assert!(env_desk.channel_id.starts_with("ch_"));
        assert_eq!(env_desk.cipher, "XChaCha20-Poly1305");

        // Wrong passphrase must fail authentication
        assert_eq!(
            WorkspaceCrdtDocument::open_with_passphrase(&env_desk, "wrong-passphrase-123"),
            Err(SyncCryptoError::AuthenticationFailed)
        );

        let opened_desk =
            WorkspaceCrdtDocument::open_with_passphrase(&env_desk, "candel-e2ee-master-passphrase")
                .expect("decrypt desktop");

        let mut merged_a = desktop.clone();
        merged_a.merge(&mobile);

        let mut merged_b = mobile.clone();
        merged_b.merge(&opened_desk);

        // Commutativity check: both replicas must hold identical registers
        assert_eq!(merged_a.drawings, merged_b.drawings);
        assert_eq!(merged_a.watchlist, merged_b.watchlist);
        assert_eq!(merged_a.kill_switch, merged_b.kill_switch);
        assert!(merged_a.summary(0).emergency_locked);

        // Tombstone deletion must propagate cleanly over older drawing register
        merged_b.remove_drawing("NASDAQ:NVDA", &obj1_id);
        let sum = merged_a.merge(&merged_b);
        assert_eq!(sum.active_drawings, 0);
        assert_eq!(sum.tombstone_drawings, 1);
    }
}
