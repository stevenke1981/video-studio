use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde::Serialize;

use super::downloader::{Chapter, OutputFormat};
use super::tools::ToolManager;

/// Structured media information read from a downloaded file via ffprobe.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct MediaInfo {
    pub path: String,
    pub file_name: String,
    pub format_name: String,
    pub duration: f64,
    pub size_bytes: u64,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub fps: Option<f64>,
}

pub struct MediaProcessor {
    tool_mgr: ToolManager,
}

impl MediaProcessor {
    pub fn new(tool_mgr: ToolManager) -> Self {
        Self { tool_mgr }
    }

    pub fn split_chapters<F: FnMut(&str)>(
        &self,
        input: &Path,
        chapters: &[Chapter],
        output_dir: &Path,
        format: &OutputFormat,
        mut on_log: F,
    ) -> Result<Vec<PathBuf>, String> {
        let ffmpeg = self.tool_mgr.ffmpeg_path();
        let mut outputs = Vec::new();

        let stem = input
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();

        for (i, ch) in chapters.iter().enumerate() {
            let title = ch
                .title
                .as_deref()
                .unwrap_or(&format!("chapter_{:02}", i + 1))
                .replace(['\\', '/', ':', '*', '?', '"', '<', '>', '|'], "_");

            let ext = format.as_str();
            let out_name = format!("{}_{:02}_{}.{}", stem, i + 1, title, ext);
            let out_path = output_dir.join(&out_name);

            let duration = ch.end_time - ch.start_time;
            if duration <= 0.0 {
                on_log(&format!("  ⚠ 跳過無效章節: {}", title));
                continue;
            }

            on_log(&format!(
                "  ✂ 分割 [{:.1}s - {:.1}s]: {}",
                ch.start_time, ch.end_time, title
            ));

            let mut cmd = Command::new(&ffmpeg);
            cmd.arg("-y")
                .arg("-ss")
                .arg(format!("{:.3}", ch.start_time))
                .arg("-i")
                .arg(input)
                .arg("-t")
                .arg(format!("{:.3}", duration));

            match format {
                OutputFormat::Mp4 | OutputFormat::Mkv | OutputFormat::Mov => {
                    cmd.arg("-c:v")
                        .arg("libx264")
                        .arg("-preset")
                        .arg("ultrafast")
                        .arg("-c:a")
                        .arg("aac");
                }
                OutputFormat::Mp3 => {
                    cmd.arg("-vn")
                        .arg("-c:a")
                        .arg("libmp3lame")
                        .arg("-q:a")
                        .arg("2");
                }
                OutputFormat::Wav => {
                    cmd.arg("-vn").arg("-c:a").arg("pcm_s16le");
                }
                OutputFormat::Wmv => {
                    cmd.arg("-c:v")
                        .arg("wmv2")
                        .arg("-c:a")
                        .arg("wmav2")
                        .arg("-b:a")
                        .arg("192k");
                }
            }

            cmd.arg(&out_path)
                .stdout(Stdio::null())
                .stderr(Stdio::piped());

            let output = cmd
                .output()
                .map_err(|e| format!("執行 FFmpeg 失敗: {}", e))?;

            if output.status.success() {
                outputs.push(out_path);
                on_log(&format!("    ✓ {}", out_name));
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr);
                on_log(&format!(
                    "    ✗ FFmpeg 錯誤: {}",
                    &stderr[..stderr.len().min(200)]
                ));
            }
        }

