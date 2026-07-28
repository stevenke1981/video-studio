# Video Studio 全能影音下載器 (Rust + Tauri 2)

以 Rust + Tauri 2 撰寫的跨平台影音下載器。

## 功能

- **多平台下載** — YouTube、Facebook、Instagram、TikTok、Vimeo、Bilibili 等
- **格式轉換** — MP4、MP3、WAV、WMV、MKV、MOV
- **畫質選擇** — 自動 / 4K / 2K / 1080p / 720p / 480p（優先 H.264 + AAC）
- **字幕下載** — 官方 + AI 自動字幕，多語言優先鏈
- **章節分割** — 依影片章節或描述中的時間戳自動分割
- **時間裁剪** — 指定起始/結束時間下載片段
- **播放清單** — 解析 YouTube 播放清單，勾選式批次下載（分頁 50 項/頁）
- **縮圖預覽** — 下載前預覽影片縮圖
- **即時進度** — 進度條、速度、ETA 即時顯示（Tauri event 推送，不阻塞 UI）
- **工具自動更新** — 自動下載/更新 yt-dlp、FFmpeg、Deno

## 技術棧

| 層級 | 技術 |
|------|------|
| 後端 | Rust (Tauri 2) |
| 前端 | HTML / CSS / JavaScript (無框架) |
| 下載引擎 | yt-dlp (外部程序) |
| 媒體處理 | FFmpeg (外部程序) |
| JS 運行時 | Deno (YouTube 反爬) |
| 打包 | Tauri bundler (NSIS / MSI) |

## 建置需求

- **Rust** (stable toolchain)
- **Node.js 18+** (僅需 npm，前端無建置步驟)
- **Windows**: MSVC Build Tools + WebView2 (Win10/11 內建)

## 快速開始

```bash
# 安裝前端依賴 (僅 @tauri-apps/cli + api)
npm install

# 開發模式 (hot reload)
npm run dev

# 生產建置 (產生安裝程式)
npm run build
```

## 專案結構

```
├── package.json            # npm 設定 (tauri CLI)
├── Cargo.toml              # Rust workspace
├── src/                    # 前端 (plain HTML/CSS/JS)
│   ├── index.html          # 主頁面
│   ├── styles.css          # 深色主題樣式
│   └── main.js             # 前端邏輯 + Tauri API 呼叫
├── src-tauri/              # Rust 後端
│   ├── Cargo.toml          # Rust 依賴
│   ├── tauri.conf.json     # Tauri 設定
│   ├── build.rs
│   ├── capabilities/       # 權限設定
│   └── src/
│       ├── main.rs         # 入口
│       ├── lib.rs          # Tauri app 設定
│       ├── commands.rs     # Tauri commands (前後端橋接)
│       └── backend/
│           ├── mod.rs
│           ├── tools.rs    # 工具管理 (yt-dlp/ffmpeg/deno)
│           ├── downloader.rs # 下載引擎 + 進度解析
│           ├── media.rs    # FFmpeg 章節分割/轉碼
│           └── playlist.rs # 播放清單解析
└── tools/                  # 執行時工具 (gitignored)
```

## 架構設計

```
┌─────────────────────────────────────────────────┐
│  Frontend (HTML/CSS/JS)                         │
│  invoke("command") ──────► Tauri IPC ──────►   │
│  listen("event")   ◄────── Tauri Event ────    │
└─────────────────────────────────────────────────┘
                        │
┌─────────────────────────────────────────────────┐
│  Backend (Rust)                                 │
│  commands.rs  ──► backend/downloader.rs         │
│       │              │                          │
│       │         tokio::spawn_blocking           │
│       │              │                          │
│       │         yt-dlp subprocess               │
│       │              │                          │
│       ◄──── app.emit("download-progress") ──    │
└─────────────────────────────────────────────────┘
```

- 下載在獨立執行緒運行，不阻塞 UI
- 進度透過 Tauri event 即時推送到前端
- 全域 AtomicBool 停止旗標實現取消下載

## 授權

僅供學習研究使用。請遵守各平台服務條款。
