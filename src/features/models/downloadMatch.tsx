import { useTranslation } from "react-i18next";
import { Loader2, Pause } from "lucide-react";
import { Button } from "@/core/components/Button";
import type { DownloadStatus, DownloadTask, StudioDownloadTask } from "@/core/types/ipc";
import { basenameOf } from "./groupResults";

export interface ActiveDownloadState {
  status: DownloadStatus;
  downloadedBytes: number;
  totalBytes: number;
}

export function findActiveLlmTask(
  tasks: DownloadTask[],
  repoId: string,
  filename: string,
): DownloadTask | undefined {
  const targetRepo = repoId.toLowerCase();
  const targetFile = basenameOf(filename).toLowerCase();
  return tasks.find(
    (t) =>
      (t.status === "downloading" || t.status === "paused") &&
      t.repoId.toLowerCase() === targetRepo &&
      basenameOf(t.filename).toLowerCase() === targetFile,
  );
}

export function findActiveStudioTask(
  tasks: StudioDownloadTask[],
  catalogId?: string | null,
  repoId?: string | null,
  filename?: string | null,
): StudioDownloadTask | undefined {
  const catLower = catalogId?.toLowerCase() ?? null;
  const repoLower = repoId?.toLowerCase() ?? null;
  const fileLower = filename ? basenameOf(filename).toLowerCase() : null;
  return tasks.find((t) => {
    if (t.status !== "downloading" && t.status !== "paused") return false;
    if (catLower && t.repoId.toLowerCase() === catLower) return true;
    if (repoLower && fileLower) {
      return (
        t.repoId.toLowerCase() === repoLower &&
        basenameOf(t.displayName).toLowerCase() === fileLower
      );
    }
    return false;
  });
}

export function formatDownloadPercent(downloaded: number, total: number): number | null {
  if (total <= 0) return null;
  return Math.min(99, Math.max(0, Math.round((downloaded / total) * 100)));
}

/**
 * Unified button shown in Discover tables, Search results, and PreFlight modal
 * when a model is already downloading or paused in the Download Queue.
 */
export function ActiveDownloadButton({
  state,
  showQueueHint = false,
  onClick,
}: {
  state: ActiveDownloadState;
  showQueueHint?: boolean;
  onClick: () => void;
}) {
  const { t } = useTranslation();
  const pct = formatDownloadPercent(state.downloadedBytes, state.totalBytes);
  const label =
    state.status === "paused"
      ? t("models.status.paused")
      : pct !== null
        ? t("models.downloadingPct", { pct })
        : t("models.status.downloading");

  return (
    <Button size="sm" variant="secondary" onClick={onClick} title={t("models.viewInQueue")}>
      {state.status === "paused" ? (
        <Pause className="h-3.5 w-3.5" />
      ) : (
        <Loader2 className="h-3.5 w-3.5 animate-spin" />
      )}
      <span className="tabular-nums">
        {showQueueHint ? `${label} · ${t("models.viewInQueue")}` : label}
      </span>
    </Button>
  );
}
