use dioxus::prelude::*;

use crate::backend::media::MediaInfo;

#[derive(Props, Clone, PartialEq)]
pub struct ResultPanelProps {
    pub files: Vec<String>,
    pub media_infos: Vec<MediaInfo>,
    pub video_title: String,
}

/// Formats a byte count into a human-readable string (B / KB / MB / GB).
fn format_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.2} GB", b / GB)
    } else if b >= MB {
        format!("{:.2} MB", b / MB)
    } else if b >= KB {
        format!("{:.2} KB", b / KB)
    } else {
        format!("{} B", bytes)
    }
}

/// Formats a duration in seconds into mm:ss or hh:mm:ss.
fn format_duration(secs: f64) -> String {
    let total = secs.round() as u64;
    let h = total / 3600;
    let m = (total % 3600) / 60;
    let s = total % 60;
    if h > 0 {
        format!("{:02}:{:02}:{:02}", h, m, s)
    } else {
        format!("{:02}:{:02}", m, s)
    }
}

/// "下載完成 / 影片資訊" section shown after a successful download.
/// Renders nothing until at least one result file is present.
#[component]
pub fn ResultPanel(props: ResultPanelProps) -> Element {
    if props.files.is_empty() {
        return rsx! {};
    }

    rsx! {
        div {
            style: "flex: 1; display: flex; flex-direction: column; background: #2A2D35; border-radius: 10px; padding: 16px; min-width: 0; min-height: 0; overflow: hidden;",

            // Header
            div {
                style: "margin-bottom: 12px;",
                h3 {
                    style: "font-size: 14px; font-weight: 600; color: #A6E3A1; margin: 0;",
                    "✓ 下載完成 / 影片資訊"
                }
                if !props.video_title.is_empty() {
                    p {
                        style: "font-size: 12px; color: #A6ADC8; margin: 4px 0 0 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;",
                        "{props.video_title}"
                    }
                }
            }

            // Scrollable list of files + per-file info
            div {
                style: "flex: 1; overflow-y: auto; display: flex; flex-direction: column; gap: 10px; min-height: 0;",
                {props.files.iter().enumerate().map(|(idx, file)| {
                    let fp_click = file.clone();
                    let display_name = std::path::Path::new(file.as_str())
                        .file_name()
                        .map(|n| n.to_string_lossy().to_string())
                        .unwrap_or_else(|| file.clone());
                    let info = props.media_infos.get(idx).cloned();

                    let resolution = info.as_ref().map(|i| match (i.width, i.height) {
                        (Some(w), Some(h)) => format!("{}×{}", w, h),
                        _ => "—".to_string(),
                    }).unwrap_or_else(|| "—".to_string());
                    let duration = info.as_ref()
                        .map(|i| format_duration(i.duration))
                        .unwrap_or_else(|| "—".to_string());
                    let vcodec = info.as_ref()
                        .and_then(|i| i.video_codec.clone())
                        .unwrap_or_else(|| "—".to_string());
                    let acodec = info.as_ref()
                        .and_then(|i| i.audio_codec.clone())
                        .unwrap_or_else(|| "—".to_string());
                    let fps = info.as_ref()
                        .and_then(|i| i.fps)
                        .map(|f| format!("{:.2}", f))
                        .unwrap_or_else(|| "—".to_string());
                    let size = info.as_ref()
                        .map(|i| format_size(i.size_bytes))
                        .unwrap_or_else(|| "—".to_string());
                    let format = info.as_ref()
                        .map(|i| i.format_name.clone())
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| "—".to_string());

                    let header_name = display_name.clone();
                    let rows: Vec<(String, String)> = vec![
                        ("檔案名稱".to_string(), display_name),
                        ("解析度".to_string(), resolution),
                        ("時長".to_string(), duration),
                        ("影片編碼".to_string(), vcodec),
                        ("音訊編碼".to_string(), acodec),
                        ("FPS".to_string(), fps),
                        ("大小".to_string(), size),
                        ("格式".to_string(), format),
                    ];

                    rsx! {
                        div {
                            key: "{idx}",
                            style: "background: #1E1E2E; border: 1px solid #45475A; border-radius: 8px; padding: 12px;",

                            // Clickable file name → open parent folder
                            div {
                                style: "display: flex; align-items: center; gap: 8px; margin-bottom: 10px; cursor: pointer;",
                                onclick: move |_| {
                                    if let Some(parent) = std::path::Path::new(&fp_click).parent() {
                                        let _ = open::that(parent);
                                    }
                                },
                                span { style: "font-size: 13px; flex-shrink: 0;", "📄" }
                                span {
                                    style: "font-size: 13px; font-weight: 600; color: #89B4FA; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;",
                                    "{header_name}"
                                }
                            }

                            // Info grid
                            div {
                                style: "display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 6px 16px;",
                                {rows.into_iter().enumerate().map(|(i, (label, value))| {
                                    rsx! {
                                        div {
                                            key: "{i}",
                                            style: "display: flex; gap: 8px; font-size: 12px; min-width: 0;",
                                            span {
                                                style: "color: #6C7086; min-width: 60px; flex-shrink: 0;",
                                                "{label}"
                                            }
                                            span {
                                                style: "color: #CDD6F4; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;",
                                                "{value}"
                                            }
                                        }
                                    }
                                })}
                            }
                        }
                    }
                })}
            }
        }
    }
}
