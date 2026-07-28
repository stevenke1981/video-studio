/* ════════════════════════════════════════════════════════════
   Video Studio — 聲音複製頁
   本機模式：執行設定的 qwen3tts-rs Voice Clone 命令
   （{reference_audio}/{reference_text}/{text}/{output} 佔位符）。
   API 模式：呼叫設定的線上端點（API Key 只存於 app 設定檔）。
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
  const apiFields = $("voiceApiFields");
  const localFields = $("voiceLocalFields");
  if (apiFields) apiFields.hidden = mode !== "api";
  if (localFields) localFields.hidden = mode !== "local";
}

function collectConfig() {
  return {
    mode: $("voiceMode")?.value || "local",
    api_url: $("voiceApiUrl")?.value || "",
    api_key: $("voiceApiKey")?.value || "",
    model: $("voiceModel")?.value || "",
    local_command: $("voiceLocalCmd")?.value || "",
    local_url: "",
  };
}

async function loadSettings() {
  let s;
  try {
    s = await invoke("get_settings");
  } catch (e) {
    s = { voice_clone: {} };
  }
  const t = s.voice_clone || {};
  if ($("voiceMode")) $("voiceMode").value = t.mode || "local";
  if ($("voiceApiUrl")) $("voiceApiUrl").value = t.api_url || "";
  if ($("voiceApiKey")) $("voiceApiKey").value = t.api_key || "";
  if ($("voiceModel")) $("voiceModel").value = t.model || "";
  if ($("voiceLocalCmd")) $("voiceLocalCmd").value = t.local_command || "";
  setMode(t.mode || "local");
}

async function persistSettings() {
  let s;
  try {
    s = await invoke("get_settings");
  } catch (e) {
    s = {};
  }
  s.voice_clone = collectConfig();
  await invoke("set_settings", { settings: s });
}

function setStatus(msg, kind) {
  const el = $("voiceStatus");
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
  const referenceAudio = $("voiceRefAudio")?.value || "";
  const referenceText = $("voiceRefText")?.value || "";
  const text = $("voiceText")?.value || "";
  if (!text.trim()) {
    setStatus("請輸入要合成的文字", "error");
    return;
  }
  if (!referenceAudio.trim()) {
    setStatus("請提供參考音訊檔路徑", "error");
    return;
  }
  try {
    await persistSettings();
  } catch (e) {
    setStatus("儲存設定失敗：" + errMsg(e), "error");
    return;
  }
  const btn = $("btnVoiceSynth");
  if (btn) {
    btn.disabled = true;
    btn.textContent = "合成中…";
  }
  setStatus("正在複製聲音並合成…", "");
  try {
    const path = await invoke("voice_clone_synthesize", {
      referenceAudio,
      referenceText,
      text,
    });
    currentAudioPath = path;
    const audio = $("voiceAudio");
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
      btn.textContent = "🎤 複製並合成";
    }
  }
}

export function initVoice() {
  if (initialized) return;
  if (!$("voiceView")) return;
  loadSettings();
  $("voiceMode")?.addEventListener("change", (e) => setMode(e.target.value));
  $("btnVoiceSave")?.addEventListener("click", saveSettings);
  $("btnVoiceSynth")?.addEventListener("click", synthesize);
  $("btnVoiceOpenFolder")?.addEventListener("click", async () => {
    if (!currentAudioPath) return;
    try {
      await invoke("open_containing_folder", { path: currentAudioPath });
    } catch (e) {
      setStatus("無法開啟資料夾：" + errMsg(e), "error");
    }
  });
  initialized = true;
}
