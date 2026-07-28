use core::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};

use cxx_qt::Threading;
use cxx_qt_lib::QString;
use serde::{Deserialize, Serialize};

use crate::backend::downloader::{DownloadOptions, DownloadProgress, Downloader, OutputFormat, Quality};
use crate::backend::media::{MediaInfo, MediaProcessor};
use crate::backend::playlist::PlaylistParser;
use crate::backend::tools::{ToolManager, ToolStatus};

/// Global stop flag shared with the download worker (mirrors the Tauri design).
static STOP_FLAG: AtomicBool = AtomicBool::new(false);

/// One row of the playlist selection dialog, serialised to JSON for QML.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct PlaylistEntryUi {
    pub title: String,
    pub url: String,
    pub duration: f64,
    pub selected: bool,
}

/// Build a QString from anything string-like.
fn qstr(s: impl AsRef<str>) -> QString {
    QString::from(s.as_ref())
}

fn tool_flags(mgr: &ToolManager) -> (bool, bool, bool) {
    (
        mgr.yt_dlp_path().exists(),
        mgr.ffmpeg_path().exists(),
        mgr.deno_path().exists(),
    )
}

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    impl cxx_qt::Threading for AppModel {}

    // `#[auto_cxx_name]` exposes snake_case Rust names as camelCase to QML
    // (e.g. status_text -> statusText, fetch_info -> fetchInfo).
    #[auto_cxx_name]
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(bool, yt_dlp_ready)]
        #[qproperty(bool, ffmpeg_ready)]
        #[qproperty(bool, deno_ready)]
        #[qproperty(bool, tools_updating)]
        #[qproperty(bool, is_downloading)]
        #[qproperty(f64, progress)]
        #[qproperty(QString, speed)]
        #[qproperty(QString, eta)]
        #[qproperty(QString, status_text)]
        #[qproperty(QString, log_text)]
        #[qproperty(QString, video_title)]
        #[qproperty(QString, thumbnail_path)]
        #[qproperty(bool, playlist_visible)]
        #[qproperty(QString, playlist_title)]
        #[qproperty(QString, playlist_entries_json)]
        #[qproperty(bool, tools_prompt_visible)]
        #[qproperty(QString, result_files_json)]
        #[qproperty(QString, media_info_json)]
        type AppModel = super::AppModelRust;

        #[qinvokable]
        fn update_tools(self: Pin<&mut Self>);

        #[qinvokable]
        fn dismiss_tools_prompt(self: Pin<&mut Self>);

        #[qinvokable]
        fn open_folder(self: Pin<&mut Self>, path: QString);

        #[qinvokable]
        fn fetch_info(self: Pin<&mut Self>, urls: QString);

        #[qinvokable]
        fn start_download(
            self: Pin<&mut Self>,
            urls: QString,
            quality: QString,
            format: QString,
            subtitles: bool,
            chapters: bool,
            clip_start: QString,
            clip_end: QString,
        );

        #[qinvokable]
        fn stop_download(self: Pin<&mut Self>);

        #[qinvokable]
        fn set_playlist_selected(self: Pin<&mut Self>, index: i32, selected: bool);

        #[qinvokable]
        fn playlist_select_all(self: Pin<&mut Self>);

        #[qinvokable]
        fn playlist_cancel(self: Pin<&mut Self>);

        #[qinvokable]
        fn playlist_confirm(
            self: Pin<&mut Self>,
            quality: QString,
            format: QString,
            subtitles: bool,
            chapters: bool,
        );
    }
}

pub struct AppModelRust {
    yt_dlp_ready: bool,
    ffmpeg_ready: bool,
    deno_ready: bool,
    tools_updating: bool,
    is_downloading: bool,
    progress: f64,
    speed: QString,
    eta: QString,
    status_text: QString,
    log_text: QString,
    video_title: QString,
    thumbnail_path: QString,
    playlist_visible: bool,
    playlist_title: QString,
    playlist_entries_json: QString,
    tools_prompt_visible: bool,
    result_files_json: QString,
    media_info_json: QString,
}

impl Default for AppModelRust {
    fn default() -> Self {
        let mgr = ToolManager::new();
        let (yt, ff, deno) = tool_flags(&mgr);
        let ready = mgr.all_ready();
        Self {
            yt_dlp_ready: yt,
            ffmpeg_ready: ff,
            deno_ready: deno,
            tools_updating: false,
            is_downloading: false,
            progress: 0.0,
            speed: QString::default(),
            eta: QString::default(),
            status_text: qstr(if ready {
                "工具就緒，可以開始下載"
            } else {
                "部分工具缺失，請點擊「更新工具」"
            }),
            log_text: QString::default(),
            video_title: QString::default(),
            thumbnail_path: QString::default(),
            playlist_visible: false,
            playlist_title: QString::default(),
            playlist_entries_json: QString::default(),
            tools_prompt_visible: !ready,
            result_files_json: qstr("[]"),
            media_info_json: qstr("[]"),
        }
    }
}

