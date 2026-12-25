import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AppErrorPayload,
  BackendKind,
  BenchmarkResult,
  Conversation,
  DownloadTask,
  EngineKind,
  EngineRecord,
  EngineReleaseInfo,
  GatewayStatus,
  HardwareBudgetSummary,
  HardwareSnapshot,
  InspectAndPlanResult,
  LaunchPlan,
  MemoryReading,
  MemoryUsageReport,
  MessageRecord,
  MirrorId,
  ModelDirectory,
  ModelProfile,
  ModelRecord,
  PlanOverrides,
  PreFlightResult,
  Project,
  QuickEditOps,
  RankingsSnapshot,
  RemoteModelResult,
  RuntimeStatus,
  SamplingOverrides,
  ScanSummary,
  StudioAsset,
  StudioAssetsUpdatedEvent,
  StudioCatalogItem,
  StudioCollection,
  StudioDownloadTask,
  StudioEditRequest,
  StudioEngineStatus,
  StudioGenerateRequest,
  StudioJobDoneEvent,
  StudioJobErrorEvent,
  StudioJobProgressEvent,
  StudioMediaType,
  StudioModelRecord,
  StudioModelRole,
  StudioPromptMode,
  StudioRemoteModelResult,
  UpscalePreset,
} from "@/core/types/ipc";

function normalizeError(err: unknown): AppErrorPayload {
  if (typeof err === "object" && err !== null && "code" in err && "message" in err) {
    const e = err as { code: unknown; message: unknown; detail?: unknown };
    return {
      code: String(e.code),
      message: String(e.message),
      detail: e.detail !== undefined && e.detail !== null ? String(e.detail) : null,
    };
  }
  return {
    code: "ERR_INTERNAL",
    message: err instanceof Error ? err.message : String(err),
    detail: null,
  };
}

async function callIpc<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(cmd, args);
  } catch (err) {
    throw normalizeError(err);
  }
}

export function isAppErrorPayload(err: unknown): err is AppErrorPayload {
  return typeof err === "object" && err !== null && "code" in err && "message" in err;
}

