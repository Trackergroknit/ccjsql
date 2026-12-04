// 📡 free trading signals — daily picks: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Phase 6 (`v2.5` – `v3.0`):
//! - Pure-Rust `XChaCha20-Poly1305` Authenticated Encryption with Associated Data (`xchacha20poly1305`)
//! - Lamport-clocked Last-Writer-Wins Element-Map (`LWW-Element-Map`) Workspace CRDT (`crdt`)
//! - Content-addressed SHA-256 Open Quant Hub strategy & `.wasm` tear-sheet registry (`hub`)

pub mod crdt;
pub mod hub;
pub mod xchacha20poly1305;

pub use crdt::{
    CrdtRegister, EncryptedSyncEnvelope, KillSwitchState, SyncMergeSummary, SyncedWatchlistEntry,
    WorkspaceCrdtDocument,
};
pub use hub::{QuantHubKind, QuantHubPackage, QuantHubRegistry, TearSheetBadge};
pub use xchacha20poly1305::{
    derive_sync_key_and_channel, xchacha20_poly1305_decrypt, xchacha20_poly1305_encrypt,
    SyncCryptoError,
};
