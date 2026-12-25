# Changelog

All notable changes to OpenLoom are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.2.2] - 2026-12-25

**Expanded Image Ecosystem, Normalized Model Hub & Studio Polish**: grows the Studio Catalog and live LMArena Image & Edit rankings board from 3 to **11 ungated, verified open-weight models** (14 Studio catalog kits), normalizes the Model Hub across domains, adds resumable Studio download startup hydration with full disk cleanup, and delivers live `sd-cli` progress & smarter GPU offloading.

### Added
- **8 New Verified Studio & LMArena Image/Edit Models (11 ranked total, 14 catalog kits)**:
  - `Qwen-Image-2.1` (Q4_K + Qwen3-VL-8B + mmproj + isolated v2.1 VAE)
  - `Qwen-Image-Edit (2511)` & `Qwen-Image (2512)` (reuse existing shared Qwen2.5-VL & VAE pool)
  - `FLUX.2 [klein] 4B` (Apache-2.0, 4-step, shares `Qwen3-4B` with Z-Image-Turbo) & `FLUX.2 [klein] 9B` (4-step, shares FLUX.2 VAE)
  - `FLUX.2 [dev]` (flagship dual-role model with Mistral Small 3.2 & FLUX.2 VAE)
  - `FLUX.1 Kontext [dev]` & `FLUX.1 [dev]` (reuse existing shared FLUX.1 companion pool)
  - Existing unranked Studio kits (`FLUX.1-schnell`, `SDXL 1.0`, `SDXL-Turbo`) remain inline at the bottom of the rankings table (`Classic` badge, `—` scores).
- **Dual-Role Instruction Editing**: `Qwen-Image-2.1` and all `FLUX.2` models route reference-image instructions through `-r` inside Studio editing.
- **Normalized Model Hub UI & Unified Download Lifecycle**:
  - Shared `EngineStatusToolbar` across both **LLM (`llama.cpp`)** and **Image & Edit (`stable-diffusion.cpp`)** Local Library tabs, with matching installed-model card headers.
  - Unified `DownloadQueue` row renderer across both domains with full lifecycle parity: **Pause / Resume / Cancel / Remove**, plus a 1-click **Clear Finished** button.
  - Unified 8-column `ModelRankingsBoard` geometry across both domains and **Active Download Status Sync (`downloadMatch.tsx`)** across Rankings, Remote Search, and Pre-Flight Preview modal (`Downloading %` / `Paused` / `View in Queue`).
- **Resumable Studio Startup Hydration & Full Temp Cleanup**:
  - Automatically restores unfinished Studio catalog and remote image downloads (via `.part.meta.json` & `.openloom_remote.json`) into the Download Queue as `Paused` after restarting OpenLoom.
  - Cancel / Remove cleans up `.part`, `.part.meta.json`, multi-shard LLM partials, incomplete primary files, empty folders, and unreferenced shared companions.
- **Studio UX Upgrades**:
  - Aspect-ratio proportional `GeneratingStage` preview replacing the empty canvas while generating, with model label, resolution, phase, step count, live elapsed timer, and Cancel button.
  - Locked prompt bar controls while a generation job is running, installed-only model dropdown (plus `+ Download more models...`), explicit **`New Image | Edit This`** toggle with session thumbnail filmstrip, **`Back to Canvas`** button in Library, and quick **Delete** actions on Canvas, Version History sidebar, and Library cards.

### Fixed
- **Live `sd-cli` Progress Streaming**: Parses both `\r` and `\n` output segments so step progress (`1/8..8/8`) and phases (`Loading model` -> `Generating` -> `Decoding VAE`) update in real time instead of stalling on carriage-return progress bars.
- **Smart GPU-Budget `--offload-to-cpu`**: Keeps compact LLM-encoded diffusion models (`Z-Image-Turbo`, `FLUX.2 [klein] 4B`, `Qwen-Image-2.1`) 100% GPU-accelerated on 16 GiB+ Arc/iGPU UMA while still automatically enabling `--offload-to-cpu` for 18+ GiB models.
- **Exact Image Installed Detection**: `match_installed_image` no longer lets `qwen-image` falsely match `qwen-image-2.1`, `qwen-image-2512`, or `qwen-image-edit`.

