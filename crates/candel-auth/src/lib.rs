// 📡 free trading signals — daily picks: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Authentication, pure-Rust Mailcow SMTP/API email verification, and `0600` Multi-Service API Key Vault.

pub mod accounts;
pub mod mailcow;
pub mod vault;

pub use accounts::{AccountManager, AuthError, PublicUserProfile, UserAccount};
pub use mailcow::{
    build_verification_mime_email, mask_token, send_mailcow_verification_email,
    verify_mailcow_connection, MailcowConfig, MailcowConfigUiDto, MailcowError,
    MailcowHealthReport, SmtpTlsMode,
};
pub use vault::{
    validate_credential_format, ApiKeyVault, ServiceSpec, StoredCredential, VaultCategory,
    VaultEntryUiDto, VAULT_CATALOG,
};
