/* ════════════════════════════════════════════════════════════
   Video Studio — 節點式影片剪輯器
   原生 JS：SVG 貝茲連接線 + HTML 節點。
   P1 圖譜核心（拖曳/拉線/選取/刪除/平移縮放）
   P2 分割（章節/手動範圍/場景偵測/固定間隔 → 節點）
   P3 匯入（對話框/拖放/貼路徑/外部送入）+ 縮圖
   P4 匯出（DAG 拓撲排序 → FFmpeg concat）
   ════════════════════════════════════════════════════════════ */

import { invoke, convertFileSrc } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

const SVG_NS = "http://www.w3.org/2000/svg";
const NODE_W = 184;
const NODE_H = 118;

let canvas, world, wireLayer;
let nodes = []; // {id,x,y,title,src,start,end,duration,thumb,h?}
let wires = []; // {id,from,to}
let sources = []; // {id,path,name}
let activeSourceId = null;
const selNodes = new Set();
const selWires = new Set();
let view = { x: 40, y: 30, scale: 1 };
let idSeq = 1;
let initialized = false;
let drag = null;

const uid = (p) => `${p}${idSeq++}`;

function errMsg(e) {
  if (e instanceof Error) return e.message;
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && e.message) return String(e.message);
  return String(e);
}

function baseName(p) {
  return String(p).split(/[\\/]/).pop() || String(p);
}

/* ---------- time helpers ---------- */
function fmtTime(s) {
  if (s == null || Number.isNaN(s)) return "--:--";
  const t = Math.round(s);
  const h = Math.floor(t / 3600);
  const m = Math.floor((t % 3600) / 60);
  const sec = String(t % 60).padStart(2, "0");
  return h > 0 ? `${h}:${String(m).padStart(2, "0")}:${sec}` : `${m}:${sec}`;
}

function parseTime(v) {
  v = String(v).trim();
  if (v === "") return NaN;
  if (/^\d+(\.\d+)?$/.test(v)) return parseFloat(v);
  const parts = v.split(":").map(Number);
  if (parts.some(Number.isNaN)) return NaN;
  if (parts.length === 3) return parts[0] * 3600 + parts[1] * 60 + parts[2];
  if (parts.length === 2) return parts[0] * 60 + parts[1];
  return NaN;
}

function parseRanges(text) {
  const ranges = [];
  for (const line of String(text).split(/\r?\n/)) {
    const m = line.trim().match(/^(.+?)\s*[-–~]\s*(.+)$/);
    if (!m) continue;
    const s = parseTime(m[1]);
    const e = parseTime(m[2]);
    if (!Number.isNaN(s) && !Number.isNaN(e) && e > s) ranges.push([s, e]);
  }
  return ranges;
}

/* ---------- view / geometry ---------- */
function applyView() {
  world.style.transform = `translate(${view.x}px, ${view.y}px) scale(${view.scale})`;
}

function portPos(node, side) {
  const h = node.h || NODE_H;
  return { x: node.x + (side === "out" ? NODE_W : 0), y: node.y + h / 2 };
}

function wirePathD(w) {
  const a = nodes.find((n) => n.id === w.from);
  const b = nodes.find((n) => n.id === w.to);
  if (!a || !b) return "";
  const p1 = portPos(a, "out");
  const p2 = portPos(b, "in");
  const dx = Math.max(46, Math.abs(p2.x - p1.x) / 2);
  return `M ${p1.x} ${p1.y} C ${p1.x + dx} ${p1.y}, ${p2.x - dx} ${p2.y}, ${p2.x} ${p2.y}`;
}

/* ---------- rendering ---------- */
function renderWires() {
  wireLayer.textContent = "";
  for (const w of wires) {
    const path = document.createElementNS(SVG_NS, "path");
    path.setAttribute("d", wirePathD(w));
    path.setAttribute("class", "wire" + (selWires.has(w.id) ? " selected" : ""));
    path.dataset.id = w.id;
    wireLayer.appendChild(path);
  }
}

function buildNodeEl(n) {
  const el = document.createElement("div");
  el.className = "node";
  el.dataset.id = n.id;
  el.innerHTML = `
    <div class="node-port node-in" data-port="in" title="輸入"></div>
    <div class="node-head"><span class="node-title"></span><button class="node-play" title="預覽播放">▶</button></div>
    <div class="node-body">
      <div class="node-thumb">▣</div>
      <div class="node-meta"></div>
      <div class="node-src"></div>
    </div>
    <div class="node-port node-out" data-port="out" title="輸出：從這裡拉線"></div>
  `;
  return el;
}

