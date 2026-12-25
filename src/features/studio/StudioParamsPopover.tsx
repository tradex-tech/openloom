import { useEffect } from "react";
import { useTranslation } from "react-i18next";
import { Lock, RotateCcw, Shuffle, Unlock, X } from "lucide-react";
import { STUDIO_MODEL_PRESETS } from "./useStudioStore";

interface StudioParamsPopoverProps {
  open: boolean;
  onClose: () => void;
  selectedModelFamily: string;
  width: number;
  height: number;
  lockAspect: boolean;
  steps: number;
  cfgScale: number;
  sampler: string;
  seed: number | null;
  seedLocked: boolean;
  negativePrompt: string;
  denoiseStrength: number;
  featherPx: number;
  hasActiveAsset: boolean;
  isAnnotating: boolean;
  onSetDimensions: (w: number, h: number) => void;
  onSetLockAspect: (lock: boolean) => void;
  onSetSteps: (steps: number) => void;
  onSetCfgScale: (cfg: number) => void;
  onSetSampler: (sampler: string) => void;
  onSetSeed: (seed: number | null) => void;
  onSetSeedLocked: (locked: boolean) => void;
  onSetNegativePrompt: (neg: string) => void;
  onSetDenoiseStrength: (v: number) => void;
  onSetFeatherPx: (px: number) => void;
  onResetDefaults: () => void;
}

