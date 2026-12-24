import { useTranslation } from "react-i18next";
import { formatDurationMs } from "@/core/components/format";
import type { ChatMetrics } from "@/core/types/ipc";

interface PerfBadgeProps {
  metrics: ChatMetrics;
}

export function PerfBadge({ metrics }: PerfBadgeProps) {
  const { t } = useTranslation();

  return (
    <div className="mt-2.5 flex flex-wrap items-center gap-x-3 gap-y-1 border-t border-[var(--border-subtle)]/80 pt-2 font-mono text-[10px] tabular-nums text-[var(--text-muted)]">
      <span>
        {t("chat.metrics.ttft")}{" "}
        <strong className="text-[var(--text-secondary)]">{formatDurationMs(metrics.ttftMs)}</strong>
      </span>
      {metrics.promptTokensPerSec !== null && metrics.promptTokensPerSec > 0 && (
        <span>
          {t("chat.metrics.prefill")}{" "}
          <strong className="text-[var(--text-secondary)]">
            {metrics.promptTokensPerSec.toFixed(1)} tok/s
          </strong>
        </span>
      )}
      <span>
        {t("chat.metrics.speed")}{" "}
        <strong className="text-[var(--text-secondary)]">
          {metrics.tokensPerSec.toFixed(1)} tok/s
        </strong>
      </span>
      <span>
        {t("chat.metrics.duration")}{" "}
        <strong className="text-[var(--text-secondary)]">
          {formatDurationMs(metrics.durationMs)}
        </strong>
      </span>
      <span>
        {t("chat.metrics.tokens")}{" "}
        <strong className="text-[var(--text-secondary)]">
          {metrics.promptTokens}/{metrics.completionTokens}
        </strong>
      </span>
      {metrics.peakVramMb !== null && (
        <span>
          {t("chat.metrics.vram")}{" "}
          <strong className="text-[var(--text-secondary)]">
            {(metrics.peakVramMb / 1024).toFixed(1)} GiB
          </strong>
        </span>
      )}
      {metrics.peakRamMb !== null && (
        <span>
          {t("chat.metrics.ram")}{" "}
          <strong className="text-[var(--text-secondary)]">
            {(metrics.peakRamMb / 1024).toFixed(1)} GiB
          </strong>
        </span>
      )}
    </div>
  );
}
