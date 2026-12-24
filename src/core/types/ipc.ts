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
export type { MemoryReading } from "./generated/MemoryReading";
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
export type { RemoteFitEstimate } from "./generated/RemoteFitEstimate";
export type { RemoteModelResult } from "./generated/RemoteModelResult";
export type { RuntimeStateKind } from "./generated/RuntimeStateKind";
export type { RuntimeStatus } from "./generated/RuntimeStatus";
export type { ScanSummary } from "./generated/ScanSummary";
export type { ScannedModel } from "./generated/ScannedModel";

import type { PlanOverrides as GeneratedPlanOverrides } from "./generated/PlanOverrides";
import type { SamplingOverrides as GeneratedSamplingOverrides } from "./generated/SamplingOverrides";

// Ergonomic partial input types for IPC calls (Rust `Option<T>` accepts omitted fields or `null`).
export type PlanOverrides = Partial<GeneratedPlanOverrides>;
export type SamplingOverrides = Partial<GeneratedSamplingOverrides>;
