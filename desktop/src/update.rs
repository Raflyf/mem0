//! GitHub Releases update check and native in-app asset downloader for Mem0 Monitor.
//!
//! Downloads stay strictly on HTTPS GitHub release hosts, verify SHA-256 when
//! the release asset publishes a `digest`, stream progress to the modal, and
//! launch the MSI installer natively without redirecting the user to a browser.

use eframe::egui;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

pub const DEFAULT_API_URL: &str = "https://api.github.com/repos/Raflyf/mem0/releases/latest";
pub const RELEASES_URL: &str = "https://github.com/Raflyf/mem0/releases/latest";
const ALLOWED_DOWNLOAD_HOSTS: &[&str] = &[
    "github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
];

#[derive(Clone, Debug, Serialize)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag: String,
    pub title: String,
    pub notes: String,
    pub html_url: String,
    pub published_at: Option<String>,
    pub msi_url: Option<String>,
    pub msi_name: Option<String>,
    pub msi_sha256: Option<String>,
    pub msi_size: Option<u64>,
    pub zip_url: Option<String>,
    pub zip_name: Option<String>,
    pub zip_sha256: Option<String>,
    pub zip_size: Option<u64>,
}

#[derive(Clone, Debug, Serialize)]
pub struct UpdateCheck {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub release: ReleaseInfo,
}

#[derive(Clone, Debug)]
pub enum DownloadEvent {
    Progress { downloaded: u64, total: Option<u64> },
    Done { path: PathBuf, is_msi: bool },
    Failed(String),
}

#[derive(Clone, Debug, Deserialize)]
struct GhAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
    #[serde(default)]
    size: Option<u64>,
    #[serde(default)]
    digest: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct GhRelease {
    #[serde(default)]
    tag_name: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

pub fn current_version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

fn parse_sha256_digest(raw: Option<&str>) -> Option<String> {
    let val = raw?.trim();
    let hex = val
        .strip_prefix("sha256:")
        .or_else(|| val.strip_prefix("SHA256:"))
        .unwrap_or(val)
        .trim();
    if hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(hex.to_ascii_lowercase())
    } else {
        None
    }
}

pub fn is_download_url(url: &str) -> bool {
    let trimmed = url.trim();
    let Some(rest) = trimmed.strip_prefix("https://") else {
        return false;
    };
    let host = rest
        .split(['/', '?', '#'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    ALLOWED_DOWNLOAD_HOSTS.contains(&host.as_str())
}

fn safe_filename(name: &str, fallback: &str) -> String {
    let clean: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        .collect();
    if clean.is_empty() || clean.starts_with('.') || clean.contains("..") {
        fallback.to_string()
    } else {
        clean
    }
}

/// Fetch the latest published GitHub release and compare it with `current_version`.
pub fn check_for_update() -> Result<UpdateCheck, String> {
    let current = current_version();
    let url = std::env::var("MEM0_UPDATE_API_URL")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && is_web_url(&v))
        .unwrap_or_else(|| DEFAULT_API_URL.to_string());
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(5))
        .timeout(Duration::from_secs(12))
        .build();
    let response = agent
        .get(&url)
        .set("Accept", "application/vnd.github+json")
        .set("X-GitHub-Api-Version", "2022-11-28")
        .set("User-Agent", &format!("mem0-monitor/{current}"))
        .call()
        .map_err(|err| match err {
            ureq::Error::Status(code, response) => {
                let body = response.into_string().unwrap_or_default();
                let detail = serde_json::from_str::<Value>(&body)
                    .ok()
                    .and_then(|v| {
                        v.get("message")
                            .and_then(Value::as_str)
                            .map(|s| s.chars().take(140).collect::<String>())
                    })
                    .unwrap_or_default();
                if detail.is_empty() {
                    format!("GitHub API returned HTTP {code}")
                } else {
                    format!("GitHub API returned HTTP {code}: {detail}")
                }
            }
            ureq::Error::Transport(transport) => {
                format!("Update server unreachable: {transport}")
            }
        })?;
    let body = response
        .into_string()
        .map_err(|err| format!("Could not read update response: {err}"))?;
    parse_release_json(&body, current)
}

