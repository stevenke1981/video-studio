use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::Serialize;

const YT_DLP_URL: &str =
    "https://github.com/yt-dlp/yt-dlp/releases/latest/download/yt-dlp.exe";
const FFMPEG_URL: &str =
    "https://github.com/BtbN/FFmpeg-Builds/releases/download/latest/ffmpeg-master-latest-win64-gpl.zip";
const DENO_URL: &str =
    "https://github.com/denoland/deno/releases/latest/download/deno-x86_64-pc-windows-msvc.zip";

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "status", content = "missing")]
pub enum ToolStatus {
    Ready,
    Missing(String),
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolStatusEntry {
    pub name: String,
    pub status: ToolStatus,
}

#[derive(Clone)]
pub struct ToolManager {
    tools_dir: PathBuf,
}

impl ToolManager {
    pub fn new() -> Self {
        let exe_dir = std::env::current_exe()
            .map(|p| p.parent().unwrap().to_path_buf())
            .unwrap_or_else(|_| PathBuf::from("."));
        let tools_dir = exe_dir.join("tools");
        fs::create_dir_all(&tools_dir).ok();
        Self { tools_dir }
    }

    pub fn tools_dir(&self) -> &Path {
        &self.tools_dir
    }

    pub fn output_dir(&self) -> PathBuf {
        let exe_dir = std::env::current_exe()
            .map(|p| p.parent().unwrap().to_path_buf())
            .unwrap_or_else(|_| PathBuf::from("."));
        let dir = exe_dir.join("Outputs").join("Downloads");
        fs::create_dir_all(&dir).ok();
        dir
    }

    pub fn yt_dlp_path(&self) -> PathBuf {
        self.tools_dir.join("yt-dlp.exe")
    }

    pub fn ffmpeg_path(&self) -> PathBuf {
        self.tools_dir.join("ffmpeg.exe")
    }

    pub fn ffprobe_path(&self) -> PathBuf {
        self.tools_dir.join("ffprobe.exe")
    }

    pub fn deno_path(&self) -> PathBuf {
        self.tools_dir.join("deno.exe")
    }

    pub fn check_status(&self) -> Vec<ToolStatusEntry> {
        let mut status = Vec::new();

        let yt = if self.yt_dlp_path().exists() {
            ToolStatus::Ready
        } else {
            ToolStatus::Missing("yt-dlp.exe".into())
        };
        status.push(ToolStatusEntry { name: "yt-dlp".into(), status: yt });

        let ff = if self.ffmpeg_path().exists() {
            ToolStatus::Ready
        } else {
            ToolStatus::Missing("ffmpeg.exe".into())
        };
        status.push(ToolStatusEntry { name: "FFmpeg".into(), status: ff });

        let deno = if self.deno_path().exists() {
            ToolStatus::Ready
        } else {
            ToolStatus::Missing("deno.exe".into())
        };
        status.push(ToolStatusEntry { name: "Deno".into(), status: deno });

        status
    }

    pub fn all_ready(&self) -> bool {
        self.yt_dlp_path().exists() && self.ffmpeg_path().exists() && self.deno_path().exists()
    }

    pub fn download_tool<F: FnMut(f64)>(&self, tool: &str, mut progress: F) -> Result<(), String> {
        match tool {
            "yt-dlp" => self.download_yt_dlp(&mut progress),
            "ffmpeg" | "FFmpeg" => self.download_ffmpeg(&mut progress),
            "deno" | "Deno" => self.download_deno(&mut progress),
            _ => Err(format!("Unknown tool: {}", tool)),
        }
    }

    fn download_yt_dlp<F: FnMut(f64)>(&self, progress: &mut F) -> Result<(), String> {
        let resp = reqwest::blocking::Client::new()
            .get(YT_DLP_URL)
            .send()
            .map_err(|e| format!("下載 yt-dlp 失敗: {}", e))?;

        let bytes = resp.bytes().map_err(|e| format!("讀取失敗: {}", e))?;

        progress(100.0);
        let dest = self.yt_dlp_path();
        let mut file = fs::File::create(&dest).map_err(|e| format!("寫入失敗: {}", e))?;
        file.write_all(&bytes)
            .map_err(|e| format!("寫入失敗: {}", e))?;

        Ok(())
    }

    fn download_ffmpeg<F: FnMut(f64)>(&self, progress: &mut F) -> Result<(), String> {
        progress(10.0);
        let resp = reqwest::blocking::Client::new()
            .get(FFMPEG_URL)
            .send()
            .map_err(|e| format!("下載 FFmpeg 失敗: {}", e))?;

        let bytes = resp.bytes().map_err(|e| format!("讀取失敗: {}", e))?;
        progress(60.0);

        let zip_path = self.tools_dir.join("ffmpeg.zip");
        fs::write(&zip_path, &bytes).map_err(|e| format!("寫入失敗: {}", e))?;

        progress(70.0);
        self.extract_ffmpeg_zip(&zip_path)?;
        fs::remove_file(&zip_path).ok();
        progress(100.0);
        Ok(())
    }

    fn extract_ffmpeg_zip(&self, zip_path: &Path) -> Result<(), String> {
        let file = fs::File::open(zip_path).map_err(|e| format!("開啟 zip 失敗: {}", e))?;
        let mut archive =
            zip::ZipArchive::new(file).map_err(|e| format!("解壓失敗: {}", e))?;

        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| format!("讀取 zip 條目失敗: {}", e))?;
            let name = entry.name().to_string();

            if name.ends_with("ffmpeg.exe") || name.ends_with("ffprobe.exe") {
                let filename = Path::new(&name)
                    .file_name()
                    .unwrap()
                    .to_string_lossy()
                    .to_string();
                let dest = self.tools_dir.join(&filename);
                let mut out =
                    fs::File::create(&dest).map_err(|e| format!("寫入失敗: {}", e))?;
                std::io::copy(&mut entry, &mut out)
                    .map_err(|e| format!("解壓寫入失敗: {}", e))?;
            }
        }
        Ok(())
    }

    fn download_deno<F: FnMut(f64)>(&self, progress: &mut F) -> Result<(), String> {
        progress(10.0);
        let resp = reqwest::blocking::Client::new()
            .get(DENO_URL)
            .send()
            .map_err(|e| format!("下載 Deno 失敗: {}", e))?;

        let bytes = resp.bytes().map_err(|e| format!("讀取失敗: {}", e))?;
        progress(60.0);

        let zip_path = self.tools_dir.join("deno.zip");
        fs::write(&zip_path, &bytes).map_err(|e| format!("寫入失敗: {}", e))?;

        progress(70.0);
        let file = fs::File::open(&zip_path).map_err(|e| format!("開啟 zip 失敗: {}", e))?;
        let mut archive =
            zip::ZipArchive::new(file).map_err(|e| format!("解壓失敗: {}", e))?;

        for i in 0..archive.len() {
            let mut entry = archive
                .by_index(i)
                .map_err(|e| format!("讀取 zip 條目失敗: {}", e))?;
            if entry.name().ends_with("deno.exe") {
                let dest = self.deno_path();
                let mut out =
                    fs::File::create(&dest).map_err(|e| format!("寫入失敗: {}", e))?;
                std::io::copy(&mut entry, &mut out)
                    .map_err(|e| format!("解壓寫入失敗: {}", e))?;
                break;
            }
        }

        fs::remove_file(&zip_path).ok();
        progress(100.0);
        Ok(())
    }
}
