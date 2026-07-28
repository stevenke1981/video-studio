/* ════════════════════════════════════════════════════════════
   Video Studio — TTS 語音合成頁
   本機模式：執行設定的 qwen3tts-rs 命令（{text}/{voice}/{output} 佔位符）。
   API 模式：呼叫設定的線上端點（API Key 只存於 app 設定檔，不存 env）。
   ════════════════════════════════════════════════════════════ */

import { invoke, convertFileSrc } from "@tauri-apps/api/core";

let initialized = false;
let currentAudioPath = "";

const $ = (id) => document.getElementById(id);

function errMsg(e) {
  if (e instanceof Error) return e.message;
  if (typeof e === "string") return e;
  if (e && typeof e === "object" && e.message) return String(e.message);
  return String(e);
}

function setMode(mode) {
  const apiFields = $("ttsApiFields");
  const localFields = $("ttsLocalFields");
  if (apiFields) apiFields.hidden = mode !== "api";
  if (localFields) localFields.hidden = mode !== "local";
}

function collectTtsConfig() {
  return {
    mode: $("ttsMode")?.value || "local",
    api_url: $("ttsApiUrl")?.value || "",
    api_key: $("ttsApiKey")?.value || "",
    model: $("ttsModel")?.value || "",
    local_command: $("ttsLocalCmd")?.value || "",
    local_url: "",
  };
}

async function loadSettings() {
  let s;
  try {
    s = await invoke("get_settings");
  } catch (e) {
    s = { tts: {} };
  }
  const t = s.tts || {};
  if ($("ttsMode")) $("ttsMode").value = t.mode || "local";
  if ($("ttsApiUrl")) $("ttsApiUrl").value = t.api_url || "";
  if ($("ttsApiKey")) $("ttsApiKey").value = t.api_key || "";
  if ($("ttsModel")) $("ttsModel").value = t.model || "";
  if ($("ttsLocalCmd")) $("ttsLocalCmd").value = t.local_command || "";
  setMode(t.mode || "local");
}

async function persistSettings() {
  let s;
  try {
    s = await invoke("get_settings");
  } catch (e) {
    s = {};
  }
  s.tts = collectTtsConfig();
  await invoke("set_settings", { settings: s });
}

function setStatus(msg, kind) {
  const el = $("ttsStatus");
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

async function synthesize() {
  const text = $("ttsText")?.value || "";
  const voice = $("ttsVoice")?.value || "";
  if (!text.trim()) {
    setStatus("請輸入要合成的文字", "error");
    return;
  }
  try {
    await persistSettings();
  } catch (e) {
    setStatus("儲存設定失敗：" + errMsg(e), "error");
    return;
  }
  const btn = $("btnTtsSynth");
  if (btn) {
    btn.disabled = true;
    btn.textContent = "合成中…";
  }
  setStatus("正在合成…", "");
  try {
    const path = await invoke("tts_synthesize", { text, voice });
    currentAudioPath = path;
    const audio = $("ttsAudio");
    if (audio) {
      audio.src = convertFileSrc(path);
      audio.play().catch(() => {});
    }
    setStatus("✓ 合成完成：" + path, "ok");
  } catch (e) {
    setStatus("合成失敗：" + errMsg(e), "error");
  } finally {
    if (btn) {
      btn.disabled = false;
      btn.textContent = "🔊 合成語音";
    }
  }
}

export function initTts() {
  if (initialized) return;
  if (!$("ttsView")) return;
  loadSettings();
  $("ttsMode")?.addEventListener("change", (e) => setMode(e.target.value));
  $("btnTtsSave")?.addEventListener("click", saveSettings);
  $("btnTtsSynth")?.addEventListener("click", synthesize);
  $("btnTtsOpenFolder")?.addEventListener("click", async () => {
    if (!currentAudioPath) return;
    try {
      await invoke("open_containing_folder", { path: currentAudioPath });
    } catch (e) {
      setStatus("無法開啟資料夾：" + errMsg(e), "error");
    }
  });
  initialized = true;
}
