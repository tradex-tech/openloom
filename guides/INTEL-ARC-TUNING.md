# Intel Arc & MoE Laptop Tuning Guide

OpenLoom is specifically tuned for everyday hybrid laptops — especially **Intel Core Ultra + Intel Arc iGPUs** with **32GB system RAM**.

## Why Intel Arc Laptops Behave Differently

Unlike discrete GPUs with dedicated GDDR6, Intel Arc integrated GPUs draw from **shared system RAM** managed by Windows WDDM:

- Windows defaults to exposing roughly **50%–57%** of total RAM as shared GPU memory (e.g., `~17.9 GiB` on a `32 GiB` laptop).
- Hybrid CPUs mix fast **P-Cores** (Performance) with slower **E-Cores** (Efficiency). Putting decode threads on E-Cores stalls token generation.
- OpenLoom probes both values automatically using **DXGI**, **PDH**, and **`GetLogicalProcessorInformationEx`**.

## Default Optimizations Applied Automatically

| Setting | What OpenLoom Sets | Why It Matters |
| :--- | :--- | :--- |
| **Backend** | `Vulkan` | Best stability and throughput on Intel Arc iGPUs |
| **Decode Threads (`-t`)** | `pCoreCount` (e.g. `6` on Ultra 9 285H) | Avoids E-Core synchronization stalls during decode |
| **Batch Threads (`-tb`)** | `physicalCores` (e.g. `16`) | Uses all physical cores during prompt prefill |
| **Flash Attention (`-fa on`)** | Enabled | Reduces KV memory overhead and speeds up long contexts |
| **KV Cache Quant** | `q8_0` | Cuts KV cache RAM ~47% vs `f16` with negligible quality loss |
| **Batch Sizing (`-b / -ub`)** | `2048 / 512` (when safe GPU ≥ 10 GiB) | Faster prompt processing on larger shared memory pools |
| **Slot Prompt Caching** | `--cache-reuse 256` | Cuts repeated prompt prefill latency in multi-turn chats |

## Running 30B MoE Models Smoothly on 32GB RAM

A **Mixture-of-Experts (MoE)** model like `Qwen3-Coder-30B-A3B` (`UD-Q4_K_XL`, ~16.5 GiB) only activates ~3B parameters per token. Instead of crashing with OOM or dropping to pure CPU:

1. OpenLoom keeps attention layers, shared layers, and as many routed experts as safely fit inside your Intel Arc GPU pool.
2. Only the excess expert layers are pinned to fast system RAM via **`--n-cpu-moe N`**.
3. If an unexpected allocation spike triggers OOM, OpenLoom's **2-level fallback state machine** automatically retries with tighter KV cache / more CPU MoE layers.

> **Tip**: Always click **Preview** (L2 Pre-Flight) in **Models → Discover & Pre-Flight** before downloading large MoE models. OpenLoom reads only ≤ 8 MiB of the remote GGUF header and shows the exact `--n-cpu-moe` count for your machine.

## Optional: Raise Shared GPU Memory Override (Windows)

On supported Intel Core Ultra systems:

1. Open **Intel Graphics Software**.
2. Go to **Graphics → Shared GPU Memory Override**.
3. Increasing the ceiling allows larger dense models (e.g. `14B Q4_K_M` or `27B IQ4_XS`) to stay fully inside the iGPU acceleration pool while leaving enough headroom for Windows.
   - Always leave at least **5–6 GiB** of free RAM for the OS and browser.

## Verify Your Real Numbers

After starting a model, go to **Hardware & Engines → Run 3s Benchmark** to measure deterministic **Prefill (`tok/s`)**, **Decode (`tok/s`)**, **TTFT (`ms`)**, **Peak VRAM**, and **Peak RAM** on your actual hardware.