export const tauriClient = {
  // Hardware
  getHardwareSnapshot(): Promise<HardwareSnapshot> {
    return callIpc<HardwareSnapshot>("get_hardware_snapshot");
  },
  getHardwareBudget(): Promise<HardwareBudgetSummary> {
    return callIpc<HardwareBudgetSummary>("get_hardware_budget");
  },
  refreshMemory(): Promise<MemoryReading> {
    return callIpc<MemoryReading>("refresh_memory");
  },
  getTopMemoryProcesses(limit = 8): Promise<MemoryUsageReport> {
    return callIpc<MemoryUsageReport>("get_top_memory_processes", { limit });
  },
  inspectGgufAndPlan(
    path: string,
    overrides?: PlanOverrides,
  ): Promise<InspectAndPlanResult> {
    return callIpc<InspectAndPlanResult>("inspect_gguf_and_plan", {
      path,
      overrides: overrides ?? null,
    });
  },

  // Engine
  listEngines(): Promise<EngineRecord[]> {
    return callIpc<EngineRecord[]>("list_engines");
  },
  fetchAvailableEngineReleases(kind: EngineKind = "llama.cpp"): Promise<EngineReleaseInfo[]> {
    return callIpc<EngineReleaseInfo[]>("fetch_available_engine_releases", { kind });
  },
  installEngine(releaseId: string, backend: BackendKind): Promise<EngineRecord> {
    return callIpc<EngineRecord>("install_engine", { releaseId, backend });
  },
  importEngineZip(zipPath: string, backend: BackendKind): Promise<EngineRecord> {
    return callIpc<EngineRecord>("import_engine_zip", { zipPath, backend });
  },
  setActiveEngine(engineId: string): Promise<void> {
    return callIpc<void>("set_active_engine", { engineId });
  },

  // Hub
  listModels(): Promise<ModelRecord[]> {
    return callIpc<ModelRecord[]>("list_models");
  },
  listModelDirectories(): Promise<ModelDirectory[]> {
    return callIpc<ModelDirectory[]>("list_model_directories");
  },
  addModelDirectory(path: string): Promise<ModelDirectory> {
    return callIpc<ModelDirectory>("add_model_directory", { path });
  },
  removeModelDirectory(id: string): Promise<void> {
    return callIpc<void>("remove_model_directory", { id });
  },
  deleteModel(modelId: string): Promise<void> {
    return callIpc<void>("delete_model", { modelId });
  },
  scanModels(detectExternal: boolean): Promise<ScanSummary> {
    return callIpc<ScanSummary>("scan_models", { detectExternal });
  },
  searchRemoteModels(params: {
    query: string;
    mirror: MirrorId;
    limit?: number;
    onlyFitting?: boolean;
    hideDegraded?: boolean;
  }): Promise<RemoteModelResult[]> {
    return callIpc<RemoteModelResult[]>("search_remote_models", params);
  },
  getModelRankings(params?: {
    mirror?: MirrorId;
    forceRefresh?: boolean;
  }): Promise<RankingsSnapshot> {
    return callIpc<RankingsSnapshot>("get_model_rankings", {
      mirror: params?.mirror ?? null,
      forceRefresh: params?.forceRefresh ?? false,
    });
  },
  preflightRemoteGguf(params: {
    repoId: string;
    filename: string;
    mirror: MirrorId;
    totalSizeBytes: number;
    shardCount?: number;
  }): Promise<PreFlightResult> {
    return callIpc<PreFlightResult>("preflight_remote_gguf", params);
  },
  listDownloads(): Promise<DownloadTask[]> {
    return callIpc<DownloadTask[]>("list_downloads");
  },
  startDownload(
    repoId: string,
    filename: string,
    mirror: MirrorId,
  ): Promise<DownloadTask> {
    return callIpc<DownloadTask>("start_download", { repoId, filename, mirror });
  },
  pauseDownload(taskId: string): Promise<void> {
    return callIpc<void>("pause_download", { taskId });
  },
  resumeDownload(taskId: string): Promise<void> {
    return callIpc<void>("resume_download", { taskId });
  },
  cancelDownload(taskId: string): Promise<void> {
    return callIpc<void>("cancel_download", { taskId });
  },
  removeDownload(taskId: string): Promise<void> {
    return callIpc<void>("remove_download", { taskId });
  },

  // Runtime
  computeLaunchPlan(modelId: string, overrides?: PlanOverrides): Promise<LaunchPlan> {
    return callIpc<LaunchPlan>("compute_launch_plan", {
      modelId,
      overrides: overrides ?? null,
    });
  },
  startModel(modelId: string, overrides?: PlanOverrides): Promise<RuntimeStatus> {
    return callIpc<RuntimeStatus>("start_model", {
      modelId,
      overrides: overrides ?? null,
    });
  },
  stopModel(): Promise<RuntimeStatus> {
    return callIpc<RuntimeStatus>("stop_model");
  },
  getRuntimeStatus(): Promise<RuntimeStatus> {
    return callIpc<RuntimeStatus>("get_runtime_status");
  },
  getEngineLogs(): Promise<string[]> {
    return callIpc<string[]>("get_engine_logs");
  },
  runQuickBenchmark(): Promise<BenchmarkResult> {
    return callIpc<BenchmarkResult>("run_quick_benchmark");
  },

  // Chat
  listProjects(): Promise<Project[]> {
    return callIpc<Project[]>("list_projects");
  },
  createProject(name: string, systemPrompt?: string): Promise<Project> {
    return callIpc<Project>("create_project", {
      name,
      systemPrompt: systemPrompt ?? null,
    });
  },
  updateProject(params: {
    projectId: string;
    name?: string | null;
    systemPrompt?: string | null;
  }): Promise<Project> {
    return callIpc<Project>("update_project", {
      projectId: params.projectId,
      name: params.name ?? null,
      systemPrompt: params.systemPrompt ?? null,
    });
  },
  deleteProject(projectId: string): Promise<void> {
    return callIpc<void>("delete_project", { projectId });
  },
  moveConversationToProject(
    conversationId: string,
    projectId: string | null,
  ): Promise<Conversation> {
    return callIpc<Conversation>("move_conversation_to_project", {
      conversationId,
      projectId,
    });
  },
  listConversations(): Promise<Conversation[]> {
    return callIpc<Conversation[]>("list_conversations");
  },
  createConversation(
    title?: string,
    modelId?: string,
    systemPrompt?: string,
    projectId?: string,
  ): Promise<Conversation> {
    return callIpc<Conversation>("create_conversation", {
      title: title ?? null,
      modelId: modelId ?? null,
      systemPrompt: systemPrompt ?? null,
      projectId: projectId ?? null,
    });
  },
  updateConversation(params: {
    conversationId: string;
    title?: string | null;
    systemPrompt?: string | null;
  }): Promise<Conversation> {
    return callIpc<Conversation>("update_conversation", {
      conversationId: params.conversationId,
      title: params.title ?? null,
      systemPrompt: params.systemPrompt ?? null,
    });
  },
  getMessages(conversationId: string): Promise<MessageRecord[]> {
    return callIpc<MessageRecord[]>("get_messages", { conversationId });
  },
  deleteConversation(conversationId: string): Promise<void> {
    return callIpc<void>("delete_conversation", { conversationId });
  },
  deleteMessage(messageId: string): Promise<void> {
    return callIpc<void>("delete_message", { messageId });
  },
  sendChatMessage(
    conversationId: string,
    content: string,
    samplingOverrides?: SamplingOverrides,
  ): Promise<string> {
    return callIpc<string>("send_chat_message", {
      conversationId,
      content,
      samplingOverrides: samplingOverrides ?? null,
    });
  },
  regenerateLastMessage(
    conversationId: string,
    samplingOverrides?: SamplingOverrides,
  ): Promise<string> {
    return callIpc<string>("regenerate_last_message", {
      conversationId,
      samplingOverrides: samplingOverrides ?? null,
    });
  },
  abortGeneration(requestId: string): Promise<void> {
    return callIpc<void>("abort_generation", { requestId });
  },
  getModelProfile(modelId: string): Promise<ModelProfile> {
    return callIpc<ModelProfile>("get_model_profile", { modelId });
  },

  // Gateway
  getGatewayStatus(): Promise<GatewayStatus> {
    return callIpc<GatewayStatus>("get_gateway_status");
  },
  updateGatewayConfig(params: {
    port: number;
    apiKey: string | null;
    idleUnloadMinutes: number;
    autoLoadEnabled?: boolean;
  }): Promise<GatewayStatus> {
    return callIpc<GatewayStatus>("update_gateway_config", params);
  },

  // Settings
  getAllSettings(): Promise<Record<string, unknown>> {
    return callIpc<Record<string, unknown>>("get_all_settings");
  },
  setSetting(key: string, value: unknown): Promise<void> {
    return callIpc<void>("set_setting", { key, value });
  },
  openLogsDir(): Promise<void> {
    return callIpc<void>("open_logs_dir");
  },

  // Studio
  studioListCollections(): Promise<StudioCollection[]> {
    return callIpc<StudioCollection[]>("studio_list_collections");
  },
  studioCreateCollection(name: string): Promise<StudioCollection> {
    return callIpc<StudioCollection>("studio_create_collection", { name });
  },
  studioRenameCollection(collectionId: string, name: string): Promise<StudioCollection> {
    return callIpc<StudioCollection>("studio_rename_collection", { collectionId, name });
  },
  studioDeleteCollection(collectionId: string, moveToInbox = true): Promise<void> {
    return callIpc<void>("studio_delete_collection", { collectionId, moveToInbox });
  },
  studioListAssets(params?: {
    collectionId?: string | null;
    inboxOnly?: boolean;
    mediaType?: StudioMediaType | null;
    favoriteOnly?: boolean;
    query?: string;
    tag?: string | null;
  }): Promise<StudioAsset[]> {
    return callIpc<StudioAsset[]>("studio_list_assets", {
      collectionId: params?.collectionId ?? null,
      inboxOnly: params?.inboxOnly ?? false,
      mediaType: params?.mediaType ?? null,
      favoriteOnly: params?.favoriteOnly ?? false,
      query: params?.query ?? null,
      tag: params?.tag ?? null,
    });
  },
  studioGetLineage(rootAssetId: string): Promise<StudioAsset[]> {
    return callIpc<StudioAsset[]>("studio_get_lineage", { rootAssetId });
  },
  studioMoveAsset(assetId: string, collectionId: string | null): Promise<StudioAsset> {
    return callIpc<StudioAsset>("studio_move_asset", { assetId, collectionId });
  },
  studioUpdateAssetMeta(params: {
    assetId: string;
    isFavorite?: boolean;
    tags?: string[];
  }): Promise<StudioAsset> {
    return callIpc<StudioAsset>("studio_update_asset_meta", {
      assetId: params.assetId,
      isFavorite: params.isFavorite ?? null,
      tags: params.tags ?? null,
    });
  },
  studioDeleteAsset(assetId: string, deleteFile = true): Promise<void> {
    return callIpc<void>("studio_delete_asset", { assetId, deleteFile });
  },
  studioImportImage(sourcePath: string, collectionId?: string | null): Promise<StudioAsset> {
    return callIpc<StudioAsset>("studio_import_image", {
      sourcePath,
      collectionId: collectionId ?? null,
    });
  },
  studioImportImageBytes(params: {
    bytesBase64: string;
    mimeType?: string;
    collectionId?: string | null;
  }): Promise<StudioAsset> {
    return callIpc<StudioAsset>("studio_import_image_bytes", {
      bytesBase64: params.bytesBase64,
      mimeType: params.mimeType ?? null,
      collectionId: params.collectionId ?? null,
    });
  },
  studioRevealInExplorer(params: {
    assetId?: string;
    collectionId?: string;
  }): Promise<void> {
    return callIpc<void>("studio_reveal_in_explorer", {
      assetId: params.assetId ?? null,
      collectionId: params.collectionId ?? null,
    });
  },
  studioExportAsset(params: {
    assetId: string;
    targetPath: string;
    format?: "png" | "jpg" | "webp";
    quality?: number;
  }): Promise<void> {
    return callIpc<void>("studio_export_asset", {
      assetId: params.assetId,
      targetPath: params.targetPath,
      format: params.format ?? null,
      quality: params.quality ?? null,
    });
  },
  studioQuickEdit(assetId: string, ops: QuickEditOps): Promise<StudioAsset> {
    return callIpc<StudioAsset>("studio_quick_edit", { assetId, ops });
  },
  studioRemoveBackground(assetId: string): Promise<string> {
    return callIpc<string>("studio_remove_background", { assetId });
  },
  studioEraseObject(
    assetId: string,
    maskBase64: string,
    featherPx?: number,
  ): Promise<string> {
    return callIpc<string>("studio_erase_object", {
      assetId,
      maskBase64,
      featherPx: featherPx ?? null,
    });
  },
  studioUpscaleImage(
    assetId: string,
    scale: 2 | 4,
    preset: UpscalePreset,
  ): Promise<string> {
    return callIpc<string>("studio_upscale_image", { assetId, scale, preset });
  },
  studioStartBatch(params: {
    paths: string[];
    tool: "bg_remove" | "upscale";
    outputDir: string;
    scale?: 2 | 4;
    preset?: UpscalePreset;
  }): Promise<string> {
    return callIpc<string>("studio_start_batch", {
      paths: params.paths,
      tool: params.tool,
      outputDir: params.outputDir,
      scale: params.scale ?? 2,
      preset: params.preset ?? "photo",
    });
  },
  studioCancelJob(jobId: string): Promise<boolean> {
    return callIpc<boolean>("studio_cancel_job", { jobId });
  },
  studioInstallToolRuntime(engineKind: "onnx" | "realesrgan"): Promise<string> {
    return callIpc<string>("studio_install_tool_runtime", { engineKind });
  },
  studioListModels(role?: StudioModelRole | null): Promise<StudioModelRecord[]> {
    return callIpc<StudioModelRecord[]>("studio_list_models", { role: role ?? null });
  },
  studioGetCatalog(): Promise<StudioCatalogItem[]> {
    return callIpc<StudioCatalogItem[]>("studio_get_catalog");
  },
  studioScanLocalModels(directoryPath: string): Promise<StudioModelRecord[]> {
    return callIpc<StudioModelRecord[]>("studio_scan_local_models", { directoryPath });
  },
  studioDeleteModel(modelId: string): Promise<void> {
    return callIpc<void>("studio_delete_model", { modelId });
  },
  studioGetEngineStatus(): Promise<StudioEngineStatus> {
    return callIpc<StudioEngineStatus>("studio_get_engine_status");
  },
  studioInstallSdcppEngine(backend: BackendKind): Promise<StudioEngineStatus> {
    return callIpc<StudioEngineStatus>("studio_install_sdcpp_engine", { backend });
  },
  studioImportSdcppZip(zipPath: string, backend: BackendKind): Promise<StudioEngineStatus> {
    return callIpc<StudioEngineStatus>("studio_import_sdcpp_zip", { zipPath, backend });
  },
  studioDownloadCatalogModel(catalogId: string, mirror: MirrorId): Promise<string> {
    return callIpc<string>("studio_download_catalog_model", { catalogId, mirror });
  },
  studioListDownloads(): Promise<StudioDownloadTask[]> {
    return callIpc<StudioDownloadTask[]>("studio_list_downloads");
  },
  studioPauseDownload(jobId: string): Promise<boolean> {
    return callIpc<boolean>("studio_pause_download", { jobId });
  },
  studioResumeDownload(jobId: string): Promise<void> {
    return callIpc<void>("studio_resume_download", { jobId });
  },
  studioRemoveDownload(jobId: string): Promise<void> {
    return callIpc<void>("studio_remove_download", { jobId });
  },
  studioSearchRemoteModels(params: {
    query: string;
    mirror: MirrorId;
    limit?: number;
    onlyFitting?: boolean;
  }): Promise<StudioRemoteModelResult[]> {
    return callIpc<StudioRemoteModelResult[]>("studio_search_remote_models", {
      query: params.query,
      mirror: params.mirror,
      limit: params.limit ?? 12,
      onlyFitting: params.onlyFitting ?? false,
    });
  },
  studioDownloadRemoteModel(params: {
    repoId: string;
    filename: string;
    mirror: MirrorId;
  }): Promise<string> {
    return callIpc<string>("studio_download_remote_model", {
      repoId: params.repoId,
      filename: params.filename,
      mirror: params.mirror,
    });
  },
  studioEnhancePrompt(params: {
    rawPrompt: string;
    mode: StudioPromptMode;
    targetFamily?: string | null;
  }): Promise<string> {
    return callIpc<string>("studio_enhance_prompt", {
      rawPrompt: params.rawPrompt,
      mode: params.mode,
      targetFamily: params.targetFamily ?? null,
    });
  },
  studioGenerateImage(req: StudioGenerateRequest): Promise<string> {
    return callIpc<string>("studio_generate_image", { req });
  },
  studioEditImage(req: StudioEditRequest): Promise<string> {
    return callIpc<string>("studio_edit_image", { req });
  },

  // Events
  listen<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
    return listen<T>(event, (e) => handler(e.payload));
  },
  onStudioJobProgress(handler: (payload: StudioJobProgressEvent) => void): Promise<UnlistenFn> {
    return listen<StudioJobProgressEvent>("studio://job-progress", (e) => handler(e.payload));
  },
  onStudioJobDone(handler: (payload: StudioJobDoneEvent) => void): Promise<UnlistenFn> {
    return listen<StudioJobDoneEvent>("studio://job-done", (e) => handler(e.payload));
  },
  onStudioJobError(handler: (payload: StudioJobErrorEvent) => void): Promise<UnlistenFn> {
    return listen<StudioJobErrorEvent>("studio://job-error", (e) => handler(e.payload));
  },
  onStudioAssetsUpdated(handler: (payload: StudioAssetsUpdatedEvent) => void): Promise<UnlistenFn> {
    return listen<StudioAssetsUpdatedEvent>("studio://assets-updated", (e) => handler(e.payload));
  },
  onStudioDownloadProgress(handler: (payload: StudioDownloadTask) => void): Promise<UnlistenFn> {
    return listen<StudioDownloadTask>("studio://download-progress", (e) => handler(e.payload));
  },
};
