use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Per-service connection config. A service can run in "local" mode (a local
/// qwen3tts-rs / qwen3-asr endpoint or CLI command) or "api" mode (an online
/// endpoint authenticated with an API key). API keys live only in this
/// app-local settings file — never in environment variables.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ServiceConfig {
    #[serde(default = "default_mode")]
    pub mode: String, // "local" | "api"
    #[serde(default)]
    pub local_url: String, // local HTTP service base URL
    #[serde(default)]
    pub local_command: String, // for CLI tools (e.g. qwen3tts-rs); {text}/{input}/{output} placeholders
    #[serde(default)]
    pub api_url: String, // online API endpoint
    #[serde(default)]
    pub api_key: String, // stored in-app only
    #[serde(default)]
    pub model: String, // configurable model name
}

fn default_mode() -> String {
    "local".into()
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            mode: default_mode(),
            local_url: String::new(),
            local_command: String::new(),
            api_url: String::new(),
            api_key: String::new(),
            model: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Settings {
    #[serde(default)]
    pub tts: ServiceConfig,
    #[serde(default)]
    pub voice_clone: ServiceConfig,
    #[serde(default)]
    pub subtitles: ServiceConfig,
}

/// Settings live next to the executable (app-local), consistent with how the
/// app resolves tools/ and Outputs/.
pub fn settings_path() -> PathBuf {
    let exe_dir = std::env::current_exe()
        .map(|p| p.parent().unwrap().to_path_buf())
        .unwrap_or_else(|_| PathBuf::from("."));
    exe_dir.join("settings.json")
}

pub fn load_settings() -> Settings {
    std::fs::read_to_string(settings_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

pub fn save_settings(settings: &Settings) -> Result<(), String> {
    let json = serde_json::to_string_pretty(settings).map_err(|e| e.to_string())?;
    std::fs::write(settings_path(), json).map_err(|e| format!("儲存設定失敗: {}", e))
}
