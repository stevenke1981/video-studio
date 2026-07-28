use core::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};

use cxx_qt::Threading;
use cxx_qt_lib::QString;
use serde::{Deserialize, Serialize};

use crate::backend::downloader::{DownloadOptions, DownloadProgress, Downloader, OutputFormat, Quality};
use crate::backend::media::{ExportSegment, MediaInfo, MediaProcessor, Segment};
use crate::backend::playlist::PlaylistParser;
use crate::backend::tools::{ToolManager, ToolStatus};

/// Global stop flag shared with the download worker (mirrors the Tauri design).
static STOP_FLAG: AtomicBool = AtomicBool::new(false);

/// One row of the playlist selection dialog, serialised to JSON for QML.
#[derive(Clone, Default, Serialize, Deserialize)]
pub struct PlaylistEntryUi {
    pub title: String,
    pub url: String,
    pub duration: f64,
    pub selected: bool,
}

/// Build a QString from anything string-like.
fn qstr(s: impl AsRef<str>) -> QString {
    QString::from(s.as_ref())
}

fn tool_flags(mgr: &ToolManager) -> (bool, bool, bool) {
    (
        mgr.yt_dlp_path().exists(),
        mgr.ffmpeg_path().exists(),
        mgr.deno_path().exists(),
    )
}

/* ════════════════════════════════════════════════════════════
   節點式影片剪輯器 — 資料模型與純函式輔助（鏡射 src/editor.js）
   圖譜狀態以 JSON QString 儲存於 qproperty，QML 端 JSON.parse。
   ════════════════════════════════════════════════════════════ */

/// 剪輯器節點：來源檔案中的一段時間範圍。
#[derive(Clone, Serialize, Deserialize)]
pub struct EditorNode {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub title: String,
    pub src: String,
    pub start: f64,
    pub end: f64,
    pub duration: f64,
    pub thumb: String,
    #[serde(default)]
    pub selected: bool,
}

/// 連接兩個節點的導線（from 的輸出 → to 的輸入）。
#[derive(Clone, Serialize, Deserialize)]
pub struct EditorWire {
    pub id: String,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub selected: bool,
}

/// 已匯入的來源影片。
#[derive(Clone, Serialize, Deserialize)]
pub struct EditorSource {
    pub id: String,
    pub path: String,
    pub name: String,
}

fn enodes_from(json: &str) -> Vec<EditorNode> {
    serde_json::from_str(json).unwrap_or_default()
}
fn ewires_from(json: &str) -> Vec<EditorWire> {
    serde_json::from_str(json).unwrap_or_default()
}
fn esources_from(json: &str) -> Vec<EditorSource> {
    serde_json::from_str(json).unwrap_or_default()
}
fn to_json<T: Serialize>(v: &T) -> String {
    serde_json::to_string(v).unwrap_or_else(|_| "[]".to_string())
}

fn base_name(p: &str) -> String {
    let s = p.replace('\\', "/");
    s.rsplit('/').next().filter(|x| !x.is_empty()).unwrap_or(p).to_string()
}

/// 序列化為 qproperty 用的 JSON，並順帶算出「所選節點」JSON（供修剪面板）。
fn nodes_json_with_selected(nodes: &[EditorNode]) -> (String, String) {
    let nj = to_json(&nodes);
    let sj = nodes
        .iter()
        .find(|n| n.selected)
        .map(|n| serde_json::to_string(n).unwrap_or_default())
        .unwrap_or_default();
    (nj, sj)
}