function renderNodes() {
  const existing = new Map();
  for (const el of world.querySelectorAll(".node")) existing.set(el.dataset.id, el);

  const seen = new Set();
  for (const n of nodes) {
    seen.add(n.id);
    let el = existing.get(n.id);
    if (!el) {
      el = buildNodeEl(n);
      world.appendChild(el);
    }
    el.style.left = n.x + "px";
    el.style.top = n.y + "px";
    el.classList.toggle("selected", selNodes.has(n.id));
    el.querySelector(".node-title").textContent = n.title;
    el.querySelector(".node-meta").textContent =
      `${fmtTime(n.start)}–${fmtTime(n.end)} · ${fmtTime(n.duration)}`;
    el.querySelector(".node-src").textContent = n.src ? baseName(n.src) : "";
    const thumbKey = n.thumb || "";
    if ((el.dataset.thumb || "") !== thumbKey) {
      el.dataset.thumb = thumbKey;
      const thumbEl = el.querySelector(".node-thumb");
      thumbEl.innerHTML = thumbKey
        ? `<img src="${thumbKey}" alt="" draggable="false" />`
        : "▣";
    }
    n.h = el.offsetHeight;
  }
  for (const [id, el] of existing) {
    if (!seen.has(id)) el.remove();
  }
}

function render() {
  applyView();
  renderNodes();
  renderWires();
  renderNodeProps();
}

function renderSources() {
  const list = document.getElementById("sourcesList");
  if (!list) return;
  list.textContent = "";
  if (!sources.length) {
    const li = document.createElement("li");
    li.className = "source-empty";
    li.textContent = "尚未匯入影片";
    list.appendChild(li);
    return;
  }
  for (const s of sources) {
    const li = document.createElement("li");
    li.className = "source-item" + (s.id === activeSourceId ? " active" : "");
    li.title = s.path;
    li.textContent = s.name;
    li.addEventListener("click", () => {
      activeSourceId = s.id;
      renderSources();
    });
    list.appendChild(li);
  }
}

/* ---------- selected-node properties (trim) ---------- */
function renderNodeProps() {
  const panel = document.getElementById("nodeProps");
  if (!panel) return;
  if (selNodes.size !== 1) {
    panel.hidden = true;
    return;
  }
  const n = nodes.find((x) => x.id === [...selNodes][0]);
  if (!n) {
    panel.hidden = true;
    return;
  }
  panel.hidden = false;
  const title = document.getElementById("propTitle");
  const start = document.getElementById("propStart");
  const end = document.getElementById("propEnd");
  const src = document.getElementById("propSrc");
  if (title && document.activeElement !== title) title.value = n.title;
  if (start && document.activeElement !== start) start.value = Number.isFinite(n.start) ? +n.start.toFixed(2) : 0;
  if (end && document.activeElement !== end) end.value = Number.isFinite(n.end) ? +n.end.toFixed(2) : 0;
  if (src) src.textContent = n.src ? baseName(n.src) : "（無來源）";
}

async function applyPropEdit() {
  if (selNodes.size !== 1) return;
  const n = nodes.find((x) => x.id === [...selNodes][0]);
  if (!n) return;
  const title = document.getElementById("propTitle");
  const start = document.getElementById("propStart");
  const end = document.getElementById("propEnd");
  if (title) n.title = title.value;
  const s = parseFloat(start?.value);
  const e = parseFloat(end?.value);
  if (!Number.isNaN(s)) n.start = Math.max(0, s);
  if (!Number.isNaN(e)) n.end = Math.max(n.start, e);
  n.duration = Math.max(0, n.end - n.start);
  render();
  if (n.src) {
    try {
      const thumbs = await invoke("extract_thumbnails", {
        path: n.src,
        times: [Math.max(0, (n.start + n.end) / 2)],
      });
      n.thumb = thumbs[0] || "";
      render();
    } catch (err) {
      /* thumbnail refresh is best-effort */
    }
  }
}

/* ---------- selection ---------- */
function selectNone() {
  selNodes.clear();
  selWires.clear();
}