impl qobject::AppModel {
    pub fn update_tools(mut self: Pin<&mut Self>) {
        self.as_mut().set_tools_prompt_visible(false);
        self.as_mut().set_tools_updating(true);
        self.as_mut().set_status_text(qstr("正在更新工具..."));
        let qt_thread = self.qt_thread();

        std::thread::spawn(move || {
            let mgr = ToolManager::new();
            let status = mgr.check_status();
            let mut log_buf = String::new();

            for entry in &status {
                if let ToolStatus::Missing(_) = entry.status {
                    log_buf.push_str(&format!("⬇ 下載 {}...\n", entry.name));
                    let tool_name = entry.name.clone();
                    let mgr2 = mgr.clone();
                    match mgr2.download_tool(&tool_name, |_p| {}) {
                        Ok(()) => log_buf.push_str(&format!("  ✓ {} 完成\n", entry.name)),
                        Err(e) => log_buf.push_str(&format!("  ✗ {} 失敗: {}\n", entry.name, e)),
                    }
                }
            }

            let ready = mgr.all_ready();
            let (yt, ff, deno) = tool_flags(&mgr);
            let _ = qt_thread.queue(move |mut q| {
                q.as_mut().set_log_text(qstr(&log_buf));
                q.as_mut().set_tools_updating(false);
                q.as_mut().set_yt_dlp_ready(yt);
                q.as_mut().set_ffmpeg_ready(ff);
                q.as_mut().set_deno_ready(deno);
                q.as_mut().set_status_text(qstr(if ready {
                    "工具更新完成 ✓"
                } else {
                    "部分工具更新失敗"
                }));
            });
        });
    }

    pub fn dismiss_tools_prompt(mut self: Pin<&mut Self>) {
        self.as_mut().set_tools_prompt_visible(false);
    }

    pub fn open_folder(self: Pin<&mut Self>, path: QString) {
        let p = std::path::PathBuf::from(path.to_string());
        if let Some(parent) = p.parent() {
            let _ = open::that(parent);
        }
    }