/// 拓撲排序（Kahn）決定匯出順序：無輸入導線的節點優先，同層以 x 再 y 排序。
fn compute_export_order(nodes: &[EditorNode], wires: &[EditorWire]) -> Vec<EditorNode> {
    use std::collections::{HashMap, HashSet};
    let mut in_deg: HashMap<String, i32> = HashMap::new();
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
    let by_pos = |a: &EditorNode, b: &EditorNode| {
        a.x.partial_cmp(&b.x)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.y.partial_cmp(&b.y).unwrap_or(std::cmp::Ordering::Equal))
            .then(a.id.cmp(&b.id))
    };
    let by_id_pos = |a: &String, b: &String| {
        let na = nodes.iter().find(|n| &n.id == a);
        let nb = nodes.iter().find(|n| &n.id == b);
        match (na, nb) {
            (Some(x), Some(y)) => by_pos(x, y),
            _ => a.cmp(b),
        }
    };
    let mut queue: Vec<String> = nodes
        .iter()
        .filter(|n| in_deg.get(&n.id) == Some(&0))
        .map(|n| n.id.clone())
        .collect();
    let mut order: Vec<String> = Vec::new();
    let mut visited: HashSet<String> = HashSet::new();
    while !queue.is_empty() {
        queue.sort_by(by_id_pos);
        let id = queue.remove(0);
        if visited.contains(&id) {
            continue;
        }
        visited.insert(id.clone());
        order.push(id.clone());
        if let Some(nbs) = adj.get(&id) {
            for nb in nbs {
                if let Some(d) = in_deg.get_mut(nb) {
                    *d -= 1;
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
        .filter_map(|id| nodes.iter().find(|n| &n.id == id).cloned())
        .collect()
}

/// 解析「每行一段」的時間範圍文字（如 0-30 或 1:00-2:30）。
fn parse_ranges_text(text: &str) -> Vec<(f64, f64)> {
    fn parse_time(v: &str) -> Option<f64> {
        let v = v.trim();
        if v.is_empty() {
            return None;
        }
        if v.chars().all(|c| c.is_ascii_digit() || c == '.') {
            return v.parse().ok();
        }
        let parts: Vec<&str> = v.split(':').collect();
        let nums: Option<Vec<f64>> = parts.iter().map(|p| p.trim().parse().ok()).collect();
        let nums = nums?;
        match nums.len() {
            3 => Some(nums[0] * 3600.0 + nums[1] * 60.0 + nums[2]),
            2 => Some(nums[0] * 60.0 + nums[1]),
            _ => None,
        }
    }
    let mut ranges = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        // 以 -、–、~ 任一分隔
        let found = line
            .char_indices()
            .find(|(_, c)| *c == '-' || *c == '–' || *c == '~')
            .map(|(i, c)| (i, c.len_utf8()));
        let Some((i, sep_len)) = found else { continue };
        let (a, rest) = line.split_at(i);
        let b = &rest[sep_len..]; // 去掉分隔字元（可能為多位元組）
        if let (Some(s), Some(e)) = (parse_time(a), parse_time(b)) {
            if e > s {
                ranges.push((s, e));
            }
        }
    }
    ranges
}

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;
    }

    impl cxx_qt::Threading for AppModel {}

    // `#[auto_cxx_name]` exposes snake_case Rust names as camelCase to QML
    // (e.g. status_text -> statusText, fetch_info -> fetchInfo).
    #[auto_cxx_name]
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(bool, yt_dlp_ready)]
        #[qproperty(bool, ffmpeg_ready)]
        #[qproperty(bool, deno_ready)]
        #[qproperty(bool, tools_updating)]
        #[qproperty(bool, is_downloading)]
        #[qproperty(f64, progress)]
        #[qproperty(QString, speed)]
        #[qproperty(QString, eta)]
        #[qproperty(QString, status_text)]
        #[qproperty(QString, log_text)]
        #[qproperty(QString, video_title)]
        #[qproperty(QString, thumbnail_path)]
        #[qproperty(bool, playlist_visible)]
        #[qproperty(QString, playlist_title)]
        #[qproperty(QString, playlist_entries_json)]
        #[qproperty(bool, tools_prompt_visible)]
        #[qproperty(QString, result_files_json)]
        #[qproperty(QString, media_info_json)]
        // ── 節點剪輯器狀態 ──
        #[qproperty(QString, nodes_json)]
        #[qproperty(QString, wires_json)]
        #[qproperty(QString, sources_json)]
        #[qproperty(QString, selected_node_json)]
        #[qproperty(QString, active_source_id)]
        #[qproperty(QString, editor_status)]
        #[qproperty(QString, thumbs_json)]
        #[qproperty(bool, editor_busy)]
        #[qproperty(i32, id_seq)]
        type AppModel = super::AppModelRust;

        #[qinvokable]
        fn update_tools(self: Pin<&mut Self>);

        #[qinvokable]
        fn dismiss_tools_prompt(self: Pin<&mut Self>);

        #[qinvokable]
        fn open_folder(self: Pin<&mut Self>, path: QString);

        #[qinvokable]
        fn fetch_info(self: Pin<&mut Self>, urls: QString);

        #[qinvokable]
        fn start_download(
            self: Pin<&mut Self>,
            urls: QString,
            quality: QString,
            format: QString,
            subtitles: bool,
            chapters: bool,
            clip_start: QString,
            clip_end: QString,
        );

        #[qinvokable]
        fn stop_download(self: Pin<&mut Self>);

        #[qinvokable]
        fn set_playlist_selected(self: Pin<&mut Self>, index: i32, selected: bool);

        #[qinvokable]
        fn playlist_select_all(self: Pin<&mut Self>);

        #[qinvokable]
        fn playlist_cancel(self: Pin<&mut Self>);

        #[qinvokable]
        fn playlist_confirm(
            self: Pin<&mut Self>,
            quality: QString,
            format: QString,
            subtitles: bool,
            chapters: bool,
        );

        // ── 節點剪輯器操作（snake_case → camelCase 於 QML）──
        #[qinvokable]
        fn import_files(self: Pin<&mut Self>, paths: QString);

        #[qinvokable]
        fn add_node(self: Pin<&mut Self>);

        #[qinvokable]
        fn delete_selected(self: Pin<&mut Self>);

        #[qinvokable]
        fn select_node(self: Pin<&mut Self>, id: QString, additive: bool);

        #[qinvokable]
        fn select_wire(self: Pin<&mut Self>, id: QString);

        #[qinvokable]
        fn select_none(self: Pin<&mut Self>);

        #[qinvokable]
        fn move_node(self: Pin<&mut Self>, id: QString, x: f64, y: f64);

        #[qinvokable]
        fn connect_nodes(self: Pin<&mut Self>, from: QString, to: QString);

        #[qinvokable]
        fn disconnect_wire(self: Pin<&mut Self>, id: QString);

        #[qinvokable]
        fn split_by_interval(self: Pin<&mut Self>, path: QString, interval: f64);

        #[qinvokable]
        fn split_by_chapters(self: Pin<&mut Self>, path: QString);

        #[qinvokable]
        fn split_by_scenes(self: Pin<&mut Self>, path: QString, threshold: f64);

        #[qinvokable]
        fn split_by_ranges(self: Pin<&mut Self>, path: QString, ranges: QString);

        #[qinvokable]
        fn extract_thumbnails(self: Pin<&mut Self>, path: QString, times_json: QString);

        #[qinvokable]
        fn export_concat(self: Pin<&mut Self>, format: QString);

        #[qinvokable]
        fn update_node_trim(self: Pin<&mut Self>, id: QString, title: QString, start: f64, end: f64);

        #[qinvokable]
        fn preview_node(self: Pin<&mut Self>, id: QString);

        #[qinvokable]
        fn set_active_source(self: Pin<&mut Self>, id: QString);

        #[qinvokable]
        fn reset_graph(self: Pin<&mut Self>);
    }
}

