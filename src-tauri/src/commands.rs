use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter};

use crate::backend::downloader::{DownloadOptions, DownloadProgress, Downloader, OutputFormat, Quality, VideoInfo};
use crate::backend::media::{ExportSegment, MediaInfo, MediaProcessor, Segment};
use crate::backend::playlist::{PlaylistInfo, PlaylistParser};
use crate::backend::settings::{load_settings, save_settings, Settings};
use crate::backend::tools::{ToolManager, ToolStatusEntry};

/// Global stop flag for download cancellation.
static STOP_FLAG: AtomicBool = AtomicBool::new(false);

// ─── Event payloads ───────────────────────────────────────────────────────────

#[derive(Clone, Serialize)]
struct ProgressPayload {
    percent: f64,
    speed: String,
    eta: String,
    size: String,
}

#[derive(Clone, Serialize)]
struct LogPayload {
    message: String,
}

#[derive(Clone, Serialize)]
struct CompletePayload {
    files: Vec<String>,
    count: usize,
}

#[derive(Clone, Serialize)]
struct ErrorPayload {
    message: String,
}

#[derive(Clone, Serialize)]
struct ToolProgressPayload {
    tool: String,
    percent: f64,
}

// ─── Request struct ───────────────────────────────────────────────────────────

#[derive(Deserialize)]
pub struct DownloadRequest {
    pub urls: Vec<String>,
    pub quality: String,
    pub format: String,
    pub subtitles: bool,
    pub split_chapters: bool,
    pub clip_start: Option<String>,
    pub clip_end: Option<String>,
}

// ─── Commands ─────────────────────────────────────────────────────────────────

#[tauri::command]
pub fn initialize() -> Result<Vec<ToolStatusEntry>, String> {
    let mgr = ToolManager::new();
    Ok(mgr.check_status())
}

#[tauri::command]
pub async fn update_tools(app: AppHandle) -> Result<(), String> {
    let mgr = ToolManager::new();
    let status = mgr.check_status();

    for entry in status {
        if let crate::backend::tools::ToolStatus::Missing(_) = entry.status {
            let tool_name = entry.name.clone();
            let app_clone = app.clone();
            let mgr_clone = mgr.clone();

            // Download in blocking task since it uses reqwest::blocking
            let result = tokio::task::spawn_blocking(move || {
                mgr_clone.download_tool(&tool_name, |percent| {
                    let _ = app_clone.emit(
                        "tool-progress",
                        ToolProgressPayload {
                            tool: tool_name.clone(),
                            percent,
                        },
                    );
                })
            })
            .await
            .map_err(|e| format!("Task join error: {}", e))?;

            result?;
        }
    }

    Ok(())
}

