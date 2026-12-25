import { useEffect, useRef, useState, type PointerEvent } from "react";
import { useTranslation } from "react-i18next";
import { Brush, Eraser, Redo2, Square, Trash2, Undo2 } from "lucide-react";

type MaskToolMode = "brush" | "box" | "eraser";

interface MaskOverlayProps {
  imageUrl: string;
  naturalWidth: number;
  naturalHeight: number;
  onMaskChange: (maskBase64: string | null) => void;
  onErase: (maskBase64: string) => void;
  busy: boolean;
}

const MAX_HISTORY = 20;

export function MaskOverlay({
  imageUrl,
  naturalWidth,
  naturalHeight,
  onMaskChange,
  onErase,
  busy,
}: MaskOverlayProps) {
  const { t } = useTranslation();
  const canvasRef = useRef<HTMLCanvasElement | null>(null);
  const drawState = useRef<{
    drawing: boolean;
    startX: number;
    startY: number;
    snapshot: ImageData | null;
  }>({ drawing: false, startX: 0, startY: 0, snapshot: null });

  const [mode, setMode] = useState<MaskToolMode>("brush");
  const [brushSize, setBrushSize] = useState(36);
  const [hasMask, setHasMask] = useState(false);
  const [undoStack, setUndoStack] = useState<ImageData[]>([]);
  const [redoStack, setRedoStack] = useState<ImageData[]>([]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    canvas.width = Math.max(1, naturalWidth);
    canvas.height = Math.max(1, naturalHeight);
    const ctx = canvas.getContext("2d");
    ctx?.clearRect(0, 0, canvas.width, canvas.height);
    setUndoStack([]);
    setRedoStack([]);
    setHasMask(false);
    onMaskChange(null);
  }, [imageUrl, naturalWidth, naturalHeight, onMaskChange]);

  const getCanvasPoint = (e: PointerEvent<HTMLCanvasElement>) => {
    const canvas = canvasRef.current;
    if (!canvas) return { x: 0, y: 0 };
    const rect = canvas.getBoundingClientRect();
    const scaleX = canvas.width / Math.max(1, rect.width);
    const scaleY = canvas.height / Math.max(1, rect.height);
    return {
      x: (e.clientX - rect.left) * scaleX,
      y: (e.clientY - rect.top) * scaleY,
    };
  };

  const computeHasMaskAndEmit = () => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const data = ctx.getImageData(0, 0, canvas.width, canvas.height).data;
    let nonEmpty = false;
    for (let i = 3; i < data.length; i += 16) {
      if (data[i] > 10) {
        nonEmpty = true;
        break;
      }
    }
    setHasMask(nonEmpty);
    onMaskChange(nonEmpty ? canvas.toDataURL("image/png") : null);
  };

  const pushUndoSnapshot = () => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const snap = ctx.getImageData(0, 0, canvas.width, canvas.height);
    setUndoStack((prev) => [...prev.slice(-(MAX_HISTORY - 1)), snap]);
    setRedoStack([]);
  };

  const onPointerDown = (e: PointerEvent<HTMLCanvasElement>) => {
    if (busy) return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    canvas.setPointerCapture(e.pointerId);
    const pt = getCanvasPoint(e);
    pushUndoSnapshot();
    const snap = ctx.getImageData(0, 0, canvas.width, canvas.height);
    drawState.current = { drawing: true, startX: pt.x, startY: pt.y, snapshot: snap };

    if (mode === "brush" || mode === "eraser") {
      ctx.save();
      ctx.globalCompositeOperation = mode === "eraser" ? "destination-out" : "source-over";
      ctx.fillStyle = "rgba(56, 189, 248, 0.55)";
      ctx.beginPath();
      ctx.arc(pt.x, pt.y, brushSize / 2, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }
  };

  const onPointerMove = (e: PointerEvent<HTMLCanvasElement>) => {
    if (!drawState.current.drawing) return;
    const canvas = canvasRef.current;
    if (!canvas) return;
    const ctx = canvas.getContext("2d");
    if (!ctx) return;
    const pt = getCanvasPoint(e);

    if (mode === "box") {
      if (drawState.current.snapshot) {
        ctx.putImageData(drawState.current.snapshot, 0, 0);
      }
      const x = Math.min(drawState.current.startX, pt.x);
      const y = Math.min(drawState.current.startY, pt.y);
      const w = Math.abs(pt.x - drawState.current.startX);
      const h = Math.abs(pt.y - drawState.current.startY);
      ctx.save();
      ctx.fillStyle = "rgba(56, 189, 248, 0.45)";
      ctx.strokeStyle = "rgba(14, 165, 233, 0.95)";
      ctx.lineWidth = Math.max(2, Math.round(canvas.width / 400));
      ctx.fillRect(x, y, w, h);
      ctx.strokeRect(x, y, w, h);
      ctx.restore();
      return;
    }

    ctx.save();
    ctx.globalCompositeOperation = mode === "eraser" ? "destination-out" : "source-over";
    ctx.strokeStyle = "rgba(56, 189, 248, 0.55)";
    ctx.lineWidth = brushSize;
    ctx.lineCap = "round";
    ctx.lineJoin = "round";
    ctx.beginPath();
    ctx.moveTo(drawState.current.startX, drawState.current.startY);
    ctx.lineTo(pt.x, pt.y);
    ctx.stroke();
    ctx.restore();
    drawState.current.startX = pt.x;
    drawState.current.startY = pt.y;
  };

  const onPointerUp = (e: PointerEvent<HTMLCanvasElement>) => {
    if (!drawState.current.drawing) return;
    drawState.current.drawing = false;
    drawState.current.snapshot = null;
    try {
      canvasRef.current?.releasePointerCapture(e.pointerId);
    } catch {
      // ignore
    }
    computeHasMaskAndEmit();
  };

  const handleUndo = () => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx || undoStack.length === 0) return;
    const cur = ctx.getImageData(0, 0, canvas.width, canvas.height);
    const prev = undoStack[undoStack.length - 1];
    ctx.putImageData(prev, 0, 0);
    setUndoStack((s) => s.slice(0, -1));
    setRedoStack((s) => [...s, cur]);
    computeHasMaskAndEmit();
  };

  const handleRedo = () => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx || redoStack.length === 0) return;
    const cur = ctx.getImageData(0, 0, canvas.width, canvas.height);
    const next = redoStack[redoStack.length - 1];
    ctx.putImageData(next, 0, 0);
    setRedoStack((s) => s.slice(0, -1));
    setUndoStack((s) => [...s, cur]);
    computeHasMaskAndEmit();
  };

  const handleClear = () => {
    const canvas = canvasRef.current;
    const ctx = canvas?.getContext("2d");
    if (!canvas || !ctx) return;
    pushUndoSnapshot();
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    setHasMask(false);
    onMaskChange(null);
  };

  const handleEraseClick = () => {
    const canvas = canvasRef.current;
    if (!canvas || !hasMask) return;
    onErase(canvas.toDataURL("image/png"));
  };

  const toolBtn = (active: boolean) =>
    `inline-flex items-center gap-1 rounded-full px-2.5 py-1 text-xs font-medium transition cursor-pointer ${
      active
        ? "bg-[var(--cta)] text-[var(--on-cta)]"
        : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)]"
    }`;

  return (
    <div className="flex h-full min-h-0 w-full flex-col items-center justify-center gap-2.5">
      {/* Sub-toolbar for annotation tools */}
      <div className="bento-card flex flex-wrap items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1">
        <button type="button" onClick={() => setMode("brush")} className={toolBtn(mode === "brush")}>
          <Brush className="h-3.5 w-3.5" />
          <span>{t("studio.mask.brush")}</span>
        </button>
        <button type="button" onClick={() => setMode("box")} className={toolBtn(mode === "box")}>
          <Square className="h-3.5 w-3.5" />
          <span>{t("studio.mask.box")}</span>
        </button>
        <button type="button" onClick={() => setMode("eraser")} className={toolBtn(mode === "eraser")}>
          <Eraser className="h-3.5 w-3.5" />
          <span>{t("studio.mask.eraser")}</span>
        </button>

        <span aria-hidden="true" className="mx-1 h-4 w-px bg-[var(--border-subtle)]" />

        <label className="flex items-center gap-2 text-[11px] text-[var(--text-muted)]">
          <span>{t("studio.mask.size")}</span>
          <input
            type="range"
            min={8}
            max={120}
            value={brushSize}
            onChange={(e) => setBrushSize(Number(e.target.value))}
            className="w-20 accent-[var(--accent)]"
          />
          <span className="w-7 tabular-nums text-[var(--text-primary)]">{brushSize}</span>
        </label>

        <span aria-hidden="true" className="mx-1 h-4 w-px bg-[var(--border-subtle)]" />

        <button
          type="button"
          onClick={handleUndo}
          disabled={undoStack.length === 0}
          title={t("studio.mask.undo")}
          className="rounded-full p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] disabled:opacity-35 cursor-pointer"
        >
          <Undo2 className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          onClick={handleRedo}
          disabled={redoStack.length === 0}
          title={t("studio.mask.redo")}
          className="rounded-full p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] disabled:opacity-35 cursor-pointer"
        >
          <Redo2 className="h-3.5 w-3.5" />
        </button>
        <button
          type="button"
          onClick={handleClear}
          disabled={!hasMask}
          title={t("studio.mask.clear")}
          className="rounded-full p-1 text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] disabled:opacity-35 cursor-pointer"
        >
          <Trash2 className="h-3.5 w-3.5" />
        </button>

        <span aria-hidden="true" className="mx-1 h-4 w-px bg-[var(--border-subtle)]" />

        <button
          type="button"
          disabled={!hasMask || busy}
          onClick={handleEraseClick}
          className="inline-flex items-center gap-1 rounded-full bg-[var(--accent)] px-3 py-1 text-xs font-medium text-white transition hover:bg-[var(--accent-hover)] disabled:opacity-40 cursor-pointer"
        >
          <Eraser className="h-3 w-3" />
          <span>{t("studio.mask.quickErase")}</span>
        </button>
      </div>

      {/* Image + synchronized drawing canvas */}
      <div className="relative flex min-h-0 flex-1 items-center justify-center overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
        <div className="relative max-h-full max-w-full">
          <img
            src={imageUrl}
            alt="canvas"
            draggable={false}
            className="block max-h-[calc(100vh-280px)] max-w-full select-none object-contain"
          />
          <canvas
            ref={canvasRef}
            onPointerDown={onPointerDown}
            onPointerMove={onPointerMove}
            onPointerUp={onPointerUp}
            className="absolute inset-0 h-full w-full cursor-crosshair touch-none"
          />
        </div>
      </div>
    </div>
  );
}
