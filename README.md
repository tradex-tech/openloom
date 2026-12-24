# OpenLoom

**English** | [繁體中文](README.zh-TW.md) | [简体中文](README.zh-CN.md)

> **A local-first, zero-telemetry desktop AI runtime & studio built for everyday laptops — automatic hardware tiering, MoE hybrid offloading, hot-pluggable `llama.cpp` engines, and a unified OpenAI + Anthropic local API gateway.**

[![License: Apache-2.0](https://img.shields.io/badge/License-Apache--2.0-blue.svg)](LICENSE)
[![Platform: Windows x64](https://img.shields.io/badge/Platform-Windows%20x64-0078D6.svg)](#quick-install)
[![Stack: Tauri v2 + Rust + React](https://img.shields.io/badge/Stack-Tauri%20v2%20%7C%20Rust%20%7C%20React-orange.svg)](#architecture)

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/chat-dark.png">
    <img alt="OpenLoom Chat Studio" src="assets/screenshots/chat-light.png" width="100%">
  </picture>
</p>

OpenLoom is developed and open-sourced by **[Tradex CO., LTD. (躍創科技股份有限公司)](https://www.tradex-tech.com/)**. It runs **100% locally** with zero telemetry, zero hardware fingerprinting, and zero outbound hardware spec reporting.

---

## Screenshots

*All screenshots automatically follow your GitHub Light / Dark appearance.*

### Model Hub & Pre-Flight Fit (Repo-Grouped Aligned Table)
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/models-dark.png">
  <img alt="OpenLoom Model Hub" src="assets/screenshots/models-light.png" width="100%">
</picture>

### Hardware & Engines (Symmetrical Live Telemetry & Quick Benchmark)
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/hardware-dark.png">
  <img alt="OpenLoom Hardware and Engines" src="assets/screenshots/hardware-light.png" width="100%">
</picture>

### Local API Gateway (OpenAI + Anthropic Compatible)
<picture>
  <source media="(prefers-color-scheme: dark)" srcset="assets/screenshots/gateway-dark.png">
  <img alt="OpenLoom Local API Gateway" src="assets/screenshots/gateway-light.png" width="100%">
</picture>

---

## Why OpenLoom?

Most local AI tools struggle on **integrated GPUs with shared WDDM memory** (e.g. Intel Core Ultra + Intel Arc, AMD Radeon iGPUs) and **large MoE models** — either crashing with OOM or falling back to slow CPU execution. OpenLoom fixes that out of the box:

- **Hardware-Aware Auto-Tiering** — Probes Windows DXGI (`DedicatedVideoMemory` vs. `SharedSystemMemory`), live system-wide GPU VRAM usage via PDH, and Intel **P-Core counts** via `GetLogicalProcessorInformationEx`. Automatically selects `Vulkan` / `CUDA` / `CPU`, Flash Attention (`-fa on`), KV cache quantization (`q8_0`), hybrid CPU dual-threading (`-t` / `-tb`), adaptive batch sizing (`-b` / `-ub`), and MoE layer offloading (`--n-cpu-moe N`), with automatic OOM downgrade retries.
- **Hot-Pluggable `llama.cpp` Engine Manager** — Engine binaries are completely decoupled from the app shell. Fetch official releases with SHA-256 verification, switch/rollback versions, or import offline `.zip` bundles.
- **Zero-Copy Model Hub & Pre-Flight Fit** — Mount local `.gguf` folders and reuse existing **Ollama / LM Studio** models read-only without duplicating files. Search **HuggingFace**, **`hf-mirror`**, and **ModelScope** with repo-grouped single-row aligned variant tables, auxiliary GGUF filtering (`mmproj` / `imatrix` / `vocab`), resumable downloads, and **L2 HTTP Range Pre-Flight preview** (parses remote GGUF headers in ≤ 8 MiB before downloading).
- **Dual-Theme Bento Chat Studio** — Frameless custom titlebar, zero-occlusion message viewport, **Projects / Groups** sidebar (with drag-and-drop, move menu, and per-project default System Prompt inheritance), thinking-block rendering, dual-theme syntax-highlighted code blocks, live TTFT / Prefill / Decode / VRAM telemetry badges, and a 3-second Quick Local Benchmark.
- **Harness-Grade Local API Gateway** — Serves both **OpenAI** (`/v1/chat/completions`, `/v1/completions`, `/v1/embeddings`, `/v1/models`) and **Anthropic Messages** (`/v1/messages`, including `tools`, `tool_use`, `tool_result`, and `thinking` SSE translation) on `http://127.0.0.1:11435`. Includes **Auto-Wake**, idle VRAM auto-unload, optional API key, CORS support, and one-click snippets for **OpenCode**, **CC Switch**, **Magpie**, and **Cursor**.
- **Privacy First** — 100% offline-capable UI (no external CDN fonts/assets), SQLite WAL local storage, and zero telemetry.

---

## Quick Install

### Windows 10/11 (x64)

Download the latest installer from **[GitHub Releases](https://github.com/tradex-tech/openloom/releases)**:

- `OpenLoom_0.1.0_x64-setup.exe` (NSIS installer, recommended)
- `OpenLoom_0.1.0_x64_en-US.msi` (MSI enterprise installer)

### First Run (3 Steps)

1. Open **Hardware & Engines** → click **Fetch Official Releases** to install `llama.cpp` (or import an offline `.zip`).
2. Open **Models** → scan your local folders / Ollama / LM Studio, or search & preview GGUF models with **Pre-Flight Fit**.
3. Click the **top-right status pill** from any page → select a model and click **Start Model**.

---

## User Guides

- **[Quickstart Guide](guides/QUICKSTART.md)** — Engine setup, reusing Ollama / LM Studio libraries, Pre-Flight preview, and organizing chats into Projects.
- **[API Integration Guide](guides/API-INTEGRATION.md)** — Connect **Cursor**, **OpenCode**, **CC Switch / Claude Code**, and **Magpie** to `http://127.0.0.1:11435` with Auto-Wake & System Tray residency.
- **[Intel Arc & MoE Tuning Guide](guides/INTEL-ARC-TUNING.md)** — Get maximum speed on Intel Core Ultra laptops (WDDM shared memory override, P-Core threading, and running 30B MoE models smoothly on 32GB RAM).

---

## Build from Source

### Prerequisites

- Node.js 22+ & `pnpm` 10+
- Rust stable toolchain (MSVC on Windows)
- Visual Studio Build Tools (C++ desktop workload)

### Commands

```bash
# Install frontend dependencies
pnpm install

# Launch desktop app in dev mode
pnpm tauri dev

# Verify frontend & Rust workspace
pnpm typecheck
pnpm test
pnpm build
cargo clippy --workspace -- -D warnings
cargo test --workspace

# Build Windows Release executable & installers (.exe / .msi)
pnpm tauri build
```

---

## Architecture

OpenLoom follows a strict unidirectional **3-Crate Cargo Workspace** paired with a **Feature-Sliced React 19** frontend:

```text
openloom/
├── crates/
│   ├── openloom-core/      # Pure domain logic: GGUF parser, Auto-Tiering planner, ModelProfile, fit scoring, TS bindings (ts-rs)
│   └── openloom-runtime/   # Hardware probing (DXGI/PDH/P-Core), EngineRegistry, Hub/Pre-Flight, Axum Gateway, SQLite WAL store
├── src-tauri/              # Thin Tauri v2 shell: IPC commands, System Tray, single-instance guard, Job Object lifecycle
└── src/                    # Feature-Sliced React 19 + TypeScript (strict) + Tailwind v4 + Zustand + i18next (zh-TW / zh-CN / en-US)
```

---

## Roadmap

| Version | Highlights |
| :--- | :--- |
| **v0.1.0** *(Released)* | Windows x64 hardware-aware Auto-Tiering, hot-pluggable `llama.cpp`, MoE hybrid offloading & OOM recovery, zero-copy Model Hub + Pre-Flight Fit, Dual-Theme Bento UI with Chat Projects/Groups, OpenAI + Anthropic local gateway |
| **v0.2** | Multi-model serial comparison benchmark, local image studio (background removal, upscaling, diffusion), speculative decoding / `ik_llama.cpp`, macOS & Linux support |
| **v0.3** | Local knowledge base (RAG), sandboxed folder agents & MCP tooling, additional runtime backends |

---

## Contributing & Security

- Please read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request.
- To report security vulnerabilities privately, see [SECURITY.md](SECURITY.md).

---

## Commercial & Enterprise Support

OpenLoom is maintained by **Tradex CO., LTD. (躍創科技股份有限公司)**. For enterprise editions, private deployment, team governance, custom integrations, or commercial licensing inquiries:

- **Website**: https://www.tradex-tech.com/
- **Email**: [service@tradex-tech.com](mailto:service@tradex-tech.com)
- **Phone**: +886-2-7742-0441 (`02-7742-0441`)

---

## License & Trademarks

- Source code is licensed under the **[Apache License 2.0](LICENSE)**. See [NOTICE](NOTICE) for copyright attribution.
- The **OpenLoom** and **Tradex** names, logos, and brand marks are trademarks of **Tradex CO., LTD. (躍創科技股份有限公司)** and are not granted under the Apache-2.0 license.
