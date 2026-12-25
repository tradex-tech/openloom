import { useMemo } from "react";
import { useTranslation } from "react-i18next";
import { AlertCircle, Pause, Play, Trash2, X } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { ProgressBar } from "@/core/components/ProgressBar";
import { formatBytes, formatEta, formatSpeed } from "@/core/components/format";
import type { DownloadStatus, DownloadTask, StudioDownloadTask } from "@/core/types/ipc";

interface UnifiedDownloadRow {
  key: string;
  id: string;
  domain: "llm" | "image";
  title: string;
  subtitle?: string;
  downloadedBytes: number;
  totalBytes: number;
  speedBps: number;
  status: DownloadStatus;
  error: string | null;
  companionLabel?: string;
}

interface DownloadQueueProps {
  tasks: DownloadTask[];
  studioTasks?: StudioDownloadTask[];
  onPause: (taskId: string) => void;
  onResume: (taskId: string) => void;
  onCancel: (taskId: string) => void;
  onRemove: (taskId: string) => void;
  onPauseStudio?: (jobId: string) => void;
  onResumeStudio?: (jobId: string) => void;
  onCancelStudio?: (jobId: string) => void;
  onRemoveStudio?: (jobId: string) => void;
  onClearFinished?: () => void;
}

function statusBadgeClass(status: DownloadStatus): string | undefined {
  if (status === "error") {
    return "border-red-500/25 bg-red-500/12 text-red-700 dark:text-red-300";
  }
  if (status === "completed") {
    return "border-emerald-500/25 bg-emerald-500/12 text-[var(--accent-emerald)]";
  }
  return undefined;
}

function isFinishedStatus(status: DownloadStatus): boolean {
  return status === "completed" || status === "cancelled" || status === "error";
}