function deleteSelected() {
  if (selNodes.size) {
    nodes = nodes.filter((n) => !selNodes.has(n.id));
    wires = wires.filter((w) => !selNodes.has(w.from) && !selNodes.has(w.to));
    selNodes.clear();
  }
  if (selWires.size) {
    wires = wires.filter((w) => !selWires.has(w.id));
    selWires.clear();
  }
  render();
}

function addNode() {
  const n = {
    id: uid("n"),
    x: 80 + Math.random() * 260,
    y: 60 + Math.random() * 200,
    title: `新片段 ${idSeq}`,
    src: "",
    start: 0,
    end: 10,
    duration: 10,
    thumb: "",
  };
  nodes.push(n);
  selectNone();
  selNodes.add(n.id);
  render();
}

/* ---------- import (P3) ---------- */
export async function importFiles(paths) {
  initEditor();
  const valid = (paths || []).filter((p) => p && !sources.some((s) => s.path === p));
  if (!valid.length) return;
  for (const path of valid) {
    const source = { id: uid("s"), path, name: baseName(path) };
    sources.push(source);
    if (!activeSourceId) activeSourceId = source.id;
    let duration = 0;
    try {
      const info = await invoke("probe_media", { path });
      duration = info.duration || 0;
    } catch (e) {
      /* probe best-effort */
    }
    nodes.push({
      id: uid("n"),
      x: 40 + (nodes.length % 5) * 230,
      y: 40 + Math.floor(nodes.length / 5) * 175,
      title: source.name,
      src: path,
      start: 0,
      end: duration,
      duration,
      thumb: "",
    });
  }
  renderSources();
  render();
}

async function pickFilesViaDialog() {
  try {
    const selected = await invoke("plugin:dialog|open", {
      options: {
        multiple: true,
        filters: [
          {
            name: "媒體",
            extensions: ["mp4", "mkv", "mov", "avi", "webm", "flv", "wmv", "m4v", "ts", "mp3", "wav", "m4a", "flac"],
          },
        ],
      },
    });
    if (selected) importFiles(Array.isArray(selected) ? selected : [selected]);
  } catch (e) {
    alert("開啟檔案對話框失敗：" + errMsg(e));
  }
}

/* ---------- split (P2) ---------- */
function updateSplitParams() {
  const method = document.getElementById("splitMethod")?.value;
  const box = document.getElementById("splitParams");
  if (!box) return;
  if (method === "interval") {
    box.innerHTML = `<label class="param-label">每段秒數<input id="paramInterval" type="number" min="1" value="10" /></label>`;
  } else if (method === "scenes") {
    box.innerHTML = `<label class="param-label">靈敏度（0–1，越小切越多）<input id="paramThreshold" type="number" min="0.05" max="1" step="0.05" value="0.3" /></label>`;
  } else if (method === "ranges") {
    box.innerHTML = `<label class="param-label">時間範圍（每行一段，如 0-30 或 1:00-2:30）<textarea id="paramRanges" rows="4" placeholder="0-30&#10;1:00-2:30"></textarea></label>`;
  } else {
    box.innerHTML = `<p class="param-note">使用影片內建章節分割（無章節則無片段）。</p>`;
  }
}

async function createSegmentNodes(segments, srcPath) {
  const base = nodes.length;
  const newNodes = segments.map((s, i) => ({
    id: uid("n"),
    x: 40 + ((base + i) % 4) * 230,
    y: 40 + Math.floor((base + i) / 4) * 175,
    title: s.title || `片段 ${i + 1}`,
    src: srcPath,
    start: s.start,
    end: s.end,
    duration: s.end - s.start,
    thumb: "",
  }));
  nodes.push(...newNodes);
  render();
  const times = newNodes.map((n) => Math.max(0, (n.start + n.end) / 2));
  try {
    const thumbs = await invoke("extract_thumbnails", { path: srcPath, times });
    newNodes.forEach((n, i) => {
      n.thumb = thumbs[i] || "";
    });
    render();
  } catch (e) {
    /* thumbnails are optional */
  }
}

