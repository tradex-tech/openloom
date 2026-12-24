<p align="center">
  <img alt="OpenLoom × Tradex CO., LTD. — 专为普通笔记本打造的本地优先、零遥测桌面 AI 工作室" src="assets/brand/social-preview-1280x640.png" width="100%">
</p>

<h1 align="center">OpenLoom</h1>

<p align="center">
  <b>OpenLoom × 跃创科技股份有限公司（Tradex CO., LTD.）</b><br>
  <a href="README.md">繁體中文</a> | <strong>简体中文</strong> | <a href="README.en.md">English</a>
</p>

<p align="center">
  <a href="LICENSE"><img alt="License: Apache-2.0" src="https://img.shields.io/badge/License-Apache--2.0-blue.svg"></a>
  <a href="#快速安装"><img alt="Platform: Windows x64" src="https://img.shields.io/badge/Platform-Windows%20x64-0078D6.svg"></a>
  <a href="#系统架构"><img alt="Stack: Tauri v2 + Rust + React" src="https://img.shields.io/badge/Stack-Tauri%20v2%20%7C%20Rust%20%7C%20React-orange.svg"></a>
</p>

> **专为普通笔记本与个人电脑打造的本地优先、零遥测桌面 AI 运行底座与工作室 —— 自动硬件分层规划、MoE 混合卸载、热插拔 `llama.cpp` 引擎，并内置统一的 OpenAI + Anthropic 本地 API 网关。**

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/chat-dark.png">
    <img alt="OpenLoom Windows 本地大模型对话工作室（深色／浅色双主题、项目分组侧边栏、Rust 代码高亮与 TTFT 速度指标）" src="assets/screenshots/chat-light.png" width="100%">
  </picture>
</p>

