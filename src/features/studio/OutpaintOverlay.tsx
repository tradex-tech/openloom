import { useEffect, useMemo, useRef, useState, type PointerEvent } from "react";
import { useTranslation } from "react-i18next";
import {
  AlignHorizontalJustifyCenter,
  AlignHorizontalJustifyEnd,
  AlignHorizontalJustifyStart,
  Expand,
} from "lucide-react";
import type { OutpaintSpec } from "@/core/types/ipc";
import { CHECKERBOARD_STYLE } from "./studioUtils";

interface OutpaintOverlayProps {
  imageUrl: string;
  origWidth: number;
  origHeight: number;
  busy: boolean;
  onSpecChange: (spec: OutpaintSpec) => void;
  onApply: (spec: OutpaintSpec) => void;
}

const ALIGN_STEP = 16;
const MAX_DIM = 2048;
const DEFAULT_OVERLAP = 16;

function snap16(v: number): number {
  return Math.max(ALIGN_STEP, Math.round(v / ALIGN_STEP) * ALIGN_STEP);
}

export function OutpaintOverlay({
  imageUrl,
  origWidth,
  origHeight,
  busy,
  onSpecChange,
  onApply,
}: OutpaintOverlayProps) {
  const { t } = useTranslation();
  const stageRef = useRef<HTMLDivElement | null>(null);
  const [stageSize, setStageSize] = useState({ w: 720, h: 420 });

  const initialW = Math.min(MAX_DIM, snap16(Math.max(origWidth, Math.round(origWidth * 1.25))));
  const initialH = Math.min(MAX_DIM, snap16(Math.max(origHeight, origHeight)));
  const [targetWidth, setTargetWidth] = useState(initialW);
  const [targetHeight, setTargetHeight] = useState(initialH);
  const [offsetX, setOffsetX] = useState(Math.round((initialW - origWidth) / 2));
  const [offsetY, setOffsetY] = useState(Math.round((initialH - origHeight) / 2));

  type DragKind = "move" | "left" | "right" | "top" | "bottom";
  const dragRef = useRef<{
    kind: DragKind;
    sx: number;
    sy: number;
    tw: number;
    th: number;
    ox: number;
    oy: number;
  } | null>(null);

  useEffect(() => {
    const el = stageRef.current;
    if (!el || typeof ResizeObserver === "undefined") return undefined;
    const ro = new ResizeObserver((entries) => {
      const rect = entries[0]?.contentRect;
      if (rect && rect.width > 0 && rect.height > 0) {
        setStageSize({ w: rect.width, h: rect.height });
      }
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const spec = useMemo<OutpaintSpec>(
    () => ({
      targetWidth,
      targetHeight,
      offsetX,
      offsetY,
      overlapPx: DEFAULT_OVERLAP,
    }),
    [targetWidth, targetHeight, offsetX, offsetY],
  );

  useEffect(() => {
    onSpecChange(spec);
  }, [spec, onSpecChange]);

  const applyRatioPreset = (ratioW: number, ratioH: number) => {
    const targetRatio = ratioW / ratioH;
    const origRatio = origWidth / Math.max(1, origHeight);
    let tw = origWidth;
    let th = origHeight;
    if (targetRatio > origRatio) {
      tw = Math.min(MAX_DIM, snap16(origHeight * targetRatio));
      th = Math.min(MAX_DIM, snap16(origHeight));
    } else {
      tw = Math.min(MAX_DIM, snap16(origWidth));
      th = Math.min(MAX_DIM, snap16(origWidth / targetRatio));
    }
    tw = Math.max(origWidth, tw);
    th = Math.max(origHeight, th);
    setTargetWidth(tw);
    setTargetHeight(th);
    setOffsetX(Math.round((tw - origWidth) / 2));
    setOffsetY(Math.round((th - origHeight) / 2));
  };

  const applyScalePreset = (factor: number) => {
    const tw = Math.max(origWidth, Math.min(MAX_DIM, snap16(origWidth * factor)));
    const th = Math.max(origHeight, Math.min(MAX_DIM, snap16(origHeight * factor)));
    setTargetWidth(tw);
    setTargetHeight(th);
    setOffsetX(Math.round((tw - origWidth) / 2));
    setOffsetY(Math.round((th - origHeight) / 2));
  };

  const alignHorizontal = (where: "left" | "center" | "right") => {
    const maxOx = Math.max(0, targetWidth - origWidth);
    if (where === "left") setOffsetX(0);
    else if (where === "right") setOffsetX(maxOx);
    else setOffsetX(Math.round(maxOx / 2));
  };

  const displayScale = useMemo(() => {
    const pad = 48;
    const availW = Math.max(120, stageSize.w - pad);
    const availH = Math.max(120, stageSize.h - pad);
    return Math.min(availW / Math.max(1, targetWidth), availH / Math.max(1, targetHeight), 1);
  }, [stageSize, targetWidth, targetHeight]);

  const startDrag = (kind: DragKind, e: PointerEvent<HTMLElement>) => {
    if (busy) return;
    e.stopPropagation();
    e.currentTarget.setPointerCapture(e.pointerId);
    dragRef.current = {
      kind,
      sx: e.clientX,
      sy: e.clientY,
      tw: targetWidth,
      th: targetHeight,
      ox: offsetX,
      oy: offsetY,
    };
  };

  const moveDrag = (e: PointerEvent<HTMLElement>) => {
    const d = dragRef.current;
    if (!d) return;
    const dx = Math.round((e.clientX - d.sx) / Math.max(0.05, displayScale));
    const dy = Math.round((e.clientY - d.sy) / Math.max(0.05, displayScale));

    if (d.kind === "move") {
      const nextOx = Math.max(0, Math.min(d.tw - origWidth, d.ox + dx));
      const nextOy = Math.max(0, Math.min(d.th - origHeight, d.oy + dy));
      setOffsetX(nextOx);
      setOffsetY(nextOy);
    } else if (d.kind === "right") {
      const nextTw = Math.max(d.ox + origWidth, Math.min(MAX_DIM, snap16(d.tw + dx)));
      setTargetWidth(nextTw);
    } else if (d.kind === "left") {
      const expand = Math.max(-d.ox, Math.min(MAX_DIM - d.tw, snap16(-dx)));
      const nextTw = Math.max(origWidth, d.tw + expand);
      const nextOx = Math.max(0, Math.min(nextTw - origWidth, d.ox + expand));
      setTargetWidth(nextTw);
      setOffsetX(nextOx);
    } else if (d.kind === "bottom") {
      const nextTh = Math.max(d.oy + origHeight, Math.min(MAX_DIM, snap16(d.th + dy)));
      setTargetHeight(nextTh);
    } else if (d.kind === "top") {
      const expand = Math.max(-d.oy, Math.min(MAX_DIM - d.th, snap16(-dy)));
      const nextTh = Math.max(origHeight, d.th + expand);
      const nextOy = Math.max(0, Math.min(nextTh - origHeight, d.oy + expand));
      setTargetHeight(nextTh);
      setOffsetY(nextOy);
    }
  };

  const endDrag = () => {
    dragRef.current = null;
  };

  const presetBtn =
    "rounded-full border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1 text-[11px] font-medium tabular-nums text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer";

  return (
    <div className="flex h-full min-h-0 w-full flex-col items-center gap-2.5">
      {/* Ratio & alignment toolbar */}
      <div className="bento-card flex flex-wrap items-center justify-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1">
        <button type="button" onClick={() => applyRatioPreset(16, 9)} className={presetBtn}>
          16:9
        </button>
        <button type="button" onClick={() => applyRatioPreset(9, 16)} className={presetBtn}>
          9:16
        </button>
        <button type="button" onClick={() => applyRatioPreset(1, 1)} className={presetBtn}>
          1:1
        </button>
        <button type="button" onClick={() => applyRatioPreset(4, 3)} className={presetBtn}>
          4:3
        </button>
        <button type="button" onClick={() => applyScalePreset(1.25)} className={presetBtn}>
          1.25x
        </button>
        <button type="button" onClick={() => applyScalePreset(1.5)} className={presetBtn}>
          1.5x
        </button>

        <span aria-hidden="true" className="mx-1 h-4 w-px bg-[var(--border-subtle)]" />

        <button
          type="button"
          onClick={() => alignHorizontal("left")}
          title={t("studio.outpaint.alignLeft")}
          className="rounded-full p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] cursor-pointer"
        >
          <AlignHorizontalJustifyStart className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          onClick={() => alignHorizontal("center")}
          title={t("studio.outpaint.alignCenter")}
          className="rounded-full p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] cursor-pointer"
        >
          <AlignHorizontalJustifyCenter className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          onClick={() => alignHorizontal("right")}
          title={t("studio.outpaint.alignRight")}
          className="rounded-full p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] cursor-pointer"
        >
          <AlignHorizontalJustifyEnd className="h-3.5 w-3.5" />
        </button>

        <span aria-hidden="true" className="mx-1 h-4 w-px bg-[var(--border-subtle)]" />

        <span className="px-1.5 text-[11px] font-medium tabular-nums text-[var(--text-primary)]">
          {targetWidth} x {targetHeight}
        </span>

        <button
          type="button"
          disabled={busy || (targetWidth === origWidth && targetHeight === origHeight)}
          onClick={() => onApply(spec)}
          className="inline-flex items-center gap-1 rounded-full bg-[var(--cta)] px-3 py-1 text-xs font-medium text-[var(--on-cta)] transition hover:bg-[var(--cta-hover)] disabled:opacity-40 cursor-pointer"
        >
          <Expand className="h-3 w-3" />
          <span>{t("studio.outpaint.apply")}</span>
        </button>
      </div>

      {/* Interactive expansion stage */}
      <div
        ref={stageRef}
        className="relative flex min-h-0 w-full flex-1 items-center justify-center overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]"
      >
        <div
          className="relative border-2 border-dashed border-[var(--accent)]"
          style={{
            width: `${Math.round(targetWidth * displayScale)}px`,
            height: `${Math.round(targetHeight * displayScale)}px`,
            ...CHECKERBOARD_STYLE,
          }}
        >
          {/* Draggable original image */}
          <img
            src={imageUrl}
            alt="original"
            draggable={false}
            onPointerDown={(e) => startDrag("move", e)}
            onPointerMove={moveDrag}
            onPointerUp={endDrag}
            style={{
              left: `${Math.round(offsetX * displayScale)}px`,
              top: `${Math.round(offsetY * displayScale)}px`,
              width: `${Math.round(origWidth * displayScale)}px`,
              height: `${Math.round(origHeight * displayScale)}px`,
            }}
            className="absolute select-none object-fill shadow-md ring-1 ring-white/80 cursor-move"
          />

          {/* 4 directional edge handles */}
          <div
            onPointerDown={(e) => startDrag("left", e)}
            onPointerMove={moveDrag}
            onPointerUp={endDrag}
            className="absolute top-1/2 -left-1.5 h-10 w-2.5 -translate-y-1/2 rounded-full border border-white bg-[var(--accent)] shadow cursor-ew-resize"
          />
          <div
            onPointerDown={(e) => startDrag("right", e)}
            onPointerMove={moveDrag}
            onPointerUp={endDrag}
            className="absolute top-1/2 -right-1.5 h-10 w-2.5 -translate-y-1/2 rounded-full border border-white bg-[var(--accent)] shadow cursor-ew-resize"
          />
          <div
            onPointerDown={(e) => startDrag("top", e)}
            onPointerMove={moveDrag}
            onPointerUp={endDrag}
            className="absolute -top-1.5 left-1/2 h-2.5 w-10 -translate-x-1/2 rounded-full border border-white bg-[var(--accent)] shadow cursor-ns-resize"
          />
          <div
            onPointerDown={(e) => startDrag("bottom", e)}
            onPointerMove={moveDrag}
            onPointerUp={endDrag}
            className="absolute -bottom-1.5 left-1/2 h-2.5 w-10 -translate-x-1/2 rounded-full border border-white bg-[var(--accent)] shadow cursor-ns-resize"
          />
        </div>
      </div>
    </div>
  );
}
