/* ════════════════════════════════════════════════════════════
   Video Studio 全能影音下載器 — frontend logic (Tauri 2)
   ════════════════════════════════════════════════════════════ */

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { initEditor, importFiles } from "./editor.js";
import { initTts } from "./tts.js";
import { initVoice } from "./voice.js";
import { initSubtitles } from "./subtitles.js";

const PAGE_SIZE = 50;
const MAX_LOG_LINES = 800;
const CLIP_RE = /^(\d{1,3}:)?\d{1,2}:\d{2}$/; // hh:mm:ss or mm:ss

/* ---------- elements ---------- */
const $ = (id) => document.getElementById(id);

const els = {};
function collectElements() {
  for (const id of [
    "urlInput", "qualitySelect", "formatSelect", "subtitlesCheck", "chaptersCheck",
    "clipStart", "clipEnd", "btnFetchInfo", "btnDownload",
    "videoTitle", "metaSpeed", "metaEta", "metaSize",
    "progressCard", "progressTrack", "progressFill", "progressPercent", "statusText",
    "logArea", "btnOpenFolder", "thumbImg", "thumbPlaceholder", "thumbBadges",
    "toolsList", "toolsSummary", "btnUpdateTools",
    "playlistModal", "playlistTitle", "playlistMeta", "playlistItems", "pageInfo",
    "btnPrevPage", "btnNextPage", "btnSelectPage", "btnDeselectPage",
    "btnSelectAll", "btnDeselectAll", "selectedCount",
    "btnConfirmPlaylist", "btnCancelPlaylist", "btnClosePlaylist",
    "toolsModal", "toolsModalSub", "toolsModalList", "btnToolsInstall", "btnToolsLater",
    "resultPanel", "resultBody",
  ]) {
    els[id] = $(id);
  }
}

/* ---------- state ---------- */
const state = {
  downloading: false,
  playlist: null,          // { title: string, entries: [{title,url,duration}] }
  page: 0,
  selected: new Set(),     // selected playlist entry urls
};

/* ---------- helpers ---------- */
function errMsg(e) {
  if (e instanceof Error) return e.message;
  if (typeof e === "string") return e;
  if (e && typeof e === "object") {
    if (e.message) return String(e.message);
    try { return JSON.stringify(e); } catch { return String(e); }
  }
  return String(e);
}

const clamp = (n, lo, hi) => Math.min(hi, Math.max(lo, n));

function setStatus(text, kind = "idle") {
  els.statusText.textContent = text;
  els.statusText.dataset.state = kind;
}

function getUrls() {
  const seen = new Set();
  const urls = [];
  for (const raw of els.urlInput.value.split(/\r?\n/)) {
    const url = raw.trim();
    if (!url || url.startsWith("#")) continue;
    if (seen.has(url)) continue;
    seen.add(url);
    urls.push(url);
  }
  return urls;
}

function isPlaylistUrl(url) {
  return /youtube\.com/i.test(url) && /[?&]list=/i.test(url);
}

/** Empty → null; valid hh:mm:ss / mm:ss → value; otherwise throws. */
function readClip(input) {
  const v = input.value.trim();
  if (!v) return null;
  if (!CLIP_RE.test(v)) throw new Error("bad clip");
  return v;
}

