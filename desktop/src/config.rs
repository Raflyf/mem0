use serde::{Deserialize, Serialize};
use std::path::PathBuf;

fn default_refresh() -> u64 {
    30
}

fn default_true() -> bool {
    true
}

fn default_instabox_base() -> String {
    "https://api.instabox.sh".to_string()
}

fn default_theme() -> String {
    "graphite".to_string()
}

fn default_accent() -> String {
    crate::theme::DEFAULT_ACCENT.to_string()
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Config {
    #[serde(default)]
    pub gateway_url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default)]
    pub instabox_api_key: String,
    #[serde(default)]
    pub instabox_machine_id: String,
    #[serde(default = "default_instabox_base")]
    pub instabox_api_base: String,
    #[serde(default = "default_refresh")]
    pub refresh_secs: u64,
    #[serde(default = "default_true")]
    pub auto_refresh: bool,
    #[serde(default = "default_theme")]
    pub theme: String,
    #[serde(default = "default_accent")]
    pub accent_hex: String,
    #[serde(default = "default_true")]
    pub ambient_motion: bool,
    #[serde(default)]
    pub dismissed_update: String,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            gateway_url: String::new(),
            api_key: String::new(),
            instabox_api_key: String::new(),
            instabox_machine_id: String::new(),
            instabox_api_base: default_instabox_base(),
            refresh_secs: default_refresh(),
            auto_refresh: true,
            theme: default_theme(),
            accent_hex: default_accent(),
            ambient_motion: true,
            dismissed_update: String::new(),
        }
    }
}

impl Config {
    pub fn config_dir() -> PathBuf {
        let base = std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("Mem0Monitor")
    }

    pub fn config_path() -> PathBuf {
        Self::config_dir().join("config.json")
    }

    /// Loads `%APPDATA%\Mem0Monitor\config.json`. When the file does not exist
    /// yet, optional environment seeds (`MEM0_MONITOR_URL`, `MEM0_MONITOR_API_KEY`)
    /// let power users start the app without hand-typing the gateway details.
    pub fn load() -> Self {
        let path = Self::config_path();
        if let Ok(raw) = std::fs::read_to_string(&path) {
            if let Ok(cfg) = serde_json::from_str::<Config>(&raw) {
                return cfg;
            }
            // Preserve unreadable config before defaults can overwrite it on save.
            let backup = path.with_file_name(format!(
                "config.json.corrupt.{}",
                chrono::Local::now().format("%Y%m%d%H%M%S")
            ));
            let _ = std::fs::rename(&path, backup);
        }
        let mut cfg = Config::default();
        if let Ok(v) = std::env::var("MEM0_MONITOR_URL") {
            cfg.gateway_url = v;
        }
        if let Ok(v) = std::env::var("MEM0_MONITOR_API_KEY") {
            cfg.api_key = v;
        }
        cfg
    }

    pub fn save(&self) -> Result<PathBuf, String> {
        let dir = Self::config_dir();
        std::fs::create_dir_all(&dir)
            .map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
        let path = dir.join("config.json");
        let tmp = dir.join("config.json.tmp");
        let raw = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(&tmp, raw)
            .map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &path)
            .map_err(|e| format!("Could not finalize {}: {e}", path.display()))?;
        Ok(path)
    }

    pub fn trimmed_gateway(&self) -> String {
        self.gateway_url.trim().trim_end_matches('/').to_string()
    }

    pub fn theme_id(&self) -> crate::theme::ThemeId {
        crate::theme::ThemeId::from_key(&self.theme)
    }
}
