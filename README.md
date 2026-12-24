<p align="center">
  <img alt="OpenLoom × Tradex CO., LTD. — 專為一般筆電打造的本地優先、零遙測桌面 AI 工作室" src="assets/brand/social-preview-1280x640.png" width="100%">
</p>

<h1 align="center">OpenLoom</h1>

<p align="center">
  <b>OpenLoom × 躍創科技股份有限公司（Tradex CO., LTD.）</b><br>
  <strong>繁體中文</strong> | <a href="README.zh-CN.md">简体中文</a> | <a href="README.en.md">English</a>
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/License-Apache--2.0-blue.svg"></a>
  <a href="#快速安裝"><img alt="Platform: Windows x64" src="https://img.shields.io/badge/Platform-Windows%20x64-0078D6.svg"></a>
  <a href="#系統架構"><img alt="Stack: Tauri v2 + Rust + React" src="https://img.shields.io/badge/Stack-Tauri%20v2%20%7C%20Rust%20%7C%20React-orange.svg"></a>
</p>

> **專為一般筆電與個人電腦打造的本地優先、零遙測桌面 AI 運行底座與工作室 —— 自動硬體分層規劃、MoE 混合卸載、熱插拔 `llama.cpp` 引擎，並內建統一的 OpenAI + Anthropic 本地 API 網關。**

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/chat-dark.png">
    <img alt="OpenLoom Windows 本地大模型對話工作室（深色／淺色雙主題、專案群組側邊欄、Rust 程式碼高亮與 TTFT 速度指標）" src="assets/screenshots/chat-light.png" width="100%">
  </picture>
</p>

