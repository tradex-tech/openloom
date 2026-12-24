import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import { Trash2 } from "lucide-react";
import { Button } from "@/core/components/Button";
import { CopyButton } from "@/core/components/CopyButton";
import { SlideOverDrawer } from "@/core/components/SlideOverDrawer";
import { tauriClient } from "@/core/ipc/tauriClient";

interface RuntimeLogEvent {
  line: string;
  level: string;
}

interface EngineLogDrawerProps {
  open: boolean;
  onClose: () => void;
}

const MAX_LINES = 300;

export function EngineLogDrawer({ open, onClose }: EngineLogDrawerProps) {
  const { t } = useTranslation();
  const [lines, setLines] = useState<string[]>([]);
  const endRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;
    void tauriClient
      .getEngineLogs()
      .then((initial) => setLines(initial.slice(-MAX_LINES)))
      .catch(() => {
        // ignore outside Tauri
      });

    let unlisten: (() => void) | undefined;
    void tauriClient
      .listen<RuntimeLogEvent>("runtime://log", (evt) => {
        setLines((prev) => {
          const next = [...prev, evt.line];
          return next.length > MAX_LINES ? next.slice(next.length - MAX_LINES) : next;
        });
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      unlisten?.();
    };
  }, [open]);

  useEffect(() => {
    if (open) {
      endRef.current?.scrollIntoView({ behavior: "auto" });
    }
  }, [lines, open]);

  return (
    <SlideOverDrawer
      open={open}
      onClose={onClose}
      closeLabel={t("common.close")}
      title={t("chat.engineLogs")}
      subtitle="llama-server"
      widthClass="w-full max-w-[540px]"
      headerActions={
        <>
          <CopyButton text={lines.join("\n")} size="sm" />
          <Button size="sm" variant="ghost" onClick={() => setLines([])}>
            <Trash2 className="h-3.5 w-3.5" />
            {t("common.clear")}
          </Button>
        </>
      }
    >
      <div
        className="min-h-full rounded-xl border border-[var(--border-subtle)] p-3.5 font-mono text-[11px] leading-relaxed"
        style={{ backgroundColor: "var(--code-bg)", color: "var(--on-code)" }}
      >
        {lines.length === 0 ? (
          <p className="text-[var(--text-muted)]">{t("chat.engineLogsEmpty")}</p>
        ) : (
          lines.map((line, i) => (
            <div
              key={i}
              className={`whitespace-pre-wrap break-all ${
                line.toLowerCase().includes("error")
                  ? "text-red-500 dark:text-red-400"
                  : line.toLowerCase().includes("warn")
                    ? "text-amber-600 dark:text-amber-300"
                    : ""
              }`}
            >
              {line}
            </div>
          ))
        )}
        <div ref={endRef} />
      </div>
    </SlideOverDrawer>
  );
}