export function DownloadQueue({
  tasks,
  studioTasks = [],
  onPause,
  onResume,
  onCancel,
  onRemove,
  onPauseStudio,
  onResumeStudio,
  onCancelStudio,
  onRemoveStudio,
  onClearFinished,
}: DownloadQueueProps) {
  const { t } = useTranslation();

  const rows = useMemo<UnifiedDownloadRow[]>(() => {
    const imgRows: UnifiedDownloadRow[] = studioTasks.map((task) => ({
      key: `image-${task.jobId}`,
      id: task.jobId,
      domain: "image",
      title: task.displayName,
      subtitle:
        task.phase === "downloading_companion"
          ? t("studio.models.downloadingCompanion")
          : task.totalFiles > 1
            ? t("studio.models.companionProgress", {
                done: Math.min(task.completedFiles + 1, task.totalFiles),
                total: task.totalFiles,
              })
            : undefined,
      companionLabel:
        task.totalFiles > 1 && task.currentFile ? task.currentFile : undefined,
      downloadedBytes: Number(task.downloadedBytes),
      totalBytes: Number(task.totalBytes),
      speedBps: Number(task.speedBps),
      status: task.status,
      error: task.error ?? null,
    }));

    const llmRows: UnifiedDownloadRow[] = tasks.map((task) => ({
      key: `llm-${task.taskId}`,
      id: task.taskId,
      domain: "llm",
      title: task.filename,
      downloadedBytes: task.downloadedBytes,
      totalBytes: task.totalBytes,
      speedBps: task.speedBps,
      status: task.status,
      error: task.error ?? null,
    }));

    return [...imgRows, ...llmRows];
  }, [studioTasks, tasks, t]);

  const hasFinished = rows.some((r) => isFinishedStatus(r.status));

  return (
    <Card className="overflow-hidden p-0!">
      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-5 py-3.5">
        <div className="flex items-center gap-2">
          <h3 className="text-sm font-semibold text-[var(--text-primary)]">
            {t("models.downloadQueue")}
          </h3>
          <Badge>{rows.length}</Badge>
        </div>

        {hasFinished && onClearFinished && (
          <Button size="sm" variant="ghost" onClick={onClearFinished}>
            <Trash2 className="h-3.5 w-3.5" />
            {t("models.clearFinished")}
          </Button>
        )}
      </div>

      {rows.length === 0 ? (
        <p className="px-5 py-12 text-center text-sm text-[var(--text-muted)]">
          {t("models.noDownloads")}
        </p>
      ) : (
        <div className="divide-y divide-[var(--border-subtle)]">
          {rows.map((row) => {
            const remaining = Math.max(0, row.totalBytes - row.downloadedBytes);
            const showEta =
              row.status === "downloading" && row.speedBps > 0 && remaining > 0;
            const handlePause = () =>
              row.domain === "image" ? onPauseStudio?.(row.id) : onPause(row.id);
            const handleResume = () =>
              row.domain === "image" ? onResumeStudio?.(row.id) : onResume(row.id);
            const handleCancel = () =>
              row.domain === "image" ? onCancelStudio?.(row.id) : onCancel(row.id);
            const handleRemove = () =>
              row.domain === "image" ? onRemoveStudio?.(row.id) : onRemove(row.id);

            return (
              <div key={row.key} className="space-y-2.5 px-5 py-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <Badge
                        className={
                          row.domain === "image"
                            ? "border-sky-500/30 bg-sky-500/12 text-[var(--accent-sky)]"
                            : undefined
                        }
                      >
                        {row.domain === "image"
                          ? t("studio.models.badgeImage")
                          : t("studio.models.badgeLlm")}
                      </Badge>
                      <span className="truncate text-sm font-semibold text-[var(--text-primary)]">
                        {row.title}
                      </span>
                      {row.subtitle && (
                        <span className="text-xs tabular-nums text-[var(--accent-sky)]">
                          {row.subtitle}
                        </span>
                      )}
                    </div>
                    <div className="mt-1.5 text-xs tabular-nums text-[var(--text-muted)]">
                      {row.companionLabel && (
                        <span className="mr-2 font-mono text-[11px]">{row.companionLabel}</span>
                      )}
                      {row.totalBytes > 0
                        ? `${formatBytes(row.downloadedBytes)} / ${formatBytes(row.totalBytes)}`
                        : row.downloadedBytes > 0
                          ? formatBytes(row.downloadedBytes)
                          : "—"}
                      {row.status === "downloading" && row.speedBps > 0
                        ? ` · ${formatSpeed(row.speedBps)}`
                        : ""}
                      {showEta ? ` · ETA ${formatEta(remaining, row.speedBps)}` : ""}
                    </div>
                  </div>

                  <div className="flex items-center gap-1.5">
                    <Badge className={statusBadgeClass(row.status)}>
                      {t(`models.status.${row.status}`)}
                    </Badge>
                    {row.status === "downloading" && (
                      <>
                        <Button size="sm" onClick={handlePause}>
                          <Pause className="h-3.5 w-3.5" />
                          {t("models.pause")}
                        </Button>
                        <Button size="sm" variant="danger" onClick={handleCancel}>
                          <X className="h-3.5 w-3.5" />
                          {t("common.cancel")}
                        </Button>
                      </>
                    )}
                    {(row.status === "paused" || row.status === "error") && (
                      <>
                        <Button size="sm" variant="primary" onClick={handleResume}>
                          <Play className="h-3.5 w-3.5" />
                          {t("models.resume")}
                        </Button>
                        <Button size="sm" variant="ghost" onClick={handleRemove}>
                          <Trash2 className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                          {t("models.removeRecord")}
                        </Button>
                      </>
                    )}
                    {(row.status === "completed" || row.status === "cancelled") && (
                      <Button size="sm" variant="ghost" onClick={handleRemove}>
                        <Trash2 className="h-3.5 w-3.5 text-[var(--text-muted)]" />
                        {t("models.removeRecord")}
                      </Button>
                    )}
                  </div>
                </div>

                <ProgressBar value={row.downloadedBytes} max={row.totalBytes || 1} />

                {row.status === "error" && row.error && (
                  <div className="flex items-start gap-2 rounded-lg border border-red-500/25 bg-red-500/10 px-2.5 py-1.5 text-xs text-red-700 dark:text-red-300">
                    <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    <span className="break-all">{row.error}</span>
                  </div>
                )}
              </div>
            );
          })}
        </div>
      )}
    </Card>
  );
}
