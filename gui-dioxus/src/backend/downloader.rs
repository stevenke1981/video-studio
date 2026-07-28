use regex::Regex;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};

use super::tools::ToolManager;

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct VideoInfo {
    pub title: String,
    pub duration: Option<f64>,
    pub thumbnail: Option<String>,
    pub chapters: Option<Vec<Chapter>>,
    pub description: Option<String>,
    #[serde(default)]
    pub subtitles: Option<serde_json::Value>,
    pub webpage_url: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Chapter {
    pub start_time: f64,
    pub end_time: f64,
    pub title: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DownloadProgress {
    pub percent: f64,
    pub speed: String,
    pub eta: String,
    pub size: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Quality {
    Auto,
    Q2160,
    Q1440,
    Q1080,
    Q720,
    Q480,
}

impl Quality {
    pub fn from_str(s: &str) -> Self {
        match s {
            "2160" => Quality::Q2160,
            "1440" => Quality::Q1440,
            "1080" => Quality::Q1080,
            "720" => Quality::Q720,
            "480" => Quality::Q480,
            _ => Quality::Auto,
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            Quality::Auto => "auto",
            Quality::Q2160 => "2160",
            Quality::Q1440 => "1440",
            Quality::Q1080 => "1080",
            Quality::Q720 => "720",
            Quality::Q480 => "480",
        }
    }

    pub fn format_filter(&self) -> Option<String> {
        match self {
            Quality::Auto => None,
            q => Some(format!("[height<={}]", q.as_str())),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum OutputFormat {
    Mp4,
    Mp3,
    Wav,
    Wmv,
    Mkv,
    Mov,
}

impl OutputFormat {
    pub fn from_str(s: &str) -> Self {
        match s {
            "mp3" => OutputFormat::Mp3,
            "wav" => OutputFormat::Wav,
            "wmv" => OutputFormat::Wmv,
            "mkv" => OutputFormat::Mkv,
            "mov" => OutputFormat::Mov,
            _ => OutputFormat::Mp4,
        }
    }

    pub fn as_str(&self) -> &str {
        match self {
            OutputFormat::Mp4 => "mp4",
            OutputFormat::Mp3 => "mp3",
            OutputFormat::Wav => "wav",
            OutputFormat::Wmv => "wmv",
            OutputFormat::Mkv => "mkv",
            OutputFormat::Mov => "mov",
        }
    }

    pub fn is_audio_only(&self) -> bool {
        matches!(self, OutputFormat::Mp3 | OutputFormat::Wav)
    }
}

pub struct DownloadOptions {
    pub urls: Vec<String>,
    pub quality: Quality,
    pub format: OutputFormat,
    pub download_subtitles: bool,
    pub split_chapters: bool,
    pub clip_start: Option<String>,
    pub clip_end: Option<String>,
    pub output_dir: PathBuf,
}

pub struct Downloader {
    tool_mgr: ToolManager,
}

impl Downloader {
    pub fn new(tool_mgr: ToolManager) -> Self {
        Self { tool_mgr }
    }

    pub fn fetch_metadata(&self, url: &str) -> Result<VideoInfo, String> {
        let yt_dlp = self.tool_mgr.yt_dlp_path();
        let mut cmd = Command::new(&yt_dlp);
        cmd.arg("-J")
            .arg("--no-warnings")
            .arg(url)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        self.add_extra_args(&mut cmd);

        let output = cmd
            .output()
            .map_err(|e| format!("執行 yt-dlp 失敗: {}", e))?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("取得 metadata 失敗: {}", stderr));
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        serde_json::from_str(&stdout).map_err(|e| format!("解析 JSON 失敗: {}", e))
    }

    pub fn download_thumbnail(&self, url: &str, dest: &Path) -> Result<(), String> {
        let resp =
            reqwest::blocking::get(url).map_err(|e| format!("下載縮圖失敗: {}", e))?;
        let bytes = resp.bytes().map_err(|e| format!("讀取縮圖失敗: {}", e))?;
        std::fs::write(dest, &bytes).map_err(|e| format!("儲存縮圖失敗: {}", e))
    }

    pub fn run_download<F: FnMut(DownloadProgress), G: FnMut(&str)>(
        &self,
        opts: &DownloadOptions,
        stop_flag: &AtomicBool,
        mut on_progress: F,
        mut on_log: G,
    ) -> Result<Vec<PathBuf>, String> {
        stop_flag.store(false, Ordering::SeqCst);
        let mut downloaded_files = Vec::new();

        for url in &opts.urls {
            if stop_flag.load(Ordering::SeqCst) {
                on_log("⏹ 使用者中止下載");
                break;
            }

            on_log(&format!("▶ 開始下載: {}", url));

            let result =
                self.download_single(url, opts, stop_flag, &mut on_progress, &mut on_log)?;
            downloaded_files.extend(result);
        }

        Ok(downloaded_files)
    }

    fn download_single<F: FnMut(DownloadProgress), G: FnMut(&str)>(
        &self,
        url: &str,
        opts: &DownloadOptions,
        stop_flag: &AtomicBool,
        on_progress: &mut F,
        on_log: &mut G,
    ) -> Result<Vec<PathBuf>, String> {
        let yt_dlp = self.tool_mgr.yt_dlp_path();
        let ffmpeg = self.tool_mgr.ffmpeg_path();

        let mut cmd = Command::new(&yt_dlp);
        cmd.arg("--no-warnings")
            .arg("--newline")
            .arg("--ffmpeg-location")
            .arg(&ffmpeg)
            .arg("-P")
            .arg(&opts.output_dir);

        self.add_extra_args(&mut cmd);

        // Format selection
        if opts.format.is_audio_only() {
            cmd.arg("-x").arg("--audio-format").arg(opts.format.as_str());
        } else {
            let format_str = self.build_format_string(&opts.quality);
            cmd.arg("-f").arg(&format_str);
            cmd.arg("--merge-output-format").arg(opts.format.as_str());
        }

        // Quality filter
        if let Some(filter) = opts.quality.format_filter() {
            cmd.arg("--format-sort").arg(format!("res:{}", filter));
        }

        // Subtitles
        if opts.download_subtitles {
            cmd.arg("--write-subs")
                .arg("--sub-langs")
                .arg("zh-Hant,zh-TW,zh,zh-Hans,en,ja")
                .arg("--write-auto-subs");
        }

        // Time-range clipping
        if opts.clip_start.is_some() || opts.clip_end.is_some() {
            let start = opts.clip_start.as_deref().unwrap_or("0");
            let end = opts.clip_end.as_deref().unwrap_or("");
            let section = format!("*{}-{}", start, end);
            cmd.arg("--download-sections").arg(&section);
        }

        // Output template
        cmd.arg("-o").arg("%(title)s.%(ext)s");
        cmd.arg(url);

        cmd.stdout(Stdio::piped()).stderr(Stdio::piped());

        on_log(&format!("  指令: yt-dlp {}", url));

        let mut child = cmd
            .spawn()
            .map_err(|e| format!("啟動 yt-dlp 失敗: {}", e))?;

        let stdout = child.stdout.take().unwrap();
        let reader = BufReader::new(stdout);

        let progress_re = Regex::new(
            r"\[download\]\s+(?P<pct>[\d.]+)%\s+of\s+(?:~?\s*)?(?P<size>[\d.]+\w+)\s+at\s+(?P<speed>[\d.]+\w+/s)\s+ETA\s+(?P<eta>[\d:]+)"
        ).unwrap();

        let ffmpeg_progress_re = Regex::new(
            r"size=\s*(?P<size>\d+\w+)\s+time=(?P<time>[\d:.]+)\s+.*speed=\s*(?P<speed>[\d.]+)x",
        )
        .unwrap();

        let mut output_files = Vec::new();
        let file_re = Regex::new(r"\[download\] Destination: (.+)").unwrap();
        let merge_re = Regex::new(r#"\[Merger\] Merging formats into "(.+)""#).unwrap();

        for line in reader.lines() {
            if stop_flag.load(Ordering::SeqCst) {
                child.kill().ok();
                return Err("使用者中止".into());
            }

            let line = match line {
                Ok(l) => l,
                Err(_) => continue,
            };

            on_log(&format!("  {}", line));

            if let Some(caps) = progress_re.captures(&line) {
                let progress = DownloadProgress {
                    percent: caps["pct"].parse().unwrap_or(0.0),
                    speed: caps["speed"].to_string(),
                    eta: caps["eta"].to_string(),
                    size: caps["size"].to_string(),
                };
                on_progress(progress);
            } else if let Some(caps) = ffmpeg_progress_re.captures(&line) {
                let progress = DownloadProgress {
                    percent: -1.0,
                    speed: format!("{}x", &caps["speed"]),
                    eta: String::new(),
                    size: caps["size"].to_string(),
                };
                on_progress(progress);
            }

            if let Some(caps) = file_re.captures(&line) {
                output_files.push(PathBuf::from(&caps[1]));
            }
            if let Some(caps) = merge_re.captures(&line) {
                output_files.clear();
                output_files.push(PathBuf::from(&caps[1]));
            }
        }

        let status = child
            .wait()
            .map_err(|e| format!("等待 yt-dlp 失敗: {}", e))?;

        if !status.success() {
            let stderr = child.stderr.take().map(|mut s| {
                let mut buf = String::new();
                std::io::Read::read_to_string(&mut s, &mut buf).ok();
                buf
            });
            let err_msg = stderr.unwrap_or_default();

            // Retry without subtitles on HTTP 429
            if err_msg.contains("429") && opts.download_subtitles {
                on_log("  ⚠ HTTP 429，重試（不含字幕）...");
                let retry_opts = DownloadOptions {
                    urls: vec![url.to_string()],
                    download_subtitles: false,
                    quality: opts.quality.clone(),
                    format: opts.format.clone(),
                    split_chapters: opts.split_chapters,
                    clip_start: opts.clip_start.clone(),
                    clip_end: opts.clip_end.clone(),
                    output_dir: opts.output_dir.clone(),
                };
                return self.download_single(url, &retry_opts, stop_flag, on_progress, on_log);
            }

            return Err(format!("下載失敗 (exit {}): {}", status, err_msg));
        }

        on_progress(DownloadProgress {
            percent: 100.0,
            speed: String::new(),
            eta: String::new(),
            size: String::new(),
        });

        on_log("  ✓ 下載完成");
        Ok(output_files)
    }

    fn build_format_string(&self, quality: &Quality) -> String {
        let height_filter = match quality {
            Quality::Auto => String::new(),
            q => format!("[height<={}]", q.as_str()),
        };

        format!(
            "bestvideo{h}[vcodec^=avc1]+bestaudio{h}[acodec^=mp4a]/bestvideo{h}+bestaudio{h}/best{h}",
            h = height_filter
        )
    }

    fn add_extra_args(&self, cmd: &mut Command) {
        let deno = self.tool_mgr.deno_path();
        if deno.exists() {
            cmd.arg("--js-runtimes")
                .arg(format!("deno:{}", deno.display()));
        }
        cmd.arg("--extractor-args").arg("generic:impersonate");
        cmd.arg("--user-agent").arg(
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/125.0.0.0 Safari/537.36",
        );
    }

    pub fn parse_chapters_from_description(desc: &str) -> Vec<Chapter> {
        let re = Regex::new(r"(?m)^(\d{1,2}):(\d{2})(?::(\d{2}))?\s+(.+)$").unwrap();
        let mut chapters = Vec::new();

        for caps in re.captures_iter(desc) {
            let h: f64 = caps[1].parse().unwrap_or(0.0);
            let m: f64 = caps[2].parse().unwrap_or(0.0);
            let s: f64 = caps
                .get(3)
                .map(|g| g.as_str().parse().unwrap_or(0.0))
                .unwrap_or(0.0);

            let total_secs = if caps.get(3).is_some() {
                h * 3600.0 + m * 60.0 + s
            } else {
                h * 60.0 + m
            };

            chapters.push(Chapter {
                start_time: total_secs,
                end_time: 0.0,
                title: Some(caps[4].trim().to_string()),
            });
        }

        // Fill end times
        for i in 0..chapters.len() {
            if i + 1 < chapters.len() {
                chapters[i].end_time = chapters[i + 1].start_time;
            }
        }

        chapters
    }
}