/// Stream a GitHub release asset to `%TEMP%\Mem0Monitor-update\` with progress
/// and optional SHA-256 verification.
pub fn download_asset(
    url: &str,
    filename: &str,
    expected_sha256: Option<&str>,
    is_msi: bool,
    tx: mpsc::Sender<DownloadEvent>,
    ctx: egui::Context,
) {
    if !is_download_url(url) {
        let _ = tx.send(DownloadEvent::Failed(
            "Download URL must use HTTPS on a GitHub release host.".to_string(),
        ));
        ctx.request_repaint();
        return;
    }
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(Duration::from_secs(10))
        .timeout_read(Duration::from_secs(60))
        .redirects(5)
        .build();
    let resp = match agent
        .get(url)
        .set("User-Agent", concat!("mem0-monitor/", env!("CARGO_PKG_VERSION")))
        .call()
    {
        Ok(r) => r,
        Err(ureq::Error::Status(code, _)) => {
            let _ = tx.send(DownloadEvent::Failed(format!("Download failed (HTTP {code}).")));
            ctx.request_repaint();
            return;
        }
        Err(ureq::Error::Transport(err)) => {
            let _ = tx.send(DownloadEvent::Failed(format!("Network error: {err}")));
            ctx.request_repaint();
            return;
        }
    };
    if !is_download_url(resp.get_url()) {
        let _ = tx.send(DownloadEvent::Failed(
            "Redirected to an untrusted download host.".to_string(),
        ));
        ctx.request_repaint();
        return;
    }
    let total = resp
        .header("content-length")
        .and_then(|s| s.trim().parse::<u64>().ok());

    let dir = std::env::temp_dir().join("Mem0Monitor-update");
    if let Err(err) = std::fs::create_dir_all(&dir) {
        let _ = tx.send(DownloadEvent::Failed(format!("Could not create temp dir: {err}")));
        ctx.request_repaint();
        return;
    }
    let fallback = if is_msi {
        "Mem0Setup.msi"
    } else {
        "Mem0Monitor-portable.zip"
    };
    let final_path = dir.join(safe_filename(filename, fallback));
    let part_path = final_path.with_extension("part");
    let mut file = match std::fs::File::create(&part_path) {
        Ok(f) => f,
        Err(err) => {
            let _ = tx.send(DownloadEvent::Failed(format!("Could not create file: {err}")));
            ctx.request_repaint();
            return;
        }
    };

    let mut reader = resp.into_reader();
    let mut buf = [0u8; 64 * 1024];
    let mut downloaded = 0u64;
    let mut hasher = Sha256::new();
    let mut last_emit = Instant::now();
    loop {
        match reader.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => {
                if let Err(err) = file.write_all(&buf[..n]) {
                    let _ = std::fs::remove_file(&part_path);
                    let _ = tx.send(DownloadEvent::Failed(format!("Write error: {err}")));
                    ctx.request_repaint();
                    return;
                }
                hasher.update(&buf[..n]);
                downloaded += n as u64;
                if last_emit.elapsed() >= Duration::from_millis(80) {
                    let _ = tx.send(DownloadEvent::Progress { downloaded, total });
                    ctx.request_repaint();
                    last_emit = Instant::now();
                }
            }
            Err(err) => {
                let _ = std::fs::remove_file(&part_path);
                let _ = tx.send(DownloadEvent::Failed(format!("Read error: {err}")));
                ctx.request_repaint();
                return;
            }
        }
    }
    let _ = file.flush();
    drop(file);

    let actual_hex = hasher.finalize_hex();
    if let Some(expected) = expected_sha256 {
        if !actual_hex.eq_ignore_ascii_case(expected) {
            let _ = std::fs::remove_file(&part_path);
            let _ = tx.send(DownloadEvent::Failed(
                "SHA-256 verification failed. The downloaded file was discarded.".to_string(),
            ));
            ctx.request_repaint();
            return;
        }
    }
    if final_path.exists() {
        let _ = std::fs::remove_file(&final_path);
    }
    if let Err(err) = std::fs::rename(&part_path, &final_path) {
        let _ = std::fs::remove_file(&part_path);
        let _ = tx.send(DownloadEvent::Failed(format!("Could not finalize file: {err}")));
        ctx.request_repaint();
        return;
    }
    let _ = tx.send(DownloadEvent::Progress {
        downloaded,
        total: Some(downloaded),
    });
    let _ = tx.send(DownloadEvent::Done {
        path: final_path,
        is_msi,
    });
    ctx.request_repaint();
}

#[cfg(windows)]
pub fn launch_msi(path: &Path) -> Result<(), String> {
    std::process::Command::new("msiexec")
        .arg("/i")
        .arg(path)
        .spawn()
        .map(|_| ())
        .map_err(|err| format!("Could not launch MSI installer: {err}"))
}

#[cfg(not(windows))]
pub fn launch_msi(path: &Path) -> Result<(), String> {
    Err(format!("MSI installer requires Windows: {}", path.display()))
}

