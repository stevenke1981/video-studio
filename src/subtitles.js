/* ════════════════════════════════════════════════════════════
   Video Studio — 字幕工具頁
   本機模式：呼叫 qwen3-asr 本機服務（local_url）或執行本機命令
   （local_command，{input}/{output} 佔位符）。
   API 模式：呼叫設定的線上端點（API Key 只存於 app 設定檔）。
   輸出 SRT 文字，可複製。
   ════════════════════════════════════════════════════════════ */

import { invoke } from "@tauri-apps/api/core";

let initialized = false;

const $ = (id) => document.getElementById(id);

function errMsg(e) {
  if (e instanceof Error) return e.message;
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && e.message) return String(e.message);
  return String(e);
}

function setMode(mode) {
  const apiFields = $("subsApiFields");
  const localFields = $("subsLocalFields");
  if (apiFields) apiFields.hidden = mode !== "api";
  if (localFields) localFields.hidden = mode !== "local";
}

function collectConfig() {
  return {
    mode: $("subsMode")?.value || "local",
    api_url: $("subsApiUrl")?.value || "",
    api_key: $("subsApiKey")?.value || "",
    model: $("subsModel")?.value || "",
    local_url: $("subsLocalUrl")?.value || "",
    local_command: $("subsLocalCmd")?.value || "",
  };
}

async function loadSettings() {
  let s;
  try {
    s = await invoke("get_settings");
  } catch (e) {
    s = { subtitles: {} };
  }
  const t = s.subtitles || {};
  if ($("subsMode")) $("subsMode").value = t.mode || "local";
  if ($("subsApiUrl")) $("subsApiUrl").value = t.api_url || "";
  if ($("subsApiKey")) $("subsApiKey").value = t.api_key || "";
  if ($("subsModel")) $("subsModel").value = t.model || "";
  if ($("subsLocalUrl")) $("subsLocalUrl").value = t.local_url || "";
  if ($("subsLocalCmd")) $("subsLocalCmd").value = t.local_command || "";
  setMode(t.mode || "local");
}

async function persistSettings() {
  let s;
  try {
    s = await invoke("get_settings");
  } catch (e) {
    s = {};
  }
  s.subtitles = collectConfig();
  await invoke("set_settings", { settings: s });
}

function setStatus(msg, kind) {
  const el = $("subsStatus");
  if (!el) return;
  el.textContent = msg;
  el.className = "tts-status " + (kind || "");
}

async function saveSettings() {
  try {
    await persistSettings();
    setStatus("設定已儲存", "ok");
  } catch (e) {
    setStatus("儲存設定失敗：" + errMsg(e), "error");
  }
}

async function transcribe() {
  const mediaPath = $("subsMediaPath")?.value || "";
  if (!mediaPath.trim()) {
    setStatus("請提供媒體檔路徑", "error");
    return;
  }
  try {
    await persistSettings();
  } catch (e) {
    setStatus("儲存設定失敗：" + errMsg(e), "error");
    return;
  }
  const btn = $("btnSubsTranscribe");
  if (btn) {
    btn.disabled = true;
    btn.textContent = "轉錄中…";
  }
  setStatus("正在轉錄語音（可能需要一段時間）…", "");
  try {
    const srt = await invoke("asr_transcribe", { mediaPath });
    if ($("subsOutput")) $("subsOutput").value = srt;
    setStatus("✓ 轉錄完成", "ok");
  } catch (e) {
    setStatus("轉錄失敗：" + errMsg(e), "error");
  } finally {
    if (btn) {
      btn.disabled = false;
      btn.textContent = "📝 產生字幕";
    }
  }
}

async function copySrt() {
  const text = $("subsOutput")?.value || "";
  if (!text.trim()) {
    setStatus("沒有可複製的字幕", "error");
    return;
  }
  try {
    await navigator.clipboard.writeText(text);
    setStatus("✓ 已複製到剪貼簿", "ok");
  } catch (e) {
    setStatus("複製失敗：" + errMsg(e), "error");
  }
}

export function initSubtitles() {
  if (initialized) return;
  if (!$("subsView")) return;
  loadSettings();
  $("subsMode")?.addEventListener("change", (e) => setMode(e.target.value));
  $("btnSubsSave")?.addEventListener("click", saveSettings);
  $("btnSubsTranscribe")?.addEventListener("click", transcribe);
  $("btnSubsCopy")?.addEventListener("click", copySrt);
  initialized = true;
}
