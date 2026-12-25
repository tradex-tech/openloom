import { create } from "zustand";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type {
  AppErrorPayload,
  OutpaintSpec,
  QuickEditOps,
  StudioAsset,
  StudioCollection,
  StudioMediaType,
  StudioModelRecord,
  StudioPromptMode,
  StudioQualityPreset,
  UpscalePreset,
} from "@/core/types/ipc";
import {
  aspectRatioToSize,
  fileToBase64DataUrl,
  isTauriRuntime,
  type StudioAspectRatio,
} from "./studioUtils";

export type StudioViewMode = "canvas" | "library";
export type StudioActiveTool = "none" | "annotate" | "outpaint" | "quick_edit";

export interface ActiveStudioJob {
  jobId: string;
  batchId?: string;
  phase: string;
  percent: number;
  currentStep: number;
  totalSteps: number;
  itemIndex?: number;
  itemTotal?: number;
  startedAtMs?: number;
  modelLabel?: string;
  promptPreview?: string;
  width?: number;
  height?: number;
}

export interface StudioModelPresetOption {
  family: string;
  label: string;
  steps: number;
  cfg: number;
  sampler: string;
  supportsNegative: boolean;
}

export const STUDIO_MODEL_PRESETS: ReadonlyArray<StudioModelPresetOption> = [
  {
    family: "qwen-image-2.1",
    label: "Qwen-Image-2.1",
    steps: 20,
    cfg: 4.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "qwen-image-edit-2511",
    label: "Qwen-Image-Edit 2511",
    steps: 20,
    cfg: 4.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "qwen-image-2512",
    label: "Qwen-Image 2512",
    steps: 20,
    cfg: 4.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "flux2-klein-4b",
    label: "FLUX.2 [klein] 4B",
    steps: 4,
    cfg: 1.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "flux2-klein-9b",
    label: "FLUX.2 [klein] 9B",
    steps: 4,
    cfg: 1.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "flux2-dev",
    label: "FLUX.2 [dev]",
    steps: 20,
    cfg: 1.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "flux1-kontext-dev",
    label: "FLUX.1 Kontext [dev]",
    steps: 20,
    cfg: 1.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "flux1-dev",
    label: "FLUX.1 [dev]",
    steps: 20,
    cfg: 1.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "qwen-image",
    label: "Qwen-Image",
    steps: 20,
    cfg: 4.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "qwen-image-edit",
    label: "Qwen-Image-Edit",
    steps: 20,
    cfg: 4.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "flux1-schnell",
    label: "FLUX.1-schnell",
    steps: 4,
    cfg: 1.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "z-image-turbo",
    label: "Z-Image-Turbo",
    steps: 8,
    cfg: 1.0,
    sampler: "euler",
    supportsNegative: false,
  },
  {
    family: "sdxl-turbo",
    label: "SDXL Turbo",
    steps: 4,
    cfg: 1.0,
    sampler: "euler_a",
    supportsNegative: false,
  },
  {
    family: "sdxl",
    label: "SDXL 1.0",
    steps: 25,
    cfg: 6.5,
    sampler: "euler_a",
    supportsNegative: true,
  },
];

export type StudioPromptSubmitMode = "generate" | "edit";

export function isInstructionEditFamily(family: string, role?: string): boolean {
  const f = family.toLowerCase();
  return (
    role === "edit" ||
    f.includes("qwen-image-edit") ||
    f.includes("qwen_image_edit") ||
    f.includes("qwen-image-2.1") ||
    f.includes("qwen_image_2.1") ||
    f.includes("flux2") ||
    f.includes("flux-2") ||
    f.includes("kontext")
  );
}

interface StudioState {
  viewMode: StudioViewMode;
  libraryScope: string; // "all" | "inbox" | "favorites" | collectionId
  libraryMediaFilter: StudioMediaType | null;
  libraryQuery: string;
  libraryTagFilter: string | null;

  collections: StudioCollection[];
  installedModels: StudioModelRecord[];
  enhancingPrompt: boolean;
  allAssetsCount: number;
  inboxCount: number;
  favoritesCount: number;
  assets: StudioAsset[];
  loading: boolean;

  activeAsset: StudioAsset | null;
  sessionAssets: StudioAsset[];
  compareBeforeAsset: StudioAsset | null;
  compareEnabled: boolean;
  lineage: StudioAsset[];
  inspectedAsset: StudioAsset | null;
  inspectedLineage: StudioAsset[];