OpenLoom 由 **[跃创科技股份有限公司（Tradex CO., LTD.）](https://www.tradex-tech.com/)** 开发并开源。**100% 本地运行、零遥测、零硬件指纹上报**，所有模型适配评分均在本机完成。

---

## 界面预览

*以下截图会自动跟随你的 GitHub 浅色／深色外观切换。*

### 模型库与 Pre-Flight 预演（单行对齐版本表）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/models-dark.png">
  <img alt="OpenLoom GGUF 模型搜索与 Pre-Flight Fit 下载前预演界面（HuggingFace / ModelScope 分组、量化评级与硬件适配评分）" src="assets/screenshots/models-light.png" width="100%">
</picture>

### 硬件与引擎（对称实时监控与 3 秒跑分）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/hardware-dark.png">
  <img alt="OpenLoom Intel Arc 核显实时显存监控、P-Core 探测与热插拔 llama.cpp 引擎管理界面" src="assets/screenshots/hardware-light.png" width="100%">
</picture>

### 本地 API 网关（兼容 OpenAI 与 Anthropic）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/gateway-dark.png">
  <img alt="OpenLoom 本地 OpenAI 与 Anthropic 兼容 API 网关（支持 Cursor、OpenCode、CC Switch、Claude Code 一键复制配置）" src="assets/screenshots/gateway-light.png" width="100%">
</picture>

---

## 为什么选择 OpenLoom？

普通笔记本跑本地大模型时，常卡在“显存上限误判、硬盘重复占用、参数难调”。OpenLoom 把这些繁琐工作交给底层自动完成：

| 常见痛点 | 一般本地工具 | OpenLoom |
| :--- | :--- | :--- |
| **核显 / 30B MoE 容易爆显存或变龟速** | 误判 WDDM 共享显存上限，直接 OOM 或掉回纯 CPU | 精准探测 **Intel Arc 核显与 P-Core**，自动混跑 GPU + RAM 并在 OOM 时自动降档重试 |
| **硬盘被多套工具重复塞爆** | Ollama、LM Studio 与其他工具各自存一份模型 | **零拷贝只读接管**本地文件夹与已有 Ollama / LM Studio 模型，绝不重复占空间 |
| **下十几 GB 模型像开盲盒** | 下载完才发现电脑根本跑不动 | **Pre-Flight Fit** 下载前仅读 ≤ 8 MiB 文件头，提前算出精准内存分配与体验评级 |
| **引擎更新总要等主程序发版** | 推理核心绑死在安装包里，无法自行回滚 | **热插拔 `llama.cpp`**，支持 SHA-256 官方一键安装、多版本切换与离线 `.zip` 导入 |
| **串接 AI 编程工具配置麻烦** | 只支持单一协议，空闲时还一直占着显存 | 内置 **OpenAI + Anthropic 双协议**本地网关，支持请求自动唤醒、空闲卸载与一键复制配置 |

### 核心能力一览

| | |
| :--- | :--- |
| **Auto-Tiering 智能规划**<br>依 DXGI、实时 PDH 显存与 P-Core 性能核数自动配置后端、量化 KV Cache 与 MoE 混合卸载，开箱即达最佳速度。 | **联邦模型库与预演**<br>整合 HuggingFace、`hf-mirror` 与 ModelScope 魔搭搜索，自动分组量化版本并过滤辅助杂讯文件，支持断点续传与下载前预演。 |
| **双主题 Bento 对话工作室**<br>一体化无边框标题栏、零遮挡阅读界面、**项目分组侧边栏**（拖拽分类 + 项目级 System Prompt），并实时显示 TTFT / Decode / VRAM 体检条。 | **Harness 等级本地 API 网关**<br>固定 `http://127.0.0.1:11435`，完整支持 Tool Calling 与 Thinking 流式输出，一键接入 **Cursor、OpenCode、CC Switch、Claude Code、Magpie**。 |
| **热插拔引擎与 3 秒跑分**<br>主程序与 `llama.cpp` 彻底解耦，支持一键回滚与微基准测试，真实量化 Prefill、Decode 与显存峰值。 | **100% 本地优先与零遥测**<br>无外部 CDN 资源、本地 SQLite WAL 存储、零硬件指纹上报，并通过 Windows Job Object 确保关闭时无残留进程。 |

---

## 常见问题（FAQ）

<details>
<summary><b>没有 NVIDIA 独立显卡（如 Intel Core Ultra / Arc 核显笔记本）可以顺跑本地大模型吗？</b></summary>

可以。OpenLoom 专为普通笔记本优化，自动识别 Intel Arc 共享显存上限与 P-Core 性能核，优先采用 Vulkan 后端与 `q8_0` KV Cache 量化。32GB 内存的 Intel Arc 笔记本实测可流畅运行 8B–14B 模型，并通过 MoE 混合卸载运行如 `Qwen3-Coder-30B-A3B` 等大模型。
</details>

<details>
<summary><b>已经装了 Ollama 或 LM Studio，使用 OpenLoom 需要重新下载模型吗？</b></summary>

不需要。在“模型库”点击 **扫描本地 + Ollama / LM Studio**，即可直接以**只读、零拷贝**方式索引并启动你原本的模型文件，不会多占用硬盘空间，也不会修改或删除原文件夹内容。
</details>

<details>
<summary><b>如何把 Cursor、Claude Code（CC Switch）或 OpenCode 接到 OpenLoom？</b></summary>

打开“API 接入”分页即可一键复制配置。OpenLoom 同时提供 OpenAI 兼容端点（`http://127.0.0.1:11435/v1`）与 Anthropic Messages 端点（`http://127.0.0.1:11435`），并支持收到请求时自动唤醒模型、空闲自动释放显存。详见 [API 接入指南](guides/API-INTEGRATION.md)。
</details>

<details>
<summary><b>OpenLoom 会上传我的对话内容或电脑硬件信息吗？</b></summary>

绝对不会。OpenLoom 采用 **100% 本地优先、零遥测** 设计，所有对话记录、项目分组与模型适配计算均在本机完成，发往 HuggingFace / ModelScope 的搜索请求也不包含任何硬件信息。
</details>

---

## 快速安装

### Windows 10/11（x64）

前往 **[GitHub Releases](https://github.com/tradex-tech/openloom/releases)** 下载最新版本：

- `OpenLoom_0.1.0_x64-setup.exe`（NSIS 安装包，推荐普通用户）
- `OpenLoom_0.1.0_x64_en-US.msi`（MSI 安装包，适合企业环境部署）

### 三步快速上手

1. 进入 **硬件与引擎** → 点击 **获取官方最新版本** 安装 `llama.cpp`（或导入离线 `.zip`）。
2. 进入 **模型库** → 扫描本地文件夹 / Ollama / LM Studio，或搜索远端 GGUF 并使用 **下载前预演**。
3. 在任意页面点击 **右上角模型状态胶囊** → 选择模型并点击 **一键启动模型**。

---

## 使用指南

- **[快速上手指南（英文）](guides/QUICKSTART.md)** — 引擎安装、零拷贝复用 Ollama / LM Studio、Pre-Flight 预演与项目分组对话整理。
- **[外部工具 API 接入指南（英文）](guides/API-INTEGRATION.md)** — 连接 **Cursor**、**OpenCode**、**CC Switch / Claude Code** 与 **Magpie** 至 `http://127.0.0.1:11435`。
- **[Intel Arc 核显与 MoE 调优指南（英文）](guides/INTEL-ARC-TUNING.md)** — Intel Core Ultra 笔记本优化实战（共享显存覆写、P-Core 双线程与 30B MoE 流畅运行技巧）。

---

## 从源码构建

### 环境要求

- Node.js 22+ 与 `pnpm` 10+
- Rust stable 工具链（Windows 使用 MSVC）
- Visual Studio Build Tools（C++ 桌面开发工作负载）

### 常用命令

```bash
# 安装前端依赖
pnpm install

# 以开发模式启动桌面应用
pnpm tauri dev

# 执行完整前端与 Rust 质量检查
pnpm typecheck
pnpm test
pnpm build
cargo clippy --workspace -- -D warnings
cargo test --workspace

# 打包 Windows Release 可执行文件与安装包（.exe / .msi）
pnpm tauri build
```

---

## 系统架构

OpenLoom 采用严格单向依赖的 **三层 Cargo Workspace** 搭配 **Feature-Sliced React 19** 前端：

```text
openloom/
├── crates/
│   ├── openloom-core/      # 纯核心领域逻辑：GGUF 解析、Auto-Tiering 规划、黄金采样表、适配打分、TS 类型导出（ts-rs）
│   └── openloom-runtime/   # 硬件探测（DXGI/PDH/P-Core）、EngineRegistry、模型搜索与预演、Axum 网关、SQLite WAL 存储
├── src-tauri/              # 薄层 Tauri v2 壳层：IPC 命令、系统托盘常驻、单实例保护、Windows Job Object 进程守护
└── src/                    # Feature-Sliced React 19 + TypeScript (strict) + Tailwind v4 + Zustand + i18next（繁中 / 简中 / 英文）
```

---

## 版本路线图

| 版本 | 重点内容 |
| :--- | :--- |
| **v0.1.0**（已发布） | Windows x64 硬件感知 Auto-Tiering、热插拔 `llama.cpp`、MoE 混合卸载与 OOM 自愈、零拷贝模型库 ＋ Pre-Flight Fit、双主题 Bento UI（含对话项目分组）、OpenAI + Anthropic 本地 API 网关 |
| **v0.2** | 单机串行多模型同题对比评测、本地免费修图／生图工坊（去背、放大、扩散模型）、投机解码 / `ik_llama.cpp`、macOS 与 Linux 支持 |
| **v0.3** | 本地知识库（RAG）、文件夹沙盒 Agent 与 MCP 扩展、更多推理引擎后端 |

---

## 贡献与安全报告

- 提交 Issue 或 Pull Request 前，请先阅读 [CONTRIBUTING.md](CONTRIBUTING.md)。
- 发现安全漏洞请通过私密渠道联系我们，详见 [SECURITY.md](SECURITY.md)。

---

## 企业版与商业合作

OpenLoom 由 **跃创科技股份有限公司（Tradex CO., LTD.）** 维护与开发。若贵公司需要企业团队版、私有化部署、权限治理、定制集成或商业授权服务，欢迎与我们联系：

- **官方网站**：https://www.tradex-tech.com/
- **电子邮箱**：[service@tradex-tech.com](mailto:service@tradex-tech.com)
- **联系电话**：`+886-2-7742-0441`（`02-7742-0441`）

---

## 许可与商标声明

- 本项目源代码采用 **[Apache License 2.0](LICENSE)** 许可；版权归属详见 [NOTICE](NOTICE)。
- **`OpenLoom`** 与 **`Tradex`（跃创科技）** 的名称、标识与品牌识别属 **跃创科技股份有限公司** 商标权范围，不包含于 Apache-2.0 许可之内。
