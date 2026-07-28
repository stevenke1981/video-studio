//! 節點式影片剪輯器（Dioxus 移植自 src/editor.js）。
//!
//! 資料模型與 src/editor.js 完全一致：
//!   Node { id, x, y, title, src, start, end, duration, thumb }
//!   Wire { id, from, to }（from = 輸出 port 節點、to = 輸入 port 節點）
//!   Source { id, path, name }
//! 匯出順序 = 沿著 wires 對無輸入節點做拓撲排序（Kahn），同層以 x 再 y 排序。
//!
//! Dioxus 桌面版透過 webview 渲染，因此沿用網頁做法：絕對定位的 div 節點 +
//! SVG 貝茲連接線，並以滑鼠事件（onmousedown/onmousemove/onmouseup/onwheel）
//! 重現 editor.js 的拖曳 / 拉線 / 選取 / 刪除 / 平移 / 縮放邏輯。

use std::collections::{HashMap, HashSet};
use std::path::Path;

use dioxus::prelude::*;

use crate::backend::media::{ExportSegment, MediaProcessor, Segment};
use crate::backend::tools::ToolManager;

// ─── 幾何常量 ────────────────────────────────────────────────────────────────
const NODE_W: f64 = 184.0;
const NODE_H: f64 = 120.0;

// ─── Catppuccin 深色主題（與 sidebar.rs / app.rs 一致）──────────────────────
const BG: &str = "#1E1E2E";
const SURFACE: &str = "#2A2D35";
const SURFACE2: &str = "#181A1F";
const BORDER: &str = "#45475A";
const TEXT: &str = "#CDD6F4";
const TEXT2: &str = "#A6ADC8";
const MUTED: &str = "#6C7086";
const ACCENT: &str = "#89B4FA";
const RED: &str = "#F38BA8";

// ─── 資料模型 ────────────────────────────────────────────────────────────────
#[derive(Clone, PartialEq)]
struct Enode {
    id: String,
    x: f64,
    y: f64,
    title: String,
    src: String,
    start: f64,
    end: f64,
    duration: f64,
    thumb: String,
}

#[derive(Clone, PartialEq)]
struct Ewire {
    id: String,
    from: String,
    to: String,
}

#[derive(Clone, PartialEq)]
struct Esource {
    id: String,
    path: String,
    name: String,
}

#[derive(Clone, PartialEq)]
struct View {
    x: f64,
    y: f64,
    scale: f64,
}

#[derive(Clone, PartialEq)]
struct Preview {
    title: String,
    url: String,
    src: String,
}

/// 拖曳狀態。Node/Pan 以 client 座標的差值計算；Wire 額外保存畫布原點以繪製暫存線。
#[derive(Clone, PartialEq)]
enum Drag {
    Node {
        starts: Vec<(String, f64, f64)>,
        mx: f64,
        my: f64,
    },
    Pan {
        mx: f64,
        my: f64,
        vx: f64,
        vy: f64,
    },
    Wire {
        from: String,
        mx: f64,
        my: f64,
        ox: f64,
        oy: f64,
    },
}

// ─── 時間 / 字串小工具 ───────────────────────────────────────────────────────
fn fmt_time(s: f64) -> String {
    if !s.is_finite() {
        return "--:--".to_string();
    }
    let t = s.round() as i64;
    let h = t / 3600;
    let m = (t % 3600) / 60;
    let sec = t % 60;
    if h > 0 {
        format!("{}:{:02}:{:02}", h, m, sec)
    } else {
        format!("{}:{:02}", m, sec)
    }
}

fn parse_time(v: &str) -> Option<f64> {
    let v = v.trim();
    if v.is_empty() {
        return None;
    }
    if let Ok(f) = v.parse::<f64>() {
        return Some(f);
    }
    let parts: Vec<&str> = v.split(':').collect();
    let nums: Option<Vec<f64>> = parts.iter().map(|p| p.trim().parse::<f64>().ok()).collect();
    let nums = nums?;
    match nums.len() {
        3 => Some(nums[0] * 3600.0 + nums[1] * 60.0 + nums[2]),
        2 => Some(nums[0] * 60.0 + nums[1]),
        _ => None,
    }
}

fn parse_ranges(text: &str) -> Vec<(f64, f64)> {
    let mut ranges = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        // 以 -、–、~ 任一字元作為起訖分隔
        let sep = line.find(|c| c == '-' || c == '–' || c == '~');
        let Some(idx) = sep else { continue };
        let (a, b) = line.split_at(idx);
        let b = &b[1..]; // 跳過分隔字元
        if let (Some(s), Some(e)) = (parse_time(a), parse_time(b)) {
            if e > s {
                ranges.push((s, e));
            }
        }
    }
    ranges
}

fn base_name(p: &str) -> String {
    p.rsplit(['\\', '/']).next().filter(|s| !s.is_empty()).unwrap_or(p).to_string()
}

fn file_url(path: &str) -> String {
    let p = path.replace('\\', "/");
    if p.starts_with('/') {
        format!("file://{}", p)
    } else {
        format!("file:///{}", p)
    }
}

fn format_num(x: f64) -> String {
    if x.is_finite() {
        format!("{}", (x * 100.0).round() / 100.0)
    } else {
        "0".to_string()
    }
}

// ─── 幾何 / 連接線 ───────────────────────────────────────────────────────────
fn port_pos(n: &Enode, out: bool) -> (f64, f64) {
    (
        n.x + if out { NODE_W } else { 0.0 },
        n.y + NODE_H / 2.0,
    )
}

fn wire_d(a: &Enode, b: &Enode) -> String {
    let (x1, y1) = port_pos(a, true);
    let (x2, y2) = port_pos(b, false);
    let dx = 46.0f64.max((x2 - x1).abs() / 2.0);
    format!(
        "M {} {} C {} {}, {} {}, {} {}",
        x1,
        y1,
        x1 + dx,
        y1,
        x2 - dx,
        y2,
        x2,
        y2
    )
}

// ─── 拓撲排序（匯出順序）─────────────────────────────────────────────────────
fn by_pos(a: &Enode, b: &Enode) -> std::cmp::Ordering {
    a.x.partial_cmp(&b.x)
        .unwrap_or(std::cmp::Ordering::Equal)
        .then(a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal))
        .then(a.id.cmp(&b.id))
}

