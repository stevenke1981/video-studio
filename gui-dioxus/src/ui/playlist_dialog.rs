use dioxus::prelude::*;

use crate::backend::playlist::{PlaylistEntry, PlaylistInfo};

const PAGE_SIZE: usize = 50;

#[derive(Props, Clone, PartialEq)]
pub struct PlaylistDialogProps {
    pub visible: bool,
    pub playlist_info: Option<PlaylistInfo>,
    pub on_confirm: EventHandler<Vec<String>>,
    pub on_cancel: EventHandler<()>,
}

#[component]
pub fn PlaylistDialog(props: PlaylistDialogProps) -> Element {
    let mut page = use_signal(|| 0usize);
    // Selection state. An index NOT present in this vector is treated as
    // SELECTED (default = all checked). This lets us avoid writing the signal
    // during render (which Dioxus warns against and can cause rerender loops).
    let mut selected: Signal<Vec<bool>> = use_signal(Vec::new);

    // Clone playlist data out of props for use in closures
    let info: Option<PlaylistInfo> = props.playlist_info.clone();
    let total = info.as_ref().map(|p| p.entries.len()).unwrap_or(0);

    if !props.visible || info.is_none() {
        return rsx! {};
    }

    let info = info.unwrap();
    let total_pages = (total + PAGE_SIZE - 1) / PAGE_SIZE;
    let current_page = (*page.read()).min(total_pages.saturating_sub(1));
    let start_idx = current_page * PAGE_SIZE;
    let end_idx = (start_idx + PAGE_SIZE).min(total);

    let selected_count = {
        let sel = selected.read();
        (0..total)
            .filter(|i| sel.get(*i).copied().unwrap_or(true))
            .count()
    };

    let page_entries: Vec<(usize, PlaylistEntry)> = info.entries[start_idx..end_idx]
        .iter()
        .enumerate()
        .map(|(i, e)| (start_idx + i, e.clone()))
        .collect();

    // Clone entries for the confirm button closure
    let all_entries: Vec<PlaylistEntry> = info.entries.clone();

    rsx! {
        // Modal overlay
        div {
            style: "position: fixed; top: 0; left: 0; right: 0; bottom: 0; background: rgba(0,0,0,0.6); display: flex; align-items: center; justify-content: center; z-index: 1000;",

            // Dialog box
            div {
                style: "width: 600px; max-height: 80vh; background: #2A2D35; border-radius: 12px; border: 1px solid #45475A; display: flex; flex-direction: column; overflow: hidden;",

                // Header
                div {
                    style: "padding: 16px 20px; border-bottom: 1px solid #45475A;",
                    h2 {
                        style: "font-size: 16px; font-weight: 600; color: #CDD6F4; margin: 0;",
                        "📋 {info.title}"
                    }
                    p {
                        style: "font-size: 12px; color: #6C7086; margin: 4px 0 0 0;",
                        "共 {total} 項"
                    }
                }

                // Pagination controls
                div {
                    style: "display: flex; align-items: center; justify-content: space-between; padding: 10px 20px; border-bottom: 1px solid #45475A;",
                    div {
                        style: "display: flex; gap: 8px; align-items: center;",
                        button {
                            style: "padding: 4px 10px; border-radius: 4px; border: 1px solid #45475A; background: #1E1E2E; color: #CDD6F4; font-size: 12px; cursor: pointer;",
                            disabled: current_page == 0,
                            onclick: move |_| {
                                let p = *page.read();
                                if p > 0 {
                                    page.set(p - 1);
                                }
                            },
                            "◀ 上一頁"
                        }
                        span {
                            style: "font-size: 12px; color: #A6ADC8;",
                            "第 {current_page + 1}/{total_pages} 頁"
                        }
                        button {
                            style: "padding: 4px 10px; border-radius: 4px; border: 1px solid #45475A; background: #1E1E2E; color: #CDD6F4; font-size: 12px; cursor: pointer;",
                            disabled: current_page + 1 >= total_pages,
                            onclick: move |_| {
                                let p = *page.read();
                                if p + 1 < total_pages {
                                    page.set(p + 1);
                                }
                            },
                            "下一頁 ▶"
                        }
                    }
                    div {
                        style: "display: flex; gap: 6px;",
                        button {
                            style: "padding: 4px 8px; border-radius: 4px; border: 1px solid #45475A; background: #1E1E2E; color: #A6ADC8; font-size: 11px; cursor: pointer;",
                            onclick: move |_| {
                                let mut sel = selected.write();
                                if sel.len() < end_idx {
                                    sel.resize(end_idx, true);
                                }
                                for item in sel.iter_mut().skip(start_idx).take(PAGE_SIZE) {
                                    *item = true;
                                }
                            },
                            "全選此頁"
                        }
                        button {
                            style: "padding: 4px 8px; border-radius: 4px; border: 1px solid #45475A; background: #1E1E2E; color: #A6ADC8; font-size: 11px; cursor: pointer;",
                            onclick: move |_| {
                                let mut sel = selected.write();
                                if sel.len() < end_idx {
                                    sel.resize(end_idx, true);
                                }
                                for item in sel.iter_mut().skip(start_idx).take(PAGE_SIZE) {
                                    *item = false;
                                }
                            },
                            "取消此頁"
                        }
                        button {
                            style: "padding: 4px 8px; border-radius: 4px; border: 1px solid #45475A; background: #1E1E2E; color: #A6ADC8; font-size: 11px; cursor: pointer;",
                            onclick: move |_| {
                                *selected.write() = vec![true; total];
                            },
                            "全選所有"
                        }
                        button {
                            style: "padding: 4px 8px; border-radius: 4px; border: 1px solid #45475A; background: #1E1E2E; color: #A6ADC8; font-size: 11px; cursor: pointer;",
                            onclick: move |_| {
                                *selected.write() = vec![false; total];
                            },
                            "取消全選"
                        }
                    }
                }

                // Entry list
                div {
                    style: "flex: 1; overflow-y: auto; padding: 8px 20px; min-height: 200px; max-height: 400px;",
                    {page_entries.iter().map(|(idx, entry)| {
                        let idx = *idx;
                        let is_selected = selected.read().get(idx).copied().unwrap_or(true);
                        let duration_str = entry.duration.map(|d| {
                            let mins = (d / 60.0) as u32;
                            let secs = (d % 60.0) as u32;
                            format!("{:02}:{:02}", mins, secs)
                        }).unwrap_or_default();
                        let title = entry.title.clone();

                        rsx! {
                            label {
                                key: "{idx}",
                                style: "display: flex; align-items: center; gap: 10px; padding: 6px 8px; border-radius: 6px; cursor: pointer; font-size: 13px; color: #CDD6F4;",
                                input {
                                    r#type: "checkbox",
                                    checked: "{is_selected}",
                                    onchange: move |evt| {
                                        let checked = evt.checked();
                                        let mut sel = selected.write();
                                        if sel.len() <= idx {
                                            sel.resize(idx + 1, true);
                                        }
                                        sel[idx] = checked;
                                    },
                                }
                                span {
                                    style: "flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;",
                                    "{title}"
                                }
                                if !duration_str.is_empty() {
                                    span {
                                        style: "font-size: 11px; color: #6C7086; min-width: 40px; text-align: right;",
                                        "{duration_str}"
                                    }
                                }
                            }
                        }
                    })}
                }

                // Footer buttons
                div {
                    style: "display: flex; justify-content: flex-end; gap: 10px; padding: 14px 20px; border-top: 1px solid #45475A;",
                    button {
                        style: "padding: 8px 16px; border-radius: 6px; border: 1px solid #45475A; background: #1E1E2E; color: #A6ADC8; font-size: 13px; cursor: pointer;",
                        onclick: move |_| props.on_cancel.call(()),
                        "取消"
                    }
                    button {
                        style: "padding: 8px 16px; border-radius: 6px; border: none; background: #89B4FA; color: #1E1E2E; font-size: 13px; font-weight: 600; cursor: pointer;",
                        onclick: move |_| {
                            let sel = selected.read();
                            let urls: Vec<String> = all_entries.iter().enumerate()
                                .filter(|(i, _)| sel.get(*i).copied().unwrap_or(true))
                                .map(|(_, e)| e.url.clone())
                                .collect();
                            props.on_confirm.call(urls);
                        },
                        "下載選取的 {selected_count} 項"
                    }
                }
            }
        }
    }
}
