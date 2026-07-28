use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use regex::Regex;
use serde::{Deserialize, Serialize};

use super::downloader::{Chapter, OutputFormat};
use super::tools::ToolManager;

/// Structured media information read from a downloaded file via ffprobe.
#[derive(Debug, Clone, Serialize)]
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

/// A single editable segment (clip) in the node editor: a time range within a source file.
#[derive(Debug, Clone, Serialize)]
pub struct Segment {
    pub title: String,
    pub start: f64,
    pub end: f64,
}

/// An ordered clip requested for export (source file + time range).
#[derive(Debug, Clone, Deserialize)]
pub struct ExportSegment {
    pub src: String,
    pub start: f64,
    pub end: f64,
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
                    cmd.arg("-vn").arg("-c:a").arg("libmp3lame").arg("-q:a").arg("2");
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

            cmd.arg(&out_path).stdout(Stdio::null()).stderr(Stdio::piped());

            let output = cmd.output().map_err(|e| format!("執行 FFmpeg 失敗: {}", e))?;

            if output.status.success() {
                outputs.push(out_path);
                on_log(&format!("    ✓ {}", out_name));
            } else {
                let stderr = String::from_utf8_lossy(&output.stderr);
                on_log(&format!("    ✗ FFmpeg 錯誤: {}", &stderr[..stderr.len().min(200)]));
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

        on_log(&format!("  🔄 轉換格式: {} → {}", input.display(), out_path.display()));

        let mut cmd = Command::new(&ffmpeg);
        cmd.arg("-y").arg("-i").arg(input);

        match target_format {
            OutputFormat::Mp4 => {
                cmd.arg("-c:v").arg("libx264").arg("-preset").arg("ultrafast");
                cmd.arg("-c:a").arg("aac");
            }
            OutputFormat::Mkv => {
                cmd.arg("-c").arg("copy");
            }
            OutputFormat::Mov => {
                cmd.arg("-c:v").arg("libx264").arg("-preset").arg("ultrafast");
                cmd.arg("-c:a").arg("aac");
            }
            OutputFormat::Mp3 => {
                cmd.arg("-vn").arg("-c:a").arg("libmp3lame").arg("-q:a").arg("2");
            }
            OutputFormat::Wav => {
                cmd.arg("-vn").arg("-c:a").arg("pcm_s16le");
            }
            OutputFormat::Wmv => {
                cmd.arg("-c:v").arg("wmv2").arg("-c:a").arg("wmav2").arg("-b:a").arg("192k");
            }
        }

        cmd.arg(&out_path).stdout(Stdio::null()).stderr(Stdio::piped());

        let output = cmd.output().map_err(|e| format!("執行 FFmpeg 失敗: {}", e))?;

        if output.status.success() {
            on_log(&format!("  ✓ 轉換完成: {}", out_path.display()));
            Ok(out_path)
        } else {
            let stderr = String::from_utf8_lossy(&output.stderr);
            Err(format!("FFmpeg 轉換失敗: {}", &stderr[..stderr.len().min(500)]))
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
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "ffprobe 失敗 (exit {}) on {}: {}",
                output.status,
                path.display(),
                stderr.trim()
            ));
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

    /* ---------- splitting (node editor P2) ---------- */

    /// Total duration (seconds) of a media file via ffprobe.
    pub fn duration(&self, input: &Path) -> Result<f64, String> {
        Ok(self.probe_info(input)?.duration)
    }

