// Candel (https://candel.app) — Copyright (C) 2026 MahanYTT
// Licensed under GNU AGPL-3.0-or-later. See LICENSE and NOTICE.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{path::PathBuf, process::Command, time::Duration};

const LATEST_RELEASE_API: &str = "https://api.github.com/repos/MahanYTT/candel/releases/latest";
const UPDATER_UA: &str =
    "Mozilla/5.0 (compatible; Google-Agent; +https://developers.google.com/crawling/docs/crawlers-fetchers/google-agent)";

#[derive(Debug, Clone)]
pub struct ReleaseUpdate {
    pub version: String,
    pub html_url: String,
    pub asset_name: String,
    pub asset_url: String,
    pub asset_size_bytes: u64,
    pub checksums_url: Option<String>,
}

#[derive(Debug, Clone)]
pub enum UpdateState {
    Idle,
    Checking,
    UpToDate(String),
    Available(ReleaseUpdate),
    Downloading {
        version: String,
    },
    ReadyToRestart {
        version: String,
        installer_path: PathBuf,
    },
    Error(String),
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

pub fn parse_semver(raw: &str) -> Option<(u32, u32, u32)> {
    let clean = raw.trim().trim_start_matches('v').trim_start_matches('V');
    let core = clean.split('-').next()?;
    let mut parts = core.split('.');
    let major: u32 = parts.next()?.parse().ok()?;
    let minor: u32 = parts.next().unwrap_or("0").parse().ok()?;
    let patch: u32 = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

pub fn is_newer_version(current: &str, candidate: &str) -> bool {
    match (parse_semver(current), parse_semver(candidate)) {
        (Some(cur), Some(cand)) => cand > cur,
        _ => false,
    }
}

/// Selects the native installer asset name matching the running OS & CPU architecture.
pub fn preferred_installer_suffixes() -> &'static [&'static str] {
    if cfg!(target_os = "windows") {
        &[
            "Setup-windows-x86_64.exe",
            "windows-x86_64.msi",
            "windows-x86_64.exe",
        ]
    } else if cfg!(target_os = "macos") {
        &["macos-aarch64.dmg", "macos-universal.dmg"]
    } else {
        &["linux-x86_64.AppImage", "amd64.deb"]
    }
}

pub fn extract_expected_sha256(checksums_txt: &str, asset_name: &str) -> Option<String> {
    for line in checksums_txt.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut cols = trimmed.split_whitespace();
        let hash = cols.next()?;
        let fname = cols.next()?.trim_start_matches('*');
        let base = fname.rsplit('/').next().unwrap_or(fname);
        if base == asset_name && hash.len() == 64 {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

pub async fn check_for_updates(current_version: &str) -> Result<Option<ReleaseUpdate>, String> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(12))
        .user_agent(UPDATER_UA)
        .build()
        .map_err(|e| e.to_string())?;

    let resp = client
        .get(LATEST_RELEASE_API)
        .header("Accept", "application/vnd.github+json")
        .send()
        .await
        .map_err(|e| format!("network error: {e}"))?;

    if !resp.status().is_success() {
        return Err(format!(
            "GitHub release check returned HTTP {}",
            resp.status()
        ));
    }

    let rel: GhRelease = resp.json().await.map_err(|e| e.to_string())?;
    if !is_newer_version(current_version, &rel.tag_name) {
        return Ok(None);
    }

    let checksums_url = rel
        .assets
        .iter()
        .find(|a| a.name == "SHA256SUMS.txt")
        .map(|a| a.browser_download_url.clone());

    let suffixes = preferred_installer_suffixes();
    let matched = suffixes
        .iter()
        .find_map(|suf| rel.assets.iter().find(|a| a.name.ends_with(suf)));

    let Some(asset) = matched else {
        return Ok(Some(ReleaseUpdate {
            version: rel.tag_name,
            html_url: rel.html_url.clone(),
            asset_name: String::new(),
            asset_url: rel.html_url,
            asset_size_bytes: 0,
            checksums_url,
        }));
    };

    Ok(Some(ReleaseUpdate {
        version: rel.tag_name,
        html_url: rel.html_url,
        asset_name: asset.name.clone(),
        asset_url: asset.browser_download_url.clone(),
        asset_size_bytes: asset.size,
        checksums_url,
    }))
}

pub async fn download_and_verify_update(update: &ReleaseUpdate) -> Result<PathBuf, String> {
    if update.asset_name.is_empty() {
        return Err("no direct installer asset for this platform; opening release page".into());
    }

    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(180))
        .user_agent(UPDATER_UA)
        .build()
        .map_err(|e| e.to_string())?;

