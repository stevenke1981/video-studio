use dioxus::prelude::*;

#[derive(Props, Clone, PartialEq)]
pub struct ThumbnailPanelProps {
    pub thumbnail_path: String,
    pub video_title: String,
}

#[component]
pub fn ThumbnailPanel(props: ThumbnailPanelProps) -> Element {
    rsx! {
        div {
            style: "width: 280px; min-width: 280px; background: #2A2D35; border-radius: 10px; padding: 16px; display: flex; flex-direction: column;",

            // Label
            div {
                style: "font-size: 13px; font-weight: 600; color: #A6ADC8; margin-bottom: 12px;",
                "🖼 預覽"
            }

            // Thumbnail image or placeholder
            if !props.thumbnail_path.is_empty() {
                img {
                    style: "width: 100%; border-radius: 8px; object-fit: cover; margin-bottom: 12px;",
                    src: "{props.thumbnail_path}",
                }
            } else {
                div {
                    style: "width: 100%; height: 140px; border-radius: 8px; background: #1E1E2E; display: flex; align-items: center; justify-content: center; color: #6C7086; font-size: 13px; margin-bottom: 12px;",
                    "尚無預覽"
                }
            }

            // Video title
            if !props.video_title.is_empty() {
                div {
                    style: "font-size: 13px; color: #CDD6F4; margin-bottom: 12px; overflow: hidden; text-overflow: ellipsis; display: -webkit-box; -webkit-line-clamp: 3; -webkit-box-orient: vertical;",
                    "{props.video_title}"
                }
            }

            // Supported platforms
            div {
                style: "margin-top: auto; padding-top: 12px; border-top: 1px solid #45475A;",
                div {
                    style: "font-size: 11px; color: #6C7086; line-height: 1.6;",
                    "支援平台：YouTube、Bilibili、Twitter/X、Instagram、TikTok、Facebook、Niconico 等 1000+ 網站"
                }
            }
        }
    }
}
