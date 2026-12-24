use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use openloom_core::fit::compute_hardware_budget;
use openloom_core::{
    BackendKind, ChatMetrics, DownloadStatus, MirrorId, ModelSourceType,
};
use openloom_runtime::engine::controller::RuntimeController;
use openloom_runtime::engine::manager::EngineManager;
use openloom_runtime::engine::ActiveProcessSlot;
use openloom_runtime::events::{EventSink, RecordingEventSink};
use openloom_runtime::hub::downloader::DownloadManager;
use openloom_runtime::hub::preflight::{preflight_remote_gguf, PREFLIGHT_MAX_BYTES};
use openloom_runtime::hub::scanner::scan_custom_directory;
use openloom_runtime::hub::search::{search_remote_models, SearchOptions};
use openloom_runtime::store::{resolve_db_path, resolve_managed_models_dir};
use openloom_runtime::{
    create_hardware_probe, ChatService, GatewayServer, Store,
};
use serde_json::{json, Value};

#[tokio::test]
#[ignore = "Live Intel Arc E2E verification (requires internet + local Vulkan GPU)"]
async fn live_intel_arc_e2e_verification() {
    // 1. Hardware & Budget Verification
    let hw = create_hardware_probe()
        .snapshot()
        .await
        .expect("hardware probe failed");
    let budget = compute_hardware_budget(&hw);
    println!("=== [1] HARDWARE & BUDGET ===");
    println!(
        "CPU: {} | physical={} p_core={} logical={}",
        hw.cpu_brand, hw.physical_cores, hw.p_core_count, hw.logical_cores
    );
    println!(
        "RAM: free={:.2} GiB / total={:.2} GiB",
        hw.free_ram_bytes as f64 / (1024f64.powi(3)),
        hw.total_ram_bytes as f64 / (1024f64.powi(3))
    );
    let gpu = hw
        .selected_gpu_index
        .and_then(|i| hw.gpus.iter().find(|g| g.index == i))
        .expect("expected selected GPU");
    println!(
        "GPU: {} | dedicated={:.0} MiB | shared={:.2} GiB | integrated={}",
        gpu.name,
        gpu.dedicated_vram_bytes as f64 / (1024f64.powi(2)),
        gpu.shared_system_memory_bytes as f64 / (1024f64.powi(3)),
        gpu.is_integrated
    );
    println!(
        "Budget: backend={:?} | max_fast={:.2} GiB | max_smooth_moe={:.2} GiB",
        budget.recommended_backend,
        budget.max_fast_model_bytes as f64 / (1024f64.powi(3)),
        budget.max_smooth_moe_bytes as f64 / (1024f64.powi(3))
    );
    assert_eq!(hw.p_core_count, 6);
    assert!(gpu.is_integrated);
    assert!(gpu.shared_system_memory_bytes > 15 * 1024 * 1024 * 1024);
    assert_eq!(hw.recommended_backend, BackendKind::Vulkan);

    // 2. Live Pre-Flight Fit Search & L2 HTTP Range Probe on 30B-A3B MoE
    println!("\n=== [2] LIVE PRE-FLIGHT FIT (30B-A3B MoE) ===");
    let (mirror, moe_results) = search_with_fallback(
        &hw,
        "Qwen3-30B-A3B-GGUF",
        5,
        false,
        true,
    )
    .await;
    println!(
        "Mirror={:?} | found {} candidate files for Qwen3-30B-A3B",
        mirror,
        moe_results.len()
    );
    let moe_pick = moe_results
        .iter()
        .find(|r| r.filename.to_ascii_uppercase().contains("Q4_K_M"))
        .or_else(|| moe_results.first())
        .expect("expected at least one 30B-A3B GGUF result");
    println!(
        "L1 Pick: {}/{} | size={:.2} GiB | shards={} | rating={:?} | fit_score={} | best={}",
        moe_pick.repo_id,
        moe_pick.filename,
        moe_pick.size_bytes as f64 / (1024f64.powi(3)),
        moe_pick.shard_count,
        moe_pick.fit.rating,
        moe_pick.fit.fit_score,
        moe_pick.is_best_for_hardware
    );
    let preflight = preflight_remote_gguf(
        &hw,
        &moe_pick.repo_id,
        &moe_pick.filename,
        mirror,
        moe_pick.size_bytes,
        moe_pick.shard_count,
    )
    .await;
    assert!(
        preflight.bytes_fetched <= PREFLIGHT_MAX_BYTES as u64,
        "preflight exceeded 2 MiB hard cap: {}",
        preflight.bytes_fetched
    );
    println!(
        "L2 Pre-Flight: exact_header={} | bytes_fetched={} | fallback_reason={:?}",
        preflight.exact_header, preflight.bytes_fetched, preflight.fallback_reason
    );
    if let (Some(meta), Some(plan)) = (&preflight.metadata, &preflight.plan) {
        println!(
            "  GGUF: arch={} | is_moe={} | layers={} | experts={:?} | active={:?}",
            meta.architecture,
            meta.is_moe,
            meta.block_count,
            meta.expert_count,
            meta.expert_used_count
        );
        println!(
            "  Plan: backend={:?} | ngl={} | n_cpu_moe={:?} | cpu_moe_all={} | ctx={} | kv={:?} | threads={} | rating={:?} | warnings={:?}",
            plan.backend,
            plan.gpu_layers,
            plan.n_cpu_moe,
            plan.cpu_moe_all,
            plan.context_length,
            plan.kv_cache_type,
            plan.threads,
            plan.experience_rating,
            plan.warnings
        );
    }

    // 3. Lightweight model search + live resumable download (.part Pause -> Resume)
    println!("\n=== [3] LIGHTWEIGHT MODEL SEARCH & RESUMABLE DOWNLOAD ===");
    let (dl_mirror, small_results) = search_with_fallback(
        &hw,
        "Qwen2.5-0.5B-Instruct-GGUF",
        5,
        true,
        true,
    )
    .await;
    let small_pick = small_results
        .iter()
        .find(|r| r.filename.to_ascii_uppercase().contains("Q4_K_M"))
        .or_else(|| small_results.iter().find(|r| r.is_best_for_hardware))
        .or_else(|| small_results.first())
        .expect("expected lightweight GGUF model");
    println!(
        "Selected test model: {}/{} ({:.1} MiB, mirror={:?})",
        small_pick.repo_id,
        small_pick.filename,
        small_pick.size_bytes as f64 / (1024f64.powi(2)),
        dl_mirror
    );

    let models_dir = resolve_managed_models_dir();
    fs::create_dir_all(&models_dir).expect("create models dir");
    let final_path = models_dir.join(
        PathBuf::from(&small_pick.filename)
            .file_name()
            .expect("filename"),
    );
    let part_path = PathBuf::from(format!("{}.part", final_path.display()));
    let sink = Arc::new(RecordingEventSink::new());

    if final_path.exists() {
        println!(
            "Reusing already-downloaded model at {} ({:.1} MiB)",
            final_path.display(),
            fs::metadata(&final_path).unwrap().len() as f64 / (1024f64.powi(2))
        );
    } else {
        let dm = DownloadManager::new();
        let task = dm
            .start_download(
                small_pick.repo_id.clone(),
                small_pick.filename.clone(),
                dl_mirror,
                models_dir.clone(),
                sink.clone(),
            )
            .await
            .expect("start_download failed");

        // Wait until at least 2 MiB downloaded, then pause and verify .part exists
        let mut paused_verified = false;
        for _ in 0..300 {
            let t = dm.get_task(&task.task_id).await.unwrap();
            if t.status == DownloadStatus::Completed {
                println!("Download completed too fast to pause (> {:.1} MiB/s)", t.total_bytes as f64 / 1e6);
                break;
            }
            if t.status == DownloadStatus::Error {
                panic!("Download error: {:?}", t.error);
            }
            if t.downloaded_bytes >= 2 * 1024 * 1024 {
                dm.pause_download(&task.task_id).await.unwrap();
                tokio::time::sleep(Duration::from_millis(500)).await;
                let tp = dm.get_task(&task.task_id).await.unwrap();
                if tp.status == DownloadStatus::Paused && part_path.exists() {
                    let part_len = fs::metadata(&part_path).unwrap().len();
                    println!(
                        "PAUSE verified: status={:?} | .part size={:.2} MiB",
                        tp.status,
                        part_len as f64 / (1024f64.powi(2))
                    );
                    assert!(part_len > 0);
                    paused_verified = true;
                    dm.resume_download(&task.task_id, sink.clone())
                        .await
                        .unwrap();
                    break;
                }
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }

        // Wait for completion
        let mut completed = false;
        for _ in 0..1200 {
            let t = dm.get_task(&task.task_id).await.unwrap();
            if t.status == DownloadStatus::Completed {
                println!(
                    "DOWNLOAD completed: {:.2} MiB | paused_and_resumed={}",
                    t.downloaded_bytes as f64 / (1024f64.powi(2)),
                    paused_verified
                );
                completed = true;
                break;
            }
            if t.status == DownloadStatus::Error {
                panic!("Download failed: {:?}", t.error);
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        assert!(completed, "Download did not complete in time");
        assert!(final_path.exists());
    }

    // 4. Zero-Copy Index + Real Intel Arc Vulkan llama-server.exe Launch + Chat + SQLite Persistence
    println!("\n=== [4] ZERO-COPY INDEX & INTEL ARC VULKAN LAUNCH ===");
    let db_path = resolve_db_path();
    let store = Store::open(&db_path).expect("open real SQLite DB");
    let before_size = fs::metadata(&final_path).unwrap().len();
    let (scanned, _skipped, scan_errs) =
        scan_custom_directory(&models_dir, None, ModelSourceType::Downloaded);
    assert!(scan_errs.is_empty(), "scan errors: {:?}", scan_errs);
    assert!(!scanned.is_empty(), "expected scanned model in {}", models_dir.display());
    assert_eq!(fs::metadata(&final_path).unwrap().len(), before_size);
    store.upsert_scanned_models(&scanned).expect("upsert models");
    let model = store
        .get_model(&scanned.iter().find(|m| m.path == final_path.to_string_lossy()).unwrap().id)
        .expect("get model");
    println!(
        "Indexed: {} | arch={} | size={:.2} MiB | zero-copy verified",
        model.display_name,
        model.architecture.as_deref().unwrap_or("?"),
        model.file_size_bytes as f64 / (1024f64.powi(2))
    );

    let engine_mgr = EngineManager::new();
    let disk_engines = engine_mgr.list_engines().expect("list disk engines");
    for rec in &disk_engines {
        store.upsert_engine(rec).expect("upsert engine");
    }
    let active_engine = store
        .get_active_engine()
        .expect("get active engine")
        .expect("expected installed Vulkan llama.cpp engine");
    println!("Engine: {} ({:?}) @ {}", active_engine.id, active_engine.backend, active_engine.binary_path);

    let process_slot = ActiveProcessSlot::new();
    let runtime = RuntimeController::new(process_slot.clone());
    let sink_dyn: Arc<dyn EventSink> = sink.clone();
    let rt_status = runtime
        .start_model(&model, &active_engine, &hw, None, sink_dyn.clone())
        .await
        .expect("failed to start llama-server on Intel Arc Vulkan");
    if let Some(plan) = &rt_status.plan {
        println!(
            "RUNNING: state={:?} | backend={:?} | ngl={} | threads={} | ctx={} | kv={:?}",
            rt_status.state,
            plan.backend,
            plan.gpu_layers,
            plan.threads,
            plan.context_length,
            plan.kv_cache_type
        );
    }

    // Real multi-turn chat & telemetry capture
    println!("\n=== [5] REAL CHAT & TELEMETRY ===");
    let chat = ChatService::new();
    let conv = store
        .create_conversation(Some("Intel Arc E2E Check"), Some(&model.id), None, None)
        .expect("create conv");
    let req_id = chat
        .send_chat_message(
            store.clone(),
            runtime.clone(),
            conv.id.clone(),
            "Write a concise 3-sentence explanation of Rust ownership.".to_string(),
            None,
            sink_dyn.clone(),
        )
        .await
        .expect("send_chat_message failed");

    let mut done_metrics: Option<ChatMetrics> = None;
    for _ in 0..300 {
        if let Some(err) = sink
            .events_named("chat://error")
            .into_iter()
            .find(|v| v["requestId"].as_str() == Some(&req_id))
        {
            runtime.stop_model(sink_dyn.clone()).await.ok();
            panic!("chat://error: {err}");
        }
        if let Some(done) = sink
            .events_named("chat://done")
            .into_iter()
            .find(|v| v["requestId"].as_str() == Some(&req_id))
        {
            done_metrics = serde_json::from_value(done["metrics"].clone()).ok();
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let metrics = done_metrics.expect("timed out waiting for chat://done");
    println!(
        "CHAT TELEMETRY: TTFT={} ms | Prefill={:?} tok/s | Decode={:.1} tok/s | Duration={} ms | Tokens={}/{} | PeakVRAM={:?} MiB | PeakRAM={:?} MiB",
        metrics.ttft_ms,
        metrics.prompt_tokens_per_sec,
        metrics.tokens_per_sec,
        metrics.duration_ms,
        metrics.prompt_tokens,
        metrics.completion_tokens,
        metrics.peak_vram_mb,
        metrics.peak_ram_mb
    );
    assert!(
        metrics.tokens_per_sec > 30.0,
        "expected real decode speed > 30 tok/s after [DONE] + warmup fix, got {}",
        metrics.tokens_per_sec
    );
    assert!(
        metrics.peak_vram_mb.unwrap_or(0) > 100,
        "expected real PDH GPU VRAM > 100 MiB, got {:?}",
        metrics.peak_vram_mb
    );

    let bench = chat
        .run_quick_benchmark(&runtime)
        .await
        .expect("quick benchmark failed");
    println!(
        "BENCHMARK RESULT: prefill={:.1} tok/s | decode={:.1} tok/s | ttft={} ms | tokens={}/{} | peak_vram={:?} MiB | peak_ram={:?} MiB",
        bench.prompt_tokens_per_sec,
        bench.decode_tokens_per_sec,
        bench.ttft_ms,
        bench.prompt_tokens,
        bench.completion_tokens,
        bench.peak_vram_mb,
        bench.peak_ram_mb
    );

    // Reopen SQLite to confirm persistence
    drop(store);
    let reopened = Store::open(&db_path).expect("reopen SQLite");
    let msgs = reopened.get_messages(&conv.id).expect("get messages");
    assert_eq!(msgs.len(), 2);
    assert!(msgs[1].metrics.is_some());
    println!("Assistant reply: {}", msgs[1].content.trim());
    println!("SQLite persistence verified (conversation_id={})", conv.id);

    // 6. Live Axum Gateway Verification (OpenAI SSE + Anthropic SSE)
    println!("\n=== [6] LIVE AXUM GATEWAY (127.0.0.1:11435) ===");
    let gw = GatewayServer::new(reopened, runtime.clone());
    let gw_status = gw
        .start(11435, None, 10, sink_dyn.clone())
        .await
        .expect("start gateway on 11435");
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(60))
        .build()
        .unwrap();

    let health: Value = client
        .get(format!("{}/health", gw_status.base_url))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(health["model_loaded"], true);
    println!("GET /health -> {health}");

    let models_json: Value = client
        .get(format!("{}/v1/models", gw_status.base_url))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert!(!models_json["data"].as_array().unwrap().is_empty());
    println!("GET /v1/models -> {} model(s)", models_json["data"].as_array().unwrap().len());

    let openai_sse = client
        .post(format!("{}/v1/chat/completions", gw_status.base_url))
        .json(&json!({
            "model": model.display_name,
            "stream": true,
            "max_tokens": 32,
            "messages": [{ "role": "user", "content": "Reply with OK only." }]
        }))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(openai_sse.contains("data:"), "expected OpenAI SSE data");
    assert!(openai_sse.contains("[DONE]"), "expected OpenAI SSE [DONE]");
    println!("POST /v1/chat/completions (SSE) -> OK ({} bytes)", openai_sse.len());

    let anth_sse = client
        .post(format!("{}/v1/messages", gw_status.base_url))
        .json(&json!({
            "model": model.display_name,
            "max_tokens": 32,
            "stream": true,
            "messages": [{ "role": "user", "content": "Reply with OK only." }]
        }))
        .send()
        .await
        .unwrap()
        .text()
        .await
        .unwrap();
    assert!(anth_sse.contains("event: message_start"));
    assert!(anth_sse.contains("event: content_block_delta"));
    assert!(anth_sse.contains("event: message_stop"));
    println!("POST /v1/messages (Anthropic SSE) -> OK ({} bytes)", anth_sse.len());

    // 7. Clean Shutdown
    println!("\n=== [7] CLEAN SHUTDOWN ===");
    gw.stop().await;
    runtime.stop_model(sink_dyn).await.expect("stop model");
    assert!(!runtime.is_running().await);
    println!("Gateway & llama-server stopped cleanly.");
}

async fn search_with_fallback(
    hw: &openloom_core::HardwareSnapshot,
    query: &str,
    limit: usize,
    only_fitting: bool,
    hide_degraded: bool,
) -> (MirrorId, Vec<openloom_core::RemoteModelResult>) {
    for mirror in [MirrorId::HuggingFace, MirrorId::HfMirror, MirrorId::ModelScope] {
        let opts = SearchOptions {
            query: query.to_string(),
            mirror,
            limit,
            only_fitting,
            hide_degraded,
            hf_token: None,
        };
        match search_remote_models(hw, &opts).await {
            Ok(list) if !list.is_empty() => return (mirror, list),
            Ok(_) => println!("Mirror {mirror:?} returned 0 results for '{query}', trying next..."),
            Err(err) => println!("Mirror {mirror:?} failed ({err}), trying next..."),
        }
    }
    panic!("All mirrors failed or returned empty for query '{query}'");
}
