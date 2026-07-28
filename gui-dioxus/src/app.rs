use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use dioxus::prelude::*;
use tokio::sync::mpsc;

use crate::backend::downloader::{DownloadOptions, DownloadProgress, Downloader, OutputFormat, Quality};
use crate::backend::media::{MediaInfo, MediaProcessor};
use crate::backend::playlist::{PlaylistInfo, PlaylistParser};
use crate::backend::tools::{ToolManager, ToolStatus};
use crate::ui::editor::Editor;
use crate::ui::options_bar::OptionsBar;
use crate::ui::playlist_dialog::PlaylistDialog;
use crate::ui::progress_panel::ProgressPanel;
use crate::ui::result_panel::ResultPanel;
use crate::ui::sidebar::Sidebar;
use crate::ui::thumbnail_panel::ThumbnailPanel;
use crate::ui::tools_setup_dialog::ToolsSetupDialog;
use crate::ui::url_input::UrlInput;

/// Messages sent from blocking download thread to the Dioxus async runtime.
enum DlMsg {
    Progress(DownloadProgress),
    Log(String),
    /// Carries the downloaded files plus their ffprobe results.
    Done(Result<(Vec<std::path::PathBuf>, Vec<MediaInfo>), String>),
}

/// Parameters for a download job, passed to the spawn helper.
struct DownloadParams {
    url_list: Vec<String>,
    quality: Quality,
    format: OutputFormat,
    subtitles: bool,
    split_chapters: bool,
    clip_start: Option<String>,
    clip_end: Option<String>,
    status_prefix: String,
}

