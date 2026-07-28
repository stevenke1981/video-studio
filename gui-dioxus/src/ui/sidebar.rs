use dioxus::prelude::*;

#[derive(Props, Clone, PartialEq)]
pub struct SidebarProps {
    pub tools_ready: bool,
    pub on_update_tools: EventHandler<()>,
}

#[component]
pub fn Sidebar(props: SidebarProps) -> Element {
    let status_color = if props.tools_ready { "#A6E3A1" } else { "#F38BA8" };
    let status_text = if props.tools_ready { "✓ 工具就緒" } else { "✗ 缺少工具" };

    rsx! {
        div {
            style: "width: 220px; min-width: 220px; background: #181A1F; display: flex; flex-direction: column; padding: 20px 16px; border-right: 1px solid #45475A; height: 100%;",

            // App title
            div {
                style: "margin-bottom: 32px;",
                h1 {
                    style: "font-size: 20px; font-weight: 700; color: #89B4FA; margin: 0;",
                    "Video Studio"
                }
                p {
                    style: "font-size: 12px; color: #6C7086; margin: 4px 0 0 0;",
                    "全能影音下載器"
                }
            }

            // Navigation
            div {
                style: "flex: 1; display: flex; flex-direction: column; gap: 4px;",

                // Active nav item
                div {
                    style: "padding: 10px 12px; border-radius: 8px; background: #2A2D35; color: #CDD6F4; font-size: 14px; cursor: pointer;",
                    "🎬 影音下載"
                }

                // Disabled nav items
                div {
                    style: "padding: 10px 12px; border-radius: 8px; color: #6C7086; font-size: 14px; opacity: 0.5; cursor: not-allowed;",
                    "📋 下載紀錄"
                }
                div {
                    style: "padding: 10px 12px; border-radius: 8px; color: #6C7086; font-size: 14px; opacity: 0.5; cursor: not-allowed;",
                    "⚙ 設定"
                }
            }

            // Tools status
            div {
                style: "margin-top: auto; padding-top: 16px; border-top: 1px solid #45475A;",
                div {
                    style: "display: flex; align-items: center; gap: 8px; margin-bottom: 12px;",
                    span {
                        style: "width: 8px; height: 8px; border-radius: 50%; background: {status_color}; display: inline-block;",
                    }
                    span {
                        style: "font-size: 12px; color: #A6ADC8;",
                        "{status_text}"
                    }
                }
                button {
                    style: "width: 100%; padding: 8px 12px; border-radius: 6px; border: 1px solid #45475A; background: #2A2D35; color: #CDD6F4; font-size: 12px; cursor: pointer;",
                    onclick: move |_| props.on_update_tools.call(()),
                    "🔄 更新工具"
                }
            }
        }
    }
}
