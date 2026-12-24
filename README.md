# OpenLoom

**繁體中文** | [简体中文](README.zh-CN.md) | [English](README.en.md)

> **專為一般筆電與個人電腦打造的本地優先、零遙測桌面 AI 運行底座與工作室 —— 自動硬體分層規劃、MoE 混合卸載、熱插拔 `llama.cpp` 引擎，並內建統一的 OpenAI + Anthropic 本地 API 網關。**

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](LICENSE)
[![Platform: Windows x64](https://img.shields.io/badge/Platform-Windows%20x64-0078D6.svg)](#快速安裝)
[![Stack: Tauri v2 + Rust + React](https://img.shields.io/badge/Stack-Tauri%20v2%20%7C%20Rust%20%7C%20React-orange.svg)](#系統架構)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/chat-dark.png">
    <img alt="OpenLoom 對話工作室" src="assets/screenshots/chat-light.png" width="100%">
  </picture>
</p>

OpenLoom 由 **[躍創科技股份有限公司（Tradex CO., LTD.）](https://www.tradex-tech.com/)** 開發並開源。**100% 本地運行、零遙測、零硬體指紋上報**，所有模型適配評估皆於本機完成。

---

## 畫面預覽

*以下截圖會自動跟隨你的 GitHub 淺色／深色外觀切換。*

### 模型庫與 Pre-Flight 預演（單行對齊版本表）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/models-dark.png">
  <img alt="OpenLoom 模型庫" src="assets/screenshots/models-light.png" width="100%">
</picture>

### 硬體與引擎（對稱即時監控與 3 秒跑分）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/hardware-dark.png">
  <img alt="OpenLoom 硬體與引擎" src="assets/screenshots/hardware-light.png" width="100%">
</picture>

### 本地 API 網關（相容 OpenAI 與 Anthropic）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/gateway-dark.png">
  <img alt="OpenLoom 本地 API 網關" src="assets/screenshots/gateway-light.png" width="100%">
</picture>

---

## 為什麼選擇 OpenLoom？

多數本地 AI 工具在面對 **核顯共享顯存（WDDM）**（如 Intel Core Ultra + Intel Arc、AMD Radeon 核顯）與 **大型 MoE（混合專家）模型** 時，常出現「硬體明明跑得動，卻直接 OOM 或掉回純 CPU 龜速」的問題。OpenLoom 專為解決這些痛點而設計：

- **硬體感知 Auto-Tiering 智慧規劃**：在 Windows 透過 DXGI 精準區分專用顯存與 WDDM 共享顯存上限，透過 PDH 讀取即時全系統 GPU 顯存佔用，並以 `GetLogicalProcessorInformationEx` 偵測 Intel **P-Core 效能核數**。自動配置 `Vulkan` / `CUDA` / `CPU`、Flash Attention (`-fa on`)、KV Cache 量化 (`q8_0`)、雙執行緒 (`-t` / `-tb`)、動態 batch (`-b` / `-ub`) 與 MoE 混合卸載 (`--n-cpu-moe N`)，遇 OOM 自動降檔重試。
- **熱插拔 `llama.cpp` 推理引擎**：引擎執行檔與主程式徹底解耦，支援抓取官方版本（含 SHA-256 校驗）、多版本切換／回滾與離線 `.zip` 匯入。
- **零拷貝模型庫 ＋ Pre-Flight Fit 下載前預演**：掛載任意本機 `.gguf` 資料夾並**唯讀複用**既有 **Ollama / LM Studio** 模型（絕不雙倍佔用硬碟）。整合 **HuggingFace**、**`hf-mirror`** 與 **ModelScope** 搜尋，依作者／倉庫分組並以單行對齊表格呈現各量化版本（自動過濾 `mmproj` / `imatrix` / `vocab` 等非主模型輔助檔），支援斷點續傳與 **L2 HTTP Range 遠端檔頭預演**（下載前僅讀 ≤ 8 MiB 即預測三段記憶體分配）。
- **雙主題 Bento 對話工作室**：一體化無邊框自訂標題列、零遮擋閱讀式對話介面、**專案／群組（Projects / Groups）側邊欄**（支援拖曳整理、一鍵移動與專案級預設 System Prompt 繼承）、思考區塊折疊、雙主題程式碼語法高亮、即時 TTFT / Prefill / Decode / VRAM 體檢條，以及一鍵 3 秒微基準跑分。
- **Harness 等級本地 API 網關**：於 `http://127.0.0.1:11435` 同時提供 **OpenAI**（`/v1/chat/completions`、`/v1/completions`、`/v1/embeddings`、`/v1/models`）與 **Anthropic Messages**（`/v1/messages`，完整支援 `tools`、`tool_use`、`tool_result` 與 `thinking` SSE 轉換）。支援請求自動喚醒（Auto-Wake）、閒置自動釋放顯存、可選 API Key、CORS，並附 **OpenCode / CC Switch / Magpie / Cursor** 一鍵複製配置。
- **極致隱私與離線優先**：UI 零外部 CDN 字型或資源依賴，本地 SQLite WAL 儲存，零資料外傳。

---

## 快速安裝

### Windows 10/11（x64）

前往 **[GitHub Releases](https://github.com/tradex-tech/openloom/releases)** 下載最新版本：

- `OpenLoom_0.1.0_x64-setup.exe`（NSIS 安裝檔，推薦一般使用者）
- `OpenLoom_0.1.0_x64_en-US.msi`（MSI 安裝檔，適合企業環境部署）

### 三步驟快速上手

1. 進入 **硬體與引擎** → 點擊 **取得官方最新版本** 安裝 `llama.cpp`（或匯入離線 `.zip`）。
2. 進入 **模型庫** → 掃描本機資料夾 / Ollama / LM Studio，或搜尋遠端 GGUF 並使用 **下載前預演**。
3. 在任何頁面點擊 **右上角模型狀態膠囊** → 選擇模型並按下 **一鍵啟動模型**。

---

## 使用教學

- **[快速上手指南（英文）](guides/QUICKSTART.md)** — 引擎安裝、零拷貝複用 Ollama / LM Studio、Pre-Flight 預演與專案群組對話整理。
- **[外部工具 API 接入教學（英文）](guides/API-INTEGRATION.md)** — 連接 **Cursor**、**OpenCode**、**CC Switch / Claude Code** 與 **Magpie** 至 `http://127.0.0.1:11435`。
- **[Intel Arc 核顯與 MoE 調校指南（英文）](guides/INTEL-ARC-TUNING.md)** — Intel Core Ultra 筆電最佳化實戰（共享顯存覆寫、P-Core 雙執行緒與 30B MoE 順跑技巧）。

---

## 從原始碼建置

### 環境需求

- Node.js 22+ 與 `pnpm` 10+
- Rust stable 工具鏈（Windows 使用 MSVC）
- Visual Studio Build Tools（C++ 桌面開發工作負載）

### 常用指令

```bash
# 安裝前端相依套件
pnpm install

# 以開發模式啟動桌面應用
pnpm tauri dev

# 執行完整前端與 Rust 品質檢查
pnpm typecheck
pnpm test
pnpm build
cargo clippy --workspace -- -D warnings
cargo test --workspace

# 打包 Windows Release 執行檔與安裝包（.exe / .msi）
pnpm tauri build
```

---

## 系統架構

OpenLoom 採用嚴格單向依賴的 **三層 Cargo Workspace** 搭配 **Feature-Sliced React 19** 前端：

```text
openloom/
├── crates/
│   ├── openloom-core/      # 純核心領域邏輯：GGUF 解析、Auto-Tiering 規劃、黃金採樣表、適配打分、TS 型別匯出（ts-rs）
│   └── openloom-runtime/   # 硬體探測（DXGI/PDH/P-Core）、EngineRegistry、模型搜尋與預演、Axum 網關、SQLite WAL 儲存
├── src-tauri/              # 薄層 Tauri v2 殼層：IPC 指令、系統匣常駐、單實例保護、Windows Job Object 進程守護
└── src/                    # Feature-Sliced React 19 + TypeScript (strict) + Tailwind v4 + Zustand + i18next（繁中 / 簡中 / 英文）
```

---

## 版本路線圖

| 版本 | 重點項目 |
| :--- | :--- |
| **v0.1.0**（已發布） | Windows x64 硬體感知 Auto-Tiering、熱插拔 `llama.cpp`、MoE 混合卸載與 OOM 自癒、零拷貝模型庫 ＋ Pre-Flight Fit、雙主題 Bento UI（含對話專案群組）、OpenAI + Anthropic 本地 API 網關 |
| **v0.2** | 單機串行多模型同題對比評測、本地免費修圖／生圖工坊（去背、放大、擴散模型）、投機解碼 / `ik_llama.cpp`、macOS 與 Linux 支援 |
| **v0.3** | 本地知識庫（RAG）、資料夾沙盒 Agent 與 MCP 擴充、更多推理引擎後端 |

---

## 貢獻與資安回報

- 提交 Issue 或 Pull Request 前，請先閱讀 [CONTRIBUTING.md](CONTRIBUTING.md)。
- 發現安全性漏洞請透過私密管道聯繫我們，詳見 [SECURITY.md](SECURITY.md)。

---

## 企業版與商業合作

OpenLoom 由 **躍創科技股份有限公司（Tradex CO., LTD.）** 維護與開發。若貴公司需要企業團隊版、私有化部署、權限治理、客製化整合或商業授權服務，歡迎與我們聯繫：

- **官方網站**：https://www.tradex-tech.com/
- **電子信箱**：[service@tradex-tech.com](mailto:service@tradex-tech.com)
- **聯絡電話**：`02-7742-0441`（`+886-2-7742-0441`）

---

## 授權與商標聲明

- 本專案原始碼採用 **[Apache License 2.0](LICENSE)** 授權；版權歸屬詳見 [NOTICE](NOTICE)。
- **`OpenLoom`** 與 **`Tradex`（躍創科技）** 之名稱、標誌與品牌識別屬 **躍創科技股份有限公司** 商標權範圍，不包含於 Apache-2.0 授權之內。