/// Spawns the download task with channel-based progress reporting.
/// All Signal params are Copy; stop_flag is cloned internally.
fn spawn_download(
    params: DownloadParams,
    stop_flag: Arc<AtomicBool>,
    mut is_downloading: Signal<bool>,
    mut progress: Signal<f64>,
    mut speed: Signal<String>,
    mut eta: Signal<String>,
    mut status_text: Signal<String>,
    mut log_text: Signal<String>,
    mut result_files: Signal<Vec<String>>,
    mut media_infos: Signal<Vec<MediaInfo>>,
) {
    stop_flag.store(false, Ordering::SeqCst);
    is_downloading.set(true);
    progress.set(0.0);
    speed.set(String::new());
    eta.set(String::new());
    log_text.set(String::new());
    result_files.set(Vec::new());
    media_infos.set(Vec::new());
    status_text.set(format!("{}...", params.status_prefix));

    let flag = stop_flag;

    spawn(async move {
        let (tx, mut rx) = mpsc::unbounded_channel::<DlMsg>();

        // Spawn blocking download work
        let _handle = tokio::task::spawn_blocking(move || {
            let mgr = ToolManager::new();
            let output_dir = mgr.output_dir();
            let downloader = Downloader::new(mgr.clone());

            let opts = DownloadOptions {
                urls: params.url_list,
                quality: params.quality,
                format: params.format.clone(),
                download_subtitles: params.subtitles,
                split_chapters: params.split_chapters,
                clip_start: params.clip_start,
                clip_end: params.clip_end,
                output_dir: output_dir.clone(),
            };

            let tx_prog = tx.clone();
            let tx_log = tx.clone();

            let result = downloader.run_download(
                &opts,
                &flag,
                move |p: DownloadProgress| {
                    let _ = tx_prog.send(DlMsg::Progress(p));
                },
                move |msg: &str| {
                    let _ = tx_log.send(DlMsg::Log(msg.to_string()));
                },
            );

            // Handle chapter splitting on success
            let final_result = match result {
                Ok(files) => {
                    if params.split_chapters {
                        let media = MediaProcessor::new(mgr.clone());
                        let mut final_files = Vec::new();

                        for file in &files {
                            if let Ok(info) = downloader.fetch_metadata(
                                &opts.urls.first().cloned().unwrap_or_default(),
                            ) {
                                let chs = info.chapters.unwrap_or_else(|| {
                                    info.description
                                        .as_deref()
                                        .map(Downloader::parse_chapters_from_description)
                                        .unwrap_or_default()
                                });

                                if !chs.is_empty() {
                                    let tx_ch = tx.clone();
                                    match media.split_chapters(
                                        file,
                                        &chs,
                                        &output_dir,
                                        &params.format,
                                        move |msg| {
                                            let _ = tx_ch.send(DlMsg::Log(msg.to_string()));
                                        },
                                    ) {
                                        Ok(split_files) => final_files.extend(split_files),
                                        Err(e) => {
                                            let _ = tx.send(DlMsg::Log(format!(
                                                "⚠ 章節分割失敗: {}",
                                                e
                                            )));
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

            // Probe each resulting file with ffprobe alongside the download work.
            let final_result: Result<(Vec<std::path::PathBuf>, Vec<MediaInfo>), String> =
                match final_result {
                    Ok(files) => {
                        let media = MediaProcessor::new(mgr.clone());
                        let infos: Vec<MediaInfo> = files
                            .iter()
                            .filter_map(|f| media.probe_info(f).ok())
                            .collect();
                        Ok((files, infos))
                    }
                    Err(e) => Err(e),
                };

            let _ = tx.send(DlMsg::Done(final_result));
        });

        // Receive messages and update signals on the Dioxus runtime
        let mut log_buf = String::new();
        while let Some(msg) = rx.recv().await {
            match msg {
                DlMsg::Progress(p) => {
                    progress.set(p.percent);
                    speed.set(p.speed);
                    eta.set(p.eta);
                }
                DlMsg::Log(line) => {
                    log_buf.push_str(&line);
                    log_buf.push('\n');
                    log_text.set(log_buf.clone());
                }
                DlMsg::Done(result) => {
                    match result {
                        Ok((files, infos)) => {
                            progress.set(100.0);
                            status_text.set(format!("✓ 下載完成（{} 個檔案）", files.len()));

                            // Auto-open the parent folder of the first file.
                            if let Some(first) = files.first() {
                                if let Some(parent) = first.parent() {
                                    let _ = open::that(parent);
                                }
                            }

                            // Store results for the result panel.
                            let file_strings: Vec<String> =
                                files.iter().map(|f| f.display().to_string()).collect();
                            result_files.set(file_strings);
                            media_infos.set(infos);
                        }
                        Err(e) => {
                            status_text.set(format!("✗ 下載失敗: {}", e));
                        }
                    }
                    is_downloading.set(false);
                }
            }
        }
    });
}

/// Downloads any missing tools in a blocking task and refreshes the related
/// signals. Shared by the sidebar "更新工具" button and the startup dialog's
/// "立即安裝" button. All Signal params are Copy.
fn spawn_tool_update(
    mut status_text: Signal<String>,
    mut tools_ready: Signal<bool>,
    mut log_text: Signal<String>,
    mut tool_rows: Signal<Vec<(String, bool)>>,
    mut tools_setup_visible: Signal<bool>,
) {
    spawn(async move {
        status_text.set("正在更新工具...".to_string());

        let result = tokio::task::spawn_blocking(move || {
            let mgr = ToolManager::new();
            let status = mgr.check_status();
            let mut log_buf = String::new();

            for entry in &status {
                if let ToolStatus::Missing(_) = entry.status {
                    log_buf.push_str(&format!("⬇ 下載 {}...\n", entry.name));
                    let tool_name = entry.name.clone();
                    let mgr2 = mgr.clone();
                    let result = mgr2.download_tool(&tool_name, |_percent| {});
                    match result {
                        Ok(()) => log_buf.push_str(&format!("  ✓ {} 完成\n", entry.name)),
                        Err(e) => {
                            log_buf.push_str(&format!("  ✗ {} 失敗: {}\n", entry.name, e))
                        }
                    }
                }
            }

            let ready = mgr.all_ready();
            let final_status = mgr.check_status();
            let rows: Vec<(String, bool)> = final_status
                .iter()
                .map(|e| (e.name.clone(), matches!(e.status, ToolStatus::Ready)))
                .collect();
            (ready, log_buf, rows)
        })
        .await;

        match result {
            Ok((ready, log_buf, rows)) => {
                tools_ready.set(ready);
                log_text.set(log_buf);
                tool_rows.set(rows);
                if ready {
                    tools_setup_visible.set(false);
                    status_text.set("工具更新完成 ✓".to_string());
                } else {
                    status_text.set("部分工具更新失敗".to_string());
                }
            }
            Err(e) => {
                status_text.set(format!("工具更新錯誤: {}", e));
            }
        }
    });
}

#[component]
pub fn App() -> Element {
    // ─── State signals ────────────────────────────────────────────────────────
    let mut urls = use_signal(String::new);
    let quality = use_signal(|| "auto".to_string());
    let format = use_signal(|| "mp4".to_string());
    let subtitles = use_signal(|| true);
    let chapters = use_signal(|| false);
    let clip_start = use_signal(String::new);
    let clip_end = use_signal(String::new);

    let is_downloading = use_signal(|| false);
    let progress = use_signal(|| 0.0f64);
    let speed = use_signal(String::new);
    let eta = use_signal(String::new);
    let mut status_text = use_signal(|| "就緒，等待操作".to_string());
    let log_text = use_signal(String::new);

    let mut thumbnail_path = use_signal(String::new);
    let mut video_title = use_signal(String::new);
    let mut tools_ready = use_signal(|| false);

    let mut playlist_visible = use_signal(|| false);
    let mut playlist_info: Signal<Option<PlaylistInfo>> = use_signal(|| None);

    // Startup tool-setup dialog state
    let mut tools_setup_visible = use_signal(|| false);
    let mut tool_rows: Signal<Vec<(String, bool)>> = use_signal(Vec::new);

    // Download result state
    let result_files: Signal<Vec<String>> = use_signal(Vec::new);
    let media_infos: Signal<Vec<MediaInfo>> = use_signal(Vec::new);

    // Active view: "download" or "editor"
    let mut view = use_signal(|| "download".to_string());

    // ─── Global stop flag ─────────────────────────────────────────────────────
    let stop_flag: Arc<AtomicBool> = use_hook(|| Arc::new(AtomicBool::new(false)));

    // ─── Initialize: check tools on mount ─────────────────────────────────────
    use_effect(move || {
        let mgr = ToolManager::new();
        let status = mgr.check_status();
        let rows: Vec<(String, bool)> = status
            .iter()
            .map(|e| (e.name.clone(), matches!(e.status, ToolStatus::Ready)))
            .collect();
        let ready = mgr.all_ready();
        tool_rows.set(rows);
        tools_ready.set(ready);
        if ready {
            status_text.set("工具就緒，可以開始下載".to_string());
        } else {
            // Pop the startup install prompt (only on this mount check).
            tools_setup_visible.set(true);
            status_text.set("部分工具缺失，請點擊「更新工具」".to_string());
        }
    });

    // ─── Event handlers ───────────────────────────────────────────────────────

    let on_update_tools = move |_| {
        spawn_tool_update(status_text, tools_ready, log_text, tool_rows, tools_setup_visible);
    };

    // Sidebar navigation: switch between the download view and the node editor.
    let on_navigate = move |target: String| {
        view.set(target);
    };

    // Startup dialog: "立即安裝" → hide dialog + run the tool-update flow.
    let on_tools_install = move |_| {
        tools_setup_visible.set(false);
        spawn_tool_update(status_text, tools_ready, log_text, tool_rows, tools_setup_visible);
    };

    // Startup dialog: "稍後再說" → dismiss (does not re-pop).
    let on_tools_dismiss = move |_| {
        tools_setup_visible.set(false);
    };

    let on_fetch_info = move |_| {
        let url_text = urls.read().clone();
        let first_url = url_text.lines().next().unwrap_or("").trim().to_string();

        if first_url.is_empty() {
            status_text.set("請輸入影片網址".to_string());
            return;
        }

        // Check if it's a playlist
        if PlaylistParser::is_playlist_url(&first_url) {
            spawn(async move {
                status_text.set("正在解析播放清單...".to_string());

                let url = first_url.clone();
                let result = tokio::task::spawn_blocking(move || {
                    let mgr = ToolManager::new();
                    let parser = PlaylistParser::new(mgr);
                    parser.parse(&url)
                })
                .await;

                match result {
                    Ok(Ok(info)) => {
                        playlist_info.set(Some(info));
                        playlist_visible.set(true);
                        status_text.set("播放清單已載入".to_string());
                    }
                    Ok(Err(e)) => {
                        status_text.set(format!("解析播放清單失敗: {}", e));
                    }
                    Err(e) => {
                        status_text.set(format!("任務錯誤: {}", e));
                    }
                }
            });
            return;
        }

        // Single video: fetch metadata
        spawn(async move {
            status_text.set("正在取得影片資訊...".to_string());

            let url = first_url.clone();
            let result = tokio::task::spawn_blocking(move || {
                let mgr = ToolManager::new();
                let downloader = Downloader::new(mgr.clone());
                let info = downloader.fetch_metadata(&url)?;

                // Download thumbnail
                let thumb_path = if let Some(ref thumb_url) = info.thumbnail {
                    let dest = mgr.tools_dir().join("thumbnail.jpg");
                    match downloader.download_thumbnail(thumb_url, &dest) {
                        Ok(()) => {
                            let path_str = dest.display().to_string().replace('\\', "/");
                            Some(format!("file:///{}", path_str))
                        }
                        Err(_) => None,
                    }
                } else {
                    None
                };

                Ok::<_, String>((info.title, thumb_path))
            })
            .await;

            match result {
                Ok(Ok((title, thumb))) => {
                    video_title.set(title);
                    if let Some(path) = thumb {
                        thumbnail_path.set(path);
                    }
                    status_text.set("影片資訊已取得".to_string());
                }
                Ok(Err(e)) => {
                    status_text.set(format!("取得資訊失敗: {}", e));
                }
                Err(e) => {
                    status_text.set(format!("任務錯誤: {}", e));
                }
            }
        });
    };

    let stop_flag_start = stop_flag.clone();
    let on_start_download = move |_| {
        let url_text = urls.read().clone();
        let url_list: Vec<String> = url_text
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();

        if url_list.is_empty() {
            status_text.set("請輸入影片網址".to_string());
            return;
        }

        let q = Quality::from_str(&quality.read());
        let fmt = OutputFormat::from_str(&format.read());
        let subs = *subtitles.read();
        let split = *chapters.read();
        let cs = {
            let s = clip_start.read().clone();
            if s.is_empty() { None } else { Some(s) }
        };
        let ce = {
            let s = clip_end.read().clone();
            if s.is_empty() { None } else { Some(s) }
        };

        spawn_download(
            DownloadParams {
                url_list,
                quality: q,
                format: fmt,
                subtitles: subs,
                split_chapters: split,
                clip_start: cs,
                clip_end: ce,
                status_prefix: "下載中".to_string(),
            },
            stop_flag_start.clone(),
            is_downloading,
            progress,
            speed,
            eta,
            status_text,
            log_text,
            result_files,
            media_infos,
        );
    };

    let stop_flag_stop = stop_flag.clone();
    let on_stop = move |_| {
        stop_flag_stop.store(true, Ordering::SeqCst);
        status_text.set("正在停止...".to_string());
    };

    let stop_flag_playlist = stop_flag.clone();
    let on_playlist_confirm = move |selected_urls: Vec<String>| {
        playlist_visible.set(false);

        if selected_urls.is_empty() {
            return;
        }

        urls.set(selected_urls.join("\n"));

        let q = Quality::from_str(&quality.read());
        let fmt = OutputFormat::from_str(&format.read());
        let subs = *subtitles.read();
        let split = *chapters.read();

        spawn_download(
            DownloadParams {
                url_list: selected_urls,
                quality: q,
                format: fmt,
                subtitles: subs,
                split_chapters: split,
                clip_start: None,
                clip_end: None,
                status_prefix: "播放清單下載中".to_string(),
            },
            stop_flag_playlist.clone(),
            is_downloading,
            progress,
            speed,
            eta,
            status_text,
            log_text,
            result_files,
            media_infos,
        );
    };

    let on_playlist_cancel = move |_| {
        playlist_visible.set(false);
    };

    // ─── Layout ───────────────────────────────────────────────────────────────

    rsx! {
        div {
            style: "display: flex; width: 100%; height: 100vh; background: #1E1E2E; font-family: 'Segoe UI', 'Microsoft JhengHei', sans-serif; color: #CDD6F4; overflow: hidden;",

            // Sidebar
            Sidebar {
                tools_ready: *tools_ready.read(),
                view: view.read().clone(),
                on_navigate: on_navigate,
                on_update_tools: on_update_tools,
            }

            if *view.read() == "editor" {
                // Node-based video editor view
                Editor {}
            } else {
            // Main content
            div {
                style: "flex: 1; display: flex; flex-direction: column; padding: 20px; min-width: 0; overflow: hidden;",

                // URL input
                UrlInput { urls }

                // Options bar
                OptionsBar {
                    quality,
                    format,
                    subtitles,
                    chapters,
                    clip_start,
                    clip_end,
                    is_downloading: *is_downloading.read(),
                    on_fetch_info: on_fetch_info,
                    on_start_download: on_start_download,
                    on_stop: on_stop,
                }

                // Content area: progress + thumbnail
                div {
                    style: "flex: 1; display: flex; gap: 16px; min-height: 0;",

                    // Progress panel (takes remaining space)
                    ProgressPanel {
                        progress: *progress.read(),
                        speed: speed.read().clone(),
                        eta: eta.read().clone(),
                        status: status_text.read().clone(),
                        log_text: log_text.read().clone(),
                        video_title: video_title.read().clone(),
                        is_downloading: *is_downloading.read(),
                    }

                    // Thumbnail panel
                    ThumbnailPanel {
                        thumbnail_path: thumbnail_path.read().clone(),
                        video_title: video_title.read().clone(),
                    }

                    // Result panel (appears once a download completes)
                    ResultPanel {
                        files: result_files.read().clone(),
                        media_infos: media_infos.read().clone(),
                        video_title: video_title.read().clone(),
                    }
                }
            }
            }

            // Playlist dialog (modal overlay)
            PlaylistDialog {
                visible: *playlist_visible.read(),
                playlist_info: playlist_info.read().clone(),
                on_confirm: on_playlist_confirm,
                on_cancel: on_playlist_cancel,
            }

            // Startup tools-setup dialog (modal overlay)
            ToolsSetupDialog {
                visible: *tools_setup_visible.read(),
                tools: tool_rows.read().clone(),
                on_install: on_tools_install,
                on_dismiss: on_tools_dismiss,
            }
        }
    }
}