## [0.2.1] - 2026-12-25

**Best Models for Your PC**: hardware-aware LLM & Image model rankings directly inside `Models -> Discover` with zero telemetry and automatic static JSON sync.

### Added
- **Hardware-Aware Model Rankings Board (`LlmRankingsBoard` + `ImageRankingsBoard`)**:
  - Replaces the empty default state of `Models -> Discover` (for both `LLM` and `Image & Edit` domains) with ranked open-weight recommendations evaluated locally against your live hardware snapshot; typing a search query switches seamlessly to live search.
  - Parallel 3-score columns displaying official **LMArena Arena Score (Elo)** ratings (`Overall / Coding / Reasoning [Hard Prompts]` for LLMs and `Overall / T2I / Edit` for Image & Edit models), with hover tooltips explaining the source and unranked sub-arenas shown as `—`.
  - 3-tier hardware scope switcher: `Fast / Smooth` (default), `Include Slow` (reveals stretch-RAM & MoE `mmap` models), and `All Models`.
  - Optional `Show closed-source baselines` toggle populated automatically with the top proprietary model per lab from LMArena (`lmarena-ai/leaderboard-dataset`) rendered as muted reference rows.
  - Automatically picks the optimal GGUF quantization for your machine per ranked model, flags `NEW` entries, shows `Use` / `Installed` for models already present locally, and downloads via the free multi-connection accelerator.
- **Zero-Telemetry Official LMArena Auto-Sync**:
  - Canonical `data/rankings.json` bundled for instant offline display, refreshed from GitHub at most once per 24h (`%LOCALAPPDATA%\OpenLoom\rankings_cache.json`) with zero hardware info sent outbound.
  - Weekly GitHub Actions sync workflow (`update-rankings.yml` & `scripts/sync-rankings.mjs`) parses official `lmarena-ai/leaderboard-dataset` Parquet snapshots (`text`, `text_to_image`, `image_edit`) via pure-JS `hyparquet` and live-verifies Hugging Face GGUF filenames, shards, and sizes.

### Fixed
- **Rust 1.101 Clippy Compatibility**: Replaced `unwrap_or_else` with `unwrap_or` in `crates/openloom-runtime/src/chat/mod.rs` so GitHub Actions CI passes on Rust `1.101+`.

## [0.2.0] - 2026-12-25

**OpenLoom Local Studio & Free Multi-Connection Downloader**: conversational local image creation, editing, upscaling, redesigned Model Hub, and zero-server-cost parallel model downloads — with zero Python and zero telemetry.

### Added
- **Free Multi-Connection Chunked Download Accelerator**:
  - 100% free, zero-server-cost HTTP Range parallel chunking (`16 MiB` dynamic work-stealing chunks) shared by both LLM Hub and Local Studio.
  - Configurable `1 / 4 / 8 / 12` parallel connections in Settings (default `8`), with CDN redirect resolution, same-origin token leak protection, chunk-level pause/resume persistence (`.part.meta.json`), signed URL refresh on `401`/`403`, and automatic `429`/`503` concurrency backoff.
- **Unified Studio Workspace (Bento UI, Zero Emojis)**:
  - Single collapsible `240px` sidebar combining **Version History** lineage thumbnails and **Collections** synced 1:1 with real local folders (rename, safe delete moving assets back to Inbox, reveal in Explorer).
  - Zero-occlusion canvas with drag-and-drop & `Ctrl+V` clipboard import, bottom conversational prompt bar with 5 editing modes, upward 2-tier parameters popover, and slide-over asset detail drawer with Remix Recipe and tags.
  - Added automated `pnpm check:emoji` guard enforced locally and in GitHub Actions CI.