pub struct AppModelRust {
    yt_dlp_ready: bool,
    ffmpeg_ready: bool,
    deno_ready: bool,
    tools_updating: bool,
    is_downloading: bool,
    progress: f64,
    speed: QString,
    eta: QString,
    status_text: QString,
    log_text: QString,
    video_title: QString,
    thumbnail_path: QString,
    playlist_visible: bool,
    playlist_title: QString,
    playlist_entries_json: QString,
    tools_prompt_visible: bool,
    result_files_json: QString,
    media_info_json: QString,
    // ── 節點剪輯器狀態 ──
    nodes_json: QString,
    wires_json: QString,
    sources_json: QString,
    selected_node_json: QString,
    active_source_id: QString,
    editor_status: QString,
    thumbs_json: QString,
    editor_busy: bool,
    id_seq: i32,
}

impl Default for AppModelRust {
    fn default() -> Self {
        let mgr = ToolManager::new();
        let (yt, ff, deno) = tool_flags(&mgr);
        let ready = mgr.all_ready();
        Self {
            yt_dlp_ready: yt,
            ffmpeg_ready: ff,
            deno_ready: deno,
            tools_updating: false,
            is_downloading: false,
            progress: 0.0,
            speed: QString::default(),
            eta: QString::default(),
            status_text: qstr(if ready {
                "工具就緒，可以開始下載"
            } else {
                "部分工具缺失，請點擊「更新工具」"
            }),
            log_text: QString::default(),
            video_title: QString::default(),
            thumbnail_path: QString::default(),
            playlist_visible: false,
            playlist_title: QString::default(),
            playlist_entries_json: QString::default(),
            tools_prompt_visible: !ready,
            result_files_json: qstr("[]"),
            media_info_json: qstr("[]"),
            // ── 節點剪輯器：初始範例圖譜（鏡射 editor.js seed）──
            nodes_json: qstr(seed_nodes_json()),
            wires_json: qstr(seed_wires_json()),
            sources_json: qstr("[]"),
            selected_node_json: QString::default(),
            active_source_id: QString::default(),
            editor_status: qstr("就緒 — 匯入影片後即可剪輯"),
            thumbs_json: qstr("[]"),
            editor_busy: false,
            id_seq: 100,
        }
    }
}

/// 初始範例節點（無來源，僅示範），與 src/editor.js 的 seed 一致。
fn seed_nodes_json() -> String {
    let nodes = vec![
        EditorNode {
            id: "n1".into(), x: 40.0, y: 50.0, title: "範例片段 1".into(),
            src: String::new(), start: 0.0, end: 12.0, duration: 12.0,
            thumb: String::new(), selected: false,
        },
        EditorNode {
            id: "n2".into(), x: 330.0, y: 170.0, title: "範例片段 2".into(),
            src: String::new(), start: 30.0, end: 75.0, duration: 45.0,
            thumb: String::new(), selected: false,
        },
        EditorNode {
            id: "n3".into(), x: 640.0, y: 50.0, title: "範例片段 3".into(),
            src: String::new(), start: 0.0, end: 8.0, duration: 8.0,
            thumb: String::new(), selected: false,
        },
    ];
    to_json(&nodes)
}

fn seed_wires_json() -> String {
    let wires = vec![
        EditorWire { id: "w1".into(), from: "n1".into(), to: "n2".into(), selected: false },
        EditorWire { id: "w2".into(), from: "n2".into(), to: "n3".into(), selected: false },
    ];
    to_json(&wires)
}

/// 為一批片段產生縮圖（best-effort），回傳 (title,start,end,thumb)。
fn with_thumbs(media: &MediaProcessor, path: &str, segs: &[Segment]) -> Vec<(String, f64, f64, String)> {
    let times: Vec<f64> = segs.iter().map(|s| ((s.start + s.end) / 2.0).max(0.0)).collect();
    let thumbs = if segs.is_empty() {
        Vec::new()
    } else {
        media.extract_thumbnails(std::path::Path::new(path), &times)
    };
    segs.iter()
        .enumerate()
        .map(|(i, s)| {
            (
                s.title.clone(),
                s.start,
                s.end,
                thumbs.get(i).cloned().unwrap_or_default(),
            )
        })
        .collect()
}

/// 把分割結果併入現有節點（配置位置、給 id），回傳 (nodes_json, id_seq, selected_json)。
fn merge_segment_nodes(
    nodes_json: String,
    mut seq: i32,
    segs: Vec<(String, f64, f64, String)>,
    src: String,
) -> (String, i32, String) {
    let mut nodes = enodes_from(&nodes_json);
    let base = nodes.len();
    for (i, (title, s, e, thumb)) in segs.into_iter().enumerate() {
        let idx = base + i;
        nodes.push(EditorNode {
            id: format!("n{}", seq),
            x: 40.0 + (idx % 4) as f64 * 230.0,
            y: 40.0 + (idx / 4) as f64 * 175.0,
            title,
            src: src.clone(),
            start: s,
            end: e,
            duration: (e - s).max(0.0),
            thumb,
            selected: false,
        });
        seq += 1;
    }
    let (nj, sj) = nodes_json_with_selected(&nodes);
    (nj, seq, sj)
}

/// 匯入來源：去重、新增 source 與對應節點。
/// 回傳 (nodes_json, sources_json, active_source_id, id_seq, selected_json)。
fn merge_imported(
    nodes_json: String,
    sources_json: String,
    active_id: String,
    mut seq: i32,
    imported: Vec<(String, String, f64)>,
) -> (String, String, String, i32, String) {
    let mut nodes = enodes_from(&nodes_json);
    let mut sources = esources_from(&sources_json);
    let mut active = active_id;
    for (path, name, dur) in imported {
        if sources.iter().any(|s| s.path == path) {
            continue;
        }
        let sid = format!("s{}", seq);
        seq += 1;
        sources.push(EditorSource {
            id: sid.clone(),
            path: path.clone(),
            name: name.clone(),
        });
        if active.is_empty() {
            active = sid;
        }
        let idx = nodes.len();
        nodes.push(EditorNode {
            id: format!("n{}", seq),
            x: 40.0 + (idx % 5) as f64 * 230.0,
            y: 40.0 + (idx / 5) as f64 * 175.0,
            title: name,
            src: path,
            start: 0.0,
            end: dur,
            duration: dur.max(0.0),
            thumb: String::new(),
            selected: false,
        });
        seq += 1;
    }
    let (nj, sj) = nodes_json_with_selected(&nodes);
    (nj, to_json(&sources), active, seq, sj)
}

