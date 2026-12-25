import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";

interface InfoTooltipProps {
  title?: string;
  body: string;
  hint?: string;
  children: ReactNode;
  className?: string;
}

interface TooltipCoords {
  top: number;
  left: number;
  placement: "top" | "bottom";
}

const HOVER_DELAY_MS = 140;
const TOOLTIP_WIDTH = 270;
const EDGE_MARGIN = 12;

/**
 * Portal-based Bento hover tooltip that escapes `overflow-hidden` / `overflow-x-auto`
 * table containers and automatically flips or clamps inside the viewport.
 */
export function InfoTooltip({
  title,
  body,
  hint,
  children,
  className = "inline-flex items-center",
}: InfoTooltipProps) {
  const triggerRef = useRef<HTMLSpanElement>(null);
  const timerRef = useRef<number | null>(null);
  const [open, setOpen] = useState(false);
  const [coords, setCoords] = useState<TooltipCoords | null>(null);

  const updatePosition = useCallback(() => {
    const el = triggerRef.current;
    if (!el || typeof window === "undefined") return;
    const rect = el.getBoundingClientRect();
    const placement: "top" | "bottom" = rect.top < 120 ? "bottom" : "top";
    const idealLeft = rect.left + rect.width / 2 - TOOLTIP_WIDTH / 2;
    const maxLeft = Math.max(EDGE_MARGIN, window.innerWidth - TOOLTIP_WIDTH - EDGE_MARGIN);
    const left = Math.min(Math.max(EDGE_MARGIN, idealLeft), maxLeft);
    const top = placement === "top" ? rect.top - 8 : rect.bottom + 8;
    setCoords({ top, left, placement });
  }, []);

  const clearTimer = useCallback(() => {
    if (timerRef.current !== null) {
      window.clearTimeout(timerRef.current);
      timerRef.current = null;
    }
  }, []);

  const handleOpen = useCallback(() => {
    clearTimer();
    timerRef.current = window.setTimeout(() => {
      updatePosition();
      setOpen(true);
    }, HOVER_DELAY_MS);
  }, [clearTimer, updatePosition]);

  const handleClose = useCallback(() => {
    clearTimer();
    setOpen(false);
  }, [clearTimer]);

  useEffect(() => {
    if (!open) return undefined;
    const onScrollOrResize = () => setOpen(false);
    window.addEventListener("scroll", onScrollOrResize, true);
    window.addEventListener("resize", onScrollOrResize);
    return () => {
      window.removeEventListener("scroll", onScrollOrResize, true);
      window.removeEventListener("resize", onScrollOrResize);
    };
  }, [open]);

  useEffect(() => clearTimer, [clearTimer]);

  return (
    <>
      <span
        ref={triggerRef}
        className={className}
        tabIndex={0}
        onMouseEnter={handleOpen}
        onMouseLeave={handleClose}
        onFocus={handleOpen}
        onBlur={handleClose}
      >
        {children}
      </span>

      {open &&
        coords &&
        typeof document !== "undefined" &&
        createPortal(
          <div
            role="tooltip"
            style={{
              position: "fixed",
              top: coords.top,
              left: coords.left,
              width: TOOLTIP_WIDTH,
              transform: coords.placement === "top" ? "translateY(-100%)" : undefined,
              zIndex: 9999,
            }}
            className="pointer-events-none rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-2.5 text-left text-xs leading-relaxed text-[var(--text-primary)] shadow-lg"
          >
            {title && (
              <div className="mb-1 text-xs font-semibold text-[var(--text-primary)]">
                {title}
              </div>
            )}
            <p className="text-[11px] font-normal text-[var(--text-secondary)]">{body}</p>
            {hint && (
              <p className="mt-1.5 border-t border-[var(--border-subtle)] pt-1.5 text-[11px] font-medium text-[var(--accent)]">
                {hint}
              </p>
            )}
          </div>,
          document.body,
        )}
    </>
  );
}