    pub fn fetch_info(mut self: Pin<&mut Self>, urls: QString) {
        let url_text = urls.to_string();
        let first_url = url_text.lines().next().unwrap_or("").trim().to_string();

        if first_url.is_empty() {
            self.as_mut().set_status_text(qstr("請輸入影片網址"));
            return;
        }

        if PlaylistParser::is_playlist_url(&first_url) {
            self.as_mut().set_status_text(qstr("正在解析播放清單..."));
            let qt_thread = self.qt_thread();
            std::thread::spawn(move || {
                let mgr = ToolManager::new();
                let parser = PlaylistParser::new(mgr);
                let result = parser.parse(&first_url);
                let _ = qt_thread.queue(move |mut q| match result {
                    Ok(info) => {
                        let entries: Vec<PlaylistEntryUi> = info
                            .entries
                            .iter()
                            .map(|e| PlaylistEntryUi {
                                title: e.title.clone(),
                                url: e.url.clone(),
                                duration: e.duration.unwrap_or(0.0),
                                selected: true,
                            })
                            .collect();
                        let json =
                            serde_json::to_string(&entries).unwrap_or_else(|_| "[]".to_string());
                        q.as_mut().set_playlist_title(qstr(&info.title));
                        q.as_mut().set_playlist_entries_json(qstr(&json));
                        q.as_mut().set_playlist_visible(true);
                        q.as_mut().set_status_text(qstr("播放清單已載入"));
                    }
                    Err(e) => {
                        q.as_mut()
                            .set_status_text(qstr(format!("解析播放清單失敗: {}", e)));
                    }
                });
            });
            return;
        }

        self.as_mut().set_status_text(qstr("正在取得影片資訊..."));
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let mgr = ToolManager::new();
            let downloader = Downloader::new(mgr.clone());
            let result = (|| -> Result<(String, Option<String>), String> {
                let info = downloader.fetch_metadata(&first_url)?;
                let thumb = if let Some(ref thumb_url) = info.thumbnail {
                    let dest = mgr.tools_dir().join("thumbnail.jpg");
                    match downloader.download_thumbnail(thumb_url, &dest) {
                        Ok(()) => {
                            let path = dest.display().to_string().replace('\\', "/");
                            Some(format!("file:///{}", path))
                        }
                        Err(_) => None,
                    }
                } else {
                    None
                };
                Ok((info.title, thumb))
            })();

            let _ = qt_thread.queue(move |mut q| match result {
                Ok((title, thumb)) => {
                    q.as_mut().set_video_title(qstr(&title));
                    if let Some(path) = thumb {
                        q.as_mut().set_thumbnail_path(qstr(&path));
                    }
                    q.as_mut().set_status_text(qstr("影片資訊已取得"));
                }
                Err(e) => {
                    q.as_mut().set_status_text(qstr(format!("取得資訊失敗: {}", e)));
                }
            });
        });
    }

    pub fn start_download(
        mut self: Pin<&mut Self>,
        urls: QString,
        quality: QString,
        format: QString,
        subtitles: bool,
        chapters: bool,
        clip_start: QString,
        clip_end: QString,
    ) {
        let url_list: Vec<String> = urls
            .to_string()
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();

        if url_list.is_empty() {
            self.as_mut().set_status_text(qstr("請輸入影片網址"));
            return;
        }

        let q = Quality::from_str(&quality.to_string());
        let fmt = OutputFormat::from_str(&format.to_string());
        let cs = {
            let s = clip_start.to_string();
            if s.is_empty() { None } else { Some(s) }
        };
        let ce = {
            let s = clip_end.to_string();
            if s.is_empty() { None } else { Some(s) }
        };

        self.spawn_download(url_list, q, fmt, subtitles, chapters, cs, ce, "下載中");
    }

    pub fn stop_download(mut self: Pin<&mut Self>) {
        STOP_FLAG.store(true, Ordering::SeqCst);
        self.as_mut().set_status_text(qstr("正在停止..."));
    }

    pub fn set_playlist_selected(mut self: Pin<&mut Self>, index: i32, selected: bool) {
        let json = self.playlist_entries_json().to_string();
        let mut entries: Vec<PlaylistEntryUi> = serde_json::from_str(&json).unwrap_or_default();
        if let Some(entry) = entries.get_mut(index as usize) {
            entry.selected = selected;
        }
        let new_json = serde_json::to_string(&entries).unwrap_or_else(|_| "[]".to_string());
        self.as_mut().set_playlist_entries_json(qstr(&new_json));
    }

    pub fn playlist_select_all(mut self: Pin<&mut Self>) {
        let json = self.playlist_entries_json().to_string();
        let mut entries: Vec<PlaylistEntryUi> = serde_json::from_str(&json).unwrap_or_default();
        for entry in entries.iter_mut() {
            entry.selected = true;
        }
        let new_json = serde_json::to_string(&entries).unwrap_or_else(|_| "[]".to_string());
        self.as_mut().set_playlist_entries_json(qstr(&new_json));
    }

    pub fn playlist_cancel(mut self: Pin<&mut Self>) {
        self.as_mut().set_playlist_visible(false);
    }

    pub fn playlist_confirm(
        mut self: Pin<&mut Self>,
        quality: QString,
        format: QString,
        subtitles: bool,
        chapters: bool,
    ) {
        let json = self.playlist_entries_json().to_string();
        let entries: Vec<PlaylistEntryUi> = serde_json::from_str(&json).unwrap_or_default();
        let urls: Vec<String> = entries
            .iter()
            .filter(|e| e.selected)
            .map(|e| e.url.clone())
            .collect();

        self.as_mut().set_playlist_visible(false);

        if urls.is_empty() {
            return;
        }

        let q = Quality::from_str(&quality.to_string());
        let fmt = OutputFormat::from_str(&format.to_string());
        self.spawn_download(urls, q, fmt, subtitles, chapters, None, None, "播放清單下載中");
    }

    fn spawn_download(
        mut self: Pin<&mut Self>,
        url_list: Vec<String>,
        quality: Quality,
        format: OutputFormat,
        subtitles: bool,
        split_chapters: bool,
        clip_start: Option<String>,
        clip_end: Option<String>,
        prefix: &str,
    ) {
        STOP_FLAG.store(false, Ordering::SeqCst);
        self.as_mut().set_is_downloading(true);
        self.as_mut().set_progress(0.0);
        self.as_mut().set_speed(QString::default());
        self.as_mut().set_eta(QString::default());
        self.as_mut().set_log_text(QString::default());
        self.as_mut()
            .set_status_text(qstr(format!("{}...", prefix)));

        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            run_download_job(
                qt_thread,
                url_list,
                quality,
                format,
                subtitles,
                split_chapters,
                clip_start,
                clip_end,
            );
        });
    }
}

