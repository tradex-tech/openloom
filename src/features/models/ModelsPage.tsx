import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { DownloadStatus, DownloadTask, RemoteModelResult } from "@/core/types/ipc";
import { DownloadQueue } from "./DownloadQueue";
import { HardwareBudgetBanner } from "./HardwareBudgetBanner";
import { LocalScanPanel } from "./LocalScanPanel";
import { PreFlightPreviewModal } from "./PreFlightPreviewModal";
import { RemoteSearch } from "./RemoteSearch";

interface DownloadProgressEvent {
  taskId: string;
  downloadedBytes: number;
  totalBytes: number;
  speedBps: number;
  status: DownloadStatus;
}

interface ModelsPageProps {
  onLaunchModel: (modelId: string) => void;
}

export function ModelsPage({ onLaunchModel }: ModelsPageProps) {
  const { t } = useTranslation();
  const [tab, setTab] = useState<"local" | "discover" | "downloads">("local");
  const [previewItem, setPreviewItem] = useState<RemoteModelResult | null>(null);
  const [downloads, setDownloads] = useState<DownloadTask[]>([]);

  const syncDownloads = useCallback(async () => {
    try {
      const list = await tauriClient.listDownloads();
      setDownloads(list);
    } catch {
      // ignore outside Tauri
    }
  }, []);

  useEffect(() => {
    void syncDownloads();

    let unlisten: (() => void) | undefined;
    void tauriClient
      .listen<DownloadProgressEvent>("hub://download-progress", (evt) => {
        setDownloads((prev) =>
          prev.map((d) =>
            d.taskId === evt.taskId
              ? {
                  ...d,
                  downloadedBytes: evt.downloadedBytes,
                  totalBytes: evt.totalBytes,
                  speedBps: evt.speedBps,
                  status: evt.status,
                }
              : d,
          ),
        );
        // Re-sync on terminal/error transitions so task.error and final metadata are up to date.
        if (evt.status === "error" || evt.status === "completed") {
          void syncDownloads();
        }
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      unlisten?.();
    };
  }, [syncDownloads]);

  const handleStartDownload = async (item: RemoteModelResult) => {
    try {
      const task = await tauriClient.startDownload(item.repoId, item.filename, item.mirror);
      setDownloads((prev) => [task, ...prev.filter((p) => p.taskId !== task.taskId)]);
      setTab("downloads");
    } catch {
      // handled cleanly by backend events
    }
  };

  return (
    <div className="mx-auto max-w-[1360px] space-y-4">
      <HardwareBudgetBanner />

      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] p-1">
          {(["local", "discover", "downloads"] as const).map((k) => {
            const labelKey =
              k === "local"
                ? "models.tabLocal"
                : k === "discover"
                  ? "models.tabDiscover"
                  : "models.tabDownloads";
            const count =
              k === "downloads" && downloads.length > 0 ? ` (${downloads.length})` : "";
            return (
              <button
                key={k}
                type="button"
                onClick={() => setTab(k)}
                className={`rounded-full px-4 py-1.5 text-xs font-medium whitespace-nowrap transition cursor-pointer ${
                  tab === k
                    ? "bg-[var(--cta)] text-[var(--on-cta)] shadow-xs"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                {t(labelKey)}
                {count}
              </button>
            );
          })}
        </div>
      </div>

      {tab === "local" && <LocalScanPanel onSelectModelToLaunch={onLaunchModel} />}
      {tab === "discover" && (
        <RemoteSearch
          onPreview={setPreviewItem}
          onDownload={(item) => void handleStartDownload(item)}
        />
      )}
      {tab === "downloads" && (
        <DownloadQueue
          tasks={downloads}
          onPause={(id) => void tauriClient.pauseDownload(id)}
          onResume={(id) => void tauriClient.resumeDownload(id)}
          onCancel={(id) => void tauriClient.cancelDownload(id)}
        />
      )}

      <PreFlightPreviewModal
        item={previewItem}
        onClose={() => setPreviewItem(null)}
        onConfirmDownload={(item) => void handleStartDownload(item)}
      />
    </div>
  );
}