async function doSplit() {
  const src = sources.find((s) => s.id === activeSourceId);
  if (!src) {
    alert("請先在左側匯入並選取一個來源影片");
    return;
  }
  const method = document.getElementById("splitMethod")?.value || "interval";
  let segments = [];
  const btn = document.getElementById("btnDoSplit");
  if (btn) {
    btn.disabled = true;
    btn.textContent = "分割中…";
  }
  try {
    if (method === "interval") {
      const interval = parseFloat(document.getElementById("paramInterval")?.value) || 10;
      segments = await invoke("split_by_interval", { path: src.path, interval });
    } else if (method === "chapters") {
      segments = await invoke("split_by_chapters", { path: src.path });
    } else if (method === "scenes") {
      const threshold = parseFloat(document.getElementById("paramThreshold")?.value) || 0.3;
      segments = await invoke("split_by_scenes", { path: src.path, threshold });
    } else if (method === "ranges") {
      const ranges = parseRanges(document.getElementById("paramRanges")?.value || "");
      if (!ranges.length) {
        alert("沒有有效的時間範圍（格式如 0-30 或 1:00-2:30）");
        return;
      }
      segments = await invoke("split_by_ranges", { ranges });
    }
  } catch (e) {
    alert("分割失敗：" + errMsg(e));
    return;
  } finally {
    if (btn) {
      btn.disabled = false;
      btn.textContent = "✂ 分割成節點";
    }
  }
  if (!segments.length) {
    alert("沒有產生任何片段（此影片可能沒有章節，或場景偵測無結果）");
    return;
  }
  await createSegmentNodes(segments, src.path);
}

/* ---------- export (P4) ---------- */
const byPos = (a, b) => (a.x - b.x) || (a.y - b.y) || String(a.id).localeCompare(String(b.id));

function computeExportOrder() {
  const inDeg = new Map();
  const adj = new Map();
  for (const n of nodes) {
    inDeg.set(n.id, 0);
    adj.set(n.id, []);
  }
  for (const w of wires) {
    if (inDeg.has(w.from) && inDeg.has(w.to)) {
      adj.get(w.from).push(w.to);
      inDeg.set(w.to, inDeg.get(w.to) + 1);
    }
  }
  const queue = nodes.filter((n) => inDeg.get(n.id) === 0).sort(byPos).map((n) => n.id);
  const order = [];
  const visited = new Set();
  while (queue.length) {
    queue.sort((a, b) => {
      const na = nodes.find((n) => n.id === a);
      const nb = nodes.find((n) => n.id === b);
      return byPos(na, nb);
    });
    const id = queue.shift();
    if (visited.has(id)) continue;
    visited.add(id);
    order.push(id);
    for (const nb of adj.get(id)) {
      inDeg.set(nb, inDeg.get(nb) - 1);
      if (inDeg.get(nb) === 0) queue.push(nb);
    }
  }
  for (const n of nodes) if (!visited.has(n.id)) order.push(n.id); // cycles / safety
  return order.map((id) => nodes.find((n) => n.id === id)).filter(Boolean);
}

async function doExport() {
  if (!nodes.length) {
    alert("沒有節點可匯出");
    return;
  }
  const ordered = computeExportOrder();
  const missing = ordered.filter((n) => !n.src);
  if (missing.length) {
    alert(`有 ${missing.length} 個節點沒有來源檔案（手動新增的空白節點無法匯出），請刪除或改為匯入的片段。`);
    return;
  }
  const segments = ordered.map((n) => ({ src: n.src, start: n.start, end: n.end }));
  const format = document.getElementById("exportFormat")?.value || "mp4";
  const btn = document.getElementById("btnExportVideo");
  if (btn) {
    btn.disabled = true;
    btn.textContent = "匯出中…";
  }
  try {
    const outPath = await invoke("export_concat", { segments, format });
    alert("✅ 匯出完成：\n" + outPath);
    try {
      await invoke("open_containing_folder", { path: outPath });
    } catch (e) {
      /* opening folder is best-effort */
    }
  } catch (e) {
    alert("匯出失敗：" + errMsg(e));
  } finally {
    if (btn) {
      btn.disabled = false;
      btn.textContent = "⬇ 匯出影片";
    }
  }
}

/* ---------- node preview playback ---------- */
function previewNode(id) {
  const n = nodes.find((x) => x.id === id);
  if (!n || !n.src) {
    alert("此節點沒有來源檔案，無法預覽");
    return;
  }
  const modal = document.getElementById("previewModal");
  const video = document.getElementById("previewVideo");
  const title = document.getElementById("previewTitle");
  if (!modal || !video) return;

  const url = convertFileSrc(n.src);
  const start = n.start || 0;
  const end = n.end || 0;
  video.src = end > start ? `${url}#t=${start},${end}` : url;
  video.ontimeupdate = () => {
    if (end > start && video.currentTime >= end) video.pause();
  };
  if (title) title.textContent = `${n.title}（${fmtTime(start)}–${fmtTime(end)}）`;
  modal.hidden = false;
  video.play().catch(() => {});
}

