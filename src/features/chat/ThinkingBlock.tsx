import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Brain, ChevronDown, ChevronRight } from "lucide-react";

interface ThinkingBlockProps {
  thinking: string;
  streaming?: boolean;
}

export function ThinkingBlock({ thinking, streaming = false }: ThinkingBlockProps) {
  const { t } = useTranslation();
  const [open, setOpen] = useState(streaming);

  if (!thinking.trim()) return null;

  return (
    <div className="mb-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
      <button
        type="button"
        onClick={() => setOpen((v) => !v)}
        className="flex w-full items-center gap-1.5 px-3 py-2 text-[11px] font-medium text-[var(--text-muted)] transition hover:text-[var(--text-primary)] cursor-pointer"
      >
        <Brain className="h-3.5 w-3.5 text-[var(--accent)]" />
        <span>{streaming ? t("chat.thinkingStreaming") : t("chat.thinking")}</span>
        {open ? (
          <ChevronDown className="ml-auto h-3.5 w-3.5" />
        ) : (
          <ChevronRight className="ml-auto h-3.5 w-3.5" />
        )}
      </button>
      {open && (
        <div className="border-t border-[var(--border-subtle)] px-3 py-2.5 text-xs leading-relaxed whitespace-pre-wrap text-[var(--text-secondary)]">
          {thinking}
        </div>
      )}
    </div>
  );
}
