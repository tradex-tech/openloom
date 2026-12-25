import { useEffect, useRef, useState, type PointerEvent, type WheelEvent } from "react";
import { useTranslation } from "react-i18next";
import { Columns2, Eye, MoveHorizontal, RotateCcw, SplitSquareHorizontal, ZoomIn, ZoomOut } from "lucide-react";
import { CHECKERBOARD_STYLE } from "./studioUtils";

type CompareMode = "split" | "side_by_side" | "hold_space";

interface CompareInspectorProps {
  beforeUrl: string;
  afterUrl: string;
  isCutout?: boolean;
  cutoutBg: string;
  onChangeCutoutBg: (bg: string) => void;
  beforeLabel: string;
  afterLabel: string;
}

const CUTOUT_SWATCHES = [
  { id: "checkerboard", label: "checkerboard" },
  { id: "#FFFFFF", label: "#FFFFFF" },
  { id: "#111318", label: "#111318" },
  { id: "#2563EB", label: "#2563EB" },
];

export function CompareInspector({
  beforeUrl,
  afterUrl,
  isCutout = false,
  cutoutBg,
  onChangeCutoutBg,
  beforeLabel,
  afterLabel,
}: CompareInspectorProps) {
  const { t } = useTranslation();
  const [mode, setMode] = useState<CompareMode>("split");
  const [splitPct, setSplitPct] = useState(50);
  const draggingSplit = useRef(false);
  const splitContainerRef = useRef<HTMLDivElement | null>(null);

  const [holdingSpace, setHoldingSpace] = useState(false);

  const [zoom, setZoom] = useState(1);
  const [pan, setPan] = useState({ x: 0, y: 0 });
  const panDrag = useRef<{ active: boolean; sx: number; sy: number; ox: number; oy: number }>({
    active: false,
    sx: 0,
    sy: 0,
    ox: 0,
    oy: 0,
  });

  useEffect(() => {
    const isTypingTarget = (el: EventTarget | null) =>
      el instanceof HTMLElement &&
      (el.tagName === "INPUT" ||
        el.tagName === "TEXTAREA" ||
        el.tagName === "SELECT" ||
        el.isContentEditable);

    const onKeyDown = (e: KeyboardEvent) => {
      if (mode !== "hold_space" || e.code !== "Space" || isTypingTarget(e.target)) return;
      e.preventDefault();
      setHoldingSpace(true);
    };
    const onKeyUp = (e: KeyboardEvent) => {
      if (e.code !== "Space") return;
      setHoldingSpace(false);
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("keyup", onKeyUp);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("keyup", onKeyUp);
    };
  }, [mode]);

  const updateSplitFromClientX = (clientX: number) => {
    const el = splitContainerRef.current;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const pct = ((clientX - rect.left) / Math.max(1, rect.width)) * 100;
    setSplitPct(Math.max(0, Math.min(100, pct)));
  };

  const handleWheel = (e: WheelEvent<HTMLDivElement>) => {
    e.preventDefault();
    const delta = e.deltaY < 0 ? 0.15 : -0.15;
    setZoom((z) => Math.max(0.5, Math.min(4, Number((z + delta).toFixed(2)))));
  };

  const bgStyle =
    isCutout && cutoutBg === "checkerboard"
      ? CHECKERBOARD_STYLE
      : isCutout
        ? { backgroundColor: cutoutBg }
        : undefined;

  const pillClass = (active: boolean) =>
    `inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-[11px] font-medium transition cursor-pointer ${
      active
        ? "bg-[var(--cta)] text-[var(--on-cta)]"
        : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)]"
    }`;

  return (
    <div className="flex h-full min-h-0 w-full flex-col items-center gap-2">
      {/* Top mode switcher + optional cutout swatches */}
      <div className="flex flex-wrap items-center justify-center gap-2">
        <div className="bento-card flex items-center gap-0.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5">
          <button type="button" onClick={() => setMode("split")} className={pillClass(mode === "split")}>
            <SplitSquareHorizontal className="h-3.5 w-3.5" />
            <span>{t("studio.compare.split")}</span>
          </button>
          <button
            type="button"
            onClick={() => setMode("side_by_side")}
            className={pillClass(mode === "side_by_side")}
          >
            <Columns2 className="h-3.5 w-3.5" />
            <span>{t("studio.compare.sideBySide")}</span>
          </button>
          <button
            type="button"
            onClick={() => setMode("hold_space")}
            className={pillClass(mode === "hold_space")}
          >
            <Eye className="h-3.5 w-3.5" />
            <span>{t("studio.compare.holdSpace")}</span>
          </button>
        </div>

        {mode === "side_by_side" && (
          <div className="bento-card flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2 py-0.5 text-[11px]">
            <button
              type="button"
              onClick={() => setZoom((z) => Math.max(0.5, Number((z - 0.25).toFixed(2))))}
              className="rounded-full p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] cursor-pointer"
            >
              <ZoomOut className="h-3.5 w-3.5" />
            </button>
            <span className="w-10 text-center tabular-nums text-[var(--text-primary)]">
              {Math.round(zoom * 100)}%
            </span>
            <button
              type="button"
              onClick={() => setZoom((z) => Math.min(4, Number((z + 0.25).toFixed(2))))}
              className="rounded-full p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] cursor-pointer"
            >
              <ZoomIn className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={() => {
                setZoom(1);
                setPan({ x: 0, y: 0 });
              }}
              className="rounded-full p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] cursor-pointer"
            >
              <RotateCcw className="h-3 w-3" />
            </button>
          </div>
        )}

        {isCutout && (
          <div className="bento-card flex items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1">
            {CUTOUT_SWATCHES.map((sw) => (
              <button
                key={sw.id}
                type="button"
                title={sw.label}
                onClick={() => onChangeCutoutBg(sw.id)}
                style={
                  sw.id === "checkerboard"
                    ? CHECKERBOARD_STYLE
                    : { backgroundColor: sw.id }
                }
                className={`h-4 w-4 rounded-full border transition cursor-pointer ${
                  cutoutBg === sw.id
                    ? "scale-110 border-[var(--accent)] ring-2 ring-[var(--accent)]/30"
                    : "border-[var(--border-subtle)]"
                }`}
              />
            ))}
            <input
              type="color"
              value={cutoutBg.startsWith("#") ? cutoutBg : "#ffffff"}
              onChange={(e) => onChangeCutoutBg(e.target.value)}
              title={t("studio.compare.customBg")}
              className="h-4 w-4 cursor-pointer rounded-full border-0 bg-transparent p-0"
            />
          </div>
        )}
      </div>

      {/* Mode 1: Split Slider */}
      {mode === "split" && (
        <div
          ref={splitContainerRef}
          onPointerDown={(e: PointerEvent<HTMLDivElement>) => {
            draggingSplit.current = true;
            e.currentTarget.setPointerCapture(e.pointerId);
            updateSplitFromClientX(e.clientX);
          }}
          onPointerMove={(e: PointerEvent<HTMLDivElement>) => {
            if (!draggingSplit.current) return;
            updateSplitFromClientX(e.clientX);
          }}
          onPointerUp={(e: PointerEvent<HTMLDivElement>) => {
            draggingSplit.current = false;
            try {
              e.currentTarget.releasePointerCapture(e.pointerId);
            } catch {
              // ignore
            }
          }}
          className="relative flex min-h-0 flex-1 select-none items-center justify-center overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] cursor-ew-resize"
          style={bgStyle}
        >
          <div className="relative max-h-full max-w-full">
            <img
              src={afterUrl}
              alt={afterLabel}
              draggable={false}
              className="block max-h-[calc(100vh-290px)] max-w-full object-contain"
            />
            <div
              className="absolute inset-0 overflow-hidden"
              style={{ clipPath: `inset(0 ${100 - splitPct}% 0 0)` }}
            >
              <img
                src={beforeUrl}
                alt={beforeLabel}
                draggable={false}
                className="block h-full w-full object-contain bg-[var(--bg-surface)]"
              />
            </div>
          </div>

          {/* Vertical divider line */}
          <div
            className="pointer-events-none absolute inset-y-0 w-0.5 bg-white shadow"
            style={{ left: `${splitPct}%` }}
          >
            <div className="absolute top-1/2 left-1/2 flex h-7 w-7 -translate-x-1/2 -translate-y-1/2 items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-md">
              <MoveHorizontal className="h-3.5 w-3.5" />
            </div>
          </div>

          <span className="pointer-events-none absolute top-2.5 left-2.5 rounded-full bg-black/55 px-2 py-0.5 text-[10px] font-medium text-white">
            {beforeLabel}
          </span>
          <span className="pointer-events-none absolute top-2.5 right-2.5 rounded-full bg-black/55 px-2 py-0.5 text-[10px] font-medium text-white">
            {afterLabel}
          </span>
        </div>
      )}

      {/* Mode 2: Side-by-Side Synchronized Zoom & Pan */}
      {mode === "side_by_side" && (
        <div
          onWheel={handleWheel}
          onPointerDown={(e: PointerEvent<HTMLDivElement>) => {
            panDrag.current = {
              active: true,
              sx: e.clientX,
              sy: e.clientY,
              ox: pan.x,
              oy: pan.y,
            };
            e.currentTarget.setPointerCapture(e.pointerId);
          }}
          onPointerMove={(e: PointerEvent<HTMLDivElement>) => {
            if (!panDrag.current.active) return;
            setPan({
              x: panDrag.current.ox + (e.clientX - panDrag.current.sx),
              y: panDrag.current.oy + (e.clientY - panDrag.current.sy),
            });
          }}
          onPointerUp={() => {
            panDrag.current.active = false;
          }}
          className="grid min-h-0 w-full flex-1 grid-cols-2 gap-2 cursor-grab active:cursor-grabbing"
        >
          <div className="relative flex min-h-0 items-center justify-center overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
            <img
              src={beforeUrl}
              alt={beforeLabel}
              draggable={false}
              style={{ transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})` }}
              className="max-h-full max-w-full object-contain transition-transform duration-75"
            />
            <span className="pointer-events-none absolute top-2.5 left-2.5 rounded-full bg-black/55 px-2 py-0.5 text-[10px] font-medium text-white">
              {beforeLabel}
            </span>
          </div>
          <div
            className="relative flex min-h-0 items-center justify-center overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]"
            style={bgStyle}
          >
            <img
              src={afterUrl}
              alt={afterLabel}
              draggable={false}
              style={{ transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})` }}
              className="max-h-full max-w-full object-contain transition-transform duration-75"
            />
            <span className="pointer-events-none absolute top-2.5 right-2.5 rounded-full bg-black/55 px-2 py-0.5 text-[10px] font-medium text-white">
              {afterLabel}
            </span>
          </div>
        </div>
      )}

      {/* Mode 3: Hold Spacebar Quick Toggle */}
      {mode === "hold_space" && (
        <div
          className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]"
          style={holdingSpace ? undefined : bgStyle}
        >
          <img
            src={holdingSpace ? beforeUrl : afterUrl}
            alt={holdingSpace ? beforeLabel : afterLabel}
            draggable={false}
            className="max-h-[calc(100vh-290px)] max-w-full select-none object-contain"
          />
          <span className="pointer-events-none absolute top-2.5 left-2.5 rounded-full bg-black/60 px-2.5 py-0.5 text-[11px] font-medium text-white">
            {holdingSpace ? beforeLabel : `${afterLabel} · ${t("studio.compare.spaceHint")}`}
          </span>
        </div>
      )}
    </div>
  );
}