/// Runs the blocking download (and optional chapter split) on a worker thread,
/// marshalling all progress/log/result updates back to the Qt GUI thread.
#[allow(clippy::too_many_arguments)]
fn run_download_job(
    qt_thread: cxx_qt::CxxQtThread<qobject::AppModel>,
    url_list: Vec<String>,
    quality: Quality,
    format: OutputFormat,
    subtitles: bool,
    split_chapters: bool,
    clip_start: Option<String>,
    clip_end: Option<String>,
) {
    let mgr = ToolManager::new();
    let output_dir = mgr.output_dir();
    let downloader = Downloader::new(mgr.clone());

    let opts = DownloadOptions {
        urls: url_list.clone(),
        quality,
        format: format.clone(),
        download_subtitles: subtitles,
        split_chapters,
        clip_start,
        clip_end,
        output_dir: output_dir.clone(),
    };

    let qt_prog = qt_thread.clone();
    let qt_log = qt_thread.clone();

    let result = downloader.run_download(
        &opts,
        &STOP_FLAG,
        move |p: DownloadProgress| {
            let _ = qt_prog.queue(move |mut q| {
                q.as_mut().set_progress(p.percent);
                q.as_mut().set_speed(qstr(&p.speed));
                q.as_mut().set_eta(qstr(&p.eta));
            });
        },
        move |msg: &str| {
            let line = format!("{}\n", msg);
            let _ = qt_log.queue(move |mut q| {
                let cur = q.log_text().to_string();
                q.as_mut().set_log_text(qstr(cur + &line));
            });
        },
    );

    let final_result = match result {
        Ok(files) => {
            if split_chapters {
                let media = MediaProcessor::new(mgr.clone());
                let mut final_files = Vec::new();
                let first_url = url_list.first().cloned().unwrap_or_default();

                for file in &files {
                    if let Ok(info) = downloader.fetch_metadata(&first_url) {
                        let chs = info.chapters.unwrap_or_else(|| {
                            info.description
                                .as_deref()
                                .map(Downloader::parse_chapters_from_description)
                                .unwrap_or_default()
                        });

                        if !chs.is_empty() {
                            let qt_ch = qt_thread.clone();
                            match media.split_chapters(
                                file,
                                &chs,
                                &output_dir,
                                &format,
                                move |m| {
                                    let line = format!("{}\n", m);
                                    let _ = qt_ch.queue(move |mut q| {
                                        let cur = q.log_text().to_string();
                                        q.as_mut().set_log_text(qstr(cur + &line));
                                    });
                                },
                            ) {
                                Ok(split_files) => final_files.extend(split_files),
                                Err(e) => {
                                    let line = format!("⚠ 章節分割失敗: {}\n", e);
                                    let _ = qt_thread.queue(move |mut q| {
                                        let cur = q.log_text().to_string();
                                        q.as_mut().set_log_text(qstr(cur + &line));
                                    });
                                    final_files.push(file.clone());
                                }
                            }
                        } else {
                            final_files.push(file.clone());
                        }
                    } else {
                        final_files.push(file.clone());
                    }
                }
                Ok(final_files)
            } else {
                Ok(files)
            }
        }
        Err(e) => Err(e),
    };

    // Probe each output file (blocking ffprobe) and auto-open the parent dir
    // of the first file — all on the worker thread before marshalling to GUI.
    let mut result_files_json = String::from("[]");
    let mut media_info_json = String::from("[]");
    if let Ok(ref files) = final_result {
        if let Some(first) = files.first() {
            if let Some(parent) = first.parent() {
                let _ = open::that(parent);
            }
        }
        let media = MediaProcessor::new(ToolManager::new());
        let mut infos: Vec<MediaInfo> = Vec::new();
        for file in files {
            if let Ok(info) = media.probe_info(file) {
                infos.push(info);
            }
        }
        result_files_json = serde_json::to_string(files).unwrap_or_else(|_| "[]".to_string());
        media_info_json = serde_json::to_string(&infos).unwrap_or_else(|_| "[]".to_string());
    }

    let _ = qt_thread.queue(move |mut q| {
        match final_result {
            Ok(files) => {
                q.as_mut().set_progress(100.0);
                q.as_mut().set_result_files_json(qstr(&result_files_json));
                q.as_mut().set_media_info_json(qstr(&media_info_json));
                q.as_mut()
                    .set_status_text(qstr(format!("✓ 下載完成（{} 個檔案）", files.len())));
            }
            Err(e) => {
                q.as_mut()
                    .set_status_text(qstr(format!("✗ 下載失敗: {}", e)));
            }
        }
        q.as_mut().set_is_downloading(false);
    });
}
