//! GitHub Releases update check for Mem0 Monitor.
//!
//! One lightweight request on launch (and on demand from Settings) compares
//! the installed version with the latest published GitHub release.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

pub const DEFAULT_API_URL: &str = "https://api.github.com/repos/Raflyf/mem0/releases/latest";
pub const RELEASES_URL: &str = "https://github.com/Raflyf/mem0/releases/latest";

#[derive(Clone, Debug, Serialize)]
pub struct ReleaseInfo {
    pub version: String,
    pub tag: String,
    pub title: String,
    pub notes: String,
    pub html_url: String,
    pub published_at: Option<String>,
    pub msi_url: Option<String>,
    pub zip_url: Option<String>,
}

#[derive(Clone, Debug, Serialize)]
pub struct UpdateCheck {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub release: ReleaseInfo,
}

#[derive(Clone, Debug, Deserialize)]
struct GhAsset {
    #[serde(default)]
    name: String,
    #[serde(default)]
    browser_download_url: String,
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

/// Fetch the latest published GitHub release and compare it with `current_version`.
pub fn check_for_update() -> Result<UpdateCheck, String> {
    let current = current_version();
    let url = std::env::var("MEM0_UPDATE_API_URL")
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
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
    let msi_url = release
        .assets
        .iter()
        .find(|a| {
            let name = a.name.to_lowercase();
            name.ends_with(".msi") && is_web_url(&a.browser_download_url)
        })
        .map(|a| a.browser_download_url.clone());
    let zip_url = release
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
        })
        .map(|a| a.browser_download_url.clone());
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
        msi_url,
        zip_url,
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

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
    fn parses_release_and_assets() {
        let raw = json!({
            "tag_name": "v0.3.0",
            "name": "Mem0 Monitor v0.3.0",
            "body": "Highlights\n- Update popup",
            "html_url": "https://github.com/Raflyf/mem0/releases/tag/v0.3.0",
            "published_at": "2026-12-24T10:00:00Z",
            "assets": [
                {"name": "Mem0Setup.msi", "browser_download_url": "https://github.com/Raflyf/mem0/releases/download/v0.3.0/Mem0Setup.msi"},
                {"name": "Mem0Monitor-portable-0.3.0-win64.zip", "browser_download_url": "https://github.com/Raflyf/mem0/releases/download/v0.3.0/portable.zip"}
            ]
        })
        .to_string();
        let check = parse_release_json(&raw, "0.2.0").expect("parse");
        assert!(check.available);
        assert_eq!(check.latest, "0.3.0");
        assert_eq!(check.release.title, "Mem0 Monitor v0.3.0");
        assert_eq!(
            check.release.msi_url.as_deref(),
            Some("https://github.com/Raflyf/mem0/releases/download/v0.3.0/Mem0Setup.msi")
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
        assert_eq!(check.release.notes, "");
    }

    #[test]
    fn rejects_invalid_release_payloads() {
        assert!(parse_release_json("{}", "0.2.0").is_err());
        assert!(parse_release_json("not json", "0.2.0").is_err());
        assert!(parse_release_json(r#"{"tag_name":"nightly"}"#, "0.2.0").is_err());
    }
}