fn compute_export_order(nodes: &[Enode], wires: &[Ewire]) -> Vec<Enode> {
    let mut in_deg: HashMap<String, usize> = HashMap::new();
    let mut adj: HashMap<String, Vec<String>> = HashMap::new();
    for n in nodes {
        in_deg.insert(n.id.clone(), 0);
        adj.insert(n.id.clone(), Vec::new());
    }
    for w in wires {
        if in_deg.contains_key(&w.from) && in_deg.contains_key(&w.to) {
            adj.get_mut(&w.from).unwrap().push(w.to.clone());
            *in_deg.get_mut(&w.to).unwrap() += 1;
        }
    }
    let node_by_id: HashMap<String, Enode> =
        nodes.iter().map(|n| (n.id.clone(), n.clone())).collect();
    let mut queue: Vec<String> = nodes
        .iter()
        .filter(|n| in_deg[&n.id] == 0)
        .map(|n| n.id.clone())
        .collect();
    let mut order: Vec<String> = Vec::new();
    let mut visited: HashSet<String> = HashSet::new();
    while !queue.is_empty() {
        queue.sort_by(|a, b| by_pos(&node_by_id[a], &node_by_id[b]));
        let id = queue.remove(0);
        if visited.contains(&id) {
            continue;
        }
        visited.insert(id.clone());
        order.push(id.clone());
        if let Some(nbs) = adj.get(&id).cloned() {
            for nb in nbs {
                if let Some(d) = in_deg.get_mut(&nb) {
                    if *d > 0 {
                        *d -= 1;
                    }
                    if *d == 0 {
                        queue.push(nb.clone());
                    }
                }
            }
        }
    }
    // 環狀 / 安全兜底：補上未走訪的節點
    for n in nodes {
        if !visited.contains(&n.id) {
            order.push(n.id.clone());
        }
    }
    order
        .iter()
        .filter_map(|id| node_by_id.get(id).cloned())
        .collect()
}

// ─── 共享動作（free fns，訊號皆為 Copy）─────────────────────────────────────
fn next_id(mut id_seq: Signal<u64>, prefix: &str) -> String {
    let mut s = id_seq.write();
    *s += 1;
    format!("{}{}", prefix, *s)
}

/// 透過 JS eval 讀取畫布的 client 原點，快取於 canvas_origin（供縮放/拉線換算）。
fn refresh_origin(mut canvas_origin: Signal<(f64, f64)>) {
    spawn(async move {
        let val = dioxus::document::eval(
            "const el=document.getElementById('node-canvas'); if(el){const r=el.getBoundingClientRect(); return {left:r.left, top:r.top};} return {left:0, top:0};",
        )
        .await;
        if let Ok(val) = val {
            let l = val.get("left").and_then(|v| v.as_f64()).unwrap_or(0.0);
            let t = val.get("top").and_then(|v| v.as_f64()).unwrap_or(0.0);
            canvas_origin.set((l, t));
        }
    });
}

fn seed_graph(
    mut nodes: Signal<Vec<Enode>>,
    mut wires: Signal<Vec<Ewire>>,
    mut id_seq: Signal<u64>,
) {
    nodes.set(vec![
        Enode {
            id: "n1".into(),
            x: 40.0,
            y: 50.0,
            title: "範例片段 1".into(),
            src: "".into(),
            start: 0.0,
            end: 12.0,
            duration: 12.0,
            thumb: "".into(),
        },
        Enode {
            id: "n2".into(),
            x: 330.0,
            y: 170.0,
            title: "範例片段 2".into(),
            src: "".into(),
            start: 30.0,
            end: 75.0,
            duration: 45.0,
            thumb: "".into(),
        },
        Enode {
            id: "n3".into(),
            x: 640.0,
            y: 50.0,
            title: "範例片段 3".into(),
            src: "".into(),
            start: 0.0,
            end: 8.0,
            duration: 8.0,
            thumb: "".into(),
        },
    ]);
    wires.set(vec![
        Ewire { id: "w1".into(), from: "n1".into(), to: "n2".into() },
        Ewire { id: "w2".into(), from: "n2".into(), to: "n3".into() },
    ]);
    id_seq.set(100);
}

fn delete_selected(
    mut nodes: Signal<Vec<Enode>>,
    mut wires: Signal<Vec<Ewire>>,
    mut sel_nodes: Signal<Vec<String>>,
    mut sel_wires: Signal<Vec<String>>,
) {
    let sn = sel_nodes.read().clone();
    let sw = sel_wires.read().clone();
    if !sn.is_empty() {
        nodes.with_mut(|ns| ns.retain(|n| !sn.contains(&n.id)));
        wires.with_mut(|ws| ws.retain(|w| !sn.contains(&w.from) && !sn.contains(&w.to)));
        sel_nodes.set(Vec::new());
    }
    if !sw.is_empty() {
        wires.with_mut(|ws| ws.retain(|w| !sw.contains(&w.id)));
        sel_wires.set(Vec::new());
    }
}

fn import_paths(
    paths: Vec<String>,
    mut nodes: Signal<Vec<Enode>>,
    mut sources: Signal<Vec<Esource>>,
    mut active_source: Signal<Option<String>>,
    id_seq: Signal<u64>,
    mut status: Signal<String>,
) {
    spawn(async move {
        let probe = paths.clone();
        let result = tokio::task::spawn_blocking(move || {
            let media = MediaProcessor::new(ToolManager::new());
            probe
                .iter()
                .map(|p| {
                    let dur = media.duration(Path::new(p)).unwrap_or(0.0);
                    (p.clone(), dur)
                })
                .collect::<Vec<_>>()
        })
        .await;
        let Ok(results) = result else {
            status.set("匯入失敗：無法執行探测".to_string());
            return;
        };
        for (path, dur) in results {
            if path.trim().is_empty() || sources.read().iter().any(|s| s.path == path) {
                continue;
            }
            let sid = next_id(id_seq, "s");
            let name = base_name(&path);
            sources.with_mut(|ss| {
                ss.push(Esource { id: sid.clone(), path: path.clone(), name: name.clone() })
            });
            if active_source.read().is_none() {
                active_source.set(Some(sid));
            }
            let nid = next_id(id_seq, "n");
            let idx = nodes.read().len() as f64;
            let x = 40.0 + (idx % 5.0) * 230.0;
            let y = 40.0 + (idx / 5.0).floor() * 175.0;
            nodes.with_mut(|ns| {
                ns.push(Enode {
                    id: nid,
                    x,
                    y,
                    title: name,
                    src: path,
                    start: 0.0,
                    end: dur,
                    duration: dur,
                    thumb: "".into(),
                })
            });
        }
        status.set("已匯入來源影片".to_string());
    });
}

