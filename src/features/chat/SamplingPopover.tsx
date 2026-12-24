import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Save, X } from "lucide-react";
import { Button } from "@/core/components/Button";
import type { Conversation, SamplingOverrides } from "@/core/types/ipc";

interface SamplingPopoverProps {
  open: boolean;
  onClose: () => void;
  conversation: Conversation | null;
  inheritedProjectPrompt?: string | null;
  overrides: SamplingOverrides;
  onChangeOverrides: (next: SamplingOverrides) => void;
  onSaveSystemPrompt: (systemPrompt: string) => Promise<void>;
}

export function SamplingPopover({
  open,
  onClose,
  conversation,
  inheritedProjectPrompt,
  overrides,
  onChangeOverrides,
  onSaveSystemPrompt,
}: SamplingPopoverProps) {
  const { t } = useTranslation();
  const [sysDraft, setSysDraft] = useState(conversation?.systemPrompt ?? "");
  const [saved, setSaved] = useState(false);

  useEffect(() => {
    setSysDraft(conversation?.systemPrompt ?? "");
  }, [conversation?.id, conversation?.systemPrompt]);

  useEffect(() => {
    if (!open) return undefined;
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  if (!open) return null;

  const handleSaveSys = async () => {
    await onSaveSystemPrompt(sysDraft);
    setSaved(true);
    window.setTimeout(() => setSaved(false), 1200);
  };

  return (
    <div className="bento-card animate-fade-in absolute bottom-full left-0 z-30 mb-2.5 w-full max-w-[460px] space-y-3 rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-xs shadow-xl">
      <div className="flex items-center justify-between">
        <span className="text-sm font-semibold text-[var(--text-primary)]">
          {t("chat.sampling")}
        </span>
        <button
          type="button"
          onClick={onClose}
          aria-label={t("common.close")}
          className="rounded-full p-1 text-[var(--text-muted)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>

      <div className="grid gap-3 sm:grid-cols-3">
        <label className="space-y-1">
          <span className="text-[var(--text-muted)]">
            {t("chat.temperature")}:{" "}
            <strong className="tabular-nums text-[var(--text-primary)]">
              {overrides.temperature ?? "auto"}
            </strong>
          </span>
          <input
            type="number"
            min={0}
            max={2}
            step={0.05}
            value={overrides.temperature ?? ""}
            placeholder="auto"
            onChange={(e) => {
              const v = e.target.value === "" ? undefined : Number(e.target.value);
              onChangeOverrides({ ...overrides, temperature: v });
            }}
            className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 tabular-nums outline-none focus:border-[var(--accent)]"
          />
        </label>
        <label className="space-y-1">
          <span className="text-[var(--text-muted)]">
            {t("chat.topP")}:{" "}
            <strong className="tabular-nums text-[var(--text-primary)]">
              {overrides.topP ?? "auto"}
            </strong>
          </span>
          <input
            type="number"
            min={0.05}
            max={1}
            step={0.05}
            value={overrides.topP ?? ""}
            placeholder="auto"
            onChange={(e) => {
              const v = e.target.value === "" ? undefined : Number(e.target.value);
              onChangeOverrides({ ...overrides, topP: v });
            }}
            className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 tabular-nums outline-none focus:border-[var(--accent)]"
          />
        </label>
        <label className="space-y-1">
          <span className="text-[var(--text-muted)]">{t("chat.maxTokens")}</span>
          <input
            type="number"
            min={0}
            max={32768}
            step={64}
            value={overrides.maxTokens ?? ""}
            placeholder="0"
            onChange={(e) => {
              const n = e.target.value === "" ? undefined : Number(e.target.value);
              onChangeOverrides({ ...overrides, maxTokens: n && n > 0 ? n : undefined });
            }}
            className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 tabular-nums outline-none focus:border-[var(--accent)]"
          />
        </label>
      </div>

      <label className="inline-flex items-center gap-2 cursor-pointer">
        <input
          type="checkbox"
          checked={overrides.stripHistoryThinking ?? true}
          onChange={(e) =>
            onChangeOverrides({ ...overrides, stripHistoryThinking: e.target.checked })
          }
          className="h-3.5 w-3.5 rounded accent-[var(--accent)]"
        />
        <span className="text-[var(--text-secondary)]">{t("chat.stripThinking")}</span>
      </label>

      {conversation && (
        <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-3">
          <span className="text-[var(--text-muted)]">{t("chat.systemPrompt")}</span>
          {!sysDraft.trim() && inheritedProjectPrompt?.trim() && (
            <p className="text-[11px] text-[var(--accent)]">
              {t("chat.projects.inheritingProjectPrompt")}
            </p>
          )}
          <textarea
            rows={2}
            value={sysDraft}
            onChange={(e) => setSysDraft(e.target.value)}
            placeholder={t("chat.systemPromptPlaceholder")}
            className="w-full resize-none rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1.5 text-xs outline-none focus:border-[var(--accent)]"
          />
          <div className="flex justify-end">
            <Button size="sm" variant="primary" onClick={() => void handleSaveSys()}>
              <Save className="h-3.5 w-3.5" />
              {saved ? t("common.saved") : t("common.save")}
            </Button>
          </div>
        </div>
      )}
    </div>
  );
}