- **Model Hub UX Redesign & Hardware Intelligence**:
  - Persistent Hardware Budget Banner with 1-click refresh, RAM-constrained hint, and safe read-only **RAM Usage Inspector** (`get_top_memory_processes`) showing top memory-consuming user apps.
  - Single-row navigation (`Local Library` / `Discover` / `Downloads`) paired with domain switcher (`LLM` / `Image & Edit`), unified Download Queue across LLM & Studio, shared companion pool + auto-pairing, and Chinese-friendly image model search.
  - Realistic 4-tier L1 fit rating (`Fast` / `Smooth` / `Usable (Slow)` with reclaimable-RAM & MoE `mmap` support / `Not Recommended`), Portal hover tooltips for Quant / Architecture / Rating, fixed-width aligned tables, and 1-click empty-filter rescue button.
  - Pure-transparent full-bleed woven logo & multi-size Windows app icons (`16–256px`).
- **Instant Local Editing & Zero-Drift Compositing (Pure Rust)**:
  - Pure Rust quick-edit (aspect crop, resize, background fill, PNG/JPG/WebP compression) with no external binaries required.
  - ROI-cropped mask processing with separable 2D Gaussian feathering and bit-for-bit preservation of unmasked pixels.
  - Center-subject restoration for AI Outpainting.
- **Dynamic ONNX DirectML/CPU Tools (`ort`, telemetry disabled)**:
  - One-click background removal (`briaai/RMBG-1.4`) and ~1s magic eraser (`Carve/LaMa-ONNX`) via dynamically loaded `onnxruntime.dll` (DirectML GPU acceleration with automatic CPU fallback and explicit `.with_telemetry(false)`).
- **Super-Resolution & Batch Queue**:
  - Hot-pluggable `realesrgan-ncnn-vulkan` supporting Photo / Anime / Fast presets, 2× / 4× scaling (native 4× downscaled to exact 2× via Lanczos3 for `x4plus`), offline `.zip` import, and sequential batch processing with cancel support.
- **Hot-Pluggable `stable-diffusion.cpp` Image & Edit Pipelines**:
  - Text-to-image, image-to-image, **`Qwen-Image-Edit`** full-image & dual-reference instruction editing, masked zero-drift local editing, and interactive AI **Outpainting** (`16:9` / `9:16` / `1:1` / `4:3` / custom edge handles).
  - `Models -> Image & Edit Models` catalog (6 curated open-source families annotated with local hardware fit) plus read-only ComfyUI / WebUI folder scanner.
  - Local LLM prompt enhancer and **VRAM mutual exclusion** (`studio_auto_unload_llm`) that safely unloads idle `llama-server` before heavy Studio jobs and rejects with `ERR_RUNTIME_BUSY` during active chat streams.
- **3-Mode Before/After Compare Inspector**:
  - Split slider, synchronized Zoom + Pan side-by-side view, and Hold-Space toggle with cutout preview background swatches.
- **Studio Settings & Asset Protocol**:
  - Configurable `studio_root` library directory and `studio_auto_unload_llm` toggle in Settings, plus Tauri `protocol-asset` support for instant local media preview.

### Fixed
- **Hardened GGUF Discovery & Pre-Launch Safety**:
  - Filters non-standalone auxiliary GGUFs (versioned drafters `Dflash2` / `MTP*` / `Draft*` / `Eagle*` / `Medusa*`, `engram` tables, `patch` / `DenseOnly` files, `< 50 MiB` stubs, and incomplete multi-shard sets) during search and blocks them pre-launch with detailed diagnostics.
  - Expanded quantization label recognition (`UD-*`, `SMX*`, bare K-quants, hyphenated/compact forms, `FP8` / `MXFP4`) and eliminated `UNKNOWN` quant score inflation.
- **Clean Packaging**: Keeps Windows x64 installers lean (`~6.0 MiB` NSIS / `~8.7 MiB` MSI) by downloading optional engines and weights on demand into `%LOCALAPPDATA%\OpenLoom\engines\`.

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
