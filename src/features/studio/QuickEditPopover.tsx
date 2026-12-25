import { useState } from "react";
import { useTranslation } from "react-i18next";
import { X } from "lucide-react";
import { Button } from "@/core/components/Button";
import type { QuickEditOps, StudioAsset } from "@/core/types/ipc";

interface QuickEditPopoverProps {
  asset: StudioAsset;
  onApply: (ops: QuickEditOps) => Promise<void>;
  onClose: () => void;
}

const BG_SWATCHES = ["", "#FFFFFF", "#111318", "#2563EB", "#E2E8F0"];

export function QuickEditPopover({ asset, onApply, onClose }: QuickEditPopoverProps) {
  const { t } = useTranslation();
  const [resizeW, setResizeW] = useState(String(asset.width));
  const [resizeH, setResizeH] = useState(String(asset.height));
  const [cropX, setCropX] = useState("");
  const [cropY, setCropY] = useState("");
  const [cropW, setCropW] = useState("");
  const [cropH, setCropH] = useState("");
  const [bgFill, setBgFill] = useState("");
  const [format, setFormat] = useState<"png" | "jpg" | "webp">("png");
  const [quality, setQuality] = useState(90);
  const [applying, setApplying] = useState(false);

  const applyRatioCrop = (rw: number, rh: number) => {
    const srcRatio = asset.width / Math.max(1, asset.height);
    const targetRatio = rw / rh;
    if (srcRatio > targetRatio) {
      const w = Math.round(asset.height * targetRatio);
      setCropX(String(Math.round((asset.width - w) / 2)));
      setCropY("0");
      setCropW(String(w));
      setCropH(String(asset.height));
      setResizeW(String(w));
      setResizeH(String(asset.height));
    } else {
      const h = Math.round(asset.width / targetRatio);
      setCropX("0");
      setCropY(String(Math.round((asset.height - h) / 2)));
      setCropW(String(asset.width));
      setCropH(String(h));
      setResizeW(String(asset.width));
      setResizeH(String(h));
    }
  };

  const handleSubmit = async () => {
    setApplying(true);
    try {
      await onApply({
        cropX: cropX !== "" ? Number(cropX) : null,
        cropY: cropY !== "" ? Number(cropY) : null,
        cropWidth: cropW !== "" ? Number(cropW) : null,
        cropHeight: cropH !== "" ? Number(cropH) : null,
        resizeWidth: resizeW !== "" ? Number(resizeW) : null,
        resizeHeight: resizeH !== "" ? Number(resizeH) : null,
        bgFillHex: bgFill.trim() || null,
        outputFormat: format,
        quality,
      });
    } finally {
      setApplying(false);
    }
  };

  return (
    <div className="bento-card animate-fade-in absolute top-14 left-1/2 z-30 w-80 -translate-x-1/2 space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-xs shadow-xl">
      <div className="flex items-center justify-between">
        <span className="text-sm font-semibold text-[var(--text-primary)]">
          {t("studio.quickEdit.title")}
        </span>
        <button
          type="button"
          onClick={onClose}
          aria-label={t("common.close")}
          className="rounded-full p-1 text-[var(--text-muted)] hover:bg-[var(--bg-muted)] cursor-pointer"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      {/* Quick aspect crop */}
      <div className="space-y-1">
        <span className="text-[11px] text-[var(--text-muted)]">{t("studio.quickEdit.cropRatio")}</span>
        <div className="grid grid-cols-4 gap-1">
          {[
            [1, 1],
            [16, 9],
            [4, 3],
            [9, 16],
          ].map(([rw, rh]) => (
            <button
              key={`${rw}:${rh}`}
              type="button"
              onClick={() => applyRatioCrop(rw, rh)}
              className="rounded-lg border border-[var(--border-subtle)] py-1 text-[11px] tabular-nums text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] cursor-pointer"
            >
              {rw}:{rh}
            </button>
          ))}
        </div>
      </div>

      {/* Resize W x H */}
      <div className="grid grid-cols-2 gap-2">
        <label className="space-y-1">
          <span className="text-[11px] text-[var(--text-muted)]">{t("studio.params.width")}</span>
          <input
            type="number"
            min={1}
            value={resizeW}
            onChange={(e) => setResizeW(e.target.value)}
            className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1 tabular-nums outline-none focus:border-[var(--accent)]"
          />
        </label>
        <label className="space-y-1">
          <span className="text-[11px] text-[var(--text-muted)]">{t("studio.params.height")}</span>
          <input
            type="number"
            min={1}
            value={resizeH}
            onChange={(e) => setResizeH(e.target.value)}
            className="w-full rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1 tabular-nums outline-none focus:border-[var(--accent)]"
          />
        </label>
      </div>

      {/* Background fill */}
      <div className="space-y-1">
        <span className="text-[11px] text-[var(--text-muted)]">{t("studio.quickEdit.bgFill")}</span>
        <div className="flex items-center gap-1.5">
          {BG_SWATCHES.map((sw) => (
            <button
              key={sw || "none"}
              type="button"
              onClick={() => setBgFill(sw)}
              style={sw ? { backgroundColor: sw } : undefined}
              className={`h-5 w-5 rounded-full border text-[9px] cursor-pointer ${
                bgFill === sw
                  ? "border-[var(--accent)] ring-2 ring-[var(--accent)]/30"
                  : "border-[var(--border-subtle)]"
              }`}
              title={sw || t("common.none")}
            >
              {!sw && "X"}
            </button>
          ))}
          <input
            type="text"
            value={bgFill}
            onChange={(e) => setBgFill(e.target.value)}
            placeholder="#FFFFFF"
            className="ml-1 min-w-0 flex-1 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2 py-0.5 tabular-nums outline-none focus:border-[var(--accent)]"
          />
        </div>
      </div>

      {/* Output format & quality */}
      <div className="space-y-2">
        <div className="grid grid-cols-3 gap-1">
          {(["png", "jpg", "webp"] as const).map((f) => (
            <button
              key={f}
              type="button"
              onClick={() => setFormat(f)}
              className={`rounded-lg border py-1 text-[11px] font-medium uppercase cursor-pointer ${
                format === f
                  ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                  : "border-[var(--border-subtle)] text-[var(--text-secondary)]"
              }`}
            >
              {f}
            </button>
          ))}
        </div>
        {format !== "png" && (
          <label className="flex items-center gap-2 text-[11px] text-[var(--text-muted)]">
            <span>{t("studio.quickEdit.quality")}</span>
            <input
              type="range"
              min={20}
              max={100}
              value={quality}
              onChange={(e) => setQuality(Number(e.target.value))}
              className="flex-1 accent-[var(--accent)]"
            />
            <span className="w-8 text-right tabular-nums text-[var(--text-primary)]">{quality}</span>
          </label>
        )}
      </div>

      <div className="flex justify-end gap-2 pt-1">
        <Button variant="secondary" size="sm" onClick={onClose}>
          {t("common.cancel")}
        </Button>
        <Button size="sm" disabled={applying} onClick={() => void handleSubmit()}>
          {t("studio.quickEdit.apply")}
        </Button>
      </div>
    </div>
  );
}
