import { useState, type KeyboardEvent } from "react";
import { useTranslation } from "react-i18next";
import { Paperclip, Send, SlidersHorizontal, Sparkles, Square } from "lucide-react";
import type { StudioQualityPreset } from "@/core/types/ipc";
import type { StudioAspectRatio } from "./studioUtils";
import { StudioParamsPopover } from "./StudioParamsPopover";
import { STUDIO_MODEL_PRESETS } from "./useStudioStore";

interface StudioPromptBarProps {
  prompt: string;
  negativePrompt: string;
  aspectRatio: StudioAspectRatio;
  qualityPreset: StudioQualityPreset;
  batchCount: 1 | 2 | 4;
  selectedModelFamily: string;
  installedModelFamilies: string[];
  enhancingPrompt: boolean;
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
  hasActiveAsset: boolean;
  isAnnotating: boolean;
  isOutpainting: boolean;
  hasMask: boolean;
  busy: boolean;
  onChangePrompt: (v: string) => void;
  onChangeNegativePrompt: (v: string) => void;
  onChangeAspectRatio: (r: StudioAspectRatio) => void;
  onChangeQualityPreset: (q: StudioQualityPreset) => void;
  onChangeBatchCount: (c: 1 | 2 | 4) => void;
  onSelectModelFamily: (family: string) => void;
  onSetDimensions: (w: number, h: number) => void;
  onSetLockAspect: (lock: boolean) => void;
  onSetSteps: (steps: number) => void;
  onSetCfgScale: (cfg: number) => void;
  onSetSampler: (sampler: string) => void;
  onSetSeed: (seed: number | null) => void;
  onSetSeedLocked: (locked: boolean) => void;
  onSetDenoiseStrength: (v: number) => void;
  onSetFeatherPx: (px: number) => void;
  onResetDefaults: () => void;
  onPickReference: () => void;
  onOpenImageModels: () => void;
  onEnhancePrompt: () => void;
  onSubmit: () => void;
  onCancel: () => void;
}

const ASPECT_RATIOS: StudioAspectRatio[] = ["1:1", "16:9", "9:16", "4:3", "3:4"];

