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
  MessageRecord,
  MirrorId,
  ModelDirectory,
  ModelProfile,
  ModelRecord,
  PlanOverrides,
  PreFlightResult,
  Project,
  RemoteModelResult,
  RuntimeStatus,
  SamplingOverrides,
  ScanSummary,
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

  // Events
  listen<T>(event: string, handler: (payload: T) => void): Promise<UnlistenFn> {
    return listen<T>(event, (e) => handler(e.payload));
  },
};