OpenLoom 由 **[躍創科技股份有限公司（Tradex CO., LTD.）](https://www.tradex-tech.com/)** 開發並開源。**100% 本地運行、零遙測、零硬體指紋上報**，所有模型適配評估皆於本機完成。

---

## 畫面預覽

*以下截圖會自動跟隨你的 GitHub 淺色／深色外觀切換。*

### 模型庫與 Pre-Flight 預演（單行對齊版本表）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/models-dark.png">
  <img alt="OpenLoom GGUF 模型搜尋與 Pre-Flight Fit 下載前預演介面（HuggingFace / ModelScope 分組、量化評級與硬體適配分數）" src="assets/screenshots/models-light.png" width="100%">
</picture>

### 硬體與引擎（對稱即時監控與 3 秒跑分）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/hardware-dark.png">
  <img alt="OpenLoom Intel Arc 核顯即時顯存監控、P-Core 探測與熱插拔 llama.cpp 引擎管理介面" src="assets/screenshots/hardware-light.png" width="100%">
</picture>

### 本地 API 網關（相容 OpenAI 與 Anthropic）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/gateway-dark.png">
  <img alt="OpenLoom 本地 OpenAI 與 Anthropic 相容 API 網關（支援 Cursor、OpenCode、CC Switch、Claude Code 一鍵複製配置）" src="assets/screenshots/gateway-light.png" width="100%">
</picture>

---

## 為什麼選擇 OpenLoom？

一般筆電跑本地大模型時，常卡在「顯存上限誤判、硬碟重複佔用、參數難調」。OpenLoom 把這些繁瑣工作交給底層自動完成：

| 常見痛點 | 一般本地工具 | OpenLoom |
| :--- | :--- | :--- |
| **核顯 / 30B MoE 容易爆顯存或變龜速** | 誤判 WDDM 共享顯存上限，直接 OOM 或掉回純 CPU | 精準偵測 **Intel Arc 核顯與 P-Core**，自動混跑 GPU + RAM 並在 OOM 時自動降檔重試 |
| **硬碟被多套工具重複塞爆** | Ollama、LM Studio 與其他工具各自存一份模型 | **零拷貝唯讀接管**本機資料夾與既有 Ollama / LM Studio 模型，絕不重複佔空間 |
| **抓十幾 GB 模型像開盲盒** | 下載完才發現電腦根本跑不動 | **Pre-Flight Fit** 下載前僅讀 ≤ 8 MiB 檔頭，提前算出精準記憶體配置與體驗評級 |
| **引擎更新總要等主程式發版** | 推理核心綁死在安裝包裡，無法自行回滾 | **熱插拔 `llama.cpp`**，支援 SHA-256 官方一鍵安裝、多版本切換與離線 `.zip` 匯入 |
| **串接 AI 寫程式工具設定麻煩** | 只支援單一協定，閒置時還一直佔著顯存 | 內建 **OpenAI + Anthropic 雙協定**本地網關，支援請求自動喚醒、閒置卸載與一鍵複製配置 |

### 核心能力一覽

| | |
| :--- | :--- |
| **Auto-Tiering 智慧規劃**<br>依 DXGI、即時 PDH 顯存與 P-Core 效能核數自動配置後端、量化 KV Cache 與 MoE 混合卸載，開箱即達最佳速度。 | **聯邦模型庫與預演**<br>整合 HuggingFace、`hf-mirror` 與 ModelScope 搜尋，自動分組量化版本並過濾輔助雜訊檔，支援斷點續傳與下載前預演。 |
| **雙主題 Bento 對話工作室**<br>一體化無邊框標題列、零遮擋閱讀介面、**專案群組側邊欄**（拖曳分類 + 專案級 System Prompt），並即時顯示 TTFT / Decode / VRAM 體檢條。 | **Harness 等級本地 API 網關**<br>固定 `http://127.0.0.1:11435`，完整支援 Tool Calling 與 Thinking 串流，一鍵接入 **Cursor、OpenCode、CC Switch、Claude Code、Magpie**。 |
| **熱插拔引擎與 3 秒跑分**<br>主程式與 `llama.cpp` 徹底解耦，支援一鍵回滾與微基準測試，真實量化 Prefill、Decode 與顯存峰值。 | **100% 本地優先與零遙測**<br>無外部 CDN 資源、本地 SQLite WAL 儲存、零硬體指紋上報，並透過 Windows Job Object 確保關閉時無殘留進程。 |

---

## 常見問題（FAQ）

<details>
<summary><b>沒有 NVIDIA 獨立顯卡（例如 Intel Core Ultra / Arc 核顯筆電）可以順跑本地大模型嗎？</b></summary>

可以。OpenLoom 專為一般筆電優化，會自動識別 Intel Arc 共享顯存上限與 P-Core 效能核，並優先採用 Vulkan 後端與 `q8_0` KV Cache 量化。32GB 記憶體的 Intel Arc 筆電實測可順跑 8B–14B 模型，並透過 MoE 混合卸載運行如 `Qwen3-Coder-30B-A3B` 等大型模型。
</details>

<details>
<summary><b>已經裝了 Ollama 或 LM Studio，使用 OpenLoom 需要重新下載模型嗎？</b></summary>

不需要。在「模型庫」點擊 **掃描本機 + Ollama / LM Studio**，即可直接以**唯讀、零拷貝**方式索引並啟動你原本的模型檔案，不會多佔用硬碟空間，也不會修改或刪除原資料夾內容。
</details>

<details>
<summary><b>如何把 Cursor、Claude Code（CC Switch）或 OpenCode 接到 OpenLoom？</b></summary>

開啟「API 接入」分頁即可一鍵複製設定。OpenLoom 同時提供 OpenAI 相容端點（`http://127.0.0.1:11435/v1`）與 Anthropic Messages 端點（`http://127.0.0.1:11435`），並支援收到請求時自動喚醒模型、閒置自動釋放顯存。詳見 [API 接入教學](guides/API-INTEGRATION.md)。
</details>

<details>
<summary><b>OpenLoom 會上傳我的對話內容或電腦硬體資訊嗎？</b></summary>

絕對不會。OpenLoom 採 **100% 本地優先、零遙測** 設計，所有對話紀錄、專案群組與模型適配計算皆在本機完成，發往 HuggingFace / ModelScope 的搜尋請求也不包含任何硬體資訊。
</details>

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