#[cfg(windows)]
pub fn reveal_file(path: &Path) {
    let arg = format!("/select,{}", path.display());
    let _ = std::process::Command::new("explorer").arg(arg).spawn();
}

#[cfg(not(windows))]
pub fn reveal_file(_path: &Path) {}

/// Parse a GitHub `releases/latest` JSON document into an [`UpdateCheck`].
pub fn parse_release_json(body: &str, current: &str) -> Result<UpdateCheck, String> {
    let release: GhRelease =
        serde_json::from_str(body).map_err(|err| format!("Invalid release JSON: {err}"))?;
    let tag = release.tag_name.trim();
    if tag.is_empty() {
        return Err("Release metadata is missing tag_name".to_string());
    }
    let latest = normalize_version(tag);
    let latest_semver =
        parse_semver(&latest).ok_or_else(|| format!("Unrecognized release tag: {tag}"))?;
    let current_semver =
        parse_semver(current).ok_or_else(|| format!("Unrecognized current version: {current}"))?;
    let available = latest_semver > current_semver;
    let html_url = if release.html_url.trim().is_empty() {
        RELEASES_URL.to_string()
    } else {
        release.html_url.trim().to_string()
    };
    let msi_asset = release.assets.iter().find(|a| {
        let name = a.name.to_lowercase();
        name.ends_with(".msi") && is_web_url(&a.browser_download_url)
    });
    let zip_asset = release
        .assets
        .iter()
        .find(|a| {
            let name = a.name.to_lowercase();
            name.contains("portable")
                && name.ends_with(".zip")
                && is_web_url(&a.browser_download_url)
        })
        .or_else(|| {
            release.assets.iter().find(|a| {
                let name = a.name.to_lowercase();
                name.ends_with(".zip") && is_web_url(&a.browser_download_url)
            })
        });
    let title = if release.name.trim().is_empty() {
        format!("Mem0 Monitor v{latest}")
    } else {
        release.name.trim().to_string()
    };
    let info = ReleaseInfo {
        version: latest.clone(),
        tag: tag.to_string(),
        title,
        notes: release.body.trim().to_string(),
        html_url,
        published_at: release.published_at,
        msi_url: msi_asset.map(|a| a.browser_download_url.clone()),
        msi_name: msi_asset.map(|a| a.name.clone()),
        msi_sha256: msi_asset.and_then(|a| parse_sha256_digest(a.digest.as_deref())),
        msi_size: msi_asset.and_then(|a| a.size),
        zip_url: zip_asset.map(|a| a.browser_download_url.clone()),
        zip_name: zip_asset.map(|a| a.name.clone()),
        zip_sha256: zip_asset.and_then(|a| parse_sha256_digest(a.digest.as_deref())),
        zip_size: zip_asset.and_then(|a| a.size),
    };
    Ok(UpdateCheck {
        current: current.to_string(),
        latest,
        available,
        release: info,
    })
}

pub fn normalize_version(tag: &str) -> String {
    tag.trim().trim_start_matches(['v', 'V']).to_string()
}

