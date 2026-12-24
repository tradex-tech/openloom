# Changelog

All notable changes to OpenLoom are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.1.1] - 2026-12-24

Brand polish, company About card, and documentation update.

### Added
- **Official 45° Flat Woven Brand Logo**: Pure-vector SVG logo (`assets/brand/openloom-logo.svg`), seamless `512×512` PNG, updated multi-size Windows `icon.ico` (`16–256px`), `32×32` & `128×128` app icons, and matching in-app `<OpenLoomLogo />` titlebar mark.
- **About OpenLoom Card (Settings)**: Added a dedicated 3-locale card displaying version `v0.1.1`, `Apache-2.0`, **Tradex CO., LTD. (躍創科技股份有限公司)** publisher attribution, website, GitHub, email, and phone.
- **Compact Hero Banner, Screenshots & Guides**: Added `1280×360` Retina README banner, `1280×640` GitHub Social Preview banner, 8 auto Light/Dark Retina screenshots, Traditional/Simplified Chinese & English READMEs with FAQ/SEO optimization, and 3 practical user guides (`guides/`).

### Fixed
- **API Gateway Card Alignment**: Top-aligned `CopyConfigCard` content so shorter config cards (e.g. `CC Switch`) no longer leave empty vertical gaps.

## [0.1.0] - 2026-12-24

Initial public open-source release by **Tradex CO., LTD. (躍創科技股份有限公司)**.

### Added
- **Hardware-Aware Auto-Tiering Engine**:
  - Windows DXGI GPU probing distinguishing dedicated VRAM vs. WDDM shared system memory.
  - Real-time system-wide GPU VRAM usage telemetry via Win32 PDH (`AdapterLuid`).
  - Intel hybrid CPU P-Core detection (`GetLogicalProcessorInformationEx`) with dual-threading (`-t` / `-tb`) and adaptive batch sizing (`-b` / `-ub`).
  - Automatic MoE hybrid offloading (`--n-cpu-moe N`), Flash Attention (`-fa on`), KV cache quantization (`q8_0`), model golden sampling profiles, and two-stage OOM fallback state machine.
  - Windows Job Object (`JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE`) ensuring zero orphaned `llama-server` processes.
- **Hot-Pluggable `llama.cpp` Engine Manager**:
  - Fetch official GitHub releases with SHA-256 checksum verification, multi-version activation/rollback, and offline `.zip` import modal.
- **Zero-Copy Model Hub & Pre-Flight Fit**:
  - Read-only mounting of local `.gguf` folders plus automatic discovery of existing **Ollama** and **LM Studio** models.
  - Concurrent search across **HuggingFace**, **`hf-mirror`**, and **ModelScope** with repo-grouped single-row aligned variant tables, auxiliary GGUF filtering (`mmproj`, `imatrix`, `projector`, `clip`, `vocab`), and resumable sharded downloads with ETA & error display.
  - 3-stage **L2 HTTP Range Pre-Flight Fit** (`256 KiB → 2 MiB → 8 MiB`) to inspect exact remote GGUF headers before downloading.
- **Dual-Theme Bento Desktop UI**:
  - Unified `48px` frameless custom titlebar with native-feel drag, double-click maximize/restore, window controls, Light/Dark/System themes, and full `zh-TW` / `zh-CN` / `en-US` i18n.
  - Zero-occlusion Chat Studio with collapsible **Projects / Groups** sidebar (drag-and-drop, inline move menu, per-project default System Prompt inheritance, `ON DELETE SET NULL` safety), thinking-block folding, dual-theme syntax-highlighted code blocks, upward Sampling popover, slide-over Engine Logs & Runtime drawers, and live TTFT / Prefill / Decode / VRAM telemetry.
  - Redesigned symmetrical **Hardware & Engines** overview with `ArcGauge`, `BarcodeTickMeter`, tabbed engine manager, and 3-second Quick Local Benchmark.
- **Harness-Grade Local API Gateway**:
  - Unified localhost Axum server (`http://127.0.0.1:11435`) supporting OpenAI (`/v1/chat/completions`, `/v1/completions`, `/v1/embeddings`, `/v1/models`) and Anthropic Messages (`/v1/messages` with `tools`, `tool_use`, `tool_result`, and `thinking` SSE translation).
  - Auto-Wake on incoming API requests, idle VRAM auto-unload countdown, optional API key auth, CORS preflight, and one-click snippets for **OpenCode**, **CC Switch**, **Magpie**, and **Cursor**.
- **Desktop Quality of Life & Open-Source Readiness**:
  - System Tray residency (`Show` / `Unload Model` / `Quit`), single-instance guard, optional local-only HuggingFace token, zero-telemetry rolling logs, CI workflow, and Windows x64 NSIS/MSI release workflow.