  activeTool: StudioActiveTool;
  promptMode: StudioPromptSubmitMode;
  pendingMaskBase64: string | null;
  pendingOutpaint: OutpaintSpec | null;
  cutoutBg: string;
  batchModalOpen: boolean;

  activeJob: ActiveStudioJob | null;
  lastError: AppErrorPayload | null;
  noticeKey: string | null;

  // Prompt & 2-tier params
  prompt: string;
  negativePrompt: string;
  aspectRatio: StudioAspectRatio;
  qualityPreset: StudioQualityPreset;
  batchCount: 1 | 2 | 4;
  selectedModelFamily: string;
  width: number;
  height: number;
  lockAspect: boolean;
  steps: number;
  cfgScale: number;
  sampler: string;
  seed: number | null;
  seedLocked: boolean;
  denoiseStrength: number;
  featherPx: number;
  referenceAsset: StudioAsset | null;

  // Actions
  hydrate: () => Promise<void>;
  initListeners: () => Promise<() => void>;
  refreshCollections: () => Promise<void>;
  refreshModels: () => Promise<void>;
  refreshAssets: () => Promise<void>;
  refreshCounts: () => Promise<void>;

  setViewMode: (mode: StudioViewMode) => void;
  openLibraryScope: (scope: string) => Promise<void>;
  setLibraryMediaFilter: (media: StudioMediaType | null) => Promise<void>;
  setLibraryQuery: (query: string) => void;
  setLibraryTagFilter: (tag: string | null) => Promise<void>;

  newCanvas: () => void;
  backToCanvas: () => void;
  openAssetInCanvas: (asset: StudioAsset) => Promise<void>;
  selectSessionAsset: (asset: StudioAsset) => Promise<void>;
  selectLineageVersion: (asset: StudioAsset) => void;
  setCompareEnabled: (enabled: boolean) => void;
  setActiveTool: (tool: StudioActiveTool) => void;
  setPromptMode: (mode: StudioPromptSubmitMode) => void;
  setPendingMaskBase64: (mask: string | null) => void;
  setPendingOutpaint: (spec: OutpaintSpec | null) => void;
  setCutoutBg: (bg: string) => void;
  setBatchModalOpen: (open: boolean) => void;
  clearError: () => void;
  showNotice: (key: string | null) => void;

  openDetailDrawer: (asset: StudioAsset) => Promise<void>;
  closeDetailDrawer: () => void;

  setPrompt: (v: string) => void;
  setNegativePrompt: (v: string) => void;
  setAspectRatio: (ratio: StudioAspectRatio) => void;
  setQualityPreset: (preset: StudioQualityPreset) => void;
  setBatchCount: (count: 1 | 2 | 4) => void;
  selectModelFamily: (family: string) => void;
  resetModelDefaults: () => void;
  setDimensions: (width: number, height: number) => void;
  setLockAspect: (lock: boolean) => void;
  setSteps: (steps: number) => void;
  setCfgScale: (cfg: number) => void;
  setSampler: (sampler: string) => void;
  setSeed: (seed: number | null) => void;
  setSeedLocked: (locked: boolean) => void;
  setDenoiseStrength: (v: number) => void;
  setFeatherPx: (px: number) => void;
  setReferenceAsset: (asset: StudioAsset | null) => void;
  applyRemix: (asset: StudioAsset) => void;

  createCollection: (name: string) => Promise<StudioCollection | null>;
  renameCollection: (id: string, name: string) => Promise<void>;
  deleteCollection: (id: string) => Promise<void>;

  importFromFile: (file: File) => Promise<StudioAsset | null>;
  importFromPath: (sourcePath: string) => Promise<StudioAsset | null>;
  moveAsset: (assetId: string, collectionId: string | null) => Promise<void>;
  toggleFavorite: (assetId: string) => Promise<void>;
  updateTags: (assetId: string, tags: string[]) => Promise<void>;
  deleteAsset: (assetId: string, deleteFile?: boolean) => Promise<void>;
  revealInExplorer: (params: { assetId?: string; collectionId?: string }) => Promise<void>;
  exportAsset: (
    assetId: string,
    targetPath: string,
    format?: "png" | "jpg" | "webp",
    quality?: number,
  ) => Promise<void>;

