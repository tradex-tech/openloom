# OpenLoom

[English](README.md) | [繁體中文](README.zh-TW.md) | **简体中文**

> **专为普通笔记本与个人电脑打造的本地优先、零遥测桌面 AI 运行底座与工作室 —— 自动硬件分层规划、MoE 混合卸载、热插拔 `llama.cpp` 引擎，并内置统一的 OpenAI + Anthropic 本地 API 网关。**

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](LICENSE)
[![Platform: Windows x64](https://img.shields.io/badge/Platform-Windows%20x64-0078D6.svg)](#快速安装)
[![Stack: Tauri v2 + Rust + React](https://img.shields.io/badge/Stack-Tauri%20v2%20%7C%20Rust%20%7C%20React-orange.svg)](#系统架构)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/chat-dark.png">
    <img alt="OpenLoom 对话工作室" src="assets/screenshots/chat-light.png" width="100%">
  </picture>
</p>

OpenLoom 由 **[跃创科技股份有限公司（Tradex CO., LTD.）](https://www.tradex-tech.com/)** 开发并开源。**100% 本地运行、零遥测、零硬件指纹上报**，所有模型适配评分均在本机完成。

---

## 界面预览

*以下截图会自动跟随你的 GitHub 浅色／深色外观切换。*

### 模型库与 Pre-Flight 预演（单行对齐版本表）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/models-dark.png">
  <img alt="OpenLoom 模型库" src="assets/screenshots/models-light.png" width="100%">
</picture>

### 硬件与引擎（对称实时监控与 3 秒跑分）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/hardware-dark.png">
  <img alt="OpenLoom 硬件与引擎" src="assets/screenshots/hardware-light.png" width="100%">
</picture>

### 本地 API 网关（兼容 OpenAI 与 Anthropic）
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/gateway-dark.png">
  <img alt="OpenLoom 本地 API 网关" src="assets/screenshots/gateway-light.png" width="100%">
</picture>

---

## 为什么选择 OpenLoom？

多数本地 AI 工具在面对 **核显共享显存（WDDM）**（如 Intel Core Ultra + Intel Arc、AMD Radeon 核显）与 **大型 MoE（混合专家）模型** 时，常出现“硬件明明跑得动，却直接 OOM 或掉回纯 CPU 龟速”的问题。OpenLoom 专为解决这些痛点而设计：

- **硬件感知 Auto-Tiering 智能规划**：在 Windows 通过 DXGI 精准区分专用显存与 WDDM 共享显存上限，通过 PDH 读取实时全系统 GPU 显存占用，并通过 `GetLogicalProcessorInformationEx` 探测 Intel **P-Core 性能核数**。自动配置 `Vulkan` / `CUDA` / `CPU`、Flash Attention (`-fa on`)、KV Cache 量化 (`q8_0`)、双线程 (`-t` / `-tb`)、动态 batch (`-b` / `-ub`) 与 MoE 混合卸载 (`--n-cpu-moe N`)，遇 OOM 自动降档重试。
- **热插拔 `llama.cpp` 推理引擎**：引擎二进制与主程序彻底解耦，支持拉取官方版本（含 SHA-256 校验）、多版本切换／回滚与离线 `.zip` 导入。
- **零拷贝模型库 ＋ Pre-Flight Fit 下载前预演**：挂载任意本地 `.gguf` 文件夹并**只读复用**已有 **Ollama / LM Studio** 模型（绝不双倍占用硬盘）。内置 **HuggingFace**、**`hf-mirror`** 与 **ModelScope（魔搭）** 并发搜索，按作者／仓库分组并以单行对齐表格呈现各量化版本（自动过滤 `mmproj` / `imatrix` / `vocab` 等辅助文件），支持断点续传与 **L2 HTTP Range 远端文件头预演**（下载前仅读 ≤ 8 MiB 即可预测三段内存分配）。
- **双主题 Bento 对话工作室**：一体化无边框自定义标题栏、零遮挡阅读式对话界面、**项目／分组（Projects / Groups）侧边栏**（支持拖拽整理、一键移动与项目级默认 System Prompt 继承）、思考区块折叠、双主题代码语法高亮、实时 TTFT / Prefill / Decode / VRAM 体检条，以及一键 3 秒微基准跑分。
- **Harness 等级本地 API 网关**：在 `http://127.0.0.1:11435` 同时提供 **OpenAI**（`/v1/chat/completions`、`/v1/completions`、`/v1/embeddings`、`/v1/models`）与 **Anthropic Messages**（`/v1/messages`，完整支持 `tools`、`tool_use`、`tool_result` 与 `thinking` SSE 转换）。支持请求自动唤醒（Auto-Wake）、空闲自动释放显存、可选 API Key、CORS，并附 **OpenCode / CC Switch / Magpie / Cursor** 一键复制配置。
- **极致隐私与离线优先**：UI 零外部 CDN 字体或资源依赖，本地 SQLite WAL 存储，零数据外传。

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