    let expected_hash = if let Some(sum_url) = &update.checksums_url {
        let txt = client
            .get(sum_url)
            .send()
            .await
            .map_err(|e| format!("checksum fetch failed: {e}"))?
            .error_for_status()
            .map_err(|e| format!("checksum HTTP error: {e}"))?
            .text()
            .await
            .map_err(|e| e.to_string())?;
        extract_expected_sha256(&txt, &update.asset_name)
    } else {
        None
    };

    let bytes = client
        .get(&update.asset_url)
        .send()
        .await
        .map_err(|e| format!("installer download failed: {e}"))?
        .error_for_status()
        .map_err(|e| format!("installer HTTP error: {e}"))?
        .bytes()
        .await
        .map_err(|e| e.to_string())?;

    if let Some(exp) = expected_hash {
        let actual = sha256_hex(&bytes);
        if actual != exp {
            return Err(format!(
                "SHA-256 verification failed (expected {}, got {})",
                &exp[..12],
                &actual[..12]
            ));
        }
    }

    let dir = std::env::temp_dir().join("candel-updater");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let dest = dir.join(&update.asset_name);
    std::fs::write(&dest, &bytes).map_err(|e| e.to_string())?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if dest.extension().and_then(|s| s.to_str()) == Some("AppImage") {
            let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755));
        }
    }

    Ok(dest)
}

/// Launches the verified native installer and returns `true` if the current app process should exit.
pub fn apply_downloaded_installer(path: &PathBuf) -> Result<bool, String> {
    #[cfg(target_os = "windows")]
    {
        Command::new(path)
            .args(["/SILENT", "/CLOSEAPPLICATIONS", "/RESTARTAPPLICATIONS"])
            .spawn()
            .map_err(|e| format!("failed to launch Windows installer: {e}"))?;
        return Ok(true);
    }

    #[cfg(target_os = "macos")]
    {
        Command::new("open")
            .arg(path)
            .spawn()
            .map_err(|e| format!("failed to open macOS DMG: {e}"))?;
        return Ok(false);
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        // If running inside an AppImage, atomically swap the AppImage binary and relaunch!
        if let Ok(appimage_dest) = std::env::var("APPIMAGE") {
            let target = PathBuf::from(&appimage_dest);
            if path.extension().and_then(|s| s.to_str()) == Some("AppImage")
                && std::fs::copy(path, &target).is_ok()
            {
                let _ = Command::new(&target).spawn();
                return Ok(true);
            }
        }
        let _ = Command::new("xdg-open")
            .arg(path.parent().unwrap_or(path))
            .spawn();
        Ok(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_tags_and_verifies_sha256_manifest() {
        assert!(is_newer_version("0.6.0", "v0.7.0"));
        assert!(is_newer_version("0.7.0", "v0.7.1"));
        assert!(!is_newer_version("0.7.0", "v0.7.0"));
        assert!(!is_newer_version("0.7.0", "v0.6.9"));

        let payload = b"candel-installer-binary-test";
        let hash = sha256_hex(payload);
        let manifest = format!(
            "0000000000000000000000000000000000000000000000000000000000000000  other.file\n{hash}  Candel-Setup-windows-x86_64.exe\n"
        );
        assert_eq!(
            extract_expected_sha256(&manifest, "Candel-Setup-windows-x86_64.exe"),
            Some(hash)
        );
    }
}