fn create_segment_nodes(
    segments: Vec<Segment>,
    src_path: String,
    mut nodes: Signal<Vec<Enode>>,
    id_seq: Signal<u64>,
    mut status: Signal<String>,
) {
    let base = nodes.read().len();
    let mut new_nodes = Vec::new();
    for (i, s) in segments.iter().enumerate() {
        let nid = next_id(id_seq, "n");
        let idx = (base + i) as f64;
        let x = 40.0 + (idx % 4.0) * 230.0;
        let y = 40.0 + (idx / 4.0).floor() * 175.0;
        let title = if s.title.trim().is_empty() {
            format!("片段 {}", i + 1)
        } else {
            s.title.clone()
        };
        new_nodes.push(Enode {
            id: nid,
            x,
            y,
            title,
            src: src_path.clone(),
            start: s.start,
            end: s.end,
            duration: s.end - s.start,
            thumb: "".into(),
        });
    }
    let ids_times: Vec<(String, f64)> = new_nodes
        .iter()
        .map(|n| (n.id.clone(), ((n.start + n.end) / 2.0).max(0.0)))
        .collect();
    let count = new_nodes.len();
    nodes.with_mut(|ns| ns.extend(new_nodes));
    status.set(format!("已建立 {} 個節點，正在產生縮圖…", count));

    let path = src_path.clone();
    spawn(async move {
        let times: Vec<f64> = ids_times.iter().map(|(_, t)| *t).collect();
        let path2 = path.clone();
        let thumbs = tokio::task::spawn_blocking(move || {
            MediaProcessor::new(ToolManager::new()).extract_thumbnails(Path::new(&path2), &times)
        })
        .await;
        if let Ok(thumbs) = thumbs {
            nodes.with_mut(|ns| {
                for (i, (id, _)) in ids_times.iter().enumerate() {
                    if let Some(url) = thumbs.get(i) {
                        if !url.is_empty() {
                            if let Some(n) = ns.iter_mut().find(|n| n.id == *id) {
                                n.thumb = url.clone();
                            }
                        }
                    }
                }
            });
            status.set("縮圖已產生".to_string());
        }
    });
}

fn refresh_thumb(node_id: String, mut nodes: Signal<Vec<Enode>>) {
    let info = nodes.read().iter().find(|n| n.id == node_id).cloned();
    let Some(n) = info else { return };
    if n.src.is_empty() {
        return;
    }
    let t = ((n.start + n.end) / 2.0).max(0.0);
    let path = n.src.clone();
    spawn(async move {
        let path2 = path.clone();
        let thumbs = tokio::task::spawn_blocking(move || {
            MediaProcessor::new(ToolManager::new()).extract_thumbnails(Path::new(&path2), &[t])
        })
        .await;
        if let Ok(thumbs) = thumbs {
            if let Some(url) = thumbs.into_iter().next() {
                if !url.is_empty() {
                    nodes.with_mut(|ns| {
                        if let Some(nn) = ns.iter_mut().find(|nn| nn.id == node_id) {
                            nn.thumb = url;
                        }
                    });
                }
            }
        }
    });
}

