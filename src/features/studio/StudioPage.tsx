import { useEffect } from "react";
import { open } from "@tauri-apps/plugin-dialog";
import { AssetDetailDrawer } from "./AssetDetailDrawer";
import { BatchQueueModal } from "./BatchQueueModal";
import { LibraryGrid } from "./LibraryGrid";
import { StudioCanvas } from "./StudioCanvas";
import { StudioPromptBar } from "./StudioPromptBar";
import { StudioSidebar } from "./StudioSidebar";
import { useStudioStore } from "./useStudioStore";

interface StudioPageProps {
  sidebarOpen: boolean;
  onOpenImageModels?: () => void;
}

/**
 * OpenLoom Local Studio (Sprint D2 + D3):
 * single collapsible 240px sidebar + zero-occlusion canvas + bottom conversational prompt bar.
 * Strictly zero emojis and 100% Bento design tokens.
 */
export function StudioPage({ sidebarOpen, onOpenImageModels }: StudioPageProps) {
  const s = useStudioStore();

  useEffect(() => {
    void s.hydrate();
    let cleanup: (() => void) | undefined;
    void s.initListeners().then((fn) => {
      cleanup = fn;
    });
    return () => {
      cleanup?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const pickImageAndImport = async () => {
    const selected = await open({
      multiple: false,
      filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp"] }],
    });
    if (typeof selected === "string" && selected) {
      await s.importFromPath(selected);
    }
  };

  const handlePromptSubmit = () => {
    if (s.activeTool === "outpaint" && s.pendingOutpaint) {
      void s.runEditImage({ outpaint: s.pendingOutpaint });
      return;
    }
    if (s.activeTool === "annotate" && s.pendingMaskBase64) {
      if (!s.prompt.trim()) {
        void s.runEraseObject(s.pendingMaskBase64);
      } else {
        void s.runEditImage({ maskBase64: s.pendingMaskBase64 });
      }
      return;
    }
    if (s.activeAsset && s.promptMode === "edit") {
      void s.runEditImage({});
      return;
    }
    void s.generateImage();
  };

  const handleRevealLibraryFolder = () => {
    if (["all", "inbox", "favorites"].includes(s.libraryScope)) {
      void s.revealInExplorer({});
    } else {
      void s.revealInExplorer({ collectionId: s.libraryScope });
    }
  };

  return (
    <div className="flex h-full min-h-0 overflow-hidden bg-[var(--bg-canvas)]">
      {sidebarOpen && (
        <StudioSidebar
          viewMode={s.viewMode}
          libraryScope={s.libraryScope}
          collections={s.collections}
          allAssetsCount={s.allAssetsCount}
          inboxCount={s.inboxCount}
          favoritesCount={s.favoritesCount}
          lineage={s.lineage}
          activeAssetId={s.activeAsset?.id ?? null}
          onNewCanvas={s.newCanvas}
          onSelectLineageVersion={s.selectLineageVersion}
          onOpenLibraryScope={(scope) => void s.openLibraryScope(scope)}
          onCreateCollection={s.createCollection}
          onRenameCollection={s.renameCollection}
          onDeleteCollection={s.deleteCollection}
          onDeleteAsset={(id) => s.deleteAsset(id, true)}
          onRevealCollection={(id) => void s.revealInExplorer({ collectionId: id })}
        />
      )}

      {s.viewMode === "library" ? (
        <LibraryGrid
          scope={s.libraryScope}
          collections={s.collections}
          assets={s.assets}
          mediaFilter={s.libraryMediaFilter}
          query={s.libraryQuery}
          tagFilter={s.libraryTagFilter}
          onChangeMediaFilter={(m) => void s.setLibraryMediaFilter(m)}
          onChangeQuery={s.setLibraryQuery}
          onChangeTagFilter={(tg) => void s.setLibraryTagFilter(tg)}
          onBackToCanvas={s.backToCanvas}
          onSelectAsset={(asset) => void s.openDetailDrawer(asset)}
          onOpenAssetInCanvas={(asset) => void s.openAssetInCanvas(asset)}
          onToggleFavorite={(id) => void s.toggleFavorite(id)}
          onDeleteAsset={(id) => s.deleteAsset(id, true)}
          onRevealFolder={handleRevealLibraryFolder}
          onImportClick={() => void pickImageAndImport()}
        />
      ) : (
        <div className="flex min-w-0 flex-1 flex-col">
          <StudioCanvas
            activeAsset={s.activeAsset}
            sessionAssets={s.sessionAssets}
            compareBeforeAsset={s.compareBeforeAsset}
            compareEnabled={s.compareEnabled}
            collections={s.collections}
            activeTool={s.activeTool}
            cutoutBg={s.cutoutBg}
            activeJob={s.activeJob}
            lastError={s.lastError}
            noticeKey={s.noticeKey}
            onImportClick={() => void pickImageAndImport()}
            onDropFile={(file) => void s.importFromFile(file)}
            onPasteFile={(file) => void s.importFromFile(file)}
            onOpenBatch={() => s.setBatchModalOpen(true)}
            onSelectSessionAsset={(asset) => void s.selectSessionAsset(asset)}
            onSelectTool={s.setActiveTool}
            onMaskChange={s.setPendingMaskBase64}
            onRemoveBackground={() => void s.runRemoveBackground()}
            onEraseObject={(mask) => void s.runEraseObject(mask)}
            onUpscale={(scale, preset) => void s.runUpscale(scale, preset)}
            onQuickEdit={async (ops) => {
              await s.runQuickEdit(ops);
            }}
            onOutpaintSpecChange={s.setPendingOutpaint}
            onApplyOutpaint={(spec) => void s.runEditImage({ outpaint: spec })}
            onToggleCompare={() => s.setCompareEnabled(!s.compareEnabled)}
            onChangeCutoutBg={s.setCutoutBg}
            onMoveAsset={(id, cid) => void s.moveAsset(id, cid)}
            onRevealAsset={(id) => void s.revealInExplorer({ assetId: id })}
            onExportAsset={(id, path) => s.exportAsset(id, path)}
            onDeleteAsset={(id) => s.deleteAsset(id, true)}
            onCancelJob={() => void s.cancelActiveJob()}
            onClearError={s.clearError}
            onClearNotice={() => s.showNotice(null)}
          />

          <StudioPromptBar
            prompt={s.prompt}
            negativePrompt={s.negativePrompt}
            aspectRatio={s.aspectRatio}
            qualityPreset={s.qualityPreset}
            batchCount={s.batchCount}
            selectedModelFamily={s.selectedModelFamily}
            installedModels={s.installedModels}
            promptMode={s.promptMode}
            enhancingPrompt={s.enhancingPrompt}
            width={s.width}
            height={s.height}
            lockAspect={s.lockAspect}
            steps={s.steps}
            cfgScale={s.cfgScale}
            sampler={s.sampler}
            seed={s.seed}
            seedLocked={s.seedLocked}
            denoiseStrength={s.denoiseStrength}
            featherPx={s.featherPx}
            hasActiveAsset={s.activeAsset !== null}
            isAnnotating={s.activeTool === "annotate"}
            isOutpainting={s.activeTool === "outpaint"}
            hasMask={s.pendingMaskBase64 !== null}
            busy={s.activeJob !== null}
            onChangePrompt={s.setPrompt}
            onChangeNegativePrompt={s.setNegativePrompt}
            onChangeAspectRatio={s.setAspectRatio}
            onChangeQualityPreset={s.setQualityPreset}
            onChangeBatchCount={s.setBatchCount}
            onChangePromptMode={s.setPromptMode}
            onSelectModelFamily={s.selectModelFamily}
            onSetDimensions={s.setDimensions}
            onSetLockAspect={s.setLockAspect}
            onSetSteps={s.setSteps}
            onSetCfgScale={s.setCfgScale}
            onSetSampler={s.setSampler}
            onSetSeed={s.setSeed}
            onSetSeedLocked={s.setSeedLocked}
            onSetDenoiseStrength={s.setDenoiseStrength}
            onSetFeatherPx={s.setFeatherPx}
            onResetDefaults={s.resetModelDefaults}
            onPickReference={() => void pickImageAndImport()}
            onOpenImageModels={() => onOpenImageModels?.()}
            onEnhancePrompt={() =>
              void s.enhancePrompt(
                s.activeTool === "outpaint"
                  ? "outpaint"
                  : s.activeAsset
                    ? "edit"
                    : "t2i",
              )
            }
            onSubmit={handlePromptSubmit}
            onCancel={() => void s.cancelActiveJob()}
          />
        </div>
      )}

      <AssetDetailDrawer
        asset={s.inspectedAsset}
        lineage={s.inspectedLineage}
        collections={s.collections}
        onClose={s.closeDetailDrawer}
        onSelectVersion={(a) => void s.openDetailDrawer(a)}
        onOpenInCanvas={(a) => {
          s.closeDetailDrawer();
          void s.openAssetInCanvas(a);
        }}
        onRemix={s.applyRemix}
        onReveal={(id) => void s.revealInExplorer({ assetId: id })}
        onDelete={(id) => void s.deleteAsset(id, true)}
        onMove={(id, cid) => void s.moveAsset(id, cid)}
        onToggleFavorite={(id) => void s.toggleFavorite(id)}
        onUpdateTags={(id, tags) => void s.updateTags(id, tags)}
      />

      <BatchQueueModal
        open={s.batchModalOpen}
        onClose={() => s.setBatchModalOpen(false)}
        activeJob={s.activeJob}
        onStartBatch={s.startBatch}
        onCancel={s.cancelActiveJob}
      />
    </div>
  );
}
