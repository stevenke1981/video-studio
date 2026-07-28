use dioxus::prelude::*;

#[derive(Props, Clone, PartialEq)]
pub struct UrlInputProps {
    pub urls: Signal<String>,
}

#[component]
pub fn UrlInput(props: UrlInputProps) -> Element {
    let mut urls = props.urls;

    rsx! {
        div {
            style: "margin-bottom: 16px;",
            label {
                style: "display: block; font-size: 13px; color: #A6ADC8; margin-bottom: 6px;",
                "影片網址（每行一個，支援批次下載）"
            }
            textarea {
                style: "width: 100%; height: 80px; padding: 10px 12px; border-radius: 8px; border: 1px solid #45475A; background: #1E1E2E; color: #CDD6F4; font-size: 13px; font-family: 'Cascadia Code', 'Fira Code', monospace; resize: vertical; box-sizing: border-box;",
                placeholder: "https://www.youtube.com/watch?v=...",
                value: "{urls}",
                oninput: move |evt| urls.set(evt.value()),
            }
        }
    }
}