/** Accepts seconds (number) or a preformatted string. */
function formatDuration(d) {
  if (d == null || d === "") return "";
  if (typeof d === "number" && Number.isFinite(d)) {
    const s = Math.round(d);
    const h = Math.floor(s / 3600);
    const m = Math.floor((s % 3600) / 60);
    const sec = String(s % 60).padStart(2, "0");
    return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${sec}` : `${m}:${sec}`;
  }
  return String(d).trim();
}

function formatPercent(p) {
  const n = clamp(Number(p) || 0, 0, 100);
  return (Number.isInteger(n) ? String(n) : n.toFixed(1)) + "%";
}

/** Human-readable size from a byte count. */
function formatSize(bytes) {
  const n = Number(bytes);
  if (!Number.isFinite(n) || n <= 0) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let v = n;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i += 1;
  }
  const str = i === 0 ? String(Math.round(v)) : v.toFixed(v >= 100 ? 0 : v >= 10 ? 1 : 2);
  return `${str} ${units[i]}`;
}

/** Basename of a Windows/POSIX path. */
function fileNameOf(path) {
  if (!path) return "";
  const norm = String(path).replace(/\\/g, "/");
  return norm.substring(norm.lastIndexOf("/") + 1) || String(path);
}

/* ---------- log ---------- */
function classifyLine(msg) {
  if (/error|failed|錯誤|失敗/i.test(msg)) return "l-err";
  if (/warn|警告/i.test(msg)) return "l-warn";
  if (/\d+(?:\.\d+)?%/.test(msg)) return "l-dim"; // progress chatter stays quiet
  return "";
}

function appendLog(message, cls) {
  const line = document.createElement("div");
  const c = cls ?? classifyLine(message);
  line.className = "log-line" + (c ? " " + c : "");
  line.textContent = message;

  const nearBottom =
    els.logArea.scrollHeight - els.logArea.scrollTop - els.logArea.clientHeight < 48;

  els.logArea.appendChild(line);
  while (els.logArea.children.length > MAX_LOG_LINES) {
    els.logArea.firstElementChild.remove();
  }
  if (nearBottom) els.logArea.scrollTop = els.logArea.scrollHeight;
}

/* ---------- tools status ---------- */
function renderTools(tools) {
  els.toolsList.textContent = "";

  if (!Array.isArray(tools) || tools.length === 0) {
    const li = document.createElement("li");
    li.className = "tool-item";
    const name = document.createElement("span");
    name.className = "tool-name";
    name.textContent = "無法取得工具狀態";
    li.appendChild(name);
    els.toolsList.appendChild(li);
    els.toolsSummary.textContent = "—";
    els.toolsSummary.className = "tools-summary bad";
    return;
  }

  const ready = tools.filter((t) => t.ready).length;
  els.toolsSummary.textContent = `${ready}/${tools.length} 就緒`;
  els.toolsSummary.className = "tools-summary " + (ready === tools.length ? "ok" : "bad");

  for (const tool of tools) {
    const li = document.createElement("li");
    li.className = "tool-item";
    li.dataset.tool = tool.name;
    if (!tool.ready && tool.missing_file) {
      li.title = `缺少檔案：${tool.missing_file}`;
    }

    const dot = document.createElement("span");
    dot.className = "dot " + (tool.ready ? "ready" : "missing");

    const name = document.createElement("span");
    name.className = "tool-name";
    name.textContent = tool.name;

    const pct = document.createElement("span");
    pct.className = "tool-pct";

    li.append(dot, name, pct);
    els.toolsList.appendChild(li);
  }
}

/**
 * Backend `initialize` returns entries shaped `{ name, status: { status: "Ready" } |
 * { status: "Missing", missing: "<file>" } }`. Normalize to the flat shape renderTools expects.
 */
function normalizeTools(raw) {
  const list = raw?.tools ?? (Array.isArray(raw) ? raw : []);
  return list.map((t) => ({
    name: t?.name ?? "unknown",
    ready: t?.status?.status === "Ready",
    missing_file: t?.status?.missing ?? null,
  }));
}

async function refreshTools() {
  try {
    const res = await invoke("initialize");
    const tools = normalizeTools(res);
    renderTools(tools);
    return tools;
  } catch (e) {
    renderTools([]);
    setStatus("工具檢查失敗：" + errMsg(e), "error");
    appendLog("initialize 失敗：" + errMsg(e), "l-err");
    return [];
  }
}

async function updateTools() {
  els.btnUpdateTools.disabled = true;
  els.btnUpdateTools.classList.add("loading");
  els.btnUpdateTools.textContent = "更新中…";
  setStatus("正在下載 / 更新相依工具…", "working");
  try {
    await invoke("update_tools");
    await refreshTools();
    setStatus("工具更新完成", "success");
    appendLog("✔ 相依工具更新完成", "l-ok");
  } catch (e) {
    setStatus("工具更新失敗：" + errMsg(e), "error");
    appendLog("update_tools 失敗：" + errMsg(e), "l-err");
  } finally {
    els.btnUpdateTools.disabled = false;
    els.btnUpdateTools.classList.remove("loading");
    els.btnUpdateTools.textContent = "🔄 更新工具";
  }
}

/* ---------- startup tools install prompt ---------- */
let toolsPromptShown = false;

function renderToolsModalList(tools) {
  els.toolsModalList.textContent = "";
  for (const tool of tools) {
    const li = document.createElement("li");
    li.className = "tool-item";

    const dot = document.createElement("span");
    dot.className = "dot " + (tool.ready ? "ready" : "missing");

    const name = document.createElement("span");
    name.className = "tool-name";
    name.textContent = tool.name;

    li.append(dot, name);
    els.toolsModalList.appendChild(li);
  }
}

function showToolsInstallModal(tools) {
  const missing = tools.filter((t) => !t.ready).length;
  els.toolsModalSub.textContent = `偵測到 ${missing} 個工具尚未安裝`;
  renderToolsModalList(tools);
  els.toolsModal.hidden = false;
}

function hideToolsInstallModal() {
  els.toolsModal.hidden = true;
}

/** Show the install prompt once per session if any tool is missing. */
function maybePromptToolsInstall(tools) {
  if (toolsPromptShown) return;
  if (!Array.isArray(tools) || tools.length === 0) return;
  if (tools.every((t) => t.ready)) return;
  toolsPromptShown = true;
  showToolsInstallModal(tools);
}

/* ---------- video info / thumbnail ---------- */
function showThumbPlaceholder() {
  els.thumbImg.hidden = true;
  els.thumbImg.classList.remove("loaded");
  els.thumbImg.removeAttribute("src");
  els.thumbPlaceholder.hidden = false;
}

function applyInfo(info) {
  const title = info?.title?.trim() || "未知標題";
  els.videoTitle.textContent = title;
  els.videoTitle.classList.remove("empty");
  els.videoTitle.title = info?.description?.trim() || "";

  // badges: duration + chapter count
  els.thumbBadges.textContent = "";
  const dur = formatDuration(info?.duration);
  if (dur) addBadge(`⏱ ${dur}`);
  if (Array.isArray(info?.chapters) && info.chapters.length > 0) {
    addBadge(`📑 ${info.chapters.length} 個章節`);
  }

  // thumbnail
  showThumbPlaceholder();
  if (info?.thumbnail) {
    els.thumbImg.hidden = false;
    els.thumbImg.src = info.thumbnail; // fade-in handled by load event
  }
}

function addBadge(text) {
  const span = document.createElement("span");
  span.className = "badge";
  span.textContent = text;
  els.thumbBadges.appendChild(span);
}

async function fetchInfo() {
  const urls = getUrls();
  if (urls.length === 0) {
    setStatus("請先輸入影片網址", "warn");
    els.urlInput.focus();
    return;
  }
  const url = urls[0];

  // Playlist links get expanded into the selection dialog instead.
  if (isPlaylistUrl(url)) {
    await openPlaylistFromUrl(url);
    return;
  }

  els.btnFetchInfo.disabled = true;
  setStatus("正在取得影片資訊…", "working");
  try {
    const info = await invoke("fetch_info", { url });
    applyInfo(info);
    setStatus("資訊取得完成", "success");
    appendLog(`✔ 取得資訊：${info?.title ?? url}`, "l-ok");
  } catch (e) {
    setStatus("取得資訊失敗：" + errMsg(e), "error");
    appendLog("fetch_info 失敗：" + errMsg(e), "l-err");
  } finally {
    els.btnFetchInfo.disabled = state.downloading;
  }
}

/* ---------- playlist dialog ---------- */
async function openPlaylistFromUrl(url) {
  setStatus("正在解析播放清單…", "working");
  appendLog(`▶ 偵測到播放清單，正在解析：${url}`, "l-dim");
  try {
    const data = await invoke("parse_playlist", { url });
    openPlaylistDialog(data);
    const n = data?.entries?.length ?? 0;
    setStatus(`播放清單已載入：共 ${n} 項`, "success");
  } catch (e) {
    setStatus("播放清單解析失敗：" + errMsg(e), "error");
    appendLog("parse_playlist 失敗：" + errMsg(e), "l-err");
  }
}

function openPlaylistDialog(data) {
  state.playlist = {
    title: data?.title?.trim() || "播放清單",
    entries: Array.isArray(data?.entries) ? data.entries : [],
  };
  state.page = 0;
  state.selected = new Set(state.playlist.entries.map((e) => e.url)); // default: all

  els.playlistTitle.textContent = state.playlist.title;
  els.playlistMeta.textContent = `共 ${state.playlist.entries.length} 項`;
  renderPlaylistPage();
  els.playlistModal.hidden = false;
  els.btnConfirmPlaylist.focus();
}

function closePlaylistDialog() {
  els.playlistModal.hidden = true;
  state.playlist = null;
  state.selected.clear();
  state.page = 0;
}

function pageCount() {
  if (!state.playlist) return 1;
  return Math.max(1, Math.ceil(state.playlist.entries.length / PAGE_SIZE));
}

function pageSlice() {
  const start = state.page * PAGE_SIZE;
  return state.playlist.entries.slice(start, start + PAGE_SIZE);
}

function renderPlaylistPage() {
  if (!state.playlist) return;
  const pages = pageCount();
  state.page = clamp(state.page, 0, pages - 1);
  const startIdx = state.page * PAGE_SIZE;

  els.playlistItems.textContent = "";
  const frag = document.createDocumentFragment();

  pageSlice().forEach((entry, i) => {
    const li = document.createElement("li");
    const label = document.createElement("label");
    const checked = state.selected.has(entry.url);
    label.className = "pl-row" + (checked ? " selected" : "");

    const cb = document.createElement("input");
    cb.type = "checkbox";
    cb.checked = checked;
    cb.dataset.url = entry.url;

    const idx = document.createElement("span");
    idx.className = "pl-idx";
    idx.textContent = String(startIdx + i + 1).padStart(3, " ");

    const title = document.createElement("span");
    title.className = "pl-title";
    title.textContent = entry.title || entry.url;
    title.title = entry.title || entry.url;

    const dur = document.createElement("span");
    dur.className = "pl-dur";
    dur.textContent = formatDuration(entry.duration);

    label.append(cb, idx, title, dur);
    li.appendChild(label);
    frag.appendChild(li);
  });

  els.playlistItems.appendChild(frag);
  els.pageInfo.textContent = `第 ${state.page + 1}/${pages} 頁`;
  els.btnPrevPage.disabled = state.page <= 0;
  els.btnNextPage.disabled = state.page >= pages - 1;
  updateSelectedCount();
}

function updateSelectedCount() {
  const n = state.selected.size;
  els.selectedCount.textContent = `已選取 ${n} 項`;
  els.btnConfirmPlaylist.textContent = `下載選取的 ${n} 項`;
  els.btnConfirmPlaylist.disabled = n === 0;
}

function setPageSelection(selected) {
  for (const entry of pageSlice()) {
    if (selected) state.selected.add(entry.url);
    else state.selected.delete(entry.url);
  }
  renderPlaylistPage();
}

function confirmPlaylist() {
  if (!state.playlist) return;
  const urls = state.playlist.entries
    .filter((e) => state.selected.has(e.url))
    .map((e) => e.url);
  closePlaylistDialog();
  if (urls.length > 0) startDownload(urls);
}

/* ---------- download ---------- */
function setDownloading(v) {
  state.downloading = v;
  els.btnDownload.classList.toggle("btn-danger", v);
  els.btnDownload.classList.toggle("btn-primary", !v);
  els.btnDownload.textContent = v ? "⏹ 停止" : "⬇ 開始下載";
  els.btnFetchInfo.disabled = v;
  els.progressCard.classList.toggle("working", v);
  if (v) els.progressFill.classList.remove("error");
}

function readOptions() {
  return {
    quality: els.qualitySelect.value,
    format: els.formatSelect.value,
    subtitles: els.subtitlesCheck.checked,
    split_chapters: els.chaptersCheck.checked,
    clip_start: readClip(els.clipStart),
    clip_end: readClip(els.clipEnd),
  };
}

async function startDownload(urls) {
  if (state.downloading) return;
  if (!urls || urls.length === 0) {
    setStatus("沒有可下載的網址", "warn");
    return;
  }

  let opts;
  try {
    opts = readOptions();
  } catch {
    setStatus("剪裁時間格式錯誤，請使用 hh:mm:ss", "error");
    return;
  }
  opts.urls = urls;

  setDownloading(true);
  els.progressFill.style.width = "0%";
  els.progressTrack.setAttribute("aria-valuenow", "0");
  els.progressPercent.textContent = "0%";
  setStatus("開始下載…", "working");
  appendLog(
    `▶ 開始下載 ${urls.length} 個影片（${opts.quality} / ${opts.format}` +
      `${opts.subtitles ? " / 字幕" : ""}${opts.split_chapters ? " / 章節分割" : ""}）`,
    "l-ok"
  );

  try {
    await invoke("start_download", { opts });
  } catch (e) {
    setDownloading(false);
    setStatus("下載啟動失敗：" + errMsg(e), "error");
    appendLog("start_download 失敗：" + errMsg(e), "l-err");
  }
}

async function stopDownload() {
  try {
    await invoke("stop_download");
    setStatus("⏹ 下載已停止", "warn");
    appendLog("⏹ 使用者停止下載", "l-warn");
  } catch (e) {
    setStatus("停止失敗：" + errMsg(e), "error");
    appendLog("stop_download 失敗：" + errMsg(e), "l-err");
  } finally {
    setDownloading(false);
  }
}

async function onDownloadClick() {
  if (state.downloading) {
    await stopDownload();
    return;
  }
  const urls = getUrls();
  if (urls.length === 0) {
    setStatus("請先輸入影片網址", "warn");
    els.urlInput.focus();
    return;
  }
  if (isPlaylistUrl(urls[0])) {
    await openPlaylistFromUrl(urls[0]);
    return;
  }
  await startDownload(urls);
}

/* ---------- download complete / media info ---------- */
async function handleDownloadComplete(files) {
  if (!Array.isArray(files) || files.length === 0) return;

  // Auto-open the containing folder of the first file.
  try {
    await invoke("open_containing_folder", { path: files[0] });
  } catch (e) {
    appendLog("開啟所在資料夾失敗：" + errMsg(e), "l-warn");
  }

  renderResultPanel(files);
}

function renderResultPanel(files) {
  els.resultBody.textContent = "";
  els.resultPanel.hidden = false;

  for (const path of files) {
    const item = document.createElement("div");
    item.className = "result-item";

    const fileBtn = document.createElement("button");
    fileBtn.type = "button";
    fileBtn.className = "result-file";
    fileBtn.title = path;
    fileBtn.textContent = "📄 " + (fileNameOf(path) || path);
    fileBtn.addEventListener("click", async () => {
      try {
        await invoke("open_containing_folder", { path });
      } catch (e) {
        setStatus("無法開啟資料夾：" + errMsg(e), "error");
      }
    });

    const sendBtn = document.createElement("button");
    sendBtn.type = "button";
    sendBtn.className = "result-send";
    sendBtn.textContent = "✂ 送入節點編輯器";
    sendBtn.addEventListener("click", async () => {
      await importFiles([path]);
      switchView("editor");
    });

    const meta = document.createElement("dl");
    meta.className = "result-meta";
    const loading = document.createElement("div");
    loading.className = "result-meta-row";
    loading.textContent = "讀取影片資訊中…";
    meta.appendChild(loading);

    item.append(fileBtn, sendBtn, meta);
    els.resultBody.appendChild(item);

    probeAndFill(path, meta);
  }
}

async function probeAndFill(path, meta) {
  try {
    const info = await invoke("probe_media", { path });
    fillMediaMeta(meta, info ?? {});
  } catch (e) {
    meta.textContent = "";
    const row = document.createElement("div");
    row.className = "result-meta-row result-meta-err";
    row.textContent = "⚠ 無法讀取影片資訊：" + errMsg(e);
    meta.appendChild(row);
  }
}

function fillMediaMeta(meta, info) {
  const resolution =
    info.width && info.height ? `${info.width}×${info.height}` : "—";
  const duration =
    info.duration > 0 ? formatDuration(info.duration) : "—";
  const fps =
    info.fps != null && Number.isFinite(info.fps) ? info.fps.toFixed(2) : "—";

  const rows = [
    ["檔案名稱", info.file_name || fileNameOf(info.path) || "—"],
    ["解析度", resolution],
    ["時長", duration],
    ["影片編碼", info.video_codec || "—"],
    ["音訊編碼", info.audio_codec || "—"],
    ["FPS", fps],
    ["大小", formatSize(info.size_bytes)],
    ["格式", info.format_name || "—"],
  ];

  meta.textContent = "";
  for (const [label, value] of rows) {
    const row = document.createElement("div");
    row.className = "result-meta-row";
    const dt = document.createElement("dt");
    dt.textContent = label;
    const dd = document.createElement("dd");
    dd.textContent = value;
    dd.title = value;
    row.append(dt, dd);
    meta.appendChild(row);
  }
}

/* ---------- backend events ---------- */
async function setupEventListeners() {
  await Promise.all([
    listen("download-progress", ({ payload }) => {
      const p = payload ?? {};
      const pct = clamp(Number(p.percent) || 0, 0, 100);
      els.progressFill.style.width = pct + "%";
      els.progressTrack.setAttribute("aria-valuenow", String(Math.round(pct)));
      els.progressPercent.textContent = formatPercent(pct);
      els.metaSpeed.textContent = p.speed ? `⚡ ${p.speed}` : "";
      els.metaEta.textContent = p.eta ? `⏳ ${p.eta}` : "";
      els.metaSize.textContent = p.size ? `💾 ${p.size}` : "";
      if (!state.downloading) setDownloading(true);
      if (els.statusText.dataset.state !== "working") setStatus("下載中…", "working");
    }),

    listen("download-log", ({ payload }) => {
      appendLog(payload?.message ?? "");
    }),

    listen("download-complete", ({ payload }) => {
      const p = payload ?? {};
      setDownloading(false);
      els.progressFill.style.width = "100%";
      els.progressTrack.setAttribute("aria-valuenow", "100");
      els.progressPercent.textContent = "100%";
      els.metaSpeed.textContent = "";
      els.metaEta.textContent = "";
      const files = Array.isArray(p.files) ? p.files : [];
      setStatus(`✅ 下載完成！共 ${p.count ?? files.length} 個檔案`, "success");
      appendLog(`✔ 下載完成（${p.count ?? files.length} 個檔案）`, "l-ok");
      for (const f of files) appendLog("   " + f, "l-ok");
      handleDownloadComplete(files);
    }),

    listen("download-error", ({ payload }) => {
      setDownloading(false);
      els.progressFill.classList.add("error");
      const msg = payload?.message ?? "未知錯誤";
      setStatus("❌ " + msg, "error");
      appendLog(msg, "l-err");
    }),

    listen("tool-progress", ({ payload }) => {
      const p = payload ?? {};
      const row = els.toolsList.querySelector(
        `[data-tool="${CSS.escape(String(p.tool ?? ""))}"] .tool-pct`
      );
      if (row) row.textContent = Math.round(Number(p.percent) || 0) + "%";
      els.btnUpdateTools.textContent = `更新中… ${p.tool ?? ""} ${Math.round(Number(p.percent) || 0)}%`;
    }),
  ]);
}

/* ---------- wiring ---------- */
/* ---------- view switching (影音下載 / 節點剪輯) ---------- */
const VIEWS = { download: "downloadView", editor: "editorView", tts: "ttsView", voice: "voiceView", subs: "subsView" };
function switchView(name) {
  for (const [key, id] of Object.entries(VIEWS)) {
    const el = document.getElementById(id);
    if (el) el.hidden = key !== name;
  }
  document.querySelectorAll(".nav-btn[data-view]").forEach((b) => {
    b.classList.toggle("active", b.dataset.view === name);
  });
  if (name === "editor") initEditor();
  if (name === "tts") initTts();
  if (name === "voice") initVoice();
  if (name === "subs") initSubtitles();
}

function bindUi() {
  document.querySelectorAll(".nav-btn[data-view]").forEach((b) => {
    b.addEventListener("click", () => switchView(b.dataset.view));
  });
  els.btnFetchInfo.addEventListener("click", fetchInfo);
  els.btnDownload.addEventListener("click", onDownloadClick);
  els.btnOpenFolder.addEventListener("click", async () => {
    try {
      await invoke("open_output_folder");
    } catch (e) {
      setStatus("無法開啟資料夾：" + errMsg(e), "error");
    }
  });
  els.btnUpdateTools.addEventListener("click", updateTools);

  // startup tools install prompt
  els.btnToolsInstall.addEventListener("click", () => {
    hideToolsInstallModal();
    updateTools();
  });
  els.btnToolsLater.addEventListener("click", hideToolsInstallModal);

  // thumbnail fade-in / fallback
  els.thumbImg.addEventListener("load", () => {
    els.thumbImg.classList.add("loaded");
    els.thumbPlaceholder.hidden = true;
  });
  els.thumbImg.addEventListener("error", showThumbPlaceholder);

  // playlist dialog
  els.btnPrevPage.addEventListener("click", () => { state.page -= 1; renderPlaylistPage(); });
  els.btnNextPage.addEventListener("click", () => { state.page += 1; renderPlaylistPage(); });
  els.btnSelectPage.addEventListener("click", () => setPageSelection(true));
  els.btnDeselectPage.addEventListener("click", () => setPageSelection(false));
  els.btnSelectAll.addEventListener("click", () => {
    if (!state.playlist) return;
    state.selected = new Set(state.playlist.entries.map((e) => e.url));
    renderPlaylistPage();
  });
  els.btnDeselectAll.addEventListener("click", () => {
    state.selected.clear();
    renderPlaylistPage();
  });
  els.btnConfirmPlaylist.addEventListener("click", confirmPlaylist);
  els.btnCancelPlaylist.addEventListener("click", closePlaylistDialog);
  els.btnClosePlaylist.addEventListener("click", closePlaylistDialog);
  els.playlistModal.addEventListener("click", (e) => {
    if (e.target === els.playlistModal) closePlaylistDialog();
  });

  // checkbox toggling (event delegation)
  els.playlistItems.addEventListener("change", (e) => {
    const cb = e.target;
    if (!(cb instanceof HTMLInputElement) || cb.type !== "checkbox") return;
    const url = cb.dataset.url;
    if (cb.checked) state.selected.add(url);
    else state.selected.delete(url);
    cb.closest(".pl-row")?.classList.toggle("selected", cb.checked);
    updateSelectedCount();
  });

  // keyboard: Esc closes dialog, Ctrl/Cmd+Enter in URL box starts download
  document.addEventListener("keydown", (e) => {
    if (e.key === "Escape" && !els.playlistModal.hidden) {
      closePlaylistDialog();
      return;
    }
    if (e.key === "Escape" && !els.toolsModal.hidden) {
      hideToolsInstallModal();
      return;
    }
    if ((e.ctrlKey || e.metaKey) && e.key === "Enter" && document.activeElement === els.urlInput) {
      e.preventDefault();
      onDownloadClick();
    }
  });
}

/* ---------- init ---------- */
async function init() {
  collectElements();
  bindUi();
  els.videoTitle.classList.add("empty");

  await setupEventListeners();
  const tools = await refreshTools();
  maybePromptToolsInstall(tools);

  appendLog("Video Studio 已就緒 — 貼上網址即可開始下載", "l-ok");
}

if (document.readyState === "loading") {
  document.addEventListener("DOMContentLoaded", init);
} else {
  init();
}
