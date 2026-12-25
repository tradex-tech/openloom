import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Brush, Crop, Expand, Layers, Maximize2, Scissors } from "lucide-react";
import type { UpscalePreset } from "@/core/types/ipc";
import type { StudioActiveTool } from "./useStudioStore";

interface EditToolbarProps {
  activeTool: StudioActiveTool;
  busy: boolean;
  onSelectTool: (tool: StudioActiveTool) => void;
  onRemoveBackground: () => void;
  onUpscale: (scale: 2 | 4, preset: UpscalePreset) => void;
  onOpenBatch: () => void;
}

export function EditToolbar({
  activeTool,
  busy,
  onSelectTool,
  onRemoveBackground,
  onUpscale,
  onOpenBatch,
}: EditToolbarProps) {
  const { t } = useTranslation();
  const [upscaleOpen, setUpscaleOpen] = useState(false);
  const [scale, setScale] = useState<2 | 4>(2);
  const [preset, setPreset] = useState<UpscalePreset>("photo");

  const btnClass = (active: boolean) =>
    `inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-medium whitespace-nowrap transition cursor-pointer disabled:opacity-45 disabled:cursor-not-allowed ${
      active
        ? "bg-[var(--cta)] text-[var(--on-cta)]"
        : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)]"
    }`;

  return (
    <div className="relative z-20 flex items-center justify-center">
      <div className="bento-card flex flex-wrap items-center gap-0.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1">
        <button
          type="button"
          disabled={busy}
          onClick={() => {
            setUpscaleOpen(false);
            onSelectTool(activeTool === "annotate" ? "none" : "annotate");
          }}
          className={btnClass(activeTool === "annotate")}
        >
          <Brush className="h-3.5 w-3.5" />
          <span>{t("studio.tools.inpaint")}</span>
        </button>

        <button
          type="button"
          disabled={busy}
          onClick={() => {
            setUpscaleOpen(false);
            onSelectTool(activeTool === "outpaint" ? "none" : "outpaint");
          }}
          className={btnClass(activeTool === "outpaint")}
        >
          <Expand className="h-3.5 w-3.5" />
          <span>{t("studio.tools.outpaint")}</span>
        </button>

        <button
          type="button"
          disabled={busy}
          onClick={() => {
            setUpscaleOpen(false);
            onRemoveBackground();
          }}
          className={btnClass(false)}
        >
          <Scissors className="h-3.5 w-3.5" />
          <span>{t("studio.tools.bgRemove")}</span>
        </button>

        <div className="relative">
          <button
            type="button"
            disabled={busy}
            onClick={() => setUpscaleOpen((v) => !v)}
            className={btnClass(upscaleOpen)}
          >
            <Maximize2 className="h-3.5 w-3.5" />
            <span>{t("studio.tools.upscale")}</span>
          </button>

          {upscaleOpen && (
            <div className="bento-card animate-fade-in absolute top-full left-1/2 z-30 mt-2 w-56 -translate-x-1/2 space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 shadow-xl">
              <div className="space-y-1">
                <span className="text-[11px] font-medium text-[var(--text-muted)]">
                  {t("studio.upscale.scale")}
                </span>
                <div className="grid grid-cols-2 gap-1.5">
                  {([2, 4] as const).map((s) => (
                    <button
                      key={s}
                      type="button"
                      onClick={() => setScale(s)}
                      className={`rounded-lg border py-1 text-xs font-medium tabular-nums cursor-pointer ${
                        scale === s
                          ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                          : "border-[var(--border-subtle)] text-[var(--text-secondary)]"
                      }`}
                    >
                      {s}x
                    </button>
                  ))}
                </div>
              </div>

              <div className="space-y-1">
                <span className="text-[11px] font-medium text-[var(--text-muted)]">
                  {t("studio.upscale.preset")}
                </span>
                <div className="grid grid-cols-3 gap-1">
                  {(["photo", "anime", "fast"] as const).map((p) => (
                    <button
                      key={p}
                      type="button"
                      onClick={() => setPreset(p)}
                      className={`rounded-lg border py-1 text-[11px] font-medium cursor-pointer ${
                        preset === p
                          ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                          : "border-[var(--border-subtle)] text-[var(--text-secondary)]"
                      }`}
                    >
                      {t(`studio.upscale.${p}`)}
                    </button>
                  ))}
                </div>
              </div>

              <button
                type="button"
                onClick={() => {
                  setUpscaleOpen(false);
                  onUpscale(scale, preset);
                }}
                className="w-full rounded-lg bg-[var(--cta)] py-1.5 text-xs font-medium text-[var(--on-cta)] transition hover:bg-[var(--cta-hover)] cursor-pointer"
              >
                {t("studio.upscale.apply")}
              </button>
            </div>
          )}
        </div>

        <button
          type="button"
          disabled={busy}
          onClick={() => {
            setUpscaleOpen(false);
            onSelectTool(activeTool === "quick_edit" ? "none" : "quick_edit");
          }}
          className={btnClass(activeTool === "quick_edit")}
        >
          <Crop className="h-3.5 w-3.5" />
          <span>{t("studio.tools.quickEdit")}</span>
        </button>

        <span aria-hidden="true" className="mx-1 h-4 w-px bg-[var(--border-subtle)]" />

        <button type="button" onClick={onOpenBatch} className={btnClass(false)}>
          <Layers className="h-3.5 w-3.5" />
          <span>{t("studio.tools.batch")}</span>
        </button>
      </div>
    </div>
  );
}
