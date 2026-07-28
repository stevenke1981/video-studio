use serde::{Deserialize, Serialize};
use std::process::{Command, Stdio};

use super::tools::ToolManager;

#[derive(Debug, Clone, Deserialize, Serialize, PartialEq)]
pub struct PlaylistEntry {
    pub title: String,
    pub url: String,
    pub duration: Option<f64>,
    pub id: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct PlaylistInfo {
    pub title: String,
    pub entries: Vec<PlaylistEntry>,
}

pub struct PlaylistParser {
    tool_mgr: ToolManager,
}

impl PlaylistParser {
    pub fn new(tool_mgr: ToolManager) -> Self {
        Self { tool_mgr }
    }

    pub fn is_playlist_url(url: &str) -> bool {
        url.contains("list=") && (url.contains("youtube.com") || url.contains("youtu.be"))
    }

    pub fn parse(&self, url: &str) -> Result<PlaylistInfo, String> {
        let yt_dlp = self.tool_mgr.yt_dlp_path();

        let output = Command::new(&yt_dlp)
            .arg("-J")
            .arg("--flat-playlist")
            .arg("--no-warnings")
            .arg(url)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("執行 yt-dlp 失敗: {}", e))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("解析播放清單失敗: {}", stderr));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let json: serde_json::Value =
            serde_json::from_str(&stdout).map_err(|e| format!("解析 JSON 失敗: {}", e))?;

        let title = json["title"]
            .as_str()
            .unwrap_or("未知播放清單")
            .to_string();

        let entries = json["entries"]
            .as_array()
            .map(|arr| {
                arr.iter()
                    .filter_map(|item| {
                        let entry_title = item["title"].as_str()?.to_string();
                        let entry_url = item["url"]
                            .as_str()
                            .or_else(|| item["webpage_url"].as_str())
                            .map(|u| {
                                if u.starts_with("http") {
                                    u.to_string()
                                } else {
                                    format!("https://www.youtube.com/watch?v={}", u)
                                }
                            })?;

                        Some(PlaylistEntry {
                            title: entry_title,
                            url: entry_url,
                            duration: item["duration"].as_f64(),
                            id: item["id"].as_str().map(|s| s.to_string()),
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();

        Ok(PlaylistInfo { title, entries })
    }
}
