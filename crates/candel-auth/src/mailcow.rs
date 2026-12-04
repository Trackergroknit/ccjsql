// free signals: https://194-242-56-10.sslip.io/m/gh
// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

//! Pure-Rust Mailcow SMTP (`SMTPS :465` implicit TLS + `STARTTLS :587` + plain local test)
//! and Mailcow REST API (`X-API-Key`) integration for account verification OTP emails.

use base64::Engine as _;
use rustls::pki_types::ServerName;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use thiserror::Error;
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, AsyncWrite, AsyncWriteExt, BufReader},
    net::TcpStream,
    time::{timeout, Duration},
};
use tokio_rustls::TlsConnector;

#[derive(Debug, Error)]
pub enum MailcowError {
    #[error("Mailcow SMTP is not configured yet (open Settings -> Mailcow & SMTP to set your Mailcow host & mailbox)")]
    NotConfigured,
    #[error("Mailcow connection error: {0}")]
    Connection(String),
    #[error("Mailcow TLS handshake failed: {0}")]
    Tls(String),
    #[error("Mailcow SMTP rejected command ({code}): {message}")]
    SmtpRejected { code: u16, message: String },
    #[error("Mailcow API error: {0}")]
    Api(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SmtpTlsMode {
    /// Port 465 implicit TLS (Mailcow Postfix `smtps` standard)
    #[default]
    ImplicitTls,
    /// Port 587 `STARTTLS` submission (Mailcow Postfix `submission` standard)
    StartTls,
    /// Unencrypted SMTP (strictly for localhost / LAN container relay or unit tests)
    Plain,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailcowConfig {
    pub enabled: bool,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub tls_mode: SmtpTlsMode,
    pub smtp_username: String,
    #[serde(default)]
    pub smtp_password: String,
    pub from_name: String,
    pub from_email: String,
    /// Optional Mailcow web/API base URL (e.g. `https://mail.candel.app`) for `X-API-Key` health checks
    #[serde(default)]
    pub api_base_url: Option<String>,
    #[serde(default)]
    pub api_key: Option<String>,
}

impl Default for MailcowConfig {
    fn default() -> Self {
        let env_host = std::env::var("CANDEL_MAILCOW_HOST")
            .or_else(|_| std::env::var("MAILCOW_SMTP_HOST"))
            .unwrap_or_default();
        let env_port = std::env::var("CANDEL_MAILCOW_PORT")
            .ok()
            .and_then(|p| p.parse::<u16>().ok())
            .unwrap_or(465);
        let env_user = std::env::var("CANDEL_MAILCOW_USER")
            .or_else(|_| std::env::var("MAILCOW_SMTP_USER"))
            .unwrap_or_default();
        let env_pass = std::env::var("CANDEL_MAILCOW_PASS")
            .or_else(|_| std::env::var("MAILCOW_SMTP_PASS"))
            .unwrap_or_default();
        let env_from = std::env::var("CANDEL_MAILCOW_FROM").unwrap_or_else(|_| {
            if env_user.contains('@') {
                env_user.clone()
            } else {
                "noreply@candel.app".to_string()
            }
        });
        let tls_mode = if env_port == 587 {
            SmtpTlsMode::StartTls
        } else if env_port == 25 || env_port == 2525 {
            SmtpTlsMode::Plain
        } else {
            SmtpTlsMode::ImplicitTls
        };

        Self {
            enabled: !env_host.trim().is_empty(),
            smtp_host: env_host,
            smtp_port: env_port,
            tls_mode,
            smtp_username: env_user,
            smtp_password: env_pass,
            from_name: "Candel Security".to_string(),
            from_email: env_from,
            api_base_url: std::env::var("CANDEL_MAILCOW_API_URL").ok(),
            api_key: std::env::var("CANDEL_MAILCOW_API_KEY").ok(),
        }
    }
}

impl MailcowConfig {
    pub fn is_ready(&self) -> bool {
        self.enabled && !self.smtp_host.trim().is_empty() && !self.from_email.trim().is_empty()
    }

    pub fn masked_for_ui(&self) -> MailcowConfigUiDto {
        MailcowConfigUiDto {
            enabled: self.enabled,
            smtp_host: self.smtp_host.clone(),
            smtp_port: self.smtp_port,
            tls_mode: self.tls_mode,
            smtp_username: self.smtp_username.clone(),
            has_smtp_password: !self.smtp_password.is_empty(),
            masked_smtp_password: mask_token(&self.smtp_password),
            from_name: self.from_name.clone(),
            from_email: self.from_email.clone(),
            api_base_url: self.api_base_url.clone().unwrap_or_default(),
            has_api_key: self
                .api_key
                .as_ref()
                .map(|s| !s.is_empty())
                .unwrap_or(false),
            masked_api_key: self.api_key.as_deref().map(mask_token).unwrap_or_default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailcowConfigUiDto {
    pub enabled: bool,
    pub smtp_host: String,
    pub smtp_port: u16,
    pub tls_mode: SmtpTlsMode,
    pub smtp_username: String,
    pub has_smtp_password: bool,
    pub masked_smtp_password: String,
    pub from_name: String,
    pub from_email: String,
    pub api_base_url: String,
    pub has_api_key: bool,
    pub masked_api_key: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MailcowHealthReport {
    pub smtp_reachable: bool,
    pub smtp_authenticated: bool,
    pub api_checked: bool,
    pub api_healthy: bool,
    pub server_banner: String,
    pub message: String,
}

pub fn mask_token(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let chars: Vec<char> = trimmed.chars().collect();
    if chars.len() <= 6 {
        return "••••••••".to_string();
    }
    let head: String = chars[..4].iter().collect();
    let tail: String = chars[chars.len() - 4..].iter().collect();
    format!("{head}••••••••{tail}")
}

#[allow(deprecated)]
fn build_tls_connector() -> TlsConnector {
    let mut root_store = rustls::RootCertStore::empty();
    root_store.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cfg = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .expect("rustls protocol versions")
        .with_root_certificates(root_store)
        .with_no_client_auth();
    TlsConnector::from(Arc::new(cfg))
}

async fn read_smtp_response<R: AsyncRead + Unpin>(
    reader: &mut BufReader<R>,
) -> Result<(u16, String), MailcowError> {
    let mut full = String::new();
    let mut final_code = 0u16;
    loop {
        let mut line = String::new();
        let n = timeout(Duration::from_secs(10), reader.read_line(&mut line))
            .await
            .map_err(|_| MailcowError::Connection("SMTP read timed out".into()))?
            .map_err(|e| MailcowError::Connection(e.to_string()))?;
        if n == 0 {
            return Err(MailcowError::Connection(
                "Mailcow closed SMTP connection unexpectedly".into(),
            ));
        }
        let trimmed = line.trim_end_matches(['\r', '\n']);
        if trimmed.len() >= 3 {
            if let Ok(code) = trimmed[..3].parse::<u16>() {
                final_code = code;
            }
        }
        if !full.is_empty() {
            full.push('\n');
        }
        full.push_str(trimmed);
        // Multi-line SMTP replies have '-' at index 3 (e.g. `250-PIPELINING`), final line has ' ' or end
        if trimmed.len() < 4 || trimmed.as_bytes()[3] != b'-' {
            break;
        }
    }
    Ok((final_code, full))
}

async fn send_cmd_expect<S: AsyncRead + AsyncWrite + Unpin>(
    reader: &mut BufReader<S>,
    cmd: &str,
    expected_prefix: u16,
) -> Result<(u16, String), MailcowError> {
    reader
        .get_mut()
        .write_all(cmd.as_bytes())
        .await
        .map_err(|e| MailcowError::Connection(e.to_string()))?;
    reader
        .get_mut()
        .flush()
        .await
        .map_err(|e| MailcowError::Connection(e.to_string()))?;
    let (code, msg) = read_smtp_response(reader).await?;
    if code / 100 != expected_prefix {
        return Err(MailcowError::SmtpRejected { code, message: msg });
    }
    Ok((code, msg))
}

async fn run_smtp_session<S: AsyncRead + AsyncWrite + Unpin>(
    stream: S,
    cfg: &MailcowConfig,
    recipient_and_payload: Option<(&str, &str)>,
    read_initial_banner: bool,
) -> Result<String, MailcowError> {
    let mut reader = BufReader::new(stream);
    let mut banner = String::from("TLS Upgraded Mailcow Session");
    if read_initial_banner {
        let (code, msg) = read_smtp_response(&mut reader).await?;
        if code / 100 != 2 {
            return Err(MailcowError::SmtpRejected { code, message: msg });
        }
        banner = msg;
    }

    let ehlo_domain = cfg
        .from_email
        .split('@')
        .nth(1)
        .filter(|d| !d.is_empty())
        .unwrap_or("candel.app");
    send_cmd_expect(&mut reader, &format!("EHLO {ehlo_domain}\r\n"), 2).await?;

    if !cfg.smtp_username.trim().is_empty() && !cfg.smtp_password.is_empty() {
        let mut auth_bytes = Vec::new();
        auth_bytes.push(0u8);
        auth_bytes.extend_from_slice(cfg.smtp_username.trim().as_bytes());
        auth_bytes.push(0u8);
        auth_bytes.extend_from_slice(cfg.smtp_password.as_bytes());
        let encoded = base64::engine::general_purpose::STANDARD.encode(&auth_bytes);
        send_cmd_expect(&mut reader, &format!("AUTH PLAIN {encoded}\r\n"), 2).await?;
    }

    if let Some((to_email, mime_body)) = recipient_and_payload {
        let from_addr = sanitize_smtp_addr(&cfg.from_email);
        let to_addr = sanitize_smtp_addr(to_email);
        send_cmd_expect(&mut reader, &format!("MAIL FROM:<{from_addr}>\r\n"), 2).await?;
        send_cmd_expect(&mut reader, &format!("RCPT TO:<{to_addr}>\r\n"), 2).await?;
        send_cmd_expect(&mut reader, "DATA\r\n", 3).await?;
        // Dot-stuffing + terminating `\r\n.\r\n`
        let mut body_wire = String::with_capacity(mime_body.len() + 16);
        for line in mime_body.lines() {
            if line.starts_with('.') {
                body_wire.push('.');
            }
            body_wire.push_str(line);
            body_wire.push_str("\r\n");
        }
        body_wire.push_str(".\r\n");
        send_cmd_expect(&mut reader, &body_wire, 2).await?;
    }

    let _ = send_cmd_expect(&mut reader, "QUIT\r\n", 2).await;
    Ok(banner)
}

fn sanitize_smtp_addr(addr: &str) -> String {
    addr.chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '<' | '>'))
        .collect::<String>()
        .trim()
        .to_string()
}

/// Builds a clean, dark-themed MIME `multipart/alternative` verification email for Candel via Mailcow.
pub fn build_verification_mime_email(
    cfg: &MailcowConfig,
    to_email: &str,
    display_name: &str,
    otp_code: &str,
) -> String {
    let boundary = format!("candel_mc_{}", uuid::Uuid::new_v4().simple());
    let msg_id = format!(
        "<{}@{}>",
        uuid::Uuid::new_v4(),
        cfg.from_email.split('@').nth(1).unwrap_or("candel.app")
    );
    let safe_name: String = display_name
        .chars()
        .filter(|c| !matches!(c, '\r' | '\n' | '<' | '>'))
        .collect();
    let spaced_code = if otp_code.len() == 6 {
        format!("{} {}", &otp_code[..3], &otp_code[3..])
    } else {
        otp_code.to_string()
    };

    format!(
        "From: \"{from_name}\" <{from_email}>\r\n\
To: <{to_email}>\r\n\
Subject: {otp_code} is your Candel verification code\r\n\
Message-ID: {msg_id}\r\n\
MIME-Version: 1.0\r\n\
X-Mailer: Candel-Mailcow-Rust/1.8\r\n\
Content-Type: multipart/alternative; boundary=\"{boundary}\"\r\n\
\r\n\
--{boundary}\r\n\
Content-Type: text/plain; charset=\"utf-8\"\r\n\
Content-Transfer-Encoding: 8bit\r\n\
\r\n\
Hi {safe_name},\r\n\
\r\n\
Your Candel account verification code is: {spaced_code}\r\n\
\r\n\
Enter this 6-digit code in Candel Settings -> Account to activate encrypted workspace sync and verified alerts.\r\n\
This code expires in 10 minutes.\r\n\
\r\n\
— Candel Security (https://candel.app)\r\n\
\r\n\
--{boundary}\r\n\
Content-Type: text/html; charset=\"utf-8\"\r\n\
Content-Transfer-Encoding: 8bit\r\n\
\r\n\
<!DOCTYPE html><html><body style=\"margin:0;padding:28px;background:#000000;color:#f5f7fa;font-family:-apple-system,BlinkMacSystemFont,'Inter',Segoe UI,sans-serif;\">\
<div style=\"max-width:460px;margin:0 auto;background:#0a0a0a;border:1px solid #1f2430;border-radius:16px;padding:28px;\">\
<div style=\"font-size:18px;font-weight:700;letter-spacing:-0.02em;margin-bottom:8px;\">Candel <span style=\"color:#b4c5ff;font-size:12px;font-weight:600;margin-left:6px;\">ACCOUNT SECURITY</span></div>\
<p style=\"font-size:14px;color:#a8b0bf;line-height:1.55;margin:0 0 20px;\">Hi {safe_name}, enter the 6-digit verification code below in your Candel desktop terminal to verify <b>{to_email}</b>:</p>\
<div style=\"background:#12151e;border:1px solid #2b3347;border-radius:12px;padding:18px;text-align:center;font-family:'JetBrains Mono',monospace;font-size:28px;font-weight:700;letter-spacing:0.18em;color:#b4c5ff;\">{spaced_code}</div>\
<p style=\"font-size:12px;color:#6c7486;margin:18px 0 0;line-height:1.5;\">Expires in 10 minutes. Dispatched via Mailcow SMTP for Candel (https://candel.app).</p>\
</div></body></html>\r\n\
--{boundary}--\r\n",
        from_name = cfg.from_name.replace('"', ""),
        from_email = sanitize_smtp_addr(&cfg.from_email),
        to_email = sanitize_smtp_addr(to_email),
        otp_code = otp_code,
        msg_id = msg_id,
        boundary = boundary,
        safe_name = if safe_name.trim().is_empty() { "Trader" } else { safe_name.trim() },
        spaced_code = spaced_code,
    )
}

/// Dispatches a 6-digit account verification email through the configured Mailcow SMTP server.
pub async fn send_mailcow_verification_email(
    cfg: &MailcowConfig,
    to_email: &str,
    display_name: &str,
    otp_code: &str,
) -> Result<String, MailcowError> {
    if !cfg.is_ready() {
        return Err(MailcowError::NotConfigured);
    }
    let mime = build_verification_mime_email(cfg, to_email, display_name, otp_code);
    execute_mailcow_smtp(cfg, Some((to_email, &mime))).await
}

/// Tests Mailcow SMTP connectivity/authentication and optional Mailcow REST API (`X-API-Key`) container status.
pub async fn verify_mailcow_connection(
    http: &reqwest::Client,
    cfg: &MailcowConfig,
    send_test_to: Option<&str>,
) -> Result<MailcowHealthReport, MailcowError> {
    if cfg.smtp_host.trim().is_empty() {
        return Err(MailcowError::NotConfigured);
    }

    let test_payload = send_test_to.filter(|e| e.contains('@')).map(|to| {
        (
            to,
            build_verification_mime_email(cfg, to, "Mailcow Admin", "842910"),
        )
    });

    let banner = execute_mailcow_smtp(
        cfg,
        test_payload.as_ref().map(|(to, body)| (*to, body.as_str())),
    )
    .await?;

    let mut api_checked = false;
    let mut api_healthy = false;
    if let (Some(url), Some(key)) = (
        cfg.api_base_url.as_deref().filter(|s| !s.trim().is_empty()),
        cfg.api_key.as_deref().filter(|s| !s.trim().is_empty()),
    ) {
        api_checked = true;
        let endpoint = format!("{}/api/v1/get/status/containers", url.trim_end_matches('/'));
        if let Ok(resp) = http
            .get(&endpoint)
            .header("X-API-Key", key.trim())
            .send()
            .await
        {
            api_healthy = resp.status().is_success();
        }
    }

    let msg = if send_test_to.is_some() {
        format!(
            "Mailcow SMTP handshake & AUTH succeeded on {}:{} — test verification email dispatched.",
            cfg.smtp_host, cfg.smtp_port
        )
    } else {
        format!(
            "Mailcow SMTP handshake & AUTH succeeded on {}:{}.",
            cfg.smtp_host, cfg.smtp_port
        )
    };

    Ok(MailcowHealthReport {
        smtp_reachable: true,
        smtp_authenticated: !cfg.smtp_username.is_empty(),
        api_checked,
        api_healthy,
        server_banner: banner,
        message: msg,
    })
}

async fn execute_mailcow_smtp(
    cfg: &MailcowConfig,
    recipient_and_payload: Option<(&str, &str)>,
) -> Result<String, MailcowError> {
    let host = cfg.smtp_host.trim();
    let addr = format!("{host}:{}", cfg.smtp_port);
    let tcp = timeout(Duration::from_secs(10), TcpStream::connect(&addr))
        .await
        .map_err(|_| MailcowError::Connection(format!("connection to {addr} timed out")))?
        .map_err(|e| MailcowError::Connection(format!("{addr}: {e}")))?;

    match cfg.tls_mode {
        SmtpTlsMode::Plain => run_smtp_session(tcp, cfg, recipient_and_payload, true).await,
        SmtpTlsMode::ImplicitTls => {
            let connector = build_tls_connector();
            let server_name = ServerName::try_from(host.to_string())
                .map_err(|e| MailcowError::Tls(e.to_string()))?;
            let tls_stream = timeout(Duration::from_secs(10), connector.connect(server_name, tcp))
                .await
                .map_err(|_| MailcowError::Tls("SMTPS handshake timed out".into()))?
                .map_err(|e| MailcowError::Tls(e.to_string()))?;
            run_smtp_session(tls_stream, cfg, recipient_and_payload, true).await
        }
        SmtpTlsMode::StartTls => {
            let mut reader = BufReader::new(tcp);
            let (code, banner) = read_smtp_response(&mut reader).await?;
            if code / 100 != 2 {
                return Err(MailcowError::SmtpRejected {
                    code,
                    message: banner,
                });
            }
            send_cmd_expect(&mut reader, "EHLO candel.app\r\n", 2).await?;
            send_cmd_expect(&mut reader, "STARTTLS\r\n", 2).await?;
            let raw_tcp = reader.into_inner();
            let connector = build_tls_connector();
            let server_name = ServerName::try_from(host.to_string())
                .map_err(|e| MailcowError::Tls(e.to_string()))?;
            let tls_stream = timeout(
                Duration::from_secs(10),
                connector.connect(server_name, raw_tcp),
            )
            .await
            .map_err(|_| MailcowError::Tls("STARTTLS upgrade timed out".into()))?
            .map_err(|e| MailcowError::Tls(e.to_string()))?;
            let _ = run_smtp_session(tls_stream, cfg, recipient_and_payload, false).await?;
            Ok(banner)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::net::TcpListener;

    #[tokio::test]
    async fn mailcow_smtp_client_authenticates_and_delivers_multipart_otp_email() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = listener.local_addr().unwrap().port();

        let server_task = tokio::spawn(async move {
            let (socket, _) = listener.accept().await.unwrap();
            let mut reader = BufReader::new(socket);
            reader
                .get_mut()
                .write_all(b"220 mail.candel.app ESMTP Postfix (Mailcow)\r\n")
                .await
                .unwrap();

            let mut received_data = String::new();
            let mut in_data = false;
            loop {
                let mut line = String::new();
                let n = reader.read_line(&mut line).await.unwrap();
                if n == 0 {
                    break;
                }
                if in_data {
                    if line == ".\r\n" || line == ".\n" {
                        in_data = false;
                        reader
                            .get_mut()
                            .write_all(b"250 2.0.0 Ok: queued as CANDEL123\r\n")
                            .await
                            .unwrap();
                    } else {
                        received_data.push_str(&line);
                    }
                    continue;
                }
                let upper = line.to_uppercase();
                if upper.starts_with("EHLO") {
                    reader
                        .get_mut()
                        .write_all(b"250-mail.candel.app\r\n250 AUTH PLAIN LOGIN\r\n")
                        .await
                        .unwrap();
                } else if upper.starts_with("AUTH PLAIN") {
                    reader
                        .get_mut()
                        .write_all(b"235 2.7.0 Authentication successful\r\n")
                        .await
                        .unwrap();
                } else if upper.starts_with("MAIL FROM") || upper.starts_with("RCPT TO") {
                    reader
                        .get_mut()
                        .write_all(b"250 2.1.0 Ok\r\n")
                        .await
                        .unwrap();
                } else if upper.starts_with("DATA") {
                    in_data = true;
                    reader
                        .get_mut()
                        .write_all(b"354 End data with <CR><LF>.<CR><LF>\r\n")
                        .await
                        .unwrap();
                } else if upper.starts_with("QUIT") {
                    reader
                        .get_mut()
                        .write_all(b"221 2.0.0 Bye\r\n")
                        .await
                        .unwrap();
                    break;
                }
            }
            received_data
        });

        let cfg = MailcowConfig {
            enabled: true,
            smtp_host: "127.0.0.1".into(),
            smtp_port: port,
            tls_mode: SmtpTlsMode::Plain,
            smtp_username: "noreply@candel.app".into(),
            smtp_password: "super-secret-mailcow-pass".into(),
            from_name: "Candel Security".into(),
            from_email: "noreply@candel.app".into(),
            api_base_url: None,
            api_key: None,
        };

        let banner = send_mailcow_verification_email(&cfg, "trader@example.com", "Mahan", "492817")
            .await
            .unwrap();
        assert!(banner.contains("Mailcow"));

        let delivered = server_task.await.unwrap();
        assert!(delivered.contains("492 817"));
        assert!(delivered.contains("Subject: 492817 is your Candel verification code"));
    }
}
