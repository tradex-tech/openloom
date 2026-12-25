import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Loader2, Sparkles, X } from "lucide-react";
import { Button } from "@/core/components/Button";
import { ProgressBar } from "@/core/components/ProgressBar";
import type { ActiveStudioJob } from "./useStudioStore";

interface GeneratingStageProps {
  job: ActiveStudioJob;
  onCancel: () => void;
}

export function formatElapsed(totalSeconds: number): string {
  const s = Math.max(0, Math.floor(totalSeconds));
  const mins = Math.floor(s / 60);
  const secs = s % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

/**
 * Centered generation preview stage replacing the empty-state card while a fresh image is rendering.
 * Scales proportionally to the requested aspect ratio and tracks live elapsed time.
 */
export function GeneratingStage({ job, onCancel }: GeneratingStageProps) {
  const { t } = useTranslation();
  const [elapsedSec, setElapsedSec] = useState(() =>
    job.startedAtMs ? Math.max(0, Math.floor((Date.now() - job.startedAtMs) / 1000)) : 0,
  );

  useEffect(() => {
    const base = job.startedAtMs ?? Date.now();
    const tick = () => setElapsedSec(Math.max(0, Math.floor((Date.now() - base) / 1000)));
    tick();
    const id = window.setInterval(tick, 1000);
    return () => window.clearInterval(id);
  }, [job.jobId, job.startedAtMs]);

  const w = job.width && job.width > 0 ? job.width : 1024;
  const h = job.height && job.height > 0 ? job.height : 1024;
  const aspectRatio = `${w} / ${h}`;
  const isPortrait = h > w;

  return (
    <div className="flex min-h-0 flex-1 items-center justify-center">
      <div
        className="bento-card relative flex flex-col justify-between overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-6 shadow-sm"
        style={{
          aspectRatio,
          width: isPortrait ? "min(360px, 90%)" : "min(520px, 92%)",
          maxHeight: "calc(100vh - 250px)",
          minHeight: "280px",
          minWidth: "280px",
        }}
      >
        {/* Top meta */}
        <div className="flex items-center justify-between gap-2 text-[11px] text-[var(--text-muted)]">
          <div className="flex min-w-0 items-center gap-1.5">
            <Sparkles className="h-3.5 w-3.5 shrink-0 animate-pulse text-[var(--accent)]" />
            <span className="truncate font-medium text-[var(--text-secondary)]">
              {job.modelLabel ?? t("studio.job.phase.generating")}
            </span>
          </div>
          <span className="shrink-0 tabular-nums">
            {w} x {h}
          </span>
        </div>

        {/* Center subtle shimmer & phase */}
        <div className="my-auto flex flex-col items-center gap-3 py-6 text-center">
          <div className="flex h-12 w-12 items-center justify-center rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]">
            <Loader2 className="h-5 w-5 animate-spin text-[var(--accent)]" />
          </div>
          <div className="space-y-1">
            <p className="text-sm font-medium text-[var(--text-primary)]">
              {t(`studio.job.phase.${job.phase}`, { defaultValue: job.phase })}
            </p>
            {job.totalSteps > 1 && job.currentStep > 0 && (
              <p className="text-xs tabular-nums text-[var(--text-muted)]">
                {t("studio.job.stepProgress", {
                  current: job.currentStep,
                  total: job.totalSteps,
                })}
              </p>
            )}
          </div>
          {job.promptPreview && (
            <p className="line-clamp-2 max-w-xs px-2 text-xs leading-relaxed text-[var(--text-muted)]">
              {job.promptPreview}
            </p>
          )}
        </div>

        {/* Bottom progress & cancel */}
        <div className="space-y-3">
          <div className="space-y-1.5">
            <ProgressBar value={job.percent} max={100} />
            <div className="flex items-center justify-between text-[11px] tabular-nums text-[var(--text-muted)]">
              <span>{Math.round(job.percent)}%</span>
              <span>{t("studio.job.elapsed", { time: formatElapsed(elapsedSec) })}</span>
            </div>
          </div>
          <div className="flex justify-center">
            <Button variant="secondary" size="sm" onClick={onCancel}>
              <X className="h-3.5 w-3.5" />
              <span>{t("studio.job.cancel")}</span>
            </Button>
          </div>
        </div>
      </div>
    </div>
  );
}
