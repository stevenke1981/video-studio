use dioxus::prelude::*;

#[derive(Props, Clone, PartialEq)]
pub struct ToolsSetupDialogProps {
    pub visible: bool,
    /// (tool name, ready) pairs.
    pub tools: Vec<(String, bool)>,
    pub on_install: EventHandler<()>,
    pub on_dismiss: EventHandler<()>,
}

/// Startup modal shown when one or more dependency tools are missing.
#[component]
pub fn ToolsSetupDialog(props: ToolsSetupDialogProps) -> Element {
    if !props.visible {
        return rsx! {};
    }

    let missing_count = props.tools.iter().filter(|(_, ready)| !ready).count();

    rsx! {
        // Modal overlay
        div {
            style: "position: fixed; top: 0; left: 0; right: 0; bottom: 0; background: rgba(0,0,0,0.6); display: flex; align-items: center; justify-content: center; z-index: 1000;",

            // Dialog box
            div {
                style: "width: 460px; background: #2A2D35; border-radius: 12px; border: 1px solid #45475A; display: flex; flex-direction: column; overflow: hidden;",

                // Header
                div {
                    style: "padding: 20px 24px 12px 24px;",
                    h2 {
                        style: "font-size: 17px; font-weight: 700; color: #CDD6F4; margin: 0;",
                        "⚙ 需要安裝相依工具"
                    }
                    p {
                        style: "font-size: 13px; color: #A6ADC8; margin: 6px 0 0 0;",
                        "偵測到 {missing_count} 個工具尚未安裝"
                    }
                    p {
                        style: "font-size: 12px; color: #6C7086; margin: 10px 0 0 0; line-height: 1.6;",
                        "首次使用需下載 yt-dlp、FFmpeg、Deno 等工具，用於影片下載與處理。安裝完成後即可正常使用。"
                    }
                }

                // Tool list
                div {
                    style: "padding: 8px 24px 16px 24px; display: flex; flex-direction: column; gap: 8px;",
                    {props.tools.iter().map(|(name, ready)| {
                        let dot_color = if *ready { "#A6E3A1" } else { "#F38BA8" };
                        let name = name.clone();
                        rsx! {
                            div {
                                key: "{name}",
                                style: "display: flex; align-items: center; gap: 10px; padding: 8px 12px; background: #1E1E2E; border-radius: 6px;",
                                span {
                                    style: "width: 9px; height: 9px; border-radius: 50%; background: {dot_color}; display: inline-block; flex-shrink: 0;",
                                }
                                span {
                                    style: "font-size: 13px; color: #CDD6F4;",
                                    "{name}"
                                }
                            }
                        }
                    })}
                }

                // Footer buttons
                div {
                    style: "display: flex; justify-content: flex-end; gap: 10px; padding: 14px 24px; border-top: 1px solid #45475A;",
                    button {
                        style: "padding: 8px 16px; border-radius: 6px; border: 1px solid #45475A; background: transparent; color: #A6ADC8; font-size: 13px; cursor: pointer;",
                        onclick: move |_| props.on_dismiss.call(()),
                        "稍後再說"
                    }
                    button {
                        style: "padding: 8px 16px; border-radius: 6px; border: none; background: #89B4FA; color: #1E1E2E; font-size: 13px; font-weight: 600; cursor: pointer;",
                        onclick: move |_| props.on_install.call(()),
                        "⬇ 立即安裝"
                    }
                }
            }
        }
    }
}
