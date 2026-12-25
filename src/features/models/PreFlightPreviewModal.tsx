import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { AlertTriangle, CheckCircle2, Download, Loader2 } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { MemoryTierBar } from "@/core/components/MemoryTierBar";
import { Modal } from "@/core/components/Modal";
import { formatBytes, ratingBadgeClass } from "@/core/components/format";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { DownloadTask, PreFlightResult, RemoteModelResult } from "@/core/types/ipc";
import { ActiveDownloadButton } from "./downloadMatch";
import { basenameOf } from "./groupResults";

interface PreFlightPreviewModalProps {
  item: RemoteModelResult | null;
  activeDownload?: DownloadTask;
  onGoToDownloads?: () => void;
  onClose: () => void;
  onConfirmDownload: (item: RemoteModelResult) => void;
}

export function PreFlightPreviewModal({
  item,
  activeDownload,
  onGoToDownloads,
  onClose,
  onConfirmDownload,
}: PreFlightPreviewModalProps) {
  const { t } = useTranslation();
  const [loading, setLoading] = useState(false);
  const [result, setResult] = useState<PreFlightResult | null>(null);

  useEffect(() => {
    if (!item) {
      setResult(null);
      return;
    }
    let cancelled = false;
    setLoading(true);
    setResult(null);
    void tauriClient
      .preflightRemoteGguf({
        repoId: item.repoId,
        filename: item.filename,
        mirror: item.mirror,
        totalSizeBytes: item.sizeBytes,
        shardCount: item.shardCount,
      })
      .then((res) => {
        if (!cancelled) setResult(res);
      })
      .finally(() => {
        if (!cancelled) setLoading(false);
      });
    return () => {
      cancelled = true;
    };
  }, [item]);

  return (
    <Modal
      open={item !== null}
      title={t("models.preflightTitle")}
      onClose={onClose}
      closeLabel={t("common.close")}
    >
      {item && (
        <div className="space-y-4">
          <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 p-3 text-xs">
            <div className="font-mono text-sm font-semibold text-[var(--text-primary)]">
              {basenameOf(item.filename)}
            </div>
            <div className="mt-1 font-mono tabular-nums text-[var(--text-muted)]">
              {item.repoId} · {formatBytes(item.sizeBytes)}
            </div>
          </div>

          {loading ? (
            <div className="flex items-center justify-center gap-2 py-8 text-sm text-[var(--text-muted)]">
              <Loader2 className="h-4 w-4 animate-spin" />
              <span>{t("models.preflightLoading")}</span>
            </div>
          ) : result ? (
            <div className="space-y-3">
              {result.exactHeader ? (
                <div className="flex items-center gap-2 rounded-xl border border-emerald-500/30 bg-emerald-500/10 p-2.5 text-xs text-emerald-800 dark:text-emerald-200">
                  <CheckCircle2 className="h-4 w-4 shrink-0" />
                  <span>
                    {t("models.preflightExact", { bytes: formatBytes(result.bytesFetched) })}
                  </span>
                </div>
              ) : (
                <div className="flex items-start gap-2 rounded-xl border border-amber-500/30 bg-amber-500/10 p-2.5 text-xs text-amber-800 dark:text-amber-200">
                  <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" />
                  <span>
                    {t("models.preflightFallback", { reason: result.fallbackReason ?? "Range" })}
                  </span>
                </div>
              )}

              {result.plan && result.metadata ? (
                <>
                  <div className="flex flex-wrap items-center gap-2">
                    <Badge className={ratingBadgeClass(result.plan.experienceRating)}>
                      {t(`planner.ratings.${result.plan.experienceRating}`)}
                    </Badge>
                    <Badge className="font-mono">{result.metadata.architecture}</Badge>
                    <Badge>
                      {result.metadata.isMoe ? t("models.moeTag") : t("models.denseTag")}
                    </Badge>
                    <Badge>
                      {t("models.layersCount", { count: result.metadata.blockCount })}
                    </Badge>
                    {result.metadata.expertCount !== null && result.metadata.expertCount > 0 && (
                      <Badge>
                        {t("models.expertsCount", {
                          count: result.metadata.expertCount,
                        })}
                      </Badge>
                    )}
                    {result.plan.nCpuMoe !== null && (
                      <Badge className="font-mono">--n-cpu-moe {result.plan.nCpuMoe}</Badge>
                    )}
                    <Badge className="font-mono">-ngl {result.plan.gpuLayers}</Badge>
                  </div>

                  <MemoryTierBar plan={result.plan} />

                  {result.plan.warnings.map((w) => (
                    <div
                      key={w}
                      className="flex items-start gap-2 rounded-xl border border-amber-500/30 bg-amber-500/10 p-2.5 text-xs text-amber-800 dark:text-amber-200"
                    >
                      <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                      <span>{t(`planner.warnings.${w}`, { defaultValue: w })}</span>
                    </div>
                  ))}
                </>
              ) : (
                <div className="flex flex-wrap items-center gap-2">
                  <Badge className={ratingBadgeClass(result.l1Estimate.rating)}>
                    {t(`planner.ratings.${result.l1Estimate.rating}`)}
                  </Badge>
                  <Badge>{t("models.fitScore", { score: result.l1Estimate.fitScore })}</Badge>
                </div>
              )}
            </div>
          ) : null}

          <div className="flex justify-end gap-2 border-t border-[var(--border-subtle)] pt-3">
            <Button size="sm" onClick={onClose}>
              {t("common.close")}
            </Button>
            {activeDownload && onGoToDownloads ? (
              <ActiveDownloadButton
                state={activeDownload}
                showQueueHint
                onClick={onGoToDownloads}
              />
            ) : (
              <Button
                size="sm"
                variant="primary"
                onClick={() => {
                  onConfirmDownload(item);
                  onClose();
                }}
              >
                <Download className="h-3.5 w-3.5" />
                {t("common.download")}
              </Button>
            )}
          </div>
        </div>
      )}
    </Modal>
  );
}