function closePreview() {
  const modal = document.getElementById("previewModal");
  const video = document.getElementById("previewVideo");
  if (video) {
    video.pause();
    video.removeAttribute("src");
    video.load();
  }
  if (modal) modal.hidden = true;
}

/* ---------- temp wire while dragging ---------- */
function removeTempWire() {
  const t = wireLayer.querySelector("#tempWire");
  if (t) t.remove();
}

function drawTempWire(e) {
  removeTempWire();
  const a = nodes.find((n) => n.id === drag.fromId);
  if (!a) return;
  const p1 = portPos(a, "out");
  const rect = canvas.getBoundingClientRect();
  const mx = (e.clientX - rect.left - view.x) / view.scale;
  const my = (e.clientY - rect.top - view.y) / view.scale;
  const dx = Math.max(46, Math.abs(mx - p1.x) / 2);
  const path = document.createElementNS(SVG_NS, "path");
  path.setAttribute("d", `M ${p1.x} ${p1.y} C ${p1.x + dx} ${p1.y}, ${mx - dx} ${my}, ${mx} ${my}`);
  path.setAttribute("class", "wire temp");
  path.id = "tempWire";
  wireLayer.appendChild(path);
}

/* ---------- interaction ---------- */
function onMouseDown(e) {
  if (e.button !== 0) return;
  const playEl = e.target.closest(".node-play");
  const portEl = e.target.closest(".node-port");
  const nodeEl = e.target.closest(".node");
  const wireEl = e.target.closest(".wire");

  if (playEl && nodeEl) {
    previewNode(nodeEl.dataset.id);
    e.preventDefault();
    return;
  }
  if (portEl && portEl.dataset.port === "out" && nodeEl) {
    selectNone();
    drag = { mode: "wire", fromId: nodeEl.dataset.id };
    e.preventDefault();
    return;
  }
  if (nodeEl) {
    const id = nodeEl.dataset.id;
    if (!selNodes.has(id)) {
      if (!e.shiftKey) selectNone();
      selNodes.add(id);
    }
    render();
    const startNodes = [...selNodes].map((nid) => {
      const n = nodes.find((x) => x.id === nid);
      return { id: nid, sx: n.x, sy: n.y };
    });
    drag = { mode: "node", startNodes, mx: e.clientX, my: e.clientY };
    e.preventDefault();
    return;
  }
  if (wireEl) {
    if (!e.shiftKey) selectNone();
    selWires.add(wireEl.dataset.id);
    render();
    return;
  }
  if (!e.shiftKey) selectNone();
  render();
  drag = { mode: "pan", mx: e.clientX, my: e.clientY, vx: view.x, vy: view.y };
}

function onMouseMove(e) {
  if (!drag) return;
  if (drag.mode === "node") {
    const dx = (e.clientX - drag.mx) / view.scale;
    const dy = (e.clientY - drag.my) / view.scale;
    for (const s of drag.startNodes) {
      const n = nodes.find((x) => x.id === s.id);
      if (n) {
        n.x = Math.round(s.sx + dx);
        n.y = Math.round(s.sy + dy);
      }
    }
    render();
  } else if (drag.mode === "pan") {
    view.x = drag.vx + (e.clientX - drag.mx);
    view.y = drag.vy + (e.clientY - drag.my);
    applyView();
  } else if (drag.mode === "wire") {
    drawTempWire(e);
  }
}

function onMouseUp(e) {
  if (drag && drag.mode === "wire") {
    const portEl = e.target.closest(".node-port");
    const nodeEl = e.target.closest(".node");
    if (portEl && portEl.dataset.port === "in" && nodeEl) {
      const toId = nodeEl.dataset.id;
      const fromId = drag.fromId;
      const dup = wires.some((w) => w.from === fromId && w.to === toId);
      if (toId !== fromId && !dup) {
        wires.push({ id: uid("w"), from: fromId, to: toId });
      }
    }
    removeTempWire();
    render();
  }
  drag = null;
}