export function StudioPromptBar(props: StudioPromptBarProps) {
  const { t } = useTranslation();
  const [paramsOpen, setParamsOpen] = useState(false);

  const placeholder = props.isOutpainting
    ? t("studio.promptPlaceholderOutpaint")
    : props.isAnnotating
      ? t("studio.promptPlaceholderMask")
      : props.hasActiveAsset
        ? t("studio.promptPlaceholderEdit")
        : t("studio.promptPlaceholder");

  const handleKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      if (!props.busy) props.onSubmit();
    }
  };

  return (
    <div className="shrink-0 px-5 pb-4 pt-1 lg:px-7">
      <div className="relative mx-auto max-w-4xl">
        <StudioParamsPopover
          open={paramsOpen}
          onClose={() => setParamsOpen(false)}
          selectedModelFamily={props.selectedModelFamily}
          width={props.width}
          height={props.height}
          lockAspect={props.lockAspect}
          steps={props.steps}
          cfgScale={props.cfgScale}
          sampler={props.sampler}
          seed={props.seed}
          seedLocked={props.seedLocked}
          negativePrompt={props.negativePrompt}
          denoiseStrength={props.denoiseStrength}
          featherPx={props.featherPx}
          hasActiveAsset={props.hasActiveAsset}
          isAnnotating={props.isAnnotating}
          onSetDimensions={props.onSetDimensions}
          onSetLockAspect={props.onSetLockAspect}
          onSetSteps={props.onSetSteps}
          onSetCfgScale={props.onSetCfgScale}
          onSetSampler={props.onSetSampler}
          onSetSeed={props.onSetSeed}
          onSetSeedLocked={props.onSetSeedLocked}
          onSetNegativePrompt={props.onChangeNegativePrompt}
          onSetDenoiseStrength={props.onSetDenoiseStrength}
          onSetFeatherPx={props.onSetFeatherPx}
          onResetDefaults={props.onResetDefaults}
        />

        <div className="bento-card rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3">
          <textarea
            rows={2}
            value={props.prompt}
            onChange={(e) => props.onChangePrompt(e.target.value)}
            onKeyDown={handleKeyDown}
            placeholder={placeholder}
            className="w-full resize-none bg-transparent px-1 text-sm text-[var(--text-primary)] placeholder:text-[var(--text-muted)] focus:outline-none"
          />
          <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2">
            <div className="flex flex-wrap items-center gap-1.5 text-xs">
              <button
                type="button"
                onClick={props.onPickReference}
                className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-1 text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <Paperclip className="h-3 w-3" />
                <span>{t("studio.attachRef")}</span>
              </button>

              {/* Model preset selector */}
              <div className="inline-flex items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-1">
                <span
                  className={`h-1.5 w-1.5 rounded-full ${
                    props.installedModelFamilies.includes(props.selectedModelFamily)
                      ? "bg-emerald-500"
                      : "bg-slate-400"
                  }`}
                />
                <select
                  value={props.selectedModelFamily}
                  onChange={(e) => {
                    if (e.target.value === "__download__") {
                      props.onOpenImageModels();
                      return;
                    }
                    props.onSelectModelFamily(e.target.value);
                  }}
                  className="bg-transparent text-xs font-medium text-[var(--text-primary)] outline-none cursor-pointer"
                >
                  {STUDIO_MODEL_PRESETS.map((p) => (
                    <option key={p.family} value={p.family} className="bg-[var(--bg-surface)]">
                      {p.label}
                    </option>
                  ))}
                  <option value="__download__" className="bg-[var(--bg-surface)]">
                    + {t("studio.models.downloadMore")}
                  </option>
                </select>
              </div>

              {!props.hasActiveAsset && (
                <select
                  value={props.aspectRatio}
                  onChange={(e) =>
                    props.onChangeAspectRatio(e.target.value as StudioAspectRatio)
                  }
                  aria-label={t("studio.aspectRatio")}
                  className="rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-1 text-xs tabular-nums text-[var(--text-secondary)] outline-none cursor-pointer"
                >
                  {ASPECT_RATIOS.map((r) => (
                    <option key={r} value={r} className="bg-[var(--bg-surface)]">
                      {r}
                    </option>
                  ))}
                </select>
              )}

              <select
                value={props.qualityPreset}
                onChange={(e) =>
                  props.onChangeQualityPreset(e.target.value as StudioQualityPreset)
                }
                className="rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-1 text-xs text-[var(--text-secondary)] outline-none cursor-pointer"
              >
                <option value="fast" className="bg-[var(--bg-surface)]">
                  {t("studio.quality.fast")}
                </option>
                <option value="balanced" className="bg-[var(--bg-surface)]">
                  {t("studio.quality.balanced")}
                </option>
                <option value="high" className="bg-[var(--bg-surface)]">
                  {t("studio.quality.high")}
                </option>
              </select>

              {!props.hasActiveAsset && (
                <select
                  value={props.batchCount}
                  onChange={(e) =>
                    props.onChangeBatchCount(Number(e.target.value) as 1 | 2 | 4)
                  }
                  className="rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2 py-1 text-xs tabular-nums text-[var(--text-secondary)] outline-none cursor-pointer"
                >
                  <option value={1} className="bg-[var(--bg-surface)]">
                    1
                  </option>
                  <option value={2} className="bg-[var(--bg-surface)]">
                    2
                  </option>
                  <option value={4} className="bg-[var(--bg-surface)]">
                    4
                  </option>
                </select>
              )}

              <button
                type="button"
                onClick={() => setParamsOpen((v) => !v)}
                className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-1 transition cursor-pointer ${
                  paramsOpen
                    ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)] hover:bg-[var(--bg-well)]"
                }`}
              >
                <SlidersHorizontal className="h-3 w-3" />
                <span>{t("studio.advancedParams")}</span>
              </button>
            </div>

            <div className="flex items-center gap-1.5">
              <button
                type="button"
                disabled={props.enhancingPrompt}
                onClick={props.onEnhancePrompt}
                className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-1 text-xs text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] disabled:opacity-50 cursor-pointer"
              >
                <Sparkles
                  className={`h-3 w-3 ${props.enhancingPrompt ? "animate-pulse text-[var(--accent)]" : ""}`}
                />
                <span>
                  {props.enhancingPrompt ? t("common.loading") : t("studio.enhancePrompt")}
                </span>
              </button>

              {props.busy ? (
                <button
                  type="button"
                  onClick={props.onCancel}
                  aria-label={t("studio.job.cancel")}
                  className="inline-flex h-8 w-8 items-center justify-center rounded-full bg-red-500 text-white transition hover:bg-red-600 cursor-pointer"
                >
                  <Square className="h-3 w-3 fill-current" />
                </button>
              ) : (
                <button
                  type="button"
                  onClick={props.onSubmit}
                  title={
                    props.isAnnotating && props.hasMask && !props.prompt.trim()
                      ? t("studio.mask.quickErase")
                      : t("studio.generate")
                  }
                  aria-label={t("studio.generate")}
                  className="inline-flex h-8 w-8 items-center justify-center rounded-full bg-[var(--cta)] text-[var(--on-cta)] transition hover:bg-[var(--cta-hover)] cursor-pointer"
                >
                  <Send className="h-3.5 w-3.5" />
                </button>
              )}
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