// ─── 主元件 ──────────────────────────────────────────────────────────────────
#[component]
pub fn Editor() -> Element {
    // 圖譜狀態
    let mut nodes: Signal<Vec<Enode>> = use_signal(Vec::new);
    let mut wires: Signal<Vec<Ewire>> = use_signal(Vec::new);
    let mut sources: Signal<Vec<Esource>> = use_signal(Vec::new);
    let mut active_source: Signal<Option<String>> = use_signal(|| None);
    let mut sel_nodes: Signal<Vec<String>> = use_signal(Vec::new);
    let mut sel_wires: Signal<Vec<String>> = use_signal(Vec::new);
    let mut view: Signal<View> = use_signal(|| View { x: 40.0, y: 30.0, scale: 1.0 });
    let id_seq: Signal<u64> = use_signal(|| 1u64);
    let mut drag: Signal<Option<Drag>> = use_signal(|| None);
    let canvas_origin: Signal<(f64, f64)> = use_signal(|| (0.0, 0.0));

    // 側欄 / 工具列狀態
    let mut src_path_input = use_signal(String::new);
    let mut split_method = use_signal(|| "interval".to_string());
    let mut param_interval = use_signal(|| "10".to_string());
    let mut param_threshold = use_signal(|| "0.3".to_string());
    let mut param_ranges = use_signal(String::new);
    let mut export_format = use_signal(|| "mp4".to_string());
    let mut status = use_signal(|| "就緒 — 匯入來源後開始剪輯".to_string());
    let mut busy = use_signal(|| false);

    // 所選節點屬性（trim）編輯緩衝
    let mut prop_title = use_signal(String::new);
    let mut prop_start = use_signal(String::new);
    let mut prop_end = use_signal(String::new);
    let mut props_loaded_id: Signal<Option<String>> = use_signal(|| None);

    // 預覽彈窗
    let mut preview: Signal<Option<Preview>> = use_signal(|| None);

    // 首次掛載：載入範例圖譜並取得畫布原點
    use_effect(move || {
        seed_graph(nodes, wires, id_seq);
        refresh_origin(canvas_origin);
    });

    // 單一選取節點 id（供 trim 面板）
    let single_id: Option<String> = {
        let s = sel_nodes.read();
        if s.len() == 1 { Some(s[0].clone()) } else { None }
    };

    // 當選取節點改變時，把節點值載入 trim 緩衝（只在 id 改變時載入，避免輸入時游標跳動）
    use_effect(move || {
        let cur: Option<String> = {
            let sel = sel_nodes.read();
            if sel.len() == 1 { Some(sel[0].clone()) } else { None }
        };
        let loaded = props_loaded_id.read().clone();
        if cur != loaded {
            if let Some(ref id) = cur {
                if let Some(n) = nodes.read().iter().find(|n| n.id == *id) {
                    prop_title.set(n.title.clone());
                    prop_start.set(format_num(n.start));
                    prop_end.set(format_num(n.end));
                }
            } else {
                prop_title.set(String::new());
                prop_start.set(String::new());
                prop_end.set(String::new());
            }
            props_loaded_id.set(cur);
        }
    });

    // ─── 事件：全域滑鼠移動 / 放開（掛在最外層，拖曳可跨越面板）───────────
    let on_mousemove = move |evt: MouseEvent| {
        let Some(d) = drag.read().clone() else { return };
        let c = evt.client_coordinates();
        let scale = view.read().scale;
        match d {
            Drag::Node { starts, mx, my } => {
                let dx = (c.x - mx) / scale;
                let dy = (c.y - my) / scale;
                nodes.with_mut(|ns| {
                    for n in ns.iter_mut() {
                        if let Some(s) = starts.iter().find(|(id, _, _)| *id == n.id) {
                            n.x = (s.1 + dx).round();
                            n.y = (s.2 + dy).round();
                        }
                    }
                });
            }
            Drag::Pan { mx, my, vx, vy } => {
                view.with_mut(|v| {
                    v.x = vx + (c.x - mx);
                    v.y = vy + (c.y - my);
                });
            }
            Drag::Wire { from, ox, oy, .. } => {
                drag.set(Some(Drag::Wire { from, mx: c.x, my: c.y, ox, oy }));
            }
        }
    };

    let on_mouseup = move |_evt: MouseEvent| {
        drag.set(None);
    };

    let on_keydown = move |evt: KeyboardEvent| {
        let k = evt.key();
        if k == Key::Delete || k == Key::Backspace {
            if !sel_nodes.read().is_empty() || !sel_wires.read().is_empty() {
                evt.prevent_default();
                delete_selected(nodes, wires, sel_nodes, sel_wires);
            }
        }
    };

    // ─── 事件：畫布（空白處按下 = 平移 / 取消選取；滾輪 = 縮放）─────────────
    let on_canvas_mousedown = move |evt: MouseEvent| {
        refresh_origin(canvas_origin);
        let shift = evt.modifiers().shift();
        if !shift {
            sel_nodes.set(Vec::new());
            sel_wires.set(Vec::new());
        }
        let c = evt.client_coordinates();
        let v = view.read().clone();
        drag.set(Some(Drag::Pan { mx: c.x, my: c.y, vx: v.x, vy: v.y }));
    };

    let on_wheel = move |evt: WheelEvent| {
        refresh_origin(canvas_origin);
        let dy = evt.delta().strip_units().y;
        let c = evt.client_coordinates();
        let (ox, oy) = canvas_origin.read().clone();
        let mx = c.x - ox;
        let my = c.y - oy;
        view.with_mut(|v| {
            let factor = (-dy * 0.0012).exp();
            let new_scale = (v.scale * factor).clamp(0.3, 2.5);
            let wx = (mx - v.x) / v.scale;
            let wy = (my - v.y) / v.scale;
            v.scale = new_scale;
            v.x = mx - wx * new_scale;
            v.y = my - wy * new_scale;
        });
    };

    // ─── 工具列動作 ──────────────────────────────────────────────────────────
    let on_import_btn = move |_| {
        spawn(async move {
            let files = tokio::task::spawn_blocking(|| {
                rfd::FileDialog::new()
                    .add_filter(
                        "媒體",
                        &[
                            "mp4", "mkv", "mov", "avi", "webm", "flv", "wmv", "m4v", "ts", "mp3",
                            "wav", "m4a", "flac",
                        ],
                    )
                    .pick_files()
            })
            .await;
            if let Ok(Some(files)) = files {
                let paths: Vec<String> = files.iter().map(|p| p.display().to_string()).collect();
                if !paths.is_empty() {
                    import_paths(paths, nodes, sources, active_source, id_seq, status);
                }
            }
        });
    };

    let on_add_node = move |_| {
        let nid = next_id(id_seq, "n");
        let count = nodes.read().len() as f64;
        let x = 80.0 + (count * 37.0) % 260.0;
        let y = 60.0 + (count * 53.0) % 200.0;
        let title = format!("新片段 {}", &nid[1..]);
        nodes.with_mut(|ns| {
            ns.push(Enode {
                id: nid.clone(),
                x,
                y,
                title,
                src: "".into(),
                start: 0.0,
                end: 10.0,
                duration: 10.0,
                thumb: "".into(),
            })
        });
        sel_nodes.set(vec![nid]);
        sel_wires.set(Vec::new());
    };

    let on_delete_btn = move |_| delete_selected(nodes, wires, sel_nodes, sel_wires);

    let on_reset = move |_| {
        nodes.set(Vec::new());
        wires.set(Vec::new());
        sources.set(Vec::new());
        active_source.set(None);
        sel_nodes.set(Vec::new());
        sel_wires.set(Vec::new());
        view.set(View { x: 40.0, y: 30.0, scale: 1.0 });
        seed_graph(nodes, wires, id_seq);
        status.set("已重置圖譜".to_string());
    };

    // ─── 分割 ────────────────────────────────────────────────────────────────
    let on_split = move |_| {
        let src = {
            let active = active_source.read().clone();
            sources.read().iter().find(|s| Some(s.id.clone()) == active).cloned()
        };
        let Some(src) = src else {
            status.set("請先在左側匯入並選取一個來源影片".to_string());
            return;
        };
        let method = split_method.read().clone();
        let interval = param_interval.read().parse::<f64>().unwrap_or(10.0);
        let threshold = param_threshold.read().parse::<f64>().unwrap_or(0.3);
        let ranges_text = param_ranges.read().clone();
        busy.set(true);
        status.set("分割中…".to_string());
        spawn(async move {
            let path = src.path.clone();
            let res = tokio::task::spawn_blocking(move || -> Result<Vec<Segment>, String> {
                let media = MediaProcessor::new(ToolManager::new());
                let p = Path::new(&path);
                match method.as_str() {
                    "interval" => {
                        let d = media.duration(p)?;
                        Ok(MediaProcessor::segments_from_interval(d, interval))
                    }
                    "chapters" => {
                        let ch = media.chapters_from_file(p)?;
                        Ok(MediaProcessor::segments_from_chapters(&ch))
                    }
                    "scenes" => {
                        let d = media.duration(p)?;
                        let t = media.detect_scenes(p, threshold as f32)?;
                        Ok(MediaProcessor::segments_from_scene_times(&t, d))
                    }
                    "ranges" => {
                        let r = parse_ranges(&ranges_text);
                        if r.is_empty() {
                            Err("沒有有效的時間範圍（格式如 0-30 或 1:00-2:30）".to_string())
                        } else {
                            Ok(MediaProcessor::segments_from_ranges(&r))
                        }
                    }
                    _ => Ok(Vec::new()),
                }
            })
            .await;
            busy.set(false);
            match res {
                Ok(Ok(segments)) => {
                    if segments.is_empty() {
                        status.set("沒有產生任何片段（此影片可能沒有章節，或場景偵測無結果）".to_string());
                        return;
                    }
                    create_segment_nodes(segments, src.path.clone(), nodes, id_seq, status);
                }
                Ok(Err(e)) => status.set(format!("分割失敗: {}", e)),
                Err(e) => status.set(format!("任務錯誤: {}", e)),
            }
        });
    };

    // ─── 匯出 ────────────────────────────────────────────────────────────────
    let on_export = move |_| {
        let ns = nodes.read().clone();
        if ns.is_empty() {
            status.set("沒有節點可匯出".to_string());
            return;
        }
        let ws = wires.read().clone();
        let ordered = compute_export_order(&ns, &ws);
        let missing = ordered.iter().filter(|n| n.src.is_empty()).count();
        if missing > 0 {
            status.set(format!(
                "有 {} 個節點沒有來源檔案（手動新增的空白節點無法匯出），請刪除或改為匯入的片段。",
                missing
            ));
            return;
        }
        let segments: Vec<ExportSegment> = ordered
            .iter()
            .map(|n| ExportSegment { src: n.src.clone(), start: n.start, end: n.end })
            .collect();
        let format = export_format.read().clone();
        busy.set(true);
        status.set("匯出中…".to_string());
        spawn(async move {
            let res = tokio::task::spawn_blocking(move || -> Result<String, String> {
                let mgr = ToolManager::new();
                let media = MediaProcessor::new(mgr.clone());
                let out_dir = mgr.output_dir();
                let (ext, audio_only) = match format.as_str() {
                    "mkv" => ("mkv", false),
                    "mov" => ("mov", false),
                    "mp3" => ("mp3", true),
                    "wav" => ("wav", true),
                    "m4a" => ("m4a", true),
                    _ => ("mp4", false),
                };
                let stamp = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs())
                    .unwrap_or(0);
                let output = out_dir.join(format!("export_{}.{}", stamp, ext));
                let r = media.export_concat(&segments, &output, audio_only, |_| {})?;
                Ok(r.display().to_string())
            })
            .await;
            busy.set(false);
            match res {
                Ok(Ok(path)) => {
                    status.set(format!("✅ 匯出完成：{}", path));
                    if let Some(parent) = Path::new(&path).parent().map(|p| p.to_path_buf()) {
                        let _ = open::that(parent);
                    }
                }
                Ok(Err(e)) => status.set(format!("匯出失敗: {}", e)),
                Err(e) => status.set(format!("任務錯誤: {}", e)),
            }
        });
    };

    // ─── 貼路徑匯入（Enter）──────────────────────────────────────────────────
    let on_path_keydown = move |evt: KeyboardEvent| {
        if evt.key() == Key::Enter {
            let v = src_path_input.read().trim().to_string();
            if !v.is_empty() {
                import_paths(vec![v], nodes, sources, active_source, id_seq, status);
                src_path_input.set(String::new());
            }
        }
    };

    // ─── 快照供渲染（避免在 rsx 內長期借用訊號）──────────────────────────────
    let nodes_snap = nodes.read().clone();
    let wires_snap = wires.read().clone();
    let sources_snap = sources.read().clone();
    let active_snap = active_source.read().clone();
    let sel_nodes_snap = sel_nodes.read().clone();
    let sel_wires_snap = sel_wires.read().clone();
    let view_snap = view.read().clone();
    let drag_snap = drag.read().clone();
    let method_snap = split_method.read().clone();
    let format_snap = export_format.read().clone();
    let busy_snap = *busy.read();
    let status_snap = status.read().clone();
    let preview_snap = preview.read().clone();
    let single_id_snap = single_id.clone();
    let selected_node = single_id_snap
        .as_ref()
        .and_then(|id| nodes_snap.iter().find(|n| n.id == *id).cloned());

    // 暫存連接線（拉線中）
    let temp_wire_d: Option<String> = match &drag_snap {
        Some(Drag::Wire { from, mx, my, ox, oy }) => {
            if let Some(a) = nodes_snap.iter().find(|n| n.id == *from) {
                let (x1, y1) = port_pos(a, true);
                let wx = (mx - ox - view_snap.x) / view_snap.scale;
                let wy = (my - oy - view_snap.y) / view_snap.scale;
                let dx = 46.0f64.max((wx - x1).abs() / 2.0);
                Some(format!(
                    "M {} {} C {} {}, {} {}, {} {}",
                    x1,
                    y1,
                    x1 + dx,
                    y1,
                    wx - dx,
                    wy,
                    wx,
                    wy
                ))
            } else {
                None
            }
        }
        _ => None,
    };

    let world_transform = format!(
        "translate({}px, {}px) scale({}); transform-origin: 0 0;",
        view_snap.x, view_snap.y, view_snap.scale
    );

    let btn_ghost = format!(
        "padding: 7px 12px; border-radius: 6px; border: 1px solid {BORDER}; background: {SURFACE}; color: {TEXT}; font-size: 12px; cursor: pointer;"
    );
    let btn_primary = format!(
        "padding: 7px 14px; border-radius: 6px; border: none; background: {ACCENT}; color: {BG}; font-size: 12px; font-weight: 600; cursor: pointer;"
    );
    let side_input = format!(
        "width: 100%; background: {BG}; border: 1px solid {BORDER}; border-radius: 6px; color: {TEXT}; font-size: 12px; padding: 7px 9px; font-family: inherit; box-sizing: border-box;"
    );

    rsx! {
        div {
            style: "flex: 1; display: flex; flex-direction: column; min-width: 0; min-height: 0; background: {BG}; color: {TEXT}; outline: none;",
            tabindex: 0,
            onmousemove: on_mousemove,
            onmouseup: on_mouseup,
            onkeydown: on_keydown,

            // ── 工具列 ──
            div {
                style: "display: flex; align-items: center; gap: 8px; flex-wrap: wrap; padding: 10px 14px; border-bottom: 1px solid {BORDER}; background: {SURFACE2};",
                button {
                    style: "{btn_ghost}",
                    onclick: on_import_btn,
                    "📥 匯入影片"
                }
                span { style: "width: 1px; height: 20px; background: {BORDER}; margin: 0 2px;" }
                button {
                    style: "{btn_ghost}",
                    onclick: on_add_node,
                    "＋ 新增節點"
                }
                button {
                    style: "{btn_ghost}",
                    onclick: on_delete_btn,
                    "🗑 刪除選取"
                }
                button {
                    style: "{btn_ghost}",
                    onclick: on_reset,
                    "↺ 重置"
                }
                div { style: "flex: 1;" }
                span {
                    style: "font-size: 11px; color: {MUTED};",
                    "拖曳節點 · 右 port 拉線到左 port · 滾輪縮放 · Delete 刪除"
                }
                select {
                    style: "background: {BG}; border: 1px solid {BORDER}; border-radius: 6px; color: {TEXT}; font-size: 12px; padding: 6px 8px;",
                    value: "{format_snap}",
                    onchange: move |evt| export_format.set(evt.value()),
                    option { value: "mp4", "MP4" }
                    option { value: "mkv", "MKV" }
                    option { value: "mov", "MOV" }
                    option { value: "mp3", "MP3（音訊）" }
                    option { value: "wav", "WAV（音訊）" }
                    option { value: "m4a", "M4A（音訊）" }
                }
                button {
                    style: "{btn_primary}",
                    disabled: busy_snap,
                    onclick: on_export,
                    if busy_snap { "處理中…" } else { "⬇ 匯出影片" }
                }
            }

            // ── 主體：側欄 + 畫布 ──
            div {
                style: "flex: 1; min-height: 0; display: flex;",

                // 側欄
                aside {
                    style: "width: 236px; flex-shrink: 0; overflow-y: auto; border-right: 1px solid {BORDER}; background: {SURFACE2}; padding: 12px; display: flex; flex-direction: column; gap: 18px;",

                    // 來源影片
                    div {
                        style: "display: flex; flex-direction: column; gap: 8px;",
                        div { style: "font-size: 12px; font-weight: 700; color: {TEXT2};", "來源影片" }
                        input {
                            style: "{side_input}",
                            placeholder: "貼上影片路徑後按 Enter",
                            value: "{src_path_input}",
                            oninput: move |evt| src_path_input.set(evt.value()),
                            onkeydown: on_path_keydown,
                        }
                        p {
                            style: "font-size: 10.5px; color: {MUTED}; line-height: 1.5; margin: 0;",
                            "或點「匯入影片」選擇檔案。"
                        }
                        div {
                            style: "display: flex; flex-direction: column; gap: 4px; max-height: 210px; overflow-y: auto;",
                            if sources_snap.is_empty() {
                                div { style: "font-size: 11.5px; color: {MUTED}; padding: 4px 2px;", "尚未匯入影片" }
                            } else {
                                for s in sources_snap.iter() {
                                    {
                                        let sid = s.id.clone();
                                        let is_active = active_snap.as_ref() == Some(&sid);
                                        let border = if is_active { ACCENT } else { "transparent" };
                                        let color = if is_active { ACCENT } else { TEXT };
                                        let bg = if is_active { "rgba(137,180,250,.1)" } else { BG };
                                        let name = s.name.clone();
                                        let path = s.path.clone();
                                        rsx! {
                                            div {
                                                key: "{sid}",
                                                style: "padding: 6px 9px; border-radius: 6px; font-size: 12px; color: {color}; background: {bg}; border: 1px solid {border}; cursor: pointer; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;",
                                                title: "{path}",
                                                onclick: move |_| active_source.set(Some(sid.clone())),
                                                "{name}"
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }

                    // 分割
                    div {
                        style: "display: flex; flex-direction: column; gap: 8px;",
                        div { style: "font-size: 12px; font-weight: 700; color: {TEXT2};", "分割（對選取的來源）" }
                        select {
                            style: "{side_input}",
                            value: "{method_snap}",
                            onchange: move |evt| split_method.set(evt.value()),
                            option { value: "interval", "固定時間間隔" }
                            option { value: "chapters", "依章節" }
                            option { value: "scenes", "場景偵測" }
                            option { value: "ranges", "手動時間範圍" }
                        }
                        match method_snap.as_str() {
                            "interval" => rsx! {
                                label {
                                    style: "font-size: 11px; color: {TEXT2}; display: flex; flex-direction: column; gap: 4px;",
                                    "每段秒數"
                                    input {
                                        style: "{side_input}",
                                        r#type: "number",
                                        min: "1",
                                        value: "{param_interval}",
                                        oninput: move |evt| param_interval.set(evt.value()),
                                    }
                                }
                            },
                            "scenes" => rsx! {
                                label {
                                    style: "font-size: 11px; color: {TEXT2}; display: flex; flex-direction: column; gap: 4px;",
                                    "靈敏度（0–1，越小切越多）"
                                    input {
                                        style: "{side_input}",
                                        r#type: "number",
                                        min: "0.05",
                                        max: "1",
                                        step: "0.05",
                                        value: "{param_threshold}",
                                        oninput: move |evt| param_threshold.set(evt.value()),
                                    }
                                }
                            },
                            "ranges" => rsx! {
                                label {
                                    style: "font-size: 11px; color: {TEXT2}; display: flex; flex-direction: column; gap: 4px;",
                                    "時間範圍（每行一段，如 0-30 或 1:00-2:30）"
                                    textarea {
                                        style: "{side_input}; resize: vertical;",
                                        rows: 4,
                                        value: "{param_ranges}",
                                        oninput: move |evt| param_ranges.set(evt.value()),
                                    }
                                }
                            },
                            _ => rsx! {
                                p { style: "font-size: 11px; color: {MUTED}; margin: 0;", "使用影片內建章節分割（無章節則無片段）。" }
                            },
                        }
                        button {
                            style: "{btn_ghost}; width: 100%;",
                            disabled: busy_snap,
                            onclick: on_split,
                            if busy_snap { "分割中…" } else { "✂ 分割成節點" }
                        }
                    }

                    // 所選節點（trim）
                    if let Some(n) = selected_node.clone() {
                        {
                            let nid = n.id.clone();
                            let nid_start = n.id.clone();
                            let nid_end = n.id.clone();
                            let nid_thumb = n.id.clone();
                            let src_label = if n.src.is_empty() { "（無來源）".to_string() } else { base_name(&n.src) };
                            rsx! {
                                div {
                                    style: "display: flex; flex-direction: column; gap: 8px;",
                                    div { style: "font-size: 12px; font-weight: 700; color: {TEXT2};", "所選節點" }
                                    label {
                                        style: "font-size: 11px; color: {TEXT2}; display: flex; flex-direction: column; gap: 4px;",
                                        "標題"
                                        input {
                                            style: "{side_input}",
                                            value: "{prop_title}",
                                            oninput: move |evt| {
                                                let v = evt.value();
                                                prop_title.set(v.clone());
                                                nodes.with_mut(|ns| {
                                                    if let Some(nn) = ns.iter_mut().find(|nn| nn.id == nid) {
                                                        nn.title = v;
                                                    }
                                                });
                                            },
                                        }
                                    }
                                    label {
                                        style: "font-size: 11px; color: {TEXT2}; display: flex; flex-direction: column; gap: 4px;",
                                        "起點（秒）"
                                        input {
                                            style: "{side_input}",
                                            r#type: "number",
                                            min: "0",
                                            step: "0.1",
                                            value: "{prop_start}",
                                            oninput: move |evt| {
                                                let v = evt.value();
                                                prop_start.set(v.clone());
                                                if let Ok(s) = v.parse::<f64>() {
                                                    nodes.with_mut(|ns| {
                                                        if let Some(nn) = ns.iter_mut().find(|nn| nn.id == nid_start) {
                                                            nn.start = s.max(0.0);
                                                            if nn.end < nn.start { nn.end = nn.start; }
                                                            nn.duration = (nn.end - nn.start).max(0.0);
                                                        }
                                                    });
                                                }
                                            },
                                        }
                                    }
                                    label {
                                        style: "font-size: 11px; color: {TEXT2}; display: flex; flex-direction: column; gap: 4px;",
                                        "終點（秒）"
                                        input {
                                            style: "{side_input}",
                                            r#type: "number",
                                            min: "0",
                                            step: "0.1",
                                            value: "{prop_end}",
                                            oninput: move |evt| {
                                                let v = evt.value();
                                                prop_end.set(v.clone());
                                                if let Ok(e) = v.parse::<f64>() {
                                                    nodes.with_mut(|ns| {
                                                        if let Some(nn) = ns.iter_mut().find(|nn| nn.id == nid_end) {
                                                            nn.end = e.max(nn.start);
                                                            nn.duration = (nn.end - nn.start).max(0.0);
                                                        }
                                                    });
                                                }
                                            },
                                        }
                                    }
                                    button {
                                        style: "{btn_ghost}; width: 100%;",
                                        onclick: move |_| refresh_thumb(nid_thumb.clone(), nodes),
                                        "🔄 更新縮圖"
                                    }
                                    div {
                                        style: "font-size: 10.5px; color: {MUTED}; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;",
                                        "{src_label}"
                                    }
                                }
                            }
                        }
                    }

                    // 狀態列
                    div {
                        style: "margin-top: auto; padding-top: 12px; border-top: 1px solid {BORDER}; font-size: 11px; color: {TEXT2}; line-height: 1.5; word-break: break-all;",
                        "{status_snap}"
                    }
                }

                // 畫布
                div {
                    id: "node-canvas",
                    style: "position: relative; flex: 1; min-height: 0; overflow: hidden; background: radial-gradient(circle, rgba(88,91,112,.28) 1px, transparent 1.4px) 0 0 / 22px 22px, {BG};",
                    onmousedown: on_canvas_mousedown,
                    onwheel: on_wheel,

                    div {
                        style: "position: absolute; top: 0; left: 0; transform: {world_transform};",

                        // 連接線層
                        svg {
                            width: 20000,
                            height: 20000,
                            style: "position: absolute; left: 0; top: 0; overflow: visible; pointer-events: none;",
                            for w in wires_snap.iter() {
                                {
                                    let a = nodes_snap.iter().find(|n| n.id == w.from).cloned();
                                    let b = nodes_snap.iter().find(|n| n.id == w.to).cloned();
                                    let is_sel = sel_wires_snap.contains(&w.id);
                                    let wid = w.id.clone();
                                    match (a, b) {
                                        (Some(a), Some(b)) => {
                                            let d = wire_d(&a, &b);
                                            let stroke = if is_sel { RED } else { ACCENT };
                                            let width = if is_sel { 3.5 } else { 2.5 };
                                            rsx! {
                                                path {
                                                    key: "{wid}",
                                                    d: "{d}",
                                                    fill: "none",
                                                    stroke: "{stroke}",
                                                    stroke_width: "{width}",
                                                    style: "pointer-events: stroke; cursor: pointer;",
                                                    onmousedown: move |evt: MouseEvent| {
                                                        evt.stop_propagation();
                                                        let shift = evt.modifiers().shift();
                                                        if !shift {
                                                            sel_nodes.set(Vec::new());
                                                            sel_wires.set(Vec::new());
                                                        }
                                                        sel_wires.with_mut(|ws| {
                                                            if !ws.contains(&wid) {
                                                                ws.push(wid.clone());
                                                            }
                                                        });
                                                    },
                                                }
                                            }
                                        }
                                        _ => rsx! {},
                                    }
                                }
                            }
                            if let Some(d) = temp_wire_d.clone() {
                                path {
                                    key: "temp-wire",
                                    d: "{d}",
                                    fill: "none",
                                    stroke: "#74C7EC",
                                    stroke_width: 2.5,
                                    stroke_dasharray: "6 5",
                                    opacity: 0.85,
                                    style: "pointer-events: none;",
                                }
                            }
                        }

                        // 節點
                        for n in nodes_snap.iter() {
                            {
                                let id = n.id.clone();
                                let id_head = n.id.clone();
                                let id_out = n.id.clone();
                                let id_in = n.id.clone();
                                let id_play = n.id.clone();
                                let is_sel = sel_nodes_snap.contains(&n.id);
                                let border = if is_sel { ACCENT } else { BORDER };
                                let shadow = if is_sel {
                                    "0 0 0 2px rgba(137,180,250,.45), 0 6px 18px rgba(0,0,0,.35)"
                                } else {
                                    "0 6px 18px rgba(0,0,0,.35)"
                                };
                                let meta = format!("{}–{} · {}", fmt_time(n.start), fmt_time(n.end), fmt_time(n.duration));
                                let src_name = if n.src.is_empty() { String::new() } else { base_name(&n.src) };
                                let thumb = n.thumb.clone();
                                let left = n.x;
                                let top = n.y;
                                rsx! {
                                    div {
                                        key: "{id}",
                                        style: "position: absolute; left: {left}px; top: {top}px; width: {NODE_W}px; background: {SURFACE}; border: 1px solid {border}; border-radius: 10px; box-shadow: {shadow}; user-select: none;",

                                        // 輸入 port
                                        div {
                                            style: "position: absolute; top: 50%; left: -7px; width: 12px; height: 12px; border-radius: 50%; background: {BG}; border: 2px solid {ACCENT}; transform: translateY(-50%); cursor: crosshair; z-index: 2;",
                                            title: "輸入",
                                            onmouseup: move |_evt: MouseEvent| {
                                                let d = drag.read().clone();
                                                if let Some(Drag::Wire { from, .. }) = d {
                                                    let to = id_in.clone();
                                                    if from != to {
                                                        let dup = wires.read().iter().any(|w| w.from == from && w.to == to);
                                                        if !dup {
                                                            let wid = next_id(id_seq, "w");
                                                            wires.with_mut(|ws| ws.push(Ewire { id: wid, from, to }));
                                                        }
                                                    }
                                                }
                                            },
                                        }

                                        // 標題列（拖曳把手 + 預覽按鈕）
                                        div {
                                            style: "display: flex; align-items: center; gap: 6px; padding: 7px 10px; background: {SURFACE2}; border-bottom: 1px solid {BORDER}; border-radius: 9px 9px 0 0; font-size: 12px; font-weight: 700; color: {TEXT}; cursor: grab;",
                                            onmousedown: move |evt: MouseEvent| {
                                                evt.stop_propagation();
                                                let shift = evt.modifiers().shift();
                                                let mut sel = sel_nodes.read().clone();
                                                if !sel.contains(&id_head) {
                                                    if !shift {
                                                        sel.clear();
                                                        sel_wires.set(Vec::new());
                                                    }
                                                    sel.push(id_head.clone());
                                                }
                                                sel_nodes.set(sel.clone());
                                                let c = evt.client_coordinates();
                                                let starts: Vec<(String, f64, f64)> = nodes
                                                    .read()
                                                    .iter()
                                                    .filter(|n| sel.contains(&n.id))
                                                    .map(|n| (n.id.clone(), n.x, n.y))
                                                    .collect();
                                                drag.set(Some(Drag::Node { starts, mx: c.x, my: c.y }));
                                            },
                                            span {
                                                style: "flex: 1; display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;",
                                                "{n.title}"
                                            }
                                            button {
                                                style: "flex-shrink: 0; width: 20px; height: 20px; border: none; border-radius: 5px; background: rgba(137,180,250,.18); color: {ACCENT}; font-size: 10px; line-height: 1; cursor: pointer; display: grid; place-items: center; padding: 0;",
                                                title: "預覽播放",
                                                onclick: move |evt: MouseEvent| {
                                                    evt.stop_propagation();
                                                    let node = nodes.read().iter().find(|n| n.id == id_play).cloned();
                                                    if let Some(node) = node {
                                                        if node.src.is_empty() {
                                                            status.set("此節點沒有來源檔案，無法預覽".to_string());
                                                        } else {
                                                            let frag = if node.end > node.start {
                                                                format!("#t={:.3},{:.3}", node.start, node.end)
                                                            } else {
                                                                String::new()
                                                            };
                                                            let url = format!("{}{}", file_url(&node.src), frag);
                                                            let title = format!("{}（{}–{}）", node.title, fmt_time(node.start), fmt_time(node.end));
                                                            preview.set(Some(Preview { title, url, src: node.src.clone() }));
                                                        }
                                                    }
                                                },
                                                "▶"
                                            }
                                        }

                                        // 內容
                                        div {
                                            style: "padding: 8px 10px 9px;",
                                            div {
                                                style: "height: 44px; margin-bottom: 6px; border-radius: 6px; background: #11111B; color: {MUTED}; display: grid; place-items: center; font-size: 18px; overflow: hidden;",
                                                if thumb.is_empty() {
                                                    "▣"
                                                } else {
                                                    img {
                                                        src: "{thumb}",
                                                        alt: "",
                                                        draggable: false,
                                                        style: "width: 100%; height: 100%; object-fit: cover; border-radius: 6px; display: block;",
                                                    }
                                                }
                                            }
                                            div {
                                                style: "font-family: monospace; font-size: 11px; color: {ACCENT};",
                                                "{meta}"
                                            }
                                            div {
                                                style: "margin-top: 2px; font-size: 10.5px; color: {MUTED}; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;",
                                                "{src_name}"
                                            }
                                        }

                                        // 輸出 port
                                        div {
                                            style: "position: absolute; top: 50%; right: -7px; width: 12px; height: 12px; border-radius: 50%; background: {BG}; border: 2px solid {ACCENT}; transform: translateY(-50%); cursor: crosshair; z-index: 2;",
                                            title: "輸出：從這裡拉線",
                                            onmousedown: move |evt: MouseEvent| {
                                                evt.stop_propagation();
                                                refresh_origin(canvas_origin);
                                                sel_nodes.set(Vec::new());
                                                sel_wires.set(Vec::new());
                                                let c = evt.client_coordinates();
                                                let (ox, oy) = canvas_origin.read().clone();
                                                drag.set(Some(Drag::Wire { from: id_out.clone(), mx: c.x, my: c.y, ox, oy }));
                                            },
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }

            // ── 預覽彈窗 ──
            if let Some(p) = preview_snap.clone() {
                {
                    let src_for_player = p.src.clone();
                    rsx! {
                        div {
                            style: "position: absolute; inset: 0; z-index: 50; background: rgba(0,0,0,.72); display: grid; place-items: center; padding: 24px;",
                            onmousedown: move |evt: MouseEvent| {
                                // 點背景關閉（節點內元素會 stop_propagation）
                                evt.stop_propagation();
                                preview.set(None);
                            },
                            div {
                                style: "width: min(880px, 100%); max-height: 100%; background: {SURFACE}; border: 1px solid {BORDER}; border-radius: 12px; overflow: hidden; display: flex; flex-direction: column; box-shadow: 0 20px 60px rgba(0,0,0,.5);",
                                onmousedown: move |evt: MouseEvent| evt.stop_propagation(),
                                div {
                                    style: "display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 10px 14px; border-bottom: 1px solid {BORDER}; font-size: 13px; font-weight: 600; color: {TEXT};",
                                    span { style: "flex: 1; overflow: hidden; text-overflow: ellipsis; white-space: nowrap;", "{p.title}" }
                                    button {
                                        style: "border: 1px solid {BORDER}; background: {SURFACE2}; color: {TEXT}; font-size: 11px; cursor: pointer; padding: 4px 8px; border-radius: 6px;",
                                        onclick: move |_| { let _ = open::that(src_for_player.clone()); },
                                        "在系統播放器開啟"
                                    }
                                    button {
                                        style: "border: none; background: transparent; color: {MUTED}; font-size: 16px; cursor: pointer; padding: 2px 6px; border-radius: 6px;",
                                        title: "關閉",
                                        onclick: move |_| preview.set(None),
                                        "✕"
                                    }
                                }
                                // 嘗試以 webview 內 <video> 播放（file:// + #t 片段，best-effort）；
                                // 若 webview 阻擋本機檔案，可改用上方「在系統播放器開啟」。
                                video {
                                    controls: true,
                                    autoplay: true,
                                    src: "{p.url}",
                                    style: "width: 100%; max-height: 70vh; background: #000; display: block;",
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