function onWheel(e) {
  e.preventDefault();
  const rect = canvas.getBoundingClientRect();
  const mx = e.clientX - rect.left;
  const my = e.clientY - rect.top;
  const factor = Math.exp(-e.deltaY * 0.0012);
  const newScale = Math.min(2.5, Math.max(0.3, view.scale * factor));
  const wx = (mx - view.x) / view.scale;
  const wy = (my - view.y) / view.scale;
  view.scale = newScale;
  view.x = mx - wx * view.scale;
  view.y = my - wy * view.scale;
  applyView();
}

function onKeyDown(e) {
  if (e.key !== "Delete" && e.key !== "Backspace") return;
  if (!selNodes.size && !selWires.size) return;
  const tag = document.activeElement && document.activeElement.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA") return;
  e.preventDefault();
  deleteSelected();
}

/* ---------- sample graph (first launch only) ---------- */
function seed() {
  nodes = [
    { id: uid("n"), x: 40, y: 50, title: "範例片段 1", src: "", start: 0, end: 12, duration: 12, thumb: "" },
    { id: uid("n"), x: 330, y: 170, title: "範例片段 2", src: "", start: 30, end: 75, duration: 45, thumb: "" },
    { id: uid("n"), x: 640, y: 50, title: "範例片段 3", src: "", start: 0, end: 8, duration: 8, thumb: "" },
  ];
  wires = [
    { id: uid("w"), from: nodes[0].id, to: nodes[1].id },
    { id: uid("w"), from: nodes[1].id, to: nodes[2].id },
  ];
}

/* ---------- public API ---------- */
export function initEditor() {
  if (initialized) return;
  canvas = document.getElementById("nodeCanvas");
  world = document.getElementById("nodeWorld");
  wireLayer = document.getElementById("wireLayer");
  if (!canvas || !world || !wireLayer) return;

  seed();
  render();
  renderSources();
  updateSplitParams();

  canvas.addEventListener("mousedown", onMouseDown);
  window.addEventListener("mousemove", onMouseMove);
  window.addEventListener("mouseup", onMouseUp);
  canvas.addEventListener("wheel", onWheel, { passive: false });
  window.addEventListener("keydown", onKeyDown);

  document.getElementById("btnAddNode")?.addEventListener("click", addNode);
  document.getElementById("btnDeleteSel")?.addEventListener("click", deleteSelected);
  document.getElementById("btnResetGraph")?.addEventListener("click", () => {
    nodes = [];
    wires = [];
    sources = [];
    activeSourceId = null;
    selectNone();
    view = { x: 40, y: 30, scale: 1 };
    seed();
    renderSources();
    render();
  });

  document.getElementById("btnImportMedia")?.addEventListener("click", pickFilesViaDialog);
  document.getElementById("btnDoSplit")?.addEventListener("click", doSplit);
  document.getElementById("splitMethod")?.addEventListener("change", updateSplitParams);
  document.getElementById("btnExportVideo")?.addEventListener("click", doExport);

  document.getElementById("btnClosePreview")?.addEventListener("click", closePreview);
  document.getElementById("previewModal")?.addEventListener("mousedown", (e) => {
    if (e.target.id === "previewModal") closePreview();
  });

  document.getElementById("propTitle")?.addEventListener("input", applyPropEdit);
  document.getElementById("propStart")?.addEventListener("change", applyPropEdit);
  document.getElementById("propEnd")?.addEventListener("change", applyPropEdit);

  const pathInput = document.getElementById("srcPathInput");
  pathInput?.addEventListener("keydown", (e) => {
    if (e.key === "Enter") {
      const v = pathInput.value.trim();
      if (v) {
        importFiles([v]);
        pathInput.value = "";
      }
    }
  });

  // Drag & drop files onto the canvas (Tauri drag-drop event)
  listen("tauri://drag-drop", (e) => {
    const p = e.payload || {};
    if (p.type === "drop" && Array.isArray(p.paths) && p.paths.length) {
      importFiles(p.paths);
    }
  }).catch(() => {
    /* drag-drop event unavailable; other import methods still work */
  });

  initialized = true;
}

/** Replace the graph with segments produced by a split operation. */
export function loadSegments(segments, srcPath = "") {
  return createSegmentNodes(segments, srcPath);
}

/** Current graph (for external inspection). */
export function getGraph() {
  return { nodes: nodes.map((n) => ({ ...n })), wires: wires.map((w) => ({ ...w })) };
}
