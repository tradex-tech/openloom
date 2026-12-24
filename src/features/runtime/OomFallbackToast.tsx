import { useTranslation } from "react-i18next";
import { AlertTriangle, X } from "lucide-react";
import { useRuntimeStore } from "./useRuntimeStore";

export function OomFallbackToast() {
  const { t } = useTranslation();
  const notice = useRuntimeStore((s) => s.fallbackNotice);
  const dismiss = useRuntimeStore((s) => s.dismissFallback);

  if (!notice) return null;

  return (
    <div className="fixed right-5 bottom-5 z-50 max-w-sm rounded-2xl border border-amber-500/40 bg-[var(--bg-surface)] p-4 shadow-xl">
      <div className="flex items-start gap-2.5">
        <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0 text-amber-500" />
        <div className="min-w-0 flex-1 text-xs">
          <div className="font-semibold text-[var(--text-primary)]">
            {t("planner.fallbackToastTitle", { level: notice.level })}
          </div>
          <p className="mt-1 text-[var(--text-secondary)]">{t("planner.fallbackToastBody")}</p>
        </div>
        <button
          type="button"
          onClick={dismiss}
          aria-label={t("common.close")}
          className="rounded p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-muted)] cursor-pointer"
        >
          <X className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
}