impl qobject::AppModel {
    pub fn update_tools(mut self: Pin<&mut Self>) {
        self.as_mut().set_tools_prompt_visible(false);
        self.as_mut().set_tools_updating(true);
        self.as_mut().set_status_text(qstr("正在更新工具..."));
        let qt_thread = self.qt_thread();

        std::thread::spawn(move || {
            let mgr = ToolManager::new();
            let status = mgr.check_status();
            let mut log_buf = String::new();

            for entry in &status {
                if let ToolStatus::Missing(_) = entry.status {
                    log_buf.push_str(&format!("⬇ 下載 {}...\n", entry.name));
                    let tool_name = entry.name.clone();
                    let mgr2 = mgr.clone();
                    match mgr2.download_tool(&tool_name, |_p| {}) {
                        Ok(()) => log_buf.push_str(&format!("  ✓ {} 完成\n", entry.name)),
                        Err(e) => log_buf.push_str(&format!("  ✗ {} 失敗: {}\n", entry.name, e)),
                    }
                }
            }

            let ready = mgr.all_ready();
            let (yt, ff, deno) = tool_flags(&mgr);
            let _ = qt_thread.queue(move |mut q| {
                q.as_mut().set_log_text(qstr(&log_buf));
                q.as_mut().set_tools_updating(false);
                q.as_mut().set_yt_dlp_ready(yt);
                q.as_mut().set_ffmpeg_ready(ff);
                q.as_mut().set_deno_ready(deno);
                q.as_mut().set_status_text(qstr(if ready {
                    "工具更新完成 ✓"
                } else {
                    "部分工具更新失敗"
                }));
            });
        });
    }

    pub fn dismiss_tools_prompt(mut self: Pin<&mut Self>) {
        self.as_mut().set_tools_prompt_visible(false);
    }

    pub fn open_folder(self: Pin<&mut Self>, path: QString) {
        let p = std::path::PathBuf::from(path.to_string());
        if let Some(parent) = p.parent() {
            let _ = open::that(parent);
        }
    }

