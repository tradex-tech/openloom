import { useTranslation } from "react-i18next";
import { AlertCircle, Pause, Play, X } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { ProgressBar } from "@/core/components/ProgressBar";
import { formatBytes, formatEta, formatSpeed } from "@/core/components/format";
import type { DownloadTask, StudioDownloadTask } from "@/core/types/ipc";

interface DownloadQueueProps {
  tasks: DownloadTask[];
  studioTasks?: StudioDownloadTask[];
  onPause: (taskId: string) => void;
  onResume: (taskId: string) => void;
  onCancel: (taskId: string) => void;
  onCancelStudio?: (jobId: string) => void;
}

function statusBadgeClass(status: DownloadTask["status"]): string | undefined {
  if (status === "error") {
    return "border-red-500/25 bg-red-500/12 text-red-700 dark:text-red-300";
  }
  if (status === "completed") {
    return "border-emerald-500/25 bg-emerald-500/12 text-[var(--accent-emerald)]";
  }
  return undefined;
}

export function DownloadQueue({
  tasks,
  studioTasks = [],
  onPause,
  onResume,
  onCancel,
  onCancelStudio,
}: DownloadQueueProps) {
  const { t } = useTranslation();
  const isEmpty = tasks.length === 0 && studioTasks.length === 0;

  return (
    <Card className="overflow-hidden p-0!">
      <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-5 py-3.5">
        <h3 className="text-sm font-semibold text-[var(--text-primary)]">
          {t("models.downloadQueue")}
        </h3>
        <Badge>{tasks.length + studioTasks.length}</Badge>
      </div>

      {isEmpty ? (
        <p className="px-5 py-12 text-center text-sm text-[var(--text-muted)]">
          {t("models.noDownloads")}
        </p>
      ) : (
        <div className="divide-y divide-[var(--border-subtle)]">
          {studioTasks.map((task) => {
            const downloaded = Number(task.downloadedBytes);
            const total = Number(task.totalBytes);
            const speed = Number(task.speedBps);
            const remaining = Math.max(0, total - downloaded);
            const showEta = task.status === "downloading" && speed > 0 && remaining > 0;
            return (
              <div key={`studio-${task.jobId}`} className="space-y-2.5 px-5 py-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <Badge className="border-sky-500/30 bg-sky-500/12 text-[var(--accent-sky)]">
                        {t("studio.models.badgeImage")}
                      </Badge>
                      <span className="truncate text-sm font-semibold text-[var(--text-primary)]">
                        {task.displayName}
                      </span>
                      {task.totalFiles > 1 && (
                        <span className="text-xs tabular-nums text-[var(--text-muted)]">
                          {t("studio.models.companionProgress", {
                            done: Math.min(task.completedFiles + 1, task.totalFiles),
                            total: task.totalFiles,
                          })}
                        </span>
                      )}
                    </div>
                    <div className="mt-1.5 text-xs tabular-nums text-[var(--text-muted)]">
                      {task.phase === "downloading_companion" && (
                        <span className="mr-2 text-[var(--accent-sky)]">
                          {t("studio.models.downloadingCompanion")}
                        </span>
                      )}
                      {total > 0 ? `${formatBytes(downloaded)} / ${formatBytes(total)}` : task.currentFile}
                      {task.status === "downloading" && speed > 0 ? ` · ${formatSpeed(speed)}` : ""}
                      {showEta ? ` · ETA ${formatEta(remaining, speed)}` : ""}
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <Badge className={statusBadgeClass(task.status)}>
                      {t(`models.status.${task.status}`)}
                    </Badge>
                    {task.status === "downloading" && onCancelStudio && (
                      <Button size="sm" variant="danger" onClick={() => onCancelStudio(task.jobId)}>
                        <X className="h-3.5 w-3.5" />
                        {t("common.cancel")}
                      </Button>
                    )}
                  </div>
                </div>
                <ProgressBar value={downloaded} max={total || 1} />
                {task.status === "error" && task.error && (
                  <div className="flex items-start gap-2 rounded-lg border border-red-500/25 bg-red-500/10 px-2.5 py-1.5 text-xs text-red-700 dark:text-red-300">
                    <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    <span className="break-all">{task.error}</span>
                  </div>
                )}
              </div>
            );
          })}

          {tasks.map((task) => {
            const remaining = Math.max(0, task.totalBytes - task.downloadedBytes);
            const showEta = task.status === "downloading" && task.speedBps > 0 && remaining > 0;
            return (
              <div key={task.taskId} className="space-y-2.5 px-5 py-4">
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <Badge>{t("studio.models.badgeLlm")}</Badge>
                      <span className="truncate text-sm font-semibold text-[var(--text-primary)]">
                        {task.filename}
                      </span>
                    </div>
                    <div className="mt-1.5 text-xs tabular-nums text-[var(--text-muted)]">
                      {formatBytes(task.downloadedBytes)} / {formatBytes(task.totalBytes)}
                      {task.status === "downloading" && task.speedBps > 0
                        ? ` · ${formatSpeed(task.speedBps)}`
                        : ""}
                      {showEta ? ` · ETA ${formatEta(remaining, task.speedBps)}` : ""}
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <Badge className={statusBadgeClass(task.status)}>
                      {t(`models.status.${task.status}`)}
                    </Badge>
                    {task.status === "downloading" && (
                      <Button size="sm" onClick={() => onPause(task.taskId)}>
                        <Pause className="h-3.5 w-3.5" />
                        {t("models.pause")}
                      </Button>
                    )}
                    {(task.status === "paused" || task.status === "error") && (
                      <Button size="sm" variant="primary" onClick={() => onResume(task.taskId)}>
                        <Play className="h-3.5 w-3.5" />
                        {t("models.resume")}
                      </Button>
                    )}
                    {(task.status === "downloading" || task.status === "paused") && (
                      <Button size="sm" variant="danger" onClick={() => onCancel(task.taskId)}>
                        <X className="h-3.5 w-3.5" />
                        {t("common.cancel")}
                      </Button>
                    )}
                  </div>
                </div>
                <ProgressBar value={task.downloadedBytes} max={task.totalBytes || 1} />
                {task.status === "error" && task.error && (
                  <div className="flex items-start gap-2 rounded-lg border border-red-500/25 bg-red-500/10 px-2.5 py-1.5 text-xs text-red-700 dark:text-red-300">
                    <AlertCircle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                    <span className="break-all">{task.error}</span>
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