    /// Read embedded chapters from a media file via ffprobe.
    pub fn chapters_from_file(&self, input: &Path) -> Result<Vec<Chapter>, String> {
        let ffprobe = self.tool_mgr.ffprobe_path();
        let output = Command::new(&ffprobe)
            .arg("-v")
            .arg("quiet")
            .arg("-print_format")
            .arg("json")
            .arg("-show_chapters")
            .arg(input)
            .output()
            .map_err(|e| format!("執行 ffprobe 失敗: {}", e))?;
        let stdout = String::from_utf8_lossy(&output.stdout);
        let json: serde_json::Value =
            serde_json::from_str(&stdout).map_err(|e| format!("解析 ffprobe JSON 失敗: {}", e))?;
        let mut chapters = Vec::new();
        if let Some(chs) = json["chapters"].as_array() {
            for c in chs {
                let start = c["start_time"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let end = c["end_time"].as_str().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let title = c["tags"]["title"].as_str().unwrap_or("").to_string();
                chapters.push(Chapter {
                    start_time: start,
                    end_time: end,
                    title: Some(title),
                });
            }
        }
        Ok(chapters)
    }

    /// Detect scene-change timestamps (seconds) via FFmpeg scene detection.
    pub fn detect_scenes(&self, input: &Path, threshold: f32) -> Result<Vec<f64>, String> {
        let ffmpeg = self.tool_mgr.ffmpeg_path();
        let vf = format!("select='gt(scene,{})',showinfo", threshold);
        let output = Command::new(&ffmpeg)
            .arg("-i")
            .arg(input)
            .arg("-vf")
            .arg(&vf)
            .arg("-vsync")
            .arg("vfr")
            .arg("-f")
            .arg("null")
            .arg("-")
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .output()
            .map_err(|e| format!("執行 FFmpeg 失敗: {}", e))?;
        let stderr = String::from_utf8_lossy(&output.stderr);
        let re = Regex::new(r"pts_time:\s*([\d.]+)").unwrap();
        let mut times: Vec<f64> = re
            .captures_iter(&stderr)
            .filter_map(|c| c[1].parse().ok())
            .collect();
        times.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        times.dedup();
        Ok(times)
    }

    pub fn segments_from_chapters(chapters: &[Chapter]) -> Vec<Segment> {
        chapters
            .iter()
            .enumerate()
            .map(|(i, c)| Segment {
                title: c
                    .title
                    .clone()
                    .filter(|t| !t.trim().is_empty())
                    .unwrap_or_else(|| format!("章節 {}", i + 1)),
                start: c.start_time,
                end: c.end_time,
            })
            .filter(|s| s.end > s.start)
            .collect()
    }

    pub fn segments_from_ranges(ranges: &[(f64, f64)]) -> Vec<Segment> {
        ranges
            .iter()
            .enumerate()
            .map(|(i, (s, e))| Segment {
                title: format!("片段 {}", i + 1),
                start: *s,
                end: *e,
            })
            .filter(|s| s.end > s.start)
            .collect()
    }

    pub fn segments_from_interval(duration: f64, interval: f64) -> Vec<Segment> {
        let mut segs = Vec::new();
        if interval <= 0.0 {
            return segs;
        }
        let mut t = 0.0;
        while t < duration {
            let end = (t + interval).min(duration);
            segs.push(Segment {
                title: format!("片段 {}", segs.len() + 1),
                start: t,
                end,
            });
            t = end;
        }
        segs
    }

    pub fn segments_from_scene_times(times: &[f64], duration: f64) -> Vec<Segment> {
        let mut bounds: Vec<f64> = vec![0.0];
        for &t in times {
            if t > 0.0 && t < duration {
                bounds.push(t);
            }
        }
        bounds.push(duration);
        bounds.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
        bounds.dedup();
        let mut segs = Vec::new();
        for w in bounds.windows(2) {
            if w[1] - w[0] > 0.05 {
                segs.push(Segment {
                    title: format!("片段 {}", segs.len() + 1),
                    start: w[0],
                    end: w[1],
                });
            }
        }
        segs
    }

    /* ---------- thumbnails + export (node editor P3/P4) ---------- */

    /// Generate JPEG thumbnails (base64 data URLs) at the given timestamps of a file.
    pub fn extract_thumbnails(&self, input: &Path, times: &[f64]) -> Vec<String> {
        use base64::Engine;
        let ffmpeg = self.tool_mgr.ffmpeg_path();
        let tmp_dir = self.tool_mgr.tools_dir().join("thumbs");
        std::fs::create_dir_all(&tmp_dir).ok();
        let pid = std::process::id();
        times
            .iter()
            .enumerate()
            .map(|(i, t)| {
                let dest = tmp_dir.join(format!("thumb_{}_{}.jpg", pid, i));
                let ok = Command::new(&ffmpeg)
                    .arg("-y")
                    .arg("-ss")
                    .arg(format!("{:.3}", t.max(0.0)))
                    .arg("-i")
                    .arg(input)
                    .arg("-vframes")
                    .arg("1")
                    .arg("-vf")
                    .arg("scale=320:-2")
                    .arg("-q:v")
                    .arg("5")
                    .arg(&dest)
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map(|s| s.success())
                    .unwrap_or(false);
                let url = if ok {
                    std::fs::read(&dest)
                        .ok()
                        .map(|bytes| {
                            format!(
                                "data:image/jpeg;base64,{}",
                                base64::engine::general_purpose::STANDARD.encode(&bytes)
                            )
                        })
                        .unwrap_or_default()
                } else {
                    String::new()
                };
                std::fs::remove_file(&dest).ok();
                url
            })
            .collect()
    }

    /// Export an ordered list of clips as one video: trim each clip from its
    /// source and concatenate via the FFmpeg concat filter (re-encodes to a
    /// consistent format so heterogeneous sources merge cleanly).
    pub fn export_concat<F: FnMut(&str)>(
        &self,
        segments: &[ExportSegment],
        output: &Path,
        audio_only: bool,
        mut on_log: F,
    ) -> Result<PathBuf, String> {
        if segments.is_empty() {
            return Err("沒有可匯出的片段".into());
        }
        let ffmpeg = self.tool_mgr.ffmpeg_path();

        let mut cmd = Command::new(&ffmpeg);
        cmd.arg("-y");
        for seg in segments {
            let dur = (seg.end - seg.start).max(0.0);
            cmd.arg("-ss")
                .arg(format!("{:.3}", seg.start.max(0.0)))
                .arg("-t")
                .arg(format!("{:.3}", dur))
                .arg("-i")
                .arg(&seg.src);
        }

        let n = segments.len();
        let filter = if audio_only {
            // [0:a][1:a]...concat=n=N:v=0:a=1[outa]
            let mut concat = String::new();
            for i in 0..n {
                concat.push_str(&format!("[{i}:a]"));
            }
            let filter = format!("{concat}concat=n={n}:v=0:a=1[outa]");
            let codec = match output.extension().and_then(|e| e.to_str()).unwrap_or("") {
                "mp3" => "libmp3lame",
                "wav" => "pcm_s16le",
                _ => "aac",
            };
            cmd.arg("-filter_complex")
                .arg(&filter)
                .arg("-map")
                .arg("[outa]")
                .arg("-c:a")
                .arg(codec);
            filter
        } else {
            // [0:v][0:a][1:v][1:a]...concat=n=N:v=1:a=1[outv][outa]
            let mut concat = String::new();
            for i in 0..n {
                concat.push_str(&format!("[{i}:v][{i}:a]"));
            }
            let filter = format!("{concat}concat=n={n}:v=1:a=1[outv][outa]");
            cmd.arg("-filter_complex")
                .arg(&filter)
                .arg("-map")
                .arg("[outv]")
                .arg("-map")
                .arg("[outa]")
                .arg("-c:v")
                .arg("libx264")
                .arg("-preset")
                .arg("ultrafast")
                .arg("-c:a")
                .arg("aac");
            filter
        };
        cmd.arg(output).stdout(Stdio::null()).stderr(Stdio::piped());
        on_log(&format!("  指令: ffmpeg -filter_complex \"{}\"", filter));

        let out = cmd
            .output()
            .map_err(|e| format!("執行 FFmpeg 失敗: {}", e))?;

        if !out.status.success() {
            let stderr = String::from_utf8_lossy(&out.stderr);
            return Err(format!(
                "FFmpeg 匯出失敗: {}",
                &stderr[..stderr.len().min(500)]
            ));
        }
        on_log(&format!("  ✓ 匯出完成: {}", output.display()));
        Ok(output.to_path_buf())
    }
}

#[cfg(test)]
mod e2e_tests {
    use super::{ExportSegment, MediaProcessor};
    use crate::backend::downloader::{DownloadOptions, Downloader, OutputFormat, Quality};
    use crate::backend::tools::{ToolManager, ToolStatus};
    use std::sync::atomic::AtomicBool;