/// Parse `major.minor.patch` (a missing minor/patch is treated as 0).
pub fn parse_semver(raw: &str) -> Option<(u64, u64, u64)> {
    let trimmed = normalize_version(raw);
    let core = trimmed.split(['-', '+']).next().unwrap_or_default().trim();
    if core.is_empty() {
        return None;
    }
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts
        .next()
        .map(|p| p.parse::<u64>())
        .transpose()
        .ok()?
        .unwrap_or(0);
    let patch = parts
        .next()
        .map(|p| p.parse::<u64>())
        .transpose()
        .ok()?
        .unwrap_or(0);
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

#[allow(dead_code)]
pub fn version_is_newer(latest: &str, current: &str) -> bool {
    match (parse_semver(latest), parse_semver(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

pub fn is_web_url(url: &str) -> bool {
    let trimmed = url.trim();
    trimmed.starts_with("https://") || trimmed.starts_with("http://")
}

// Compact pure-Rust FIPS 180-4 SHA-256 (avoids pulling an extra crate for verification).
struct Sha256 {
    state: [u32; 8],
    buf: [u8; 64],
    buf_len: usize,
    total_len: u64,
}

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

impl Sha256 {
    fn new() -> Self {
        Self {
            state: [
                0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a,
                0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
            ],
            buf: [0u8; 64],
            buf_len: 0,
            total_len: 0,
        }
    }

    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[4 * i],
                block[4 * i + 1],
                block[4 * i + 2],
                block[4 * i + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    fn update(&mut self, mut data: &[u8]) {
        self.total_len += data.len() as u64;
        if self.buf_len > 0 {
            let take = (64 - self.buf_len).min(data.len());
            self.buf[self.buf_len..self.buf_len + take].copy_from_slice(&data[..take]);
            self.buf_len += take;
            data = &data[take..];
            if self.buf_len == 64 {
                Self::compress(&mut self.state, &self.buf);
                self.buf_len = 0;
            }
        }
        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            Self::compress(&mut self.state, &block);
            data = &data[64..];
        }
        if !data.is_empty() {
            self.buf[..data.len()].copy_from_slice(data);
            self.buf_len = data.len();
        }
    }

    fn finalize_hex(mut self) -> String {
        let bit_len = self.total_len * 8;
        self.buf[self.buf_len] = 0x80;
        self.buf_len += 1;
        if self.buf_len > 56 {
            for slot in &mut self.buf[self.buf_len..64] {
                *slot = 0;
            }
            Self::compress(&mut self.state, &self.buf);
            self.buf_len = 0;
        }
        for slot in &mut self.buf[self.buf_len..56] {
            *slot = 0;
        }
        self.buf[56..64].copy_from_slice(&bit_len.to_be_bytes());
        Self::compress(&mut self.state, &self.buf);
        let mut out = String::with_capacity(64);
        for word in self.state {
            out.push_str(&format!("{word:08x}"));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn sha256_matches_nist_vectors() {
        let mut h = Sha256::new();
        assert_eq!(
            h.finalize_hex(),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        h = Sha256::new();
        h.update(b"abc");
        assert_eq!(
            h.finalize_hex(),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn download_url_restricts_to_github_https() {
        assert!(is_download_url("https://github.com/Raflyf/mem0/releases/download/v0.1.5/Mem0Setup.msi"));
        assert!(is_download_url("https://objects.githubusercontent.com/abc/file.msi"));
        assert!(!is_download_url("http://github.com/Raflyf/mem0/file.msi"));
        assert!(!is_download_url("https://evil.example.com/file.msi"));
    }

    #[test]
    fn compares_versions_numerically() {
        assert!(version_is_newer("v0.10.0", "0.9.9"));
        assert!(version_is_newer("0.2.1", "0.2.0"));
        assert!(version_is_newer("1.0.0", "0.9.9"));
        assert!(!version_is_newer("v0.2.0", "0.2.0"));
        assert!(!version_is_newer("0.1.9", "0.2.0"));
        assert!(!version_is_newer("0.2.0-beta.1", "0.2.0"));
        assert_eq!(parse_semver("v1.2"), Some((1, 2, 0)));
        assert_eq!(parse_semver("not-a-version"), None);
    }

    #[test]
    fn parses_release_and_assets_with_digest() {
        let digest = "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let raw = json!({
            "tag_name": "v0.3.0",
            "name": "Mem0 Monitor v0.3.0",
            "body": "Highlights\n- Native download",
            "html_url": "https://github.com/Raflyf/mem0/releases/tag/v0.3.0",
            "published_at": "2026-12-24T10:00:00Z",
            "assets": [
                {"name": "Mem0Setup.msi", "size": 5000, "digest": digest, "browser_download_url": "https://github.com/Raflyf/mem0/releases/download/v0.3.0/Mem0Setup.msi"},
                {"name": "Mem0Monitor-portable-0.3.0-win64.zip", "size": 2500, "browser_download_url": "https://github.com/Raflyf/mem0/releases/download/v0.3.0/portable.zip"}
            ]
        })
        .to_string();
        let check = parse_release_json(&raw, "0.2.0").expect("parse");
        assert!(check.available);
        assert_eq!(check.release.msi_size, Some(5000));
        assert_eq!(
            check.release.msi_sha256.as_deref(),
            Some("ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad")
        );
        assert!(check.release.zip_url.is_some());
    }

    #[test]
    fn detects_up_to_date_release() {
        let raw = json!({
            "tag_name": "v0.2.0",
            "html_url": "https://github.com/Raflyf/mem0/releases/tag/v0.2.0"
        })
        .to_string();
        let check = parse_release_json(&raw, "0.2.0").expect("parse");
        assert!(!check.available);
        assert_eq!(check.release.title, "Mem0 Monitor v0.2.0");
    }

    #[test]
    fn rejects_invalid_release_payloads() {
        assert!(parse_release_json("{}", "0.2.0").is_err());
        assert!(parse_release_json("not json", "0.2.0").is_err());
        assert!(parse_release_json(r#"{"tag_name":"nightly"}"#, "0.2.0").is_err());
    }
}
