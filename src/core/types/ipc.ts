// Re-exports auto-generated DTOs from `openloom-core` (`cargo test -p openloom-core --features ts`).
export type { AppErrorPayload } from "./generated/AppErrorPayload";
export type { BackendKind } from "./generated/BackendKind";
export type { BenchmarkResult } from "./generated/BenchmarkResult";
export type { ChatMetrics } from "./generated/ChatMetrics";
export type { Conversation } from "./generated/Conversation";
export type { DirectorySourceType } from "./generated/DirectorySourceType";
export type { DownloadStatus } from "./generated/DownloadStatus";
export type { DownloadTask } from "./generated/DownloadTask";
export type { EngineKind } from "./generated/EngineKind";
export type { EngineRecord } from "./generated/EngineRecord";
export type { EngineReleaseInfo } from "./generated/EngineReleaseInfo";
export type { ExperienceRating } from "./generated/ExperienceRating";
export type { GatewayStatus } from "./generated/GatewayStatus";
export type { GgufMetadata } from "./generated/GgufMetadata";
export type { GpuAdapter } from "./generated/GpuAdapter";
export type { HardwareBudgetSummary } from "./generated/HardwareBudgetSummary";
export type { HardwareSnapshot } from "./generated/HardwareSnapshot";
export type { InspectAndPlanResult } from "./generated/InspectAndPlanResult";
export type { KvCacheType } from "./generated/KvCacheType";
export type { LaunchPlan } from "./generated/LaunchPlan";
export type { MemoryProcessEntry } from "./generated/MemoryProcessEntry";
export type { MemoryReading } from "./generated/MemoryReading";
export type { MemoryUsageReport } from "./generated/MemoryUsageReport";
export type { MessageRecord } from "./generated/MessageRecord";
export type { MessageRole } from "./generated/MessageRole";
export type { MirrorId } from "./generated/MirrorId";
export type { ModelDirectory } from "./generated/ModelDirectory";
export type { ModelProfile } from "./generated/ModelProfile";
export type { ModelRecord } from "./generated/ModelRecord";
export type { ModelSourceType } from "./generated/ModelSourceType";
export type { PreFlightResult } from "./generated/PreFlightResult";
export type { Project } from "./generated/Project";
export type { QuantQualityTier } from "./generated/QuantQualityTier";
export type { RankedImageItem } from "./generated/RankedImageItem";
export type { RankedLlmItem } from "./generated/RankedLlmItem";
export type { RankingSource } from "./generated/RankingSource";
export type { RankingsSnapshot } from "./generated/RankingsSnapshot";
export type { RemoteFitEstimate } from "./generated/RemoteFitEstimate";
export type { RemoteModelResult } from "./generated/RemoteModelResult";
export type { RuntimeStateKind } from "./generated/RuntimeStateKind";
export type { RuntimeStatus } from "./generated/RuntimeStatus";
export type { ScanSummary } from "./generated/ScanSummary";
export type { ScannedModel } from "./generated/ScannedModel";
export type { OutpaintSpec } from "./generated/OutpaintSpec";
export type { QuickEditOps } from "./generated/QuickEditOps";
export type { StudioAsset } from "./generated/StudioAsset";
export type { StudioCatalogComponent } from "./generated/StudioCatalogComponent";
export type { StudioCatalogItem } from "./generated/StudioCatalogItem";
export type { StudioCollection } from "./generated/StudioCollection";
export type { StudioDownloadTask } from "./generated/StudioDownloadTask";
export type { StudioEditRequest } from "./generated/StudioEditRequest";
export type { StudioEngineKind } from "./generated/StudioEngineKind";
export type { StudioEngineStatus } from "./generated/StudioEngineStatus";
export type { StudioGenerateRequest } from "./generated/StudioGenerateRequest";
export type { StudioHardwareFit } from "./generated/StudioHardwareFit";
export type { StudioMediaType } from "./generated/StudioMediaType";
export type { StudioModelProfile } from "./generated/StudioModelProfile";
export type { StudioModelRecord } from "./generated/StudioModelRecord";
export type { StudioModelRole } from "./generated/StudioModelRole";
export type { StudioModelSource } from "./generated/StudioModelSource";
export type { StudioOperation } from "./generated/StudioOperation";
export type { StudioPromptMode } from "./generated/StudioPromptMode";
export type { StudioQualityPreset } from "./generated/StudioQualityPreset";
export type { StudioRemoteModelResult } from "./generated/StudioRemoteModelResult";

import type { AppErrorPayload as GeneratedAppErrorPayload } from "./generated/AppErrorPayload";
import type { PlanOverrides as GeneratedPlanOverrides } from "./generated/PlanOverrides";
import type { SamplingOverrides as GeneratedSamplingOverrides } from "./generated/SamplingOverrides";
import type { StudioAsset as GeneratedStudioAsset } from "./generated/StudioAsset";

// Ergonomic partial input types for IPC calls (Rust `Option<T>` accepts omitted fields or `null`).
export type PlanOverrides = Partial<GeneratedPlanOverrides>;
export type SamplingOverrides = Partial<GeneratedSamplingOverrides>;

export type UpscalePreset = "photo" | "anime" | "fast";

export interface StudioJobProgressEvent {
  jobId: string;
  batchId?: string;
  phase: string;
  currentStep: number;
  totalSteps: number;
  percent: number;
  etaSeconds?: number;
  itemIndex?: number;
  itemTotal?: number;
}

export interface StudioJobDoneEvent {
  jobId: string;
  assets: GeneratedStudioAsset[];
}

export interface StudioJobErrorEvent {
  jobId: string;
  error: GeneratedAppErrorPayload;
}

export interface StudioAssetsUpdatedEvent {
  collectionId?: string | null;
  rootAssetId?: string | null;
}