    pub fn fetch_info(mut self: Pin<&mut Self>, urls: QString) {
        let url_text = urls.to_string();
        let first_url = url_text.lines().next().unwrap_or("").trim().to_string();

        if first_url.is_empty() {
            self.as_mut().set_status_text(qstr("請輸入影片網址"));
            return;
        }

        if PlaylistParser::is_playlist_url(&first_url) {
            self.as_mut().set_status_text(qstr("正在解析播放清單..."));
            let qt_thread = self.qt_thread();
            std::thread::spawn(move || {
                let mgr = ToolManager::new();
                let parser = PlaylistParser::new(mgr);
                let result = parser.parse(&first_url);
                let _ = qt_thread.queue(move |mut q| match result {
                    Ok(info) => {
                        let entries: Vec<PlaylistEntryUi> = info
                            .entries
                            .iter()
                            .map(|e| PlaylistEntryUi {
                                title: e.title.clone(),
                                url: e.url.clone(),
                                duration: e.duration.unwrap_or(0.0),
                                selected: true,
                            })
                            .collect();
                        let json =
                            serde_json::to_string(&entries).unwrap_or_else(|_| "[]".to_string());
                        q.as_mut().set_playlist_title(qstr(&info.title));
                        q.as_mut().set_playlist_entries_json(qstr(&json));
                        q.as_mut().set_playlist_visible(true);
                        q.as_mut().set_status_text(qstr("播放清單已載入"));
                    }
                    Err(e) => {
                        q.as_mut()
                            .set_status_text(qstr(format!("解析播放清單失敗: {}", e)));
                    }
                });
            });
            return;
        }

        self.as_mut().set_status_text(qstr("正在取得影片資訊..."));
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let mgr = ToolManager::new();
            let downloader = Downloader::new(mgr.clone());
            let result = (|| -> Result<(String, Option<String>), String> {
                let info = downloader.fetch_metadata(&first_url)?;
                let thumb = if let Some(ref thumb_url) = info.thumbnail {
                    let dest = mgr.tools_dir().join("thumbnail.jpg");
                    match downloader.download_thumbnail(thumb_url, &dest) {
                        Ok(()) => {
                            let path = dest.display().to_string().replace('\\', "/");
                            Some(format!("file:///{}", path))
                        }
                        Err(_) => None,
                    }
                } else {
                    None
                };
                Ok((info.title, thumb))
            })();

            let _ = qt_thread.queue(move |mut q| match result {
                Ok((title, thumb)) => {
                    q.as_mut().set_video_title(qstr(&title));
                    if let Some(path) = thumb {
                        q.as_mut().set_thumbnail_path(qstr(&path));
                    }
                    q.as_mut().set_status_text(qstr("影片資訊已取得"));
                }
                Err(e) => {
                    q.as_mut().set_status_text(qstr(format!("取得資訊失敗: {}", e)));
                }
            });
        });
    }

    pub fn start_download(
        mut self: Pin<&mut Self>,
        urls: QString,
        quality: QString,
        format: QString,
        subtitles: bool,
        chapters: bool,
        clip_start: QString,
        clip_end: QString,
    ) {
        let url_list: Vec<String> = urls
            .to_string()
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();

        if url_list.is_empty() {
            self.as_mut().set_status_text(qstr("請輸入影片網址"));
            return;
        }

        let q = Quality::from_str(&quality.to_string());
        let fmt = OutputFormat::from_str(&format.to_string());
        let cs = {
            let s = clip_start.to_string();
            if s.is_empty() { None } else { Some(s) }
        };
        let ce = {
            let s = clip_end.to_string();
            if s.is_empty() { None } else { Some(s) }
        };

        self.spawn_download(url_list, q, fmt, subtitles, chapters, cs, ce, "下載中");
    }

    pub fn stop_download(mut self: Pin<&mut Self>) {
        STOP_FLAG.store(true, Ordering::SeqCst);
        self.as_mut().set_status_text(qstr("正在停止..."));
    }

    pub fn set_playlist_selected(mut self: Pin<&mut Self>, index: i32, selected: bool) {
        let json = self.playlist_entries_json().to_string();
        let mut entries: Vec<PlaylistEntryUi> = serde_json::from_str(&json).unwrap_or_default();
        if let Some(entry) = entries.get_mut(index as usize) {
            entry.selected = selected;
        }
        let new_json = serde_json::to_string(&entries).unwrap_or_else(|_| "[]".to_string());
        self.as_mut().set_playlist_entries_json(qstr(&new_json));
    }

    pub fn playlist_select_all(mut self: Pin<&mut Self>) {
        let json = self.playlist_entries_json().to_string();
        let mut entries: Vec<PlaylistEntryUi> = serde_json::from_str(&json).unwrap_or_default();
        for entry in entries.iter_mut() {
            entry.selected = true;
        }
        let new_json = serde_json::to_string(&entries).unwrap_or_else(|_| "[]".to_string());
        self.as_mut().set_playlist_entries_json(qstr(&new_json));
    }

    pub fn playlist_cancel(mut self: Pin<&mut Self>) {
        self.as_mut().set_playlist_visible(false);
    }

    pub fn playlist_confirm(
        mut self: Pin<&mut Self>,
        quality: QString,
        format: QString,
        subtitles: bool,
        chapters: bool,
    ) {
        let json = self.playlist_entries_json().to_string();
        let entries: Vec<PlaylistEntryUi> = serde_json::from_str(&json).unwrap_or_default();
        let urls: Vec<String> = entries
            .iter()
            .filter(|e| e.selected)
            .map(|e| e.url.clone())
            .collect();

        self.as_mut().set_playlist_visible(false);

        if urls.is_empty() {
            return;
        }

        let q = Quality::from_str(&quality.to_string());
        let fmt = OutputFormat::from_str(&format.to_string());
        self.spawn_download(urls, q, fmt, subtitles, chapters, None, None, "播放清單下載中");
    }

    fn spawn_download(
        mut self: Pin<&mut Self>,
        url_list: Vec<String>,
        quality: Quality,
        format: OutputFormat,
        subtitles: bool,
        split_chapters: bool,
        clip_start: Option<String>,
        clip_end: Option<String>,
        prefix: &str,
    ) {
        STOP_FLAG.store(false, Ordering::SeqCst);
        self.as_mut().set_is_downloading(true);
        self.as_mut().set_progress(0.0);
        self.as_mut().set_speed(QString::default());
        self.as_mut().set_eta(QString::default());
        self.as_mut().set_log_text(QString::default());
        self.as_mut()
            .set_status_text(qstr(format!("{}...", prefix)));

        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            run_download_job(
                qt_thread,
                url_list,
                quality,
                format,
                subtitles,
                split_chapters,
                clip_start,
                clip_end,
            );
        });
    }

    /* ══════════════ 節點式影片剪輯器 ══════════════ */

    /// 背景執行分割（compute 回傳片段），完成後於 GUI 執行緒併入節點並產生縮圖。
    fn spawn_split<F>(mut self: Pin<&mut Self>, path: String, compute: F)
    where
        F: FnOnce(&MediaProcessor) -> Result<Vec<Segment>, String> + Send + 'static,
    {
        if path.is_empty() {
            self.as_mut()
                .set_editor_status(qstr("請先匯入並選取一個來源影片"));
            return;
        }
        self.as_mut().set_editor_busy(true);
        self.as_mut().set_editor_status(qstr("分割中…"));
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let media = MediaProcessor::new(ToolManager::new());
            let res = compute(&media).map(|segs| with_thumbs(&media, &path, &segs));
            let path2 = path.clone();
            let _ = qt_thread.queue(move |mut q| {
                q.as_mut().set_editor_busy(false);
                match res {
                    Ok(segs) if !segs.is_empty() => {
                        let (nj, seq, sj) = merge_segment_nodes(
                            q.nodes_json().to_string(),
                            *q.id_seq(),
                            segs,
                            path2,
                        );
                        q.as_mut().set_id_seq(seq);
                        q.as_mut().set_nodes_json(qstr(nj));
                        q.as_mut().set_selected_node_json(qstr(sj));
                        q.as_mut().set_editor_status(qstr("分割完成"));
                    }
                    Ok(_) => q
                        .as_mut()
                        .set_editor_status(qstr("沒有產生任何片段（可能無章節或場景偵測無結果）")),
                    Err(e) => q
                        .as_mut()
                        .set_editor_status(qstr(format!("分割失敗: {}", e))),
                }
            });
        });
    }

    pub fn import_files(mut self: Pin<&mut Self>, paths: QString) {
        let list: Vec<String> = paths
            .to_string()
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        if list.is_empty() {
            self.as_mut().set_editor_status(qstr("請輸入影片路徑"));
            return;
        }
        self.as_mut().set_editor_busy(true);
        self.as_mut().set_editor_status(qstr("匯入中…"));
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let media = MediaProcessor::new(ToolManager::new());
            let imported: Vec<(String, String, f64)> = list
                .iter()
                .map(|p| {
                    let dur = media.duration(std::path::Path::new(p)).unwrap_or(0.0);
                    (p.clone(), base_name(p), dur)
                })
                .collect();
            let _ = qt_thread.queue(move |mut q| {
                q.as_mut().set_editor_busy(false);
                let (nj, srcj, active, seq, selj) = merge_imported(
                    q.nodes_json().to_string(),
                    q.sources_json().to_string(),
                    q.active_source_id().to_string(),
                    *q.id_seq(),
                    imported,
                );
                q.as_mut().set_nodes_json(qstr(nj));
                q.as_mut().set_sources_json(qstr(srcj));
                q.as_mut().set_active_source_id(qstr(active));
                q.as_mut().set_id_seq(seq);
                q.as_mut().set_selected_node_json(qstr(selj));
                q.as_mut().set_editor_status(qstr("匯入完成"));
            });
        });
    }

    pub fn add_node(mut self: Pin<&mut Self>) {
        let mut nodes = enodes_from(&self.nodes_json().to_string());
        let mut wires = ewires_from(&self.wires_json().to_string());
        let mut seq = *self.id_seq();
        for n in &mut nodes {
            n.selected = false;
        }
        for w in &mut wires {
            w.selected = false;
        }
        let id = format!("n{}", seq);
        seq += 1;
        let rx = 80.0 + ((seq as f64 * 37.0) % 260.0);
        let ry = 60.0 + ((seq as f64 * 53.0) % 200.0);
        nodes.push(EditorNode {
            id,
            x: rx,
            y: ry,
            title: format!("新片段 {}", seq),
            src: String::new(),
            start: 0.0,
            end: 10.0,
            duration: 10.0,
            thumb: String::new(),
            selected: true,
        });
        self.as_mut().set_id_seq(seq);
        let (nj, sj) = nodes_json_with_selected(&nodes);
        self.as_mut().set_nodes_json(qstr(nj));
        self.as_mut().set_wires_json(qstr(to_json(&wires)));
        self.as_mut().set_selected_node_json(qstr(sj));
    }

    pub fn delete_selected(mut self: Pin<&mut Self>) {
        let nodes = enodes_from(&self.nodes_json().to_string());
        let wires = ewires_from(&self.wires_json().to_string());
        let sel_ids: std::collections::HashSet<String> = nodes
            .iter()
            .filter(|n| n.selected)
            .map(|n| n.id.clone())
            .collect();
        let nodes: Vec<EditorNode> = nodes.into_iter().filter(|n| !n.selected).collect();
        let wires: Vec<EditorWire> = wires
            .into_iter()
            .filter(|w| !w.selected && !sel_ids.contains(&w.from) && !sel_ids.contains(&w.to))
            .collect();
        let (nj, sj) = nodes_json_with_selected(&nodes);
        self.as_mut().set_nodes_json(qstr(nj));
        self.as_mut().set_wires_json(qstr(to_json(&wires)));
        self.as_mut().set_selected_node_json(qstr(sj));
    }

    pub fn select_node(mut self: Pin<&mut Self>, id: QString, additive: bool) {
        let id = id.to_string();
        let mut nodes = enodes_from(&self.nodes_json().to_string());
        let mut wires = ewires_from(&self.wires_json().to_string());
        if !additive {
            for n in &mut nodes {
                n.selected = false;
            }
            for w in &mut wires {
                w.selected = false;
            }
        }
        if let Some(n) = nodes.iter_mut().find(|n| n.id == id) {
            n.selected = if additive { !n.selected } else { true };
        }
        let (nj, sj) = nodes_json_with_selected(&nodes);
        self.as_mut().set_nodes_json(qstr(nj));
        self.as_mut().set_wires_json(qstr(to_json(&wires)));
        self.as_mut().set_selected_node_json(qstr(sj));
    }

    pub fn select_wire(mut self: Pin<&mut Self>, id: QString) {
        let id = id.to_string();
        let mut nodes = enodes_from(&self.nodes_json().to_string());
        let mut wires = ewires_from(&self.wires_json().to_string());
        for n in &mut nodes {
            n.selected = false;
        }
        for w in &mut wires {
            w.selected = w.id == id;
        }
        let (nj, sj) = nodes_json_with_selected(&nodes);
        self.as_mut().set_nodes_json(qstr(nj));
        self.as_mut().set_wires_json(qstr(to_json(&wires)));
        self.as_mut().set_selected_node_json(qstr(sj));
    }

    pub fn select_none(mut self: Pin<&mut Self>) {
        let mut nodes = enodes_from(&self.nodes_json().to_string());
        let mut wires = ewires_from(&self.wires_json().to_string());
        for n in &mut nodes {
            n.selected = false;
        }
        for w in &mut wires {
            w.selected = false;
        }
        let (nj, sj) = nodes_json_with_selected(&nodes);
        self.as_mut().set_nodes_json(qstr(nj));
        self.as_mut().set_wires_json(qstr(to_json(&wires)));
        self.as_mut().set_selected_node_json(qstr(sj));
    }

    pub fn move_node(mut self: Pin<&mut Self>, id: QString, x: f64, y: f64) {
        let id = id.to_string();
        let mut nodes = enodes_from(&self.nodes_json().to_string());
        if let Some(n) = nodes.iter_mut().find(|n| n.id == id) {
            n.x = x.round();
            n.y = y.round();
        }
        let (nj, sj) = nodes_json_with_selected(&nodes);
        self.as_mut().set_nodes_json(qstr(nj));
        self.as_mut().set_selected_node_json(qstr(sj));
    }

    pub fn connect_nodes(mut self: Pin<&mut Self>, from: QString, to: QString) {
        let from = from.to_string();
        let to = to.to_string();
        if from.is_empty() || to.is_empty() || from == to {
            return;
        }
        let mut wires = ewires_from(&self.wires_json().to_string());
        if wires.iter().any(|w| w.from == from && w.to == to) {
            return;
        }
        let mut seq = *self.id_seq();
        wires.push(EditorWire {
            id: format!("w{}", seq),
            from,
            to,
            selected: false,
        });
        seq += 1;
        self.as_mut().set_id_seq(seq);
        self.as_mut().set_wires_json(qstr(to_json(&wires)));
    }

    pub fn disconnect_wire(mut self: Pin<&mut Self>, id: QString) {
        let id = id.to_string();
        let wires = ewires_from(&self.wires_json().to_string());
        let wires: Vec<EditorWire> = wires.into_iter().filter(|w| w.id != id).collect();
        self.as_mut().set_wires_json(qstr(to_json(&wires)));
    }

    pub fn split_by_interval(self: Pin<&mut Self>, path: QString, interval: f64) {
        let p = path.to_string();
        self.spawn_split(p.clone(), move |media| {
            let dur = media.duration(std::path::Path::new(&p))?;
            Ok(MediaProcessor::segments_from_interval(dur, interval))
        });
    }

    pub fn split_by_chapters(self: Pin<&mut Self>, path: QString) {
        let p = path.to_string();
        self.spawn_split(p.clone(), move |media| {
            let chs = media.chapters_from_file(std::path::Path::new(&p))?;
            Ok(MediaProcessor::segments_from_chapters(&chs))
        });
    }

    pub fn split_by_scenes(self: Pin<&mut Self>, path: QString, threshold: f64) {
        let p = path.to_string();
        self.spawn_split(p.clone(), move |media| {
            let pp = std::path::Path::new(&p);
            let dur = media.duration(pp)?;
            let times = media.detect_scenes(pp, threshold as f32)?;
            Ok(MediaProcessor::segments_from_scene_times(&times, dur))
        });
    }

    pub fn split_by_ranges(mut self: Pin<&mut Self>, path: QString, ranges: QString) {
        let p = path.to_string();
        let parsed = parse_ranges_text(&ranges.to_string());
        if parsed.is_empty() {
            self.as_mut()
                .set_editor_status(qstr("沒有有效的時間範圍（格式如 0-30 或 1:00-2:30）"));
            return;
        }
        self.spawn_split(p.clone(), move |_media| {
            Ok(MediaProcessor::segments_from_ranges(&parsed))
        });
    }

    pub fn extract_thumbnails(mut self: Pin<&mut Self>, path: QString, times_json: QString) {
        let path = path.to_string();
        let times: Vec<f64> = serde_json::from_str(&times_json.to_string()).unwrap_or_default();
        self.as_mut().set_editor_busy(true);
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let media = MediaProcessor::new(ToolManager::new());
            let thumbs = media.extract_thumbnails(std::path::Path::new(&path), &times);
            let json = to_json(&thumbs);
            let _ = qt_thread.queue(move |mut q| {
                q.as_mut().set_editor_busy(false);
                q.as_mut().set_thumbs_json(qstr(json));
            });
        });
    }

    pub fn export_concat(mut self: Pin<&mut Self>, format: QString) {
        let nodes = enodes_from(&self.nodes_json().to_string());
        let wires = ewires_from(&self.wires_json().to_string());
        if nodes.is_empty() {
            self.as_mut().set_editor_status(qstr("沒有節點可匯出"));
            return;
        }
        let ordered = compute_export_order(&nodes, &wires);
        let missing = ordered.iter().filter(|n| n.src.is_empty()).count();
        if missing > 0 {
            self.as_mut()
                .set_editor_status(qstr(format!("有 {} 個節點沒有來源檔案，無法匯出", missing)));
            return;
        }
        let segments: Vec<ExportSegment> = ordered
            .iter()
            .map(|n| ExportSegment {
                src: n.src.clone(),
                start: n.start,
                end: n.end,
            })
            .collect();
        let fmt = format.to_string();
        self.as_mut().set_editor_busy(true);
        self.as_mut().set_editor_status(qstr("匯出中…"));
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let mgr = ToolManager::new();
            let media = MediaProcessor::new(mgr.clone());
            let outdir = mgr.output_dir();
            let (ext, audio_only) = match fmt.as_str() {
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
            let output = outdir.join(format!("export_{}.{}", stamp, ext));
            let res = media.export_concat(&segments, &output, audio_only, |_| {});
            let _ = qt_thread.queue(move |mut q| {
                q.as_mut().set_editor_busy(false);
                match res {
                    Ok(p) => {
                        if let Some(parent) = p.parent() {
                            let _ = open::that(parent);
                        }
                        q.as_mut()
                            .set_editor_status(qstr(format!("✓ 匯出完成：{}", p.display())));
                    }
                    Err(e) => q
                        .as_mut()
                        .set_editor_status(qstr(format!("匯出失敗: {}", e))),
                }
            });
        });
    }

    pub fn update_node_trim(
        mut self: Pin<&mut Self>,
        id: QString,
        title: QString,
        start: f64,
        end: f64,
    ) {
        let id = id.to_string();
        let mut nodes = enodes_from(&self.nodes_json().to_string());
        let mut src = String::new();
        let mut mid = 0.0_f64;
        if let Some(n) = nodes.iter_mut().find(|n| n.id == id) {
            n.title = title.to_string();
            n.start = start.max(0.0);
            n.end = end.max(n.start);
            n.duration = (n.end - n.start).max(0.0);
            src = n.src.clone();
            mid = ((n.start + n.end) / 2.0).max(0.0);
        }
        let (nj, sj) = nodes_json_with_selected(&nodes);
        self.as_mut().set_nodes_json(qstr(nj));
        self.as_mut().set_selected_node_json(qstr(sj));
        if src.is_empty() {
            return;
        }
        // 更新縮圖（best-effort，背景執行）
        let id2 = id.clone();
        let qt_thread = self.qt_thread();
        std::thread::spawn(move || {
            let media = MediaProcessor::new(ToolManager::new());
            let thumbs = media.extract_thumbnails(std::path::Path::new(&src), &[mid]);
            let thumb = thumbs.into_iter().next().unwrap_or_default();
            let _ = qt_thread.queue(move |mut q| {
                let mut ns = enodes_from(&q.nodes_json().to_string());
                if let Some(n) = ns.iter_mut().find(|n| n.id == id2) {
                    n.thumb = thumb;
                }
                let (nj, sj) = nodes_json_with_selected(&ns);
                q.as_mut().set_nodes_json(qstr(nj));
                q.as_mut().set_selected_node_json(qstr(sj));
            });
        });
    }

    pub fn preview_node(mut self: Pin<&mut Self>, id: QString) {
        let id = id.to_string();
        let nodes = enodes_from(&self.nodes_json().to_string());
        match nodes.iter().find(|n| n.id == id) {
            Some(n) if !n.src.is_empty() => {
                let title = n.title.clone();
                let p = std::path::PathBuf::from(&n.src);
                if let Some(parent) = p.parent() {
                    let _ = open::that(parent);
                }
                self.as_mut().set_editor_status(qstr(format!(
                    "已開啟「{}」所在資料夾（此 Qt 未含 QtMultimedia，無法內嵌播放）",
                    title
                )));
            }
            _ => self
                .as_mut()
                .set_editor_status(qstr("此節點沒有來源檔案，無法預覽")),
        }
    }

    pub fn set_active_source(mut self: Pin<&mut Self>, id: QString) {
        self.as_mut().set_active_source_id(id);
    }

    pub fn reset_graph(mut self: Pin<&mut Self>) {
        self.as_mut().set_nodes_json(qstr(seed_nodes_json()));
        self.as_mut().set_wires_json(qstr(seed_wires_json()));
        self.as_mut().set_sources_json(qstr("[]"));
        self.as_mut().set_active_source_id(QString::default());
        self.as_mut().set_selected_node_json(QString::default());
        self.as_mut().set_id_seq(100);
        self.as_mut().set_editor_status(qstr("已重置圖譜"));
    }
}

