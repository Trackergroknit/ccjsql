// 📡 Trading signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Account registration, PBKDF-HMAC-SHA256 password hashing, 6-digit Mailcow OTP verification,
//! session token management, and user profile preferences.

use crate::mailcow::MailcowConfig;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};
use thiserror::Error;
use uuid::Uuid;

const PBKDF_ITERATIONS: u32 = 100_000;
const OTP_TTL_MS: i64 = 10 * 60 * 1000; // 10 minutes
const MAX_OTP_ATTEMPTS: u8 = 5;

#[derive(Debug, Error)]
pub enum AuthError {
    #[error("invalid email address")]
    InvalidEmail,
    #[error("password must be at least 8 characters")]
    WeakPassword,
    #[error("an account with this email already exists — sign in instead")]
    EmailAlreadyExists,
    #[error("invalid email or password")]
    InvalidCredentials,
    #[error("email verification required — check your inbox for the 6-digit Mailcow code")]
    EmailNotVerified,
    #[error("verification code expired — click Resend Code")]
    OtpExpired,
    #[error("too many incorrect attempts — click Resend Code to generate a fresh code")]
    TooManyOtpAttempts,
    #[error("incorrect 6-digit verification code")]
    InvalidOtpCode,
    #[error("session expired or unauthorized")]
    Unauthorized,
    #[error("storage error: {0}")]
    Storage(String),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UserAccount {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub handle: String,
    pub avatar_color: String,
    pub timezone: String,
    pub sync_server_url: Option<String>,
    pub email_verified: bool,
    pub created_at_ms: i64,
    pub verified_at_ms: Option<i64>,
    password_salt_hex: String,
    password_hash_hex: String,
    pending_otp_hash: Option<String>,
    pending_otp_expires_ms: Option<i64>,
    pending_otp_attempts: u8,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PublicUserProfile {
    pub id: Uuid,
    pub email: String,
    pub display_name: String,
    pub handle: String,
    pub avatar_color: String,
    pub timezone: String,
    pub sync_server_url: Option<String>,
    pub email_verified: bool,
    pub created_at_ms: i64,
    pub verified_at_ms: Option<i64>,
}

impl UserAccount {
    pub fn to_public(&self) -> PublicUserProfile {
        PublicUserProfile {
            id: self.id,
            email: self.email.clone(),
            display_name: self.display_name.clone(),
            handle: self.handle.clone(),
            avatar_color: self.avatar_color.clone(),
            timezone: self.timezone.clone(),
            sync_server_url: self.sync_server_url.clone(),
            email_verified: self.email_verified,
            created_at_ms: self.created_at_ms,
            verified_at_ms: self.verified_at_ms,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct PersistedAuthDb {
    users: BTreeMap<String, UserAccount>,
    /// Session token SHA-256 -> user email
    sessions: BTreeMap<String, String>,
    active_session_token: Option<String>,
    mailcow: MailcowConfig,
}

#[derive(Debug, Clone)]
pub struct AccountManager {
    path: PathBuf,
}

impl AccountManager {
    pub fn new(path: impl AsRef<Path>) -> Self {
        Self {
            path: path.as_ref().to_path_buf(),
        }
    }

    fn load_db(&self) -> PersistedAuthDb {
        let Ok(raw) = fs::read_to_string(&self.path) else {
            return PersistedAuthDb::default();
        };
        serde_json::from_str(&raw).unwrap_or_default()
    }

    fn save_db(&self, db: &PersistedAuthDb) -> Result<(), AuthError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent).map_err(|e| AuthError::Storage(e.to_string()))?;
        }
        let encoded =
            serde_json::to_string_pretty(db).map_err(|e| AuthError::Storage(e.to_string()))?;
        let tmp = self.path.with_extension("json.tmp");
        fs::write(&tmp, encoded).map_err(|e| AuthError::Storage(e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600));
        }
        fs::rename(&tmp, &self.path).map_err(|e| AuthError::Storage(e.to_string()))?;
        Ok(())
    }

    pub fn mailcow_config(&self) -> MailcowConfig {
        self.load_db().mailcow
    }

    pub fn update_mailcow_config(
        &self,
        mut incoming: MailcowConfig,
        keep_existing_secrets_if_blank: bool,
    ) -> Result<MailcowConfig, AuthError> {
        let mut db = self.load_db();
        if keep_existing_secrets_if_blank {
            if incoming.smtp_password.trim().is_empty() {
                incoming.smtp_password = db.mailcow.smtp_password.clone();
            }
            if incoming
                .api_key
                .as_deref()
                .map(|s| s.trim().is_empty())
                .unwrap_or(true)
            {
                incoming.api_key = db.mailcow.api_key.clone();
            }
        }
        db.mailcow = incoming.clone();
        self.save_db(&db)?;
        Ok(incoming)
    }

    /// Returns the currently active signed-in desktop user profile (if any).
    pub fn active_profile(&self) -> Option<(PublicUserProfile, String)> {
        let db = self.load_db();
        let token = db.active_session_token.clone()?;
        let token_hash = sha256_hex(token.as_bytes());
        let email = db.sessions.get(&token_hash)?;
        let user = db.users.get(email)?;
        Some((user.to_public(), token))
    }

    /// Registers a new account (or refreshes OTP for an unverified pending registration)
    /// and returns `(PublicUserProfile, plain_6_digit_otp_for_mailcow)`.
    pub fn register_pending(
        &self,
        email_raw: &str,
        display_name_raw: &str,
        password: &str,
    ) -> Result<(PublicUserProfile, String), AuthError> {
        let email = normalize_email(email_raw)?;
        if password.chars().count() < 8 {
            return Err(AuthError::WeakPassword);
        }

        let mut db = self.load_db();
        if let Some(existing) = db.users.get(&email) {
            if existing.email_verified {
                return Err(AuthError::EmailAlreadyExists);
            }
        }

        let salt_hex = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        let pass_hash = pbkdf_sha256_hex(password, &salt_hex);
        let otp_code = generate_6_digit_otp();
        let otp_hash = sha256_hex(format!("{salt_hex}:{otp_code}").as_bytes());
        let now = now_ms();

        let display_name = if display_name_raw.trim().is_empty() {
            email.split('@').next().unwrap_or("Trader").to_string()
        } else {
            display_name_raw.trim().to_string()
        };
        let handle = display_name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect::<String>()
            .to_lowercase();

        let user = UserAccount {
            id: Uuid::new_v4(),
            email: email.clone(),
            display_name,
            handle: if handle.is_empty() {
                "trader".into()
            } else {
                handle
            },
            avatar_color: "#b4c5ff".into(),
            timezone: "Europe/Brussels".into(),
            sync_server_url: None,
            email_verified: false,
            created_at_ms: now,
            verified_at_ms: None,
            password_salt_hex: salt_hex,
            password_hash_hex: pass_hash,
            pending_otp_hash: Some(otp_hash),
            pending_otp_expires_ms: Some(now + OTP_TTL_MS),
            pending_otp_attempts: 0,
        };

        let pub_prof = user.to_public();
        db.users.insert(email, user);
        self.save_db(&db)?;
        Ok((pub_prof, otp_code))
    }

    /// Generates a fresh 6-digit verification OTP for an existing account.
    pub fn regenerate_otp(
        &self,
        email_raw: &str,
    ) -> Result<(PublicUserProfile, String), AuthError> {
        let email = normalize_email(email_raw)?;
        let mut db = self.load_db();
        let user = db
            .users
            .get_mut(&email)
            .ok_or(AuthError::InvalidCredentials)?;
        let otp_code = generate_6_digit_otp();
        user.pending_otp_hash = Some(sha256_hex(
            format!("{}:{otp_code}", user.password_salt_hex).as_bytes(),
        ));
        user.pending_otp_expires_ms = Some(now_ms() + OTP_TTL_MS);
        user.pending_otp_attempts = 0;
        let prof = user.to_public();
        self.save_db(&db)?;
        Ok((prof, otp_code))
    }

    /// Verifies the 6-digit Mailcow OTP code, marks the account verified, and starts an authenticated session.
    pub fn verify_email_otp(
        &self,
        email_raw: &str,
        code_raw: &str,
    ) -> Result<(PublicUserProfile, String), AuthError> {
        let email = normalize_email(email_raw)?;
        let code: String = code_raw.chars().filter(|c| c.is_ascii_digit()).collect();
        if code.len() != 6 {
            return Err(AuthError::InvalidOtpCode);
        }

        let mut db = self.load_db();
        let user = db
            .users
            .get_mut(&email)
            .ok_or(AuthError::InvalidCredentials)?;

        if user.pending_otp_attempts >= MAX_OTP_ATTEMPTS {
            return Err(AuthError::TooManyOtpAttempts);
        }
        let now = now_ms();
        let exp = user.pending_otp_expires_ms.unwrap_or(0);
        if now > exp {
            return Err(AuthError::OtpExpired);
        }

        let expected = user.pending_otp_hash.clone().unwrap_or_default();
        let candidate = sha256_hex(format!("{}:{code}", user.password_salt_hex).as_bytes());
        if !constant_time_eq(expected.as_bytes(), candidate.as_bytes()) {
            user.pending_otp_attempts += 1;
            let _ = self.save_db(&db);
            return Err(AuthError::InvalidOtpCode);
        }

        user.email_verified = true;
        user.verified_at_ms = Some(now);
        user.pending_otp_hash = None;
        user.pending_otp_expires_ms = None;
        user.pending_otp_attempts = 0;
        let prof = user.to_public();

        let token = format!(
            "cdl_sess_{}{}",
            Uuid::new_v4().simple(),
            Uuid::new_v4().simple()
        );
        db.sessions.insert(sha256_hex(token.as_bytes()), email);
        db.active_session_token = Some(token.clone());
        self.save_db(&db)?;
        Ok((prof, token))
    }

    pub fn login(
        &self,
        email_raw: &str,
        password: &str,
    ) -> Result<(PublicUserProfile, String), AuthError> {
        let email = normalize_email(email_raw)?;
        let mut db = self.load_db();
        let user = db.users.get(&email).ok_or(AuthError::InvalidCredentials)?;

        let candidate = pbkdf_sha256_hex(password, &user.password_salt_hex);
        if !constant_time_eq(user.password_hash_hex.as_bytes(), candidate.as_bytes()) {
            return Err(AuthError::InvalidCredentials);
        }
        if !user.email_verified {
            return Err(AuthError::EmailNotVerified);
        }

        let prof = user.to_public();
        let token = format!(
            "cdl_sess_{}{}",
            Uuid::new_v4().simple(),
            Uuid::new_v4().simple()
        );
        db.sessions.insert(sha256_hex(token.as_bytes()), email);
        db.active_session_token = Some(token.clone());
        self.save_db(&db)?;
        Ok((prof, token))
    }

    pub fn update_active_profile(
        &self,
        display_name: Option<String>,
        timezone: Option<String>,
        sync_server_url: Option<String>,
        avatar_color: Option<String>,
    ) -> Result<PublicUserProfile, AuthError> {
        let mut db = self.load_db();
        let token = db
            .active_session_token
            .clone()
            .ok_or(AuthError::Unauthorized)?;
        let email = db
            .sessions
            .get(&sha256_hex(token.as_bytes()))
            .cloned()
            .ok_or(AuthError::Unauthorized)?;
        let user = db.users.get_mut(&email).ok_or(AuthError::Unauthorized)?;

        if let Some(name) = display_name.filter(|s| !s.trim().is_empty()) {
            user.display_name = name.trim().to_string();
        }
        if let Some(tz) = timezone.filter(|s| !s.trim().is_empty()) {
            user.timezone = tz.trim().to_string();
        }
        if let Some(url) = sync_server_url {
            user.sync_server_url = if url.trim().is_empty() {
                None
            } else {
                Some(url.trim().to_string())
            };
        }
        if let Some(col) = avatar_color.filter(|s| s.starts_with('#')) {
            user.avatar_color = col;
        }
        let prof = user.to_public();
        self.save_db(&db)?;
        Ok(prof)
    }

    pub fn logout(&self) -> Result<(), AuthError> {
        let mut db = self.load_db();
        if let Some(tok) = db.active_session_token.take() {
            db.sessions.remove(&sha256_hex(tok.as_bytes()));
        }
        self.save_db(&db)
    }
}

fn normalize_email(raw: &str) -> Result<String, AuthError> {
    let clean = raw.trim().to_lowercase();
    let parts: Vec<&str> = clean.split('@').collect();
    if parts.len() != 2 || parts[0].is_empty() || !parts[1].contains('.') || clean.len() > 254 {
        return Err(AuthError::InvalidEmail);
    }
    Ok(clean)
}

fn pbkdf_sha256_hex(password: &str, salt: &str) -> String {
    let mut state = {
        let mut h = Sha256::new();
        h.update(salt.as_bytes());
        h.update(b":candel-auth-v1:");
        h.update(password.as_bytes());
        h.finalize()
    };
    for round in 1..PBKDF_ITERATIONS {
        let mut h = Sha256::new();
        h.update(state);
        h.update(round.to_le_bytes());
        h.update(password.as_bytes());
        state = h.finalize();
    }
    bytes_to_hex(&state)
}

fn sha256_hex(bytes: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(bytes);
    bytes_to_hex(&h.finalize())
}

fn bytes_to_hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (&x, &y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

fn generate_6_digit_otp() -> String {
    let u = Uuid::new_v4().as_u128();
    let n = ((u % 900_000) + 100_000) as u32;
    format!("{n:06}")
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_registration_otp_verification_and_login_flow() {
        let tmp = std::env::temp_dir().join(format!("candel_auth_test_{}.json", Uuid::new_v4()));
        let mgr = AccountManager::new(&tmp);

        let (prof, otp) = mgr
            .register_pending("Trader@Candel.app", "Mahan", "StrongPass!2026")
            .unwrap();
        assert_eq!(prof.email, "trader@candel.app");
        assert!(!prof.email_verified);
        assert_eq!(otp.len(), 6);

        // Login before email verification must be blocked
        let pre_login = mgr.login("trader@candel.app", "StrongPass!2026");
        assert!(matches!(pre_login, Err(AuthError::EmailNotVerified)));

        // Wrong OTP rejected
        assert!(matches!(
            mgr.verify_email_otp("trader@candel.app", "000000"),
            Err(AuthError::InvalidOtpCode)
        ));

        // Correct OTP activates account & starts session
        let (verified, tok) = mgr.verify_email_otp("trader@candel.app", &otp).unwrap();
        assert!(verified.email_verified);
        assert!(tok.starts_with("cdl_sess_"));

        mgr.logout().unwrap();
        assert!(mgr.active_profile().is_none());

        let (logged_in, _) = mgr.login("trader@candel.app", "StrongPass!2026").unwrap();
        assert_eq!(logged_in.display_name, "Mahan");

        let _ = fs::remove_file(&tmp);
    }
}
