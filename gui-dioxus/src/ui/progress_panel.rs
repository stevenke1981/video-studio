use dioxus::prelude::*;

#[derive(Props, Clone, PartialEq)]
pub struct ProgressPanelProps {
    pub progress: f64,
    pub speed: String,
    pub eta: String,
    pub status: String,
    pub log_text: String,
    pub video_title: String,
    pub is_downloading: bool,
}

#[component]
pub fn ProgressPanel(props: ProgressPanelProps) -> Element {
    let bar_width = if props.progress < 0.0 {
        "100%".to_string()
    } else {
        format!("{}%", props.progress.min(100.0))
    };

    let bar_color = if props.progress < 0.0 {
        "#F9E2AF" // indeterminate (ffmpeg merge) — yellow
    } else if props.progress >= 100.0 {
        "#A6E3A1" // complete — green
    } else {
        "#89B4FA" // in progress — blue
    };

    let speed_eta = {
        let mut parts = Vec::new();
        if !props.speed.is_empty() {
            parts.push(format!("速度: {}", props.speed));
        }
        if !props.eta.is_empty() {
            parts.push(format!("ETA: {}", props.eta));
        }
        parts.join("  |  ")
    };

    rsx! {
        div {
            style: "flex: 1; display: flex; flex-direction: column; background: #2A2D35; border-radius: 10px; padding: 16px; min-height: 0; overflow: hidden;",

            // Header row: title + speed/eta
            div {
                style: "display: flex; justify-content: space-between; align-items: center; margin-bottom: 10px;",
                span {
                    style: "font-size: 14px; font-weight: 600; color: #CDD6F4; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 60%;",
                    if props.video_title.is_empty() { "就緒" } else { "{props.video_title}" }
                }
                span {
                    style: "font-size: 12px; color: #A6ADC8;",
                    "{speed_eta}"
                }
            }

            // Progress bar
            div {
                style: "width: 100%; height: 8px; background: #45475A; border-radius: 4px; overflow: hidden; margin-bottom: 8px;",
                div {
                    style: "height: 100%; width: {bar_width}; background: {bar_color}; border-radius: 4px; transition: width 0.3s ease;",
                }
            }

            // Status text
            div {
                style: "font-size: 12px; color: #A6ADC8; margin-bottom: 12px;",
                "{props.status}"
            }

            // Log area
            div {
                style: "flex: 1; overflow-y: auto; background: #1E1E2E; border-radius: 6px; padding: 10px; font-family: 'Cascadia Code', 'Fira Code', monospace; font-size: 11px; color: #6C7086; white-space: pre-wrap; word-break: break-all; min-height: 0;",
                "{props.log_text}"
            }

            // Open folder button
            div {
                style: "margin-top: 10px; display: flex; justify-content: flex-end;",
                button {
                    style: "padding: 6px 14px; border-radius: 6px; border: 1px solid #45475A; background: #2A2D35; color: #A6ADC8; font-size: 12px; cursor: pointer;",
                    onclick: move |_| {
                        let mgr = crate::backend::tools::ToolManager::new();
                        let dir = mgr.output_dir();
                        let _ = open::that(&dir);
                    },
                    "📂 開啟資料夾"
                }
            }
        }
    }
}
