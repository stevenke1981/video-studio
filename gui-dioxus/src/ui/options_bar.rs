use dioxus::prelude::*;

#[derive(Props, Clone, PartialEq)]
pub struct OptionsBarProps {
    pub quality: Signal<String>,
    pub format: Signal<String>,
    pub subtitles: Signal<bool>,
    pub chapters: Signal<bool>,
    pub clip_start: Signal<String>,
    pub clip_end: Signal<String>,
    pub is_downloading: bool,
    pub on_fetch_info: EventHandler<()>,
    pub on_start_download: EventHandler<()>,
    pub on_stop: EventHandler<()>,
}

#[component]
pub fn OptionsBar(props: OptionsBarProps) -> Element {
    let mut quality = props.quality;
    let mut format = props.format;
    let mut subtitles = props.subtitles;
    let mut chapters = props.chapters;
    let mut clip_start = props.clip_start;
    let mut clip_end = props.clip_end;

    let select_style = "padding: 6px 10px; border-radius: 6px; border: 1px solid #45475A; background: #1E1E2E; color: #CDD6F4; font-size: 13px;";
    let input_style = "padding: 6px 10px; border-radius: 6px; border: 1px solid #45475A; background: #1E1E2E; color: #CDD6F4; font-size: 13px; width: 80px;";
    let label_style = "font-size: 12px; color: #A6ADC8; margin-right: 4px;";

    rsx! {
        div {
            style: "display: flex; flex-wrap: wrap; align-items: center; gap: 12px; margin-bottom: 16px; padding: 12px; background: #2A2D35; border-radius: 10px;",

            // Quality select
            div {
                style: "display: flex; align-items: center;",
                span { style: "{label_style}", "畫質" }
                select {
                    style: "{select_style}",
                    value: "{quality}",
                    onchange: move |evt| quality.set(evt.value()),
                    option { value: "auto", "自動" }
                    option { value: "2160", "4K (2160p)" }
                    option { value: "1440", "2K (1440p)" }
                    option { value: "1080", "1080p" }
                    option { value: "720", "720p" }
                    option { value: "480", "480p" }
                }
            }

            // Format select
            div {
                style: "display: flex; align-items: center;",
                span { style: "{label_style}", "格式" }
                select {
                    style: "{select_style}",
                    value: "{format}",
                    onchange: move |evt| format.set(evt.value()),
                    option { value: "mp4", "MP4" }
                    option { value: "mp3", "MP3" }
                    option { value: "wav", "WAV" }
                    option { value: "wmv", "WMV" }
                    option { value: "mkv", "MKV" }
                    option { value: "mov", "MOV" }
                }
            }

            // Subtitles checkbox
            label {
                style: "display: flex; align-items: center; gap: 4px; font-size: 13px; color: #CDD6F4; cursor: pointer;",
                input {
                    r#type: "checkbox",
                    checked: "{subtitles}",
                    onchange: move |evt| subtitles.set(evt.checked()),
                }
                "字幕"
            }

            // Chapters checkbox
            label {
                style: "display: flex; align-items: center; gap: 4px; font-size: 13px; color: #CDD6F4; cursor: pointer;",
                input {
                    r#type: "checkbox",
                    checked: "{chapters}",
                    onchange: move |evt| chapters.set(evt.checked()),
                }
                "章節分割"
            }

            // Clip start/end
            div {
                style: "display: flex; align-items: center; gap: 4px;",
                span { style: "{label_style}", "剪輯" }
                input {
                    style: "{input_style}",
                    placeholder: "hh:mm:ss",
                    value: "{clip_start}",
                    oninput: move |evt| clip_start.set(evt.value()),
                }
                span { style: "color: #6C7086;", "–" }
                input {
                    style: "{input_style}",
                    placeholder: "hh:mm:ss",
                    value: "{clip_end}",
                    oninput: move |evt| clip_end.set(evt.value()),
                }
            }

            // Spacer
            div { style: "flex: 1;" }

            // Fetch info button
            button {
                style: "padding: 8px 16px; border-radius: 6px; border: 1px solid #45475A; background: #2A2D35; color: #89B4FA; font-size: 13px; cursor: pointer;",
                onclick: move |_| props.on_fetch_info.call(()),
                "🔍 取得資訊"
            }

            // Start / Stop button
            if props.is_downloading {
                button {
                    style: "padding: 8px 16px; border-radius: 6px; border: none; background: #F38BA8; color: #1E1E2E; font-size: 13px; font-weight: 600; cursor: pointer;",
                    onclick: move |_| props.on_stop.call(()),
                    "⏹ 停止"
                }
            } else {
                button {
                    style: "padding: 8px 16px; border-radius: 6px; border: none; background: #89B4FA; color: #1E1E2E; font-size: 13px; font-weight: 600; cursor: pointer;",
                    onclick: move |_| props.on_start_download.call(()),
                    "⬇ 開始下載"
                }
            }
        }
    }
}