  runQuickEdit: (ops: QuickEditOps) => Promise<StudioAsset | null>;
  runRemoveBackground: () => Promise<void>;
  runEraseObject: (maskBase64: string) => Promise<void>;
  runUpscale: (scale: 2 | 4, preset: UpscalePreset) => Promise<void>;
  enhancePrompt: (mode: StudioPromptMode) => Promise<void>;
  generateImage: () => Promise<void>;
  runEditImage: (opts?: {
    maskBase64?: string | null;
    outpaint?: OutpaintSpec | null;
  }) => Promise<void>;
  startBatch: (params: {
    paths: string[];
    tool: "bg_remove" | "upscale";
    outputDir: string;
    scale?: 2 | 4;
    preset?: UpscalePreset;
  }) => Promise<void>;
  cancelActiveJob: () => Promise<void>;
}

function toAppError(err: unknown): AppErrorPayload {
  if (isAppErrorPayload(err)) return err;
  return {
    code: "ERR_INTERNAL",
    message: err instanceof Error ? err.message : String(err),
    detail: null,
  };
}

export const useStudioStore = create<StudioState>((set, get) => ({
  viewMode: "canvas",
  libraryScope: "all",
  libraryMediaFilter: null,
  libraryQuery: "",
  libraryTagFilter: null,

  collections: [],
  installedModels: [],
  enhancingPrompt: false,
  allAssetsCount: 0,
  inboxCount: 0,
  favoritesCount: 0,
  assets: [],
  loading: false,

  activeAsset: null,
  sessionAssets: [],
  compareBeforeAsset: null,
  compareEnabled: false,
  lineage: [],
  inspectedAsset: null,
  inspectedLineage: [],

  activeTool: "none",
  promptMode: "generate",
  pendingMaskBase64: null,
  pendingOutpaint: null,
  cutoutBg: "checkerboard",
  batchModalOpen: false,

  activeJob: null,
  lastError: null,
  noticeKey: null,

  prompt: "",
  negativePrompt: "",
  aspectRatio: "1:1",
  qualityPreset: "balanced",
  batchCount: 1,
  selectedModelFamily: "qwen-image",
  width: 1024,
  height: 1024,
  lockAspect: true,
  steps: 20,
  cfgScale: 4.0,
  sampler: "euler",
  seed: null,
  seedLocked: false,
  denoiseStrength: 0.75,
  featherPx: 16,
  referenceAsset: null,

  hydrate: async () => {
    if (!isTauriRuntime()) return;
    set({ loading: true });
    try {
      await Promise.all([
        get().refreshCollections(),
        get().refreshModels(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
    } catch (err) {
      set({ lastError: toAppError(err) });
    } finally {
      set({ loading: false });
    }
  },

  initListeners: async () => {
    if (!isTauriRuntime()) return () => {};
    const unlisteners = await Promise.all([
      tauriClient.onStudioJobProgress((p) => {
        set((state) => {
          const prev = state.activeJob?.jobId === p.jobId ? state.activeJob : null;
          return {
            activeJob: {
              jobId: p.jobId,
              batchId: p.batchId ?? prev?.batchId,
              phase: p.phase,
              percent: p.percent,
              currentStep: p.currentStep || prev?.currentStep || 0,
              totalSteps: p.totalSteps || prev?.totalSteps || 0,
              itemIndex: p.itemIndex ?? prev?.itemIndex,
              itemTotal: p.itemTotal ?? prev?.itemTotal,
              startedAtMs: prev?.startedAtMs ?? Date.now(),
              modelLabel: prev?.modelLabel,
              promptPreview: prev?.promptPreview,
              width: prev?.width,
              height: prev?.height,
            },
          };
        });
      }),
      tauriClient.onStudioJobDone((payload) => {
        const current = get().activeAsset;
        const createdList = payload.assets;
        const created = createdList[0];
        if (created) {
          const wasEdit = get().promptMode === "edit" || get().activeTool !== "none";
          const nextSession = [...get().sessionAssets];
          for (const asset of createdList) {
            if (!nextSession.some((item) => item.id === asset.id)) {
              nextSession.push(asset);
            }
          }
          set({
            activeJob: null,
            sessionAssets: nextSession,
            compareBeforeAsset: wasEdit ? current : null,
            activeAsset: created,
            compareEnabled: wasEdit && current !== null,
            activeTool: "none",
            pendingMaskBase64: null,
            promptMode: wasEdit ? "edit" : "generate",
          });
          void tauriClient
            .studioGetLineage(created.rootAssetId)
            .then((lin) => set({ lineage: lin }))
            .catch(() => {});
        } else {
          set({ activeJob: null, noticeKey: "studio.batch.completed" });
        }
        void get().refreshCollections();
        void get().refreshModels();
        void get().refreshAssets();
        void get().refreshCounts();
      }),
      tauriClient.onStudioJobError((payload) => {
        const isCancelled = payload.error.message.toLowerCase().includes("cancelled");
        set({
          activeJob: null,
          lastError: isCancelled ? null : payload.error,
          noticeKey: isCancelled ? "studio.job.cancelled" : null,
        });
      }),
      tauriClient.onStudioAssetsUpdated(() => {
        void get().refreshCollections();
        void get().refreshModels();
        void get().refreshAssets();
        void get().refreshCounts();
        const cur = get().activeAsset;
        if (cur) {
          void tauriClient
            .studioGetLineage(cur.rootAssetId)
            .then((lin) => set({ lineage: lin }))
            .catch(() => {});
        }
      }),
    ]);

    return () => {
      for (const fn of unlisteners) fn();
    };
  },

  refreshCollections: async () => {
    if (!isTauriRuntime()) return;
    const cols = await tauriClient.studioListCollections();
    set({ collections: cols });
  },

  refreshModels: async () => {
    if (!isTauriRuntime()) return;
    const list = await tauriClient.studioListModels();
    const curFam = get().selectedModelFamily;
    const usable = list.filter(
      (m) => m.role === "t2i" || m.role === "edit" || m.role === "inpaint",
    );
    const pool = usable.length > 0 ? usable : list;
    set({ installedModels: list });
    if (pool.length > 0 && !pool.some((m) => m.family === curFam || m.id === curFam)) {
      const firstGen = pool.find((m) => m.role === "t2i" || m.role === "edit") ?? pool[0];
      get().selectModelFamily(firstGen.family);
    }
  },

  refreshCounts: async () => {
    if (!isTauriRuntime()) return;
    const all = await tauriClient.studioListAssets();
    const inbox = all.filter((a) => a.collectionId === null).length;
    const favs = all.filter((a) => a.isFavorite).length;
    set({ allAssetsCount: all.length, inboxCount: inbox, favoritesCount: favs });
  },

  refreshAssets: async () => {
    if (!isTauriRuntime()) return;
    const { libraryScope, libraryMediaFilter, libraryQuery, libraryTagFilter } = get();
    const params =
      libraryScope === "all"
        ? {}
        : libraryScope === "inbox"
          ? { inboxOnly: true }
          : libraryScope === "favorites"
            ? { favoriteOnly: true }
            : { collectionId: libraryScope };
    const assets = await tauriClient.studioListAssets({
      ...params,
      mediaType: libraryMediaFilter,
      query: libraryQuery.trim() || undefined,
      tag: libraryTagFilter,
    });
    set({ assets });
  },

  setViewMode: (mode) => set({ viewMode: mode }),

  openLibraryScope: async (scope) => {
    set({ libraryScope: scope, viewMode: "library", libraryTagFilter: null });
    await get().refreshAssets();
  },

  setLibraryMediaFilter: async (media) => {
    set({ libraryMediaFilter: media });
    await get().refreshAssets();
  },

  setLibraryQuery: (query) => {
    set({ libraryQuery: query });
    void get().refreshAssets();
  },

  setLibraryTagFilter: async (tag) => {
    set({ libraryTagFilter: tag });
    await get().refreshAssets();
  },

  newCanvas: () =>
    set({
      viewMode: "canvas",
      activeAsset: null,
      sessionAssets: [],
      compareBeforeAsset: null,
      compareEnabled: false,
      lineage: [],
      activeTool: "none",
      promptMode: "generate",
      pendingMaskBase64: null,
      lastError: null,
    }),

  backToCanvas: () => set({ viewMode: "canvas" }),

  openAssetInCanvas: async (asset) => {
    set((s) => ({
      viewMode: "canvas",
      activeAsset: asset,
      sessionAssets: s.sessionAssets.some((a) => a.id === asset.id)
        ? s.sessionAssets
        : [...s.sessionAssets, asset],
      activeTool: "none",
      promptMode: "edit",
      pendingMaskBase64: null,
      lastError: null,
    }));
    if (!isTauriRuntime()) return;
    try {
      const lin = await tauriClient.studioGetLineage(asset.rootAssetId);
      const parent = asset.parentAssetId
        ? lin.find((a) => a.id === asset.parentAssetId) ?? null
        : null;
      set({
        lineage: lin,
        compareBeforeAsset: parent,
        compareEnabled: false,
      });
    } catch {
      set({ lineage: [asset], compareBeforeAsset: null, compareEnabled: false });
    }
  },

  selectSessionAsset: async (asset) => {
    set({
      viewMode: "canvas",
      activeAsset: asset,
      activeTool: "none",
      pendingMaskBase64: null,
      lastError: null,
    });
    if (!isTauriRuntime()) return;
    try {
      const lin = await tauriClient.studioGetLineage(asset.rootAssetId);
      const parent = asset.parentAssetId
        ? lin.find((a) => a.id === asset.parentAssetId) ?? null
        : null;
      set({ lineage: lin, compareBeforeAsset: parent, compareEnabled: false });
    } catch {
      set({ lineage: [asset], compareBeforeAsset: null, compareEnabled: false });
    }
  },

  selectLineageVersion: (asset) => {
    const lin = get().lineage;
    const parent = asset.parentAssetId
      ? lin.find((a) => a.id === asset.parentAssetId) ?? null
      : null;
    set({
      viewMode: "canvas",
      activeAsset: asset,
      compareBeforeAsset: parent,
      compareEnabled: false,
      activeTool: "none",
      pendingMaskBase64: null,
    });
  },

  setCompareEnabled: (enabled) => set({ compareEnabled: enabled }),
  setActiveTool: (tool) =>
    set((s) => ({
      activeTool: tool,
      promptMode: tool === "annotate" || tool === "outpaint" ? "edit" : s.promptMode,
      pendingMaskBase64: tool === "annotate" ? s.pendingMaskBase64 : null,
    })),
  setPromptMode: (promptMode) => set({ promptMode }),
  setPendingMaskBase64: (mask) => set({ pendingMaskBase64: mask }),
  setPendingOutpaint: (spec) => set({ pendingOutpaint: spec }),
  setCutoutBg: (bg) => set({ cutoutBg: bg }),
  setBatchModalOpen: (open) => set({ batchModalOpen: open }),
  clearError: () => set({ lastError: null }),
  showNotice: (key) => set({ noticeKey: key }),

  openDetailDrawer: async (asset) => {
    set({ inspectedAsset: asset, inspectedLineage: [asset] });
    if (!isTauriRuntime()) return;
    try {
      const lin = await tauriClient.studioGetLineage(asset.rootAssetId);
      set({ inspectedLineage: lin });
    } catch {
      // Keep single asset fallback.
    }
  },

  closeDetailDrawer: () => set({ inspectedAsset: null, inspectedLineage: [] }),

  setPrompt: (prompt) => set({ prompt }),
  setNegativePrompt: (negativePrompt) => set({ negativePrompt }),
  setAspectRatio: (aspectRatio) => {
    const dims = aspectRatioToSize(aspectRatio);
    set({ aspectRatio, width: dims.width, height: dims.height });
  },
  setQualityPreset: (qualityPreset) => set({ qualityPreset }),
  setBatchCount: (batchCount) => set({ batchCount }),
  selectModelFamily: (family) => {
    const preset = STUDIO_MODEL_PRESETS.find((p) => p.family === family);
    if (!preset) {
      set({ selectedModelFamily: family });
      return;
    }
    set({
      selectedModelFamily: preset.family,
      steps: preset.steps,
      cfgScale: preset.cfg,
      sampler: preset.sampler,
    });
  },
  resetModelDefaults: () => {
    const family = get().selectedModelFamily;
    get().selectModelFamily(family);
  },
  setDimensions: (width, height) => set({ width, height }),
  setLockAspect: (lockAspect) => set({ lockAspect }),
  setSteps: (steps) => set({ steps }),
  setCfgScale: (cfgScale) => set({ cfgScale }),
  setSampler: (sampler) => set({ sampler }),
  setSeed: (seed) => set({ seed }),
  setSeedLocked: (seedLocked) => set({ seedLocked }),
  setDenoiseStrength: (denoiseStrength) => set({ denoiseStrength }),
  setFeatherPx: (featherPx) => set({ featherPx }),
  setReferenceAsset: (referenceAsset) => set({ referenceAsset }),

  applyRemix: (asset) => {
    let parsed: Record<string, unknown> = {};
    try {
      parsed = JSON.parse(asset.paramsJson) as Record<string, unknown>;
    } catch {
      parsed = {};
    }
    set({
      viewMode: "canvas",
      prompt: asset.prompt ?? "",
      negativePrompt: asset.negativePrompt ?? "",
      width: asset.width || 1024,
      height: asset.height || 1024,
      steps: typeof parsed.steps === "number" ? parsed.steps : get().steps,
      cfgScale: typeof parsed.cfg === "number" ? parsed.cfg : get().cfgScale,
      seed: typeof parsed.seed === "number" ? parsed.seed : null,
      seedLocked: typeof parsed.seed === "number",
      inspectedAsset: null,
      noticeKey: "studio.remixLoaded",
    });
  },

  createCollection: async (name) => {
    try {
      const created = await tauriClient.studioCreateCollection(name);
      await get().refreshCollections();
      return created;
    } catch (err) {
      set({ lastError: toAppError(err) });
      return null;
    }
  },

  renameCollection: async (id, name) => {
    try {
      await tauriClient.studioRenameCollection(id, name);
      await Promise.all([get().refreshCollections(), get().refreshAssets()]);
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  deleteCollection: async (id) => {
    try {
      await tauriClient.studioDeleteCollection(id, true);
      if (get().libraryScope === id) {
        set({ libraryScope: "all" });
      }
      await Promise.all([
        get().refreshCollections(),
        get().refreshModels(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  importFromFile: async (file) => {
    try {
      const { dataUrl, mimeType } = await fileToBase64DataUrl(file);
      const colId =
        get().viewMode === "library" &&
        !["all", "inbox", "favorites"].includes(get().libraryScope)
          ? get().libraryScope
          : null;
      const asset = await tauriClient.studioImportImageBytes({
        bytesBase64: dataUrl,
        mimeType,
        collectionId: colId,
      });
      await get().openAssetInCanvas(asset);
      await Promise.all([
        get().refreshCollections(),
        get().refreshModels(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
      return asset;
    } catch (err) {
      set({ lastError: toAppError(err) });
      return null;
    }
  },

  importFromPath: async (sourcePath) => {
    try {
      const colId =
        get().viewMode === "library" &&
        !["all", "inbox", "favorites"].includes(get().libraryScope)
          ? get().libraryScope
          : null;
      const asset = await tauriClient.studioImportImage(sourcePath, colId);
      await get().openAssetInCanvas(asset);
      await Promise.all([
        get().refreshCollections(),
        get().refreshModels(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
      return asset;
    } catch (err) {
      set({ lastError: toAppError(err) });
      return null;
    }
  },

  moveAsset: async (assetId, collectionId) => {
    try {
      const updated = await tauriClient.studioMoveAsset(assetId, collectionId);
      set((s) => ({
        activeAsset: s.activeAsset?.id === assetId ? updated : s.activeAsset,
        inspectedAsset: s.inspectedAsset?.id === assetId ? updated : s.inspectedAsset,
        lineage: s.lineage.map((a) => (a.id === assetId ? updated : a)),
      }));
      await Promise.all([
        get().refreshCollections(),
        get().refreshModels(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  toggleFavorite: async (assetId) => {
    const target =
      get().assets.find((a) => a.id === assetId) ??
      (get().activeAsset?.id === assetId ? get().activeAsset : null) ??
      (get().inspectedAsset?.id === assetId ? get().inspectedAsset : null);
    if (!target) return;
    try {
      const updated = await tauriClient.studioUpdateAssetMeta({
        assetId,
        isFavorite: !target.isFavorite,
      });
      set((s) => ({
        activeAsset: s.activeAsset?.id === assetId ? updated : s.activeAsset,
        inspectedAsset: s.inspectedAsset?.id === assetId ? updated : s.inspectedAsset,
        assets: s.assets.map((a) => (a.id === assetId ? updated : a)),
      }));
      await get().refreshCounts();
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  updateTags: async (assetId, tags) => {
    try {
      const updated = await tauriClient.studioUpdateAssetMeta({ assetId, tags });
      set((s) => ({
        activeAsset: s.activeAsset?.id === assetId ? updated : s.activeAsset,
        inspectedAsset: s.inspectedAsset?.id === assetId ? updated : s.inspectedAsset,
        assets: s.assets.map((a) => (a.id === assetId ? updated : a)),
      }));
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  deleteAsset: async (assetId, deleteFile = true) => {
    try {
      await tauriClient.studioDeleteAsset(assetId, deleteFile);
      const prev = get();
      const nextSession = prev.sessionAssets.filter((a) => a.id !== assetId);
      const nextLineage = prev.lineage.filter((a) => a.id !== assetId);
      if (prev.activeAsset?.id === assetId) {
        const fallback =
          nextLineage.length > 0
            ? nextLineage[nextLineage.length - 1]
            : nextSession.length > 0
              ? nextSession[nextSession.length - 1]
              : null;
        set({
          activeAsset: fallback,
          sessionAssets: nextSession,
          lineage: fallback && nextLineage.some((a) => a.id === fallback.id) ? nextLineage : fallback ? [fallback] : [],
          compareBeforeAsset: null,
          compareEnabled: false,
          activeTool: "none",
          pendingMaskBase64: null,
          promptMode: fallback ? prev.promptMode : "generate",
        });
      } else {
        set({
          sessionAssets: nextSession,
          lineage: nextLineage,
        });
      }
      if (prev.inspectedAsset?.id === assetId) {
        set({ inspectedAsset: null, inspectedLineage: [] });
      }
      await Promise.all([
        get().refreshCollections(),
        get().refreshModels(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  revealInExplorer: async (params) => {
    try {
      await tauriClient.studioRevealInExplorer(params);
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  exportAsset: async (assetId, targetPath, format, quality) => {
    try {
      await tauriClient.studioExportAsset({ assetId, targetPath, format, quality });
      set({ noticeKey: "studio.exported" });
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  runQuickEdit: async (ops) => {
    const current = get().activeAsset;
    if (!current) return null;
    try {
      const updated = await tauriClient.studioQuickEdit(current.id, ops);
      set({
        compareBeforeAsset: current,
        activeAsset: updated,
        compareEnabled: true,
        activeTool: "none",
      });
      const lin = await tauriClient.studioGetLineage(updated.rootAssetId);
      set({ lineage: lin });
      await Promise.all([
        get().refreshCollections(),
        get().refreshModels(),
        get().refreshAssets(),
        get().refreshCounts(),
      ]);
      return updated;
    } catch (err) {
      set({ lastError: toAppError(err) });
      return null;
    }
  },

  runRemoveBackground: async () => {
    const current = get().activeAsset;
    if (!current) return;
    try {
      set({ lastError: null, noticeKey: null });
      const jobId = await tauriClient.studioRemoveBackground(current.id);
      set({
        activeJob: {
          jobId,
          phase: "preparing",
          percent: 5,
          currentStep: 0,
          totalSteps: 1,
        },
      });
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  runEraseObject: async (maskBase64) => {
    const current = get().activeAsset;
    if (!current) return;
    try {
      set({ lastError: null, noticeKey: null });
      const jobId = await tauriClient.studioEraseObject(
        current.id,
        maskBase64,
        get().featherPx,
      );
      set({
        activeJob: {
          jobId,
          phase: "preparing",
          percent: 5,
          currentStep: 0,
          totalSteps: 1,
        },
      });
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  runUpscale: async (scale, preset) => {
    const current = get().activeAsset;
    if (!current) return;
    try {
      set({ lastError: null, noticeKey: null });
      const jobId = await tauriClient.studioUpscaleImage(current.id, scale, preset);
      set({
        activeJob: {
          jobId,
          phase: "preparing",
          percent: 5,
          currentStep: 0,
          totalSteps: 1,
        },
      });
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  enhancePrompt: async (mode) => {
    const raw = get().prompt.trim();
    if (!raw) {
      set({ noticeKey: "studio.notice.enterPromptFirst" });
      return;
    }
    set({ enhancingPrompt: true, lastError: null, noticeKey: null });
    try {
      const enhanced = await tauriClient.studioEnhancePrompt({
        rawPrompt: raw,
        mode,
        targetFamily: get().selectedModelFamily,
      });
      set({ prompt: enhanced, noticeKey: "studio.notice.promptEnhanced" });
    } catch (err) {
      set({ lastError: toAppError(err) });
    } finally {
      set({ enhancingPrompt: false });
    }
  },

  generateImage: async () => {
    const s = get();
    const trimmed = s.prompt.trim();
    if (!trimmed) {
      set({ noticeKey: "studio.notice.enterPromptFirst" });
      return;
    }
    const matched =
      s.installedModels.find(
        (m) => m.family === s.selectedModelFamily || m.id === s.selectedModelFamily,
      ) ?? s.installedModels.find((m) => m.role === "t2i");
    if (!matched) {
      set({ noticeKey: "studio.notice.noImageModelInstalled" });
      return;
    }
    const colId =
      s.viewMode === "library" && !["all", "inbox", "favorites"].includes(s.libraryScope)
        ? s.libraryScope
        : null;
    try {
      set({ lastError: null, noticeKey: null });
      const jobId = await tauriClient.studioGenerateImage({
        modelId: matched.id,
        prompt: trimmed,
        negativePrompt: s.negativePrompt.trim() || null,
        referenceAssetId: s.referenceAsset?.id ?? null,
        width: s.width,
        height: s.height,
        steps: s.steps,
        cfgScale: s.cfgScale,
        sampler: s.sampler,
        seed: s.seedLocked && s.seed !== null ? BigInt(Math.round(s.seed)) : null,
        batchCount: s.batchCount,
        denoiseStrength: s.referenceAsset ? s.denoiseStrength : null,
        collectionId: colId,
      });
      set({
        activeJob: {
          jobId,
          phase: "loading_model",
          percent: 5,
          currentStep: 0,
          totalSteps: s.steps,
          startedAtMs: Date.now(),
          modelLabel: matched.displayName,
          promptPreview: trimmed,
          width: s.width,
          height: s.height,
        },
      });
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  runEditImage: async (opts) => {
    const s = get();
    const current = s.activeAsset;
    if (!current) return;
    const isOutpaint = opts?.outpaint !== undefined && opts?.outpaint !== null;
    if (!isOutpaint && !s.prompt.trim()) {
      set({ noticeKey: "studio.notice.enterPromptFirst" });
      return;
    }
    const preferEdit = !isOutpaint;
    const matched =
      s.installedModels.find(
        (m) => m.family === s.selectedModelFamily || m.id === s.selectedModelFamily,
      ) ??
      (preferEdit
        ? s.installedModels.find((m) => m.role === "edit")
        : undefined) ??
      s.installedModels.find((m) => m.role === "inpaint" || m.role === "t2i");
    if (!matched) {
      set({ noticeKey: "studio.notice.noImageModelInstalled" });
      return;
    }
    try {
      set({ lastError: null, noticeKey: null });
      const jobId = await tauriClient.studioEditImage({
        assetId: current.id,
        modelId: matched.id,
        prompt: s.prompt.trim(),
        negativePrompt: s.negativePrompt.trim() || null,
        referenceAssetId: s.referenceAsset?.id ?? null,
        maskBase64: opts?.maskBase64 ?? null,
        outpaint: opts?.outpaint ?? null,
        steps: s.steps,
        cfgScale: s.cfgScale,
        denoiseStrength: s.denoiseStrength,
        seed: s.seedLocked && s.seed !== null ? BigInt(Math.round(s.seed)) : null,
        featherPx: s.featherPx,
      });
      set({
        activeJob: {
          jobId,
          phase: "loading_model",
          percent: 5,
          currentStep: 0,
          totalSteps: s.steps,
          startedAtMs: Date.now(),
          modelLabel: matched.displayName,
          promptPreview: s.prompt.trim(),
          width: opts?.outpaint?.targetWidth ?? current.width,
          height: opts?.outpaint?.targetHeight ?? current.height,
        },
      });
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  startBatch: async (params) => {
    try {
      set({ lastError: null, noticeKey: null });
      const batchId = await tauriClient.studioStartBatch(params);
      set({
        activeJob: {
          jobId: batchId,
          batchId,
          phase: "batch_processing",
          percent: 0,
          currentStep: 0,
          totalSteps: params.paths.length,
          itemIndex: 0,
          itemTotal: params.paths.length,
        },
      });
    } catch (err) {
      set({ lastError: toAppError(err) });
    }
  },

  cancelActiveJob: async () => {
    const job = get().activeJob;
    if (!job) return;
    try {
      await tauriClient.studioCancelJob(job.jobId);
    } catch {
      // Ignore cancel race.
    }
  },
}));