    /// Real end-to-end test: ensure tools -> download a short video -> ffprobe it -> open folder.
    /// Run with: cargo test -p video-studio -- --ignored --nocapture e2e_download_and_probe
    #[test]
    #[ignore]
    fn e2e_download_and_probe() {
        let mgr = ToolManager::new();

        // 1. Ensure tools are present (download any that are missing).
        for entry in mgr.check_status() {
            if let ToolStatus::Missing(_) = entry.status {
                eprintln!("⬇ 下載缺失工具: {}", entry.name);
                mgr.download_tool(&entry.name, |_| {})
                    .expect("tool download failed");
            }
        }
        assert!(mgr.all_ready(), "tools not ready");
        eprintln!("✓ 工具就緒 (yt-dlp / ffmpeg / ffprobe / deno)");

        // 2. Download a short, stable test video ("Me at the zoo", ~19s).
        let url = "https://www.youtube.com/watch?v=jNQXAC9IVRw";
        let output_dir = mgr.output_dir();
        // Remove previous outputs so yt-dlp downloads fresh (it skips existing files).
        let _ = std::fs::remove_dir_all(&output_dir);
        let downloader = Downloader::new(mgr.clone());
        let stop = AtomicBool::new(false);
        let opts = DownloadOptions {
            urls: vec![url.to_string()],
            quality: Quality::from_str("auto"),
            format: OutputFormat::from_str("mp4"),
            download_subtitles: false,
            split_chapters: false,
            clip_start: None,
            clip_end: None,
            output_dir: output_dir.clone(),
        };
        let files = downloader
            .run_download(
                &opts,
                &stop,
                |p| eprintln!("  進度: {:.1}%  {}  {}", p.percent, p.speed, p.eta),
                |msg| eprintln!("  {}", msg),
            )
            .expect("download failed");
        assert!(!files.is_empty(), "no files downloaded");
        eprintln!("✓ 下載完成 {} 個檔案:", files.len());
        for f in &files {
            eprintln!("    {}", f.display());
        }

        // 3. Probe the first file — this is exactly what Feature B displays.
        //    Retry a few times: Windows may briefly lock a freshly downloaded file
        //    (e.g. antivirus scan), causing a transient ffprobe failure.
        let media = MediaProcessor::new(mgr.clone());
        let mut probed = None;
        for attempt in 1..=5 {
            match media.probe_info(&files[0]) {
                Ok(info) => {
                    probed = Some(info);
                    break;
                }
                Err(e) => {
                    eprintln!("  probe 嘗試 {} 失敗: {}", attempt, e);
                    std::thread::sleep(std::time::Duration::from_millis(700));
                }
            }
        }
        let info = probed.expect("probe_info failed after retries");
        let json = serde_json::to_string_pretty(&info).unwrap();
        eprintln!("✓ ffprobe MediaInfo:\n{}", json);

        assert!(info.duration > 0.0, "duration should be > 0");
        assert!(info.size_bytes > 0, "size should be > 0");
        assert!(info.video_codec.is_some(), "should have a video codec");
        assert!(
            info.width.is_some() && info.height.is_some(),
            "should have resolution"
        );

        // 4. Auto-open the containing folder (what Feature B does on completion).
        if let Some(parent) = files[0].parent() {
            eprintln!("✓ 開啟資料夾: {}", parent.display());
            let _ = open::that(parent);
        }

        // 5. Split by interval (P2) — every 5 seconds.
        let duration = info.duration;
        let segments = MediaProcessor::segments_from_interval(duration, 5.0);
        assert!(!segments.is_empty(), "interval split produced no segments");
        eprintln!("✓ 分割成 {} 段（每 5 秒）", segments.len());

        // 6. Export concat (P4) — reassemble the segments into a new file.
        let src_path = files[0].display().to_string();
        let export_segments: Vec<ExportSegment> = segments
            .iter()
            .map(|s| ExportSegment {
                src: src_path.clone(),
                start: s.start,
                end: s.end,
            })
            .collect();
        let export_path = output_dir.join("e2e_export.mp4");
        let exported = media
            .export_concat(&export_segments, &export_path, false, |m| eprintln!("  {}", m))
            .expect("export_concat failed");
        assert!(exported.exists(), "exported file missing");
        eprintln!("✓ 匯出完成: {}", exported.display());

        // 7. Probe the exported file and sanity-check its duration.
        let mut export_info = None;
        for attempt in 1..=5 {
            match media.probe_info(&exported) {
                Ok(i) => {
                    export_info = Some(i);
                    break;
                }
                Err(e) => {
                    eprintln!("  export probe 嘗試 {} 失敗: {}", attempt, e);
                    std::thread::sleep(std::time::Duration::from_millis(700));
                }
            }
        }
        let einfo = export_info.expect("probe of exported file failed");
        eprintln!(
            "✓ 匯出檔案 MediaInfo: duration={:.2}s size={} {}x{}",
            einfo.duration,
            einfo.size_bytes,
            einfo.width.unwrap_or(0),
            einfo.height.unwrap_or(0)
        );
        assert!(einfo.duration > 0.0, "exported duration should be > 0");
        assert!(
            (einfo.duration - duration).abs() < 2.0,
            "exported duration differs too much from source"
        );

        eprintln!("✅ E2E PASS (download + probe + split + export)");
    }
}