/// Runs the blocking download (and optional chapter split) on a worker thread,
/// marshalling all progress/log/result updates back to the Qt GUI thread.
#[allow(clippy::too_many_arguments)]
fn run_download_job(
    qt_thread: cxx_qt::CxxQtThread<qobject::AppModel>,
    url_list: Vec<String>,
    quality: Quality,
    format: OutputFormat,
    subtitles: bool,
    split_chapters: bool,
    clip_start: Option<String>,
    clip_end: Option<String>,
) {
    let mgr = ToolManager::new();
    let output_dir = mgr.output_dir();
    let downloader = Downloader::new(mgr.clone());

    let opts = DownloadOptions {
        urls: url_list.clone(),
        quality,
        format: format.clone(),
        download_subtitles: subtitles,
        split_chapters,
        clip_start,
        clip_end,
        output_dir: output_dir.clone(),
    };

    let qt_prog = qt_thread.clone();
    let qt_log = qt_thread.clone();

    let result = downloader.run_download(
        &opts,
        &STOP_FLAG,
        move |p: DownloadProgress| {
            let _ = qt_prog.queue(move |mut q| {
                q.as_mut().set_progress(p.percent);
                q.as_mut().set_speed(qstr(&p.speed));
                q.as_mut().set_eta(qstr(&p.eta));
            });
        },
        move |msg: &str| {
            let line = format!("{}\n", msg);
            let _ = qt_log.queue(move |mut q| {
                let cur = q.log_text().to_string();
                q.as_mut().set_log_text(qstr(cur + &line));
            });
        },
    );

    let final_result = match result {
        Ok(files) => {
            if split_chapters {
                let media = MediaProcessor::new(mgr.clone());
                let mut final_files = Vec::new();
                let first_url = url_list.first().cloned().unwrap_or_default();

                for file in &files {
                    if let Ok(info) = downloader.fetch_metadata(&first_url) {
                        let chs = info.chapters.unwrap_or_else(|| {
                            info.description
                                .as_deref()
                                .map(Downloader::parse_chapters_from_description)
                                .unwrap_or_default()
                        });

                        if !chs.is_empty() {
                            let qt_ch = qt_thread.clone();
                            match media.split_chapters(
                                file,
                                &chs,
                                &output_dir,
                                &format,
                                move |m| {
                                    let line = format!("{}\n", m);
                                    let _ = qt_ch.queue(move |mut q| {
                                        let cur = q.log_text().to_string();
                                        q.as_mut().set_log_text(qstr(cur + &line));
                                    });
                                },
                            ) {
                                Ok(split_files) => final_files.extend(split_files),
                                Err(e) => {
                                    let line = format!("⚠ 章節分割失敗: {}\n", e);
                                    let _ = qt_thread.queue(move |mut q| {
                                        let cur = q.log_text().to_string();
                                        q.as_mut().set_log_text(qstr(cur + &line));
                                    });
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

    // Probe each output file (blocking ffprobe) and auto-open the parent dir
    // of the first file — all on the worker thread before marshalling to GUI.
    let mut result_files_json = String::from("[]");
    let mut media_info_json = String::from("[]");
    if let Ok(ref files) = final_result {
        if let Some(first) = files.first() {
            if let Some(parent) = first.parent() {
                let _ = open::that(parent);
            }
        }
        let media = MediaProcessor::new(ToolManager::new());
        let mut infos: Vec<MediaInfo> = Vec::new();
        for file in files {
            if let Ok(info) = media.probe_info(file) {
                infos.push(info);
            }
        }
        result_files_json = serde_json::to_string(files).unwrap_or_else(|_| "[]".to_string());
        media_info_json = serde_json::to_string(&infos).unwrap_or_else(|_| "[]".to_string());
    }

    let _ = qt_thread.queue(move |mut q| {
        match final_result {
            Ok(files) => {
                q.as_mut().set_progress(100.0);
                q.as_mut().set_result_files_json(qstr(&result_files_json));
                q.as_mut().set_media_info_json(qstr(&media_info_json));
                q.as_mut()
                    .set_status_text(qstr(format!("✓ 下載完成（{} 個檔案）", files.len())));
            }
            Err(e) => {
                q.as_mut()
                    .set_status_text(qstr(format!("✗ 下載失敗: {}", e)));
            }
        }
        q.as_mut().set_is_downloading(false);
    });
}