#[tauri::command]
pub async fn fetch_info(url: String) -> Result<VideoInfo, String> {
    tokio::task::spawn_blocking(move || {
        let mgr = ToolManager::new();
        let downloader = Downloader::new(mgr);
        downloader.fetch_metadata(&url)
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub async fn parse_playlist(url: String) -> Result<PlaylistInfo, String> {
    tokio::task::spawn_blocking(move || {
        let mgr = ToolManager::new();
        let parser = PlaylistParser::new(mgr);
        parser.parse(&url)
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub fn start_download(app: AppHandle, opts: DownloadRequest) -> Result<(), String> {
    // Reset stop flag
    STOP_FLAG.store(false, Ordering::SeqCst);

    let mgr = ToolManager::new();
    let output_dir = mgr.output_dir();

    let download_opts = DownloadOptions {
        urls: opts.urls,
        quality: Quality::from_str(&opts.quality),
        format: OutputFormat::from_str(&opts.format),
        download_subtitles: opts.subtitles,
        split_chapters: opts.split_chapters,
        clip_start: opts.clip_start,
        clip_end: opts.clip_end,
        output_dir: output_dir.clone(),
    };

    // Spawn a blocking thread for the download (yt-dlp is a subprocess)
    std::thread::spawn(move || {
        let downloader = Downloader::new(mgr.clone());

        let app_progress = app.clone();
        let app_log = app.clone();
        let app_log_chapters = app.clone();
        let app_complete = app.clone();
        let app_error = app.clone();

        let result = downloader.run_download(
            &download_opts,
            &STOP_FLAG,
            move |progress: DownloadProgress| {
                let _ = app_progress.emit(
                    "download-progress",
                    ProgressPayload {
                        percent: progress.percent,
                        speed: progress.speed,
                        eta: progress.eta,
                        size: progress.size,
                    },
                );
            },
            move |msg: &str| {
                let _ = app_log.emit(
                    "download-log",
                    LogPayload {
                        message: msg.to_string(),
                    },
                );
            },
        );

        match result {
            Ok(files) => {
                // If split_chapters is requested, split each downloaded file
                let mut final_files: Vec<String> = Vec::new();

                if download_opts.split_chapters {
                    let media = MediaProcessor::new(mgr.clone());
                    for file in &files {
                        // Try to get chapters from the video metadata
                        if let Ok(info) = downloader.fetch_metadata(
                            &download_opts.urls.first().cloned().unwrap_or_default(),
                        ) {
                            let chapters = info.chapters.unwrap_or_else(|| {
                                info.description
                                    .as_deref()
                                    .map(Downloader::parse_chapters_from_description)
                                    .unwrap_or_default()
                            });

                            if !chapters.is_empty() {
                                let app_log2 = app_log_chapters.clone();
                                match media.split_chapters(
                                    file,
                                    &chapters,
                                    &output_dir,
                                    &download_opts.format,
                                    |msg| {
                                        let _ = app_log2.emit(
                                            "download-log",
                                            LogPayload { message: msg.to_string() },
                                        );
                                    },
                                ) {
                                    Ok(split_files) => {
                                        for f in split_files {
                                            final_files.push(f.display().to_string());
                                        }
                                    }
                                    Err(e) => {
                                        let _ = app_log_chapters.emit(
                                            "download-log",
                                            LogPayload {
                                                message: format!("⚠ 章節分割失敗: {}", e),
                                            },
                                        );
                                        final_files.push(file.display().to_string());
                                    }
                                }
                            } else {
                                final_files.push(file.display().to_string());
                            }
                        } else {
                            final_files.push(file.display().to_string());
                        }
                    }
                } else {
                    final_files = files.iter().map(|f| f.display().to_string()).collect();
                }

                let count = final_files.len();
                let _ = app_complete.emit(
                    "download-complete",
                    CompletePayload {
                        files: final_files,
                        count,
                    },
                );
            }
            Err(e) => {
                let _ = app_error.emit(
                    "download-error",
                    ErrorPayload {
                        message: e.to_string(),
                    },
                );
            }
        }
    });

    Ok(())
}

#[tauri::command]
pub fn stop_download() {
    STOP_FLAG.store(true, Ordering::SeqCst);
}

#[tauri::command]
pub fn open_output_folder() -> Result<(), String> {
    let mgr = ToolManager::new();
    let dir = mgr.output_dir();
    open::that(&dir).map_err(|e| format!("開啟資料夾失敗: {}", e))
}

#[tauri::command]
pub fn probe_media(path: String) -> Result<MediaInfo, String> {
    MediaProcessor::new(ToolManager::new()).probe_info(std::path::Path::new(&path))
}

#[tauri::command]
pub fn open_containing_folder(path: String) -> Result<(), String> {
    let file = std::path::Path::new(&path);
    let parent = file
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .ok_or_else(|| format!("無法取得所在資料夾：{}", path))?;
    open::that(parent).map_err(|e| format!("開啟資料夾失敗: {}", e))
}

// ─── Node editor: splitting (P2) ──────────────────────────────────────────────

#[tauri::command]
pub async fn split_by_chapters(path: String) -> Result<Vec<Segment>, String> {
    tokio::task::spawn_blocking(move || {
        let media = MediaProcessor::new(ToolManager::new());
        let chapters = media.chapters_from_file(Path::new(&path))?;
        Ok(MediaProcessor::segments_from_chapters(&chapters))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub fn split_by_ranges(ranges: Vec<(f64, f64)>) -> Result<Vec<Segment>, String> {
    Ok(MediaProcessor::segments_from_ranges(&ranges))
}

#[tauri::command]
pub async fn split_by_scenes(path: String, threshold: f32) -> Result<Vec<Segment>, String> {
    tokio::task::spawn_blocking(move || {
        let media = MediaProcessor::new(ToolManager::new());
        let p = Path::new(&path);
        let duration = media.duration(p)?;
        let times = media.detect_scenes(p, threshold)?;
        Ok(MediaProcessor::segments_from_scene_times(&times, duration))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub async fn split_by_interval(path: String, interval: f64) -> Result<Vec<Segment>, String> {
    tokio::task::spawn_blocking(move || {
        let media = MediaProcessor::new(ToolManager::new());
        let duration = media.duration(Path::new(&path))?;
        Ok(MediaProcessor::segments_from_interval(duration, interval))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

// ─── Node editor: thumbnails + export (P3/P4) ─────────────────────────────────

#[tauri::command]
pub async fn extract_thumbnails(path: String, times: Vec<f64>) -> Result<Vec<String>, String> {
    tokio::task::spawn_blocking(move || {
        Ok(MediaProcessor::new(ToolManager::new()).extract_thumbnails(Path::new(&path), &times))
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

#[tauri::command]
pub async fn export_concat(segments: Vec<ExportSegment>, format: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        let mgr = ToolManager::new();
        let media = MediaProcessor::new(mgr.clone());
        let output_dir = mgr.output_dir();
        let (ext, audio_only) = match format.as_str() {
            "mkv" => ("mkv", false),
            "mov" => ("mov", false),
            "mp3" => ("mp3", true),
            "wav" => ("wav", true),
            "m4a" => ("m4a", true),
            _ => ("mp4", false),
        };
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let output = output_dir.join(format!("export_{}.{}", stamp, ext));
        let result = media.export_concat(&segments, &output, audio_only, |_| {})?;
        Ok(result.display().to_string())
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

// ─── Settings (app-local config for TTS / voice-clone / subtitles) ────────────

#[tauri::command]
pub fn get_settings() -> Settings {
    load_settings()
}

#[tauri::command]
pub fn set_settings(settings: Settings) -> Result<(), String> {
    save_settings(&settings)
}

// ─── TTS 語音合成（本機 qwen3tts-rs 命令 或 線上 API）─────────────────────────

#[tauri::command]
pub async fn tts_synthesize(text: String, voice: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        if text.trim().is_empty() {
            return Err("請輸入要合成的文字".into());
        }
        let settings = load_settings();
        let cfg = settings.tts;
        let out_dir = ToolManager::new().output_dir();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let out_path = out_dir.join(format!("tts_{}.wav", stamp));

        if cfg.mode == "api" {
            if cfg.api_url.is_empty() || cfg.api_key.is_empty() {
                return Err("API 模式需先設定 API URL 與 API Key".into());
            }
            let url = if cfg.api_url.contains("/v1/") {
                cfg.api_url.clone()
            } else {
                format!("{}/v1/audio/speech", cfg.api_url.trim_end_matches('/'))
            };
            let client = reqwest::blocking::Client::new();
            let resp = client
                .post(&url)
                .header("Authorization", format!("Bearer {}", cfg.api_key))
                .header("Content-Type", "application/json")
                .json(&serde_json::json!({
                    "model": cfg.model,
                    "input": text,
                    "voice": voice,
                }))
                .send()
                .map_err(|e| format!("TTS API 請求失敗: {}", e))?;
            if !resp.status().is_success() {
                return Err(format!(
                    "TTS API 錯誤 ({}): {}",
                    resp.status(),
                    resp.text().unwrap_or_default()
                ));
            }
            let bytes = resp.bytes().map_err(|e| format!("讀取音訊失敗: {}", e))?;
            std::fs::write(&out_path, &bytes).map_err(|e| format!("儲存音訊失敗: {}", e))?;
        } else {
            if cfg.local_command.is_empty() {
                return Err("本機模式需先設定 local_command（qwen3tts-rs 合成命令）".into());
            }
            let cmd_str = cfg
                .local_command
                .replace("{text}", &text)
                .replace("{voice}", &voice)
                .replace("{output}", &out_path.display().to_string());
            let status = std::process::Command::new("cmd")
                .args(["/C", &cmd_str])
                .status()
                .map_err(|e| format!("執行本機 TTS 失敗: {}", e))?;
            if !status.success() {
                return Err(format!("本機 TTS 命令失敗 (exit {})", status));
            }
        }

        if !out_path.exists() {
            return Err("未產生音訊檔".into());
        }
        Ok(out_path.display().to_string())
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

// ─── 聲音複製（qwen3tts-rs Voice Clone 本機命令 或 線上 API）──────────────────

#[tauri::command]
pub async fn voice_clone_synthesize(
    reference_audio: String,
    reference_text: String,
    text: String,
) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        if text.trim().is_empty() {
            return Err("請輸入要合成的文字".into());
        }
        if reference_audio.trim().is_empty() {
            return Err("請提供參考音訊檔路徑".into());
        }
        let settings = load_settings();
        let cfg = settings.voice_clone;
        let out_dir = ToolManager::new().output_dir();
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let out_path = out_dir.join(format!("voice_clone_{}.wav", stamp));

        if cfg.mode == "api" {
            if cfg.api_url.is_empty() || cfg.api_key.is_empty() {
                return Err("API 模式需先設定 API URL 與 API Key".into());
            }
            let client = reqwest::blocking::Client::new();
            let resp = client
                .post(&cfg.api_url)
                .header("Authorization", format!("Bearer {}", cfg.api_key))
                .header("Content-Type", "application/json")
                .json(&serde_json::json!({
                    "model": cfg.model,
                    "input": text,
                    "reference_audio": reference_audio,
                    "reference_text": reference_text,
                }))
                .send()
                .map_err(|e| format!("聲音複製 API 請求失敗: {}", e))?;
            if !resp.status().is_success() {
                return Err(format!(
                    "聲音複製 API 錯誤 ({}): {}",
                    resp.status(),
                    resp.text().unwrap_or_default()
                ));
            }
            let bytes = resp.bytes().map_err(|e| format!("讀取音訊失敗: {}", e))?;
            std::fs::write(&out_path, &bytes).map_err(|e| format!("儲存音訊失敗: {}", e))?;
        } else {
            if cfg.local_command.is_empty() {
                return Err("本機模式需先設定 local_command（qwen3tts-rs Voice Clone 命令）".into());
            }
            let cmd_str = cfg
                .local_command
                .replace("{reference_audio}", &reference_audio)
                .replace("{reference_text}", &reference_text)
                .replace("{text}", &text)
                .replace("{output}", &out_path.display().to_string());
            let status = std::process::Command::new("cmd")
                .args(["/C", &cmd_str])
                .status()
                .map_err(|e| format!("執行本機聲音複製失敗: {}", e))?;
            if !status.success() {
                return Err(format!("本機聲音複製命令失敗 (exit {})", status));
            }
        }

        if !out_path.exists() {
            return Err("未產生音訊檔".into());
        }
        Ok(out_path.display().to_string())
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}

// ─── 字幕工具（qwen3-asr 本機 或 線上 API → SRT）──────────────────────────────

#[tauri::command]
pub async fn asr_transcribe(media_path: String) -> Result<String, String> {
    tokio::task::spawn_blocking(move || {
        if media_path.trim().is_empty() {
            return Err("請提供媒體檔路徑".into());
        }
        let settings = load_settings();
        let cfg = settings.subtitles;

        if cfg.mode == "api" {
            if cfg.api_url.is_empty() || cfg.api_key.is_empty() {
                return Err("API 模式需先設定 API URL 與 API Key".into());
            }
            let client = reqwest::blocking::Client::new();
            let resp = client
                .post(&cfg.api_url)
                .header("Authorization", format!("Bearer {}", cfg.api_key))
                .header("Content-Type", "application/json")
                .json(&serde_json::json!({
                    "model": cfg.model,
                    "input": media_path,
                }))
                .send()
                .map_err(|e| format!("ASR API 請求失敗: {}", e))?;
            if !resp.status().is_success() {
                return Err(format!(
                    "ASR API 錯誤 ({}): {}",
                    resp.status(),
                    resp.text().unwrap_or_default()
                ));
            }
            let body = resp.text().map_err(|e| format!("讀取回應失敗: {}", e))?;
            // Accept either plain SRT text or JSON with a "text" field.
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) {
                if let Some(t) = json.get("text").and_then(|v| v.as_str()) {
                    return Ok(t.to_string());
                }
            }
            Ok(body)
        } else if !cfg.local_url.is_empty() {
            // Local qwen3-asr HTTP service.
            let client = reqwest::blocking::Client::new();
            let resp = client
                .post(&cfg.local_url)
                .json(&serde_json::json!({
                    "model": cfg.model,
                    "input": media_path,
                }))
                .send()
                .map_err(|e| format!("本機 ASR 請求失敗: {}", e))?;
            if !resp.status().is_success() {
                return Err(format!(
                    "本機 ASR 錯誤 ({}): {}",
                    resp.status(),
                    resp.text().unwrap_or_default()
                ));
            }
            let body = resp.text().map_err(|e| format!("讀取回應失敗: {}", e))?;
            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&body) {
                if let Some(t) = json.get("text").and_then(|v| v.as_str()) {
                    return Ok(t.to_string());
                }
            }
            Ok(body)
        } else if !cfg.local_command.is_empty() {
            // Local CLI command producing an SRT file ({input}/{output} placeholders).
            let out_dir = ToolManager::new().output_dir();
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let out_path = out_dir.join(format!("subs_{}.srt", stamp));
            let cmd_str = cfg
                .local_command
                .replace("{input}", &media_path)
                .replace("{output}", &out_path.display().to_string());
            let status = std::process::Command::new("cmd")
                .args(["/C", &cmd_str])
                .status()
                .map_err(|e| format!("執行本機 ASR 失敗: {}", e))?;
            if !status.success() {
                return Err(format!("本機 ASR 命令失敗 (exit {})", status));
            }
            std::fs::read_to_string(&out_path)
                .map_err(|e| format!("讀取 SRT 失敗: {}（輸出檔：{}）", e, out_path.display()))
        } else {
            Err("本機模式需先設定 local_url（qwen3-asr 服務）或 local_command".into())
        }
    })
    .await
    .map_err(|e| format!("Task join error: {}", e))?
}
