import { useTranslation } from "react-i18next";
import { AlertCircle, Pause, Play, X } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { ProgressBar } from "@/core/components/ProgressBar";
import { formatBytes, formatEta, formatSpeed } from "@/core/components/format";
import type { DownloadTask } from "@/core/types/ipc";

interface DownloadQueueProps {
  tasks: DownloadTask[];
  onPause: (taskId: string) => void;
  onResume: (taskId: string) => void;
  onCancel: (taskId: string) => void;
}

export function DownloadQueue({ tasks, onPause, onResume, onCancel }: DownloadQueueProps) {
  const { t } = useTranslation();

  return (
    <Card className="space-y-3 p-4">
      <h3 className="text-sm font-semibold">{t("models.downloadQueue")}</h3>
      {tasks.length === 0 ? (
        <p className="py-8 text-center text-sm text-[var(--text-muted)]">
          {t("models.noDownloads")}
        </p>
      ) : (
        <div className="space-y-3">
          {tasks.map((task) => {
            const remaining = Math.max(0, task.totalBytes - task.downloadedBytes);
            const showEta = task.status === "downloading" && task.speedBps > 0 && remaining > 0;
            return (
              <div
                key={task.taskId}
                className="space-y-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/50 p-3.5"
              >
                <div className="flex flex-wrap items-center justify-between gap-2">
                  <div className="min-w-0">
                    <div className="truncate text-sm font-semibold text-[var(--text-primary)]">
                      {task.filename}
                    </div>
                    <div className="text-xs tabular-nums text-[var(--text-muted)]">
                      {formatBytes(task.downloadedBytes)} / {formatBytes(task.totalBytes)}
                      {task.status === "downloading" && task.speedBps > 0
                        ? ` · ${formatSpeed(task.speedBps)}`
                        : ""}
                      {showEta ? ` · ETA ${formatEta(remaining, task.speedBps)}` : ""}
                    </div>
                  </div>
                  <div className="flex items-center gap-1.5">
                    <Badge
                      className={
                        task.status === "error"
                          ? "border-red-500/25 bg-red-500/12 text-red-700 dark:text-red-300"
                          : task.status === "completed"
                            ? "border-emerald-500/25 bg-emerald-500/12 text-[var(--accent-emerald)]"
                            : undefined
                      }
                    >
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