export function StudioParamsPopover({
  open,
  onClose,
  selectedModelFamily,
  width,
  height,
  lockAspect,
  steps,
  cfgScale,
  sampler,
  seed,
  seedLocked,
  negativePrompt,
  denoiseStrength,
  featherPx,
  hasActiveAsset,
  isAnnotating,
  onSetDimensions,
  onSetLockAspect,
  onSetSteps,
  onSetCfgScale,
  onSetSampler,
  onSetSeed,
  onSetSeedLocked,
  onSetNegativePrompt,
  onSetDenoiseStrength,
  onSetFeatherPx,
  onResetDefaults,
}: StudioParamsPopoverProps) {
  const { t } = useTranslation();

  useEffect(() => {
    if (!open) return undefined;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  const preset = STUDIO_MODEL_PRESETS.find((p) => p.family === selectedModelFamily);
  const showNegative = preset?.supportsNegative ?? false;

  const handleWidthChange = (val: number) => {
    const nextW = Math.max(256, Math.min(2048, val || 1024));
    if (lockAspect && width > 0) {
      const nextH = Math.max(256, Math.min(2048, Math.round((nextW * height) / width / 16) * 16));
      onSetDimensions(nextW, nextH);
    } else {
      onSetDimensions(nextW, height);
    }
  };

  const handleHeightChange = (val: number) => {
    const nextH = Math.max(256, Math.min(2048, val || 1024));
    if (lockAspect && height > 0) {
      const nextW = Math.max(256, Math.min(2048, Math.round((nextH * width) / height / 16) * 16));
      onSetDimensions(nextW, nextH);
    } else {
      onSetDimensions(width, nextH);
    }
  };

  return (
    <div className="bento-card animate-fade-in absolute bottom-full left-0 z-30 mb-2.5 w-full max-w-[460px] space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-xs shadow-xl">
      <div className="flex items-center justify-between">
        <span className="text-sm font-semibold text-[var(--text-primary)]">
          {t("studio.params.title")}
        </span>
        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={onResetDefaults}
            className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2 py-0.5 text-[11px] text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] cursor-pointer"
          >
            <RotateCcw className="h-3 w-3" />
            <span>{t("studio.params.reset")}</span>
          </button>
          <button
            type="button"
            onClick={onClose}
            aria-label={t("common.close")}
            className="rounded-full p-1 text-[var(--text-muted)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      {/* Custom dimensions with aspect lock */}
      <div className="flex items-end gap-2">
        <label className="flex-1 space-y-1">
          <span className="text-[var(--text-muted)]">{t("studio.params.width")}</span>
          <input
            type="number"
            step={64}
            min={256}
            max={2048}
            value={width}
            onChange={(e) => handleWidthChange(Number(e.target.value))}
            className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 tabular-nums outline-none focus:border-[var(--accent)]"
          />
        </label>
        <button
          type="button"
          onClick={() => onSetLockAspect(!lockAspect)}
          title={t("studio.params.lockAspect")}
          className={`mb-0.5 rounded-xl border p-1.5 transition cursor-pointer ${
            lockAspect
              ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
              : "border-[var(--border-subtle)] text-[var(--text-muted)]"
          }`}
        >
          {lockAspect ? <Lock className="h-3.5 w-3.5" /> : <Unlock className="h-3.5 w-3.5" />}
        </button>
        <label className="flex-1 space-y-1">
          <span className="text-[var(--text-muted)]">{t("studio.params.height")}</span>
          <input
            type="number"
            step={64}
            min={256}
            max={2048}
            value={height}
            onChange={(e) => handleHeightChange(Number(e.target.value))}
            className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 tabular-nums outline-none focus:border-[var(--accent)]"
          />
        </label>
      </div>

      {/* Steps & CFG */}
      <div className="grid grid-cols-2 gap-3">
        <label className="space-y-1">
          <div className="flex justify-between text-[var(--text-muted)]">
            <span>{t("studio.params.steps")}</span>
            <strong className="tabular-nums text-[var(--text-primary)]">{steps}</strong>
          </div>
          <input
            type="range"
            min={1}
            max={50}
            value={steps}
            onChange={(e) => onSetSteps(Number(e.target.value))}
            className="w-full accent-[var(--accent)]"
          />
        </label>
        <label className="space-y-1">
          <div className="flex justify-between text-[var(--text-muted)]">
            <span>{t("studio.params.cfg")}</span>
            <strong className="tabular-nums text-[var(--text-primary)]">{cfgScale.toFixed(1)}</strong>
          </div>
          <input
            type="range"
            min={1}
            max={12}
            step={0.5}
            value={cfgScale}
            onChange={(e) => onSetCfgScale(Number(e.target.value))}
            className="w-full accent-[var(--accent)]"
          />
        </label>
      </div>

      {/* Sampler & Seed */}
      <div className="grid grid-cols-2 gap-3">
        <label className="space-y-1">
          <span className="text-[var(--text-muted)]">{t("studio.params.sampler")}</span>
          <select
            value={sampler}
            onChange={(e) => onSetSampler(e.target.value)}
            className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
          >
            <option value="euler">euler</option>
            <option value="euler_a">euler_a</option>
            <option value="dpm++2m">dpm++2m</option>
          </select>
        </label>
        <div className="space-y-1">
          <span className="text-[var(--text-muted)]">{t("studio.params.seed")}</span>
          <div className="flex items-center gap-1">
            <input
              type="number"
              value={seed ?? ""}
              placeholder={t("studio.params.random")}
              onChange={(e) => onSetSeed(e.target.value === "" ? null : Number(e.target.value))}
              className="min-w-0 flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 tabular-nums outline-none focus:border-[var(--accent)]"
            />
            <button
              type="button"
              onClick={() => {
                onSetSeed(Math.floor(Math.random() * 2147483647));
                onSetSeedLocked(true);
              }}
              title={t("studio.params.random")}
              className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-1.5 text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] cursor-pointer"
            >
              <Shuffle className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => onSetSeedLocked(!seedLocked)}
              title={t("studio.params.lockSeed")}
              className={`rounded-xl border p-1.5 cursor-pointer ${
                seedLocked
                  ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                  : "border-[var(--border-subtle)] text-[var(--text-muted)]"
              }`}
            >
              {seedLocked ? <Lock className="h-3.5 w-3.5" /> : <Unlock className="h-3.5 w-3.5" />}
            </button>
          </div>
        </div>
      </div>

      {/* Denoise & Mask Feather (contextual) */}
      {(hasActiveAsset || isAnnotating) && (
        <div className="grid grid-cols-2 gap-3">
          {hasActiveAsset && (
            <label className="space-y-1">
              <div className="flex justify-between text-[var(--text-muted)]">
                <span>{t("studio.params.denoise")}</span>
                <strong className="tabular-nums text-[var(--text-primary)]">
                  {denoiseStrength.toFixed(2)}
                </strong>
              </div>
              <input
                type="range"
                min={0.1}
                max={1}
                step={0.05}
                value={denoiseStrength}
                onChange={(e) => onSetDenoiseStrength(Number(e.target.value))}
                className="w-full accent-[var(--accent)]"
              />
            </label>
          )}
          <label className="space-y-1">
            <div className="flex justify-between text-[var(--text-muted)]">
              <span>{t("studio.params.feather")}</span>
              <strong className="tabular-nums text-[var(--text-primary)]">{featherPx}px</strong>
            </div>
            <input
              type="range"
              min={0}
              max={64}
              step={2}
              value={featherPx}
              onChange={(e) => onSetFeatherPx(Number(e.target.value))}
              className="w-full accent-[var(--accent)]"
            />
          </label>
        </div>
      )}

      {/* Negative prompt only shown for architectures that use it (e.g. SDXL) */}
      {showNegative && (
        <label className="block space-y-1">
          <span className="text-[var(--text-muted)]">{t("studio.params.negativePrompt")}</span>
          <textarea
            rows={2}
            value={negativePrompt}
            onChange={(e) => onSetNegativePrompt(e.target.value)}
            placeholder={t("studio.params.negativePlaceholder")}
            className="w-full resize-none rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 outline-none focus:border-[var(--accent)]"
          />
        </label>
      )}
    </div>
  );
}