        Ok(outputs)
    }

    pub fn convert_format<F: FnMut(&str)>(
        &self,
        input: &Path,
        target_format: &OutputFormat,
        output_dir: &Path,
        mut on_log: F,
    ) -> Result<PathBuf, String> {
        let ffmpeg = self.tool_mgr.ffmpeg_path();

        let stem = input
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string();
        let ext = target_format.as_str();
        let out_path = output_dir.join(format!("{}.{}", stem, ext));

        on_log(&format!(
            "  🔄 轉換格式: {} → {}",
            input.display(),
            out_path.display()
        ));

        let mut cmd = Command::new(&ffmpeg);
        cmd.arg("-y").arg("-i").arg(input);

        match target_format {
            OutputFormat::Mp4 => {
                cmd.arg("-c:v")
                    .arg("libx264")
                    .arg("-preset")
                    .arg("ultrafast");
                cmd.arg("-c:a").arg("aac");
            }
            OutputFormat::Mkv => {
                cmd.arg("-c").arg("copy");
            }
            OutputFormat::Mov => {
                cmd.arg("-c:v")
                    .arg("libx264")
                    .arg("-preset")
                    .arg("ultrafast");
                cmd.arg("-c:a").arg("aac");
            }
            OutputFormat::Mp3 => {
                cmd.arg("-vn")
                    .arg("-c:a")
                    .arg("libmp3lame")
                    .arg("-q:a")
                    .arg("2");
            }
            OutputFormat::Wav => {
                cmd.arg("-vn").arg("-c:a").arg("pcm_s16le");
            }
            OutputFormat::Wmv => {
                cmd.arg("-c:v")
                    .arg("wmv2")
                    .arg("-c:a")
                    .arg("wmav2")
                    .arg("-b:a")
                    .arg("192k");
            }
        }

        cmd.arg(&out_path)
            .stdout(Stdio::null())
            .stderr(Stdio::piped());

        let output = cmd
            .output()
            .map_err(|e| format!("執行 FFmpeg 失敗: {}", e))?;

        if output.status.success() {
            on_log(&format!("  ✓ 轉換完成: {}", out_path.display()));
            Ok(out_path)
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            Err(format!(
                "FFmpeg 轉換失敗: {}",
                &stderr[..stderr.len().min(500)]
            ))
        }
    }

    /// Reads resolution / duration / codecs / size from a media file via ffprobe.
    pub fn probe_info(&self, path: &Path) -> Result<MediaInfo, String> {
        let ffprobe = self.tool_mgr.ffprobe_path();
        let output = Command::new(&ffprobe)
            .arg("-v")
            .arg("quiet")
            .arg("-print_format")
            .arg("json")
            .arg("-show_format")
            .arg("-show_streams")
            .arg(path)
            .output()
            .map_err(|e| format!("執行 ffprobe 失敗: {}", e))?;

        if !output.status.success() {
            return Err(format!("ffprobe 失敗 (exit {})", output.status));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let json: serde_json::Value =
            serde_json::from_str(&stdout).map_err(|e| format!("解析 ffprobe JSON 失敗: {}", e))?;

        let format = &json["format"];
        let duration = format["duration"]
            .as_str()
            .and_then(|s| s.parse().ok())
            .unwrap_or(0.0);
        let size_bytes = format["size"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0);
        let format_name = format["format_name"].as_str().unwrap_or("").to_string();

        let mut width = None;
        let mut height = None;
        let mut video_codec = None;
        let mut audio_codec = None;
        let mut fps = None;

        if let Some(streams) = json["streams"].as_array() {
            for s in streams {
                match s["codec_type"].as_str() {
                    Some("video") if video_codec.is_none() => {
                        video_codec = s["codec_name"].as_str().map(|x| x.to_string());
                        width = s["width"].as_u64().map(|x| x as u32);
                        height = s["height"].as_u64().map(|x| x as u32);
                        if let Some(rate) = s["avg_frame_rate"].as_str() {
                            if let Some((n, d)) = rate.split_once('/') {
                                if let (Ok(n), Ok(d)) = (n.parse::<f64>(), d.parse::<f64>()) {
                                    if d > 0.0 {
                                        fps = Some(n / d);
                                    }
                                }
                            }
                        }
                    }
                    Some("audio") if audio_codec.is_none() => {
                        audio_codec = s["codec_name"].as_str().map(|x| x.to_string());
                    }
                    _ => {}
                }
            }
        }

        Ok(MediaInfo {
            path: path.display().to_string(),
            file_name: path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default(),
            format_name,
            duration,
            size_bytes,
            width,
            height,
            video_codec,
            audio_codec,
            fps,
        })
    }
}
