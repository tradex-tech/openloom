import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { FolderOpen, FolderPlus, HardDrive, Play, Radar, Trash2 } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { Modal } from "@/core/components/Modal";
import { formatGiB, quantBadgeClass } from "@/core/components/format";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type { ModelDirectory, ModelRecord, ScanSummary } from "@/core/types/ipc";

interface LocalScanPanelProps {
  onSelectModelToLaunch: (modelId: string) => void;
}

export function LocalScanPanel({ onSelectModelToLaunch }: LocalScanPanelProps) {
  const { t } = useTranslation();
  const [dirs, setDirs] = useState<ModelDirectory[]>([]);
  const [models, setModels] = useState<ModelRecord[]>([]);
  const [dirInput, setDirInput] = useState("");
  const [scanning, setScanning] = useState(false);
  const [summary, setSummary] = useState<ScanSummary | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<ModelRecord | null>(null);
  const [deleting, setDeleting] = useState(false);

  const loadData = useCallback(async () => {
    try {
      const [d, m] = await Promise.all([
        tauriClient.listModelDirectories(),
        tauriClient.listModels(),
      ]);
      setDirs(d);
      setModels(m);
    } catch {
      // ignore outside Tauri
    }
  }, []);

  useEffect(() => {
    void loadData();
    let unlisten: (() => void) | undefined;
    void tauriClient
      .listen("hub://models-updated", () => {
        void loadData();
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      unlisten?.();
    };
  }, [loadData]);

  const handleBrowseDir = async () => {
    try {
      const selected = await openDialog({ directory: true, multiple: false });
      if (typeof selected === "string" && selected.trim()) {
        setDirInput(selected);
      }
    } catch {
      // dialog cancelled or outside Tauri
    }
  };

  const handleAddDir = async () => {
    if (!dirInput.trim()) return;
    setError(null);
    try {
      await tauriClient.addModelDirectory(dirInput.trim());
      setDirInput("");
      await loadData();
    } catch (err) {
      setError(
        isAppErrorPayload(err)
          ? t(`errors.${err.code}`, { defaultValue: err.message })
          : t("errors.ERR_INTERNAL"),
      );
    }
  };

  const handleRemoveDir = async (id: string) => {
    setError(null);
    try {
      await tauriClient.removeModelDirectory(id);
      await loadData();
    } catch (err) {
      setError(
        isAppErrorPayload(err)
          ? t(`errors.${err.code}`, { defaultValue: err.message })
          : t("errors.ERR_INTERNAL"),
      );
    }
  };

  const handleScanAll = async () => {
    setScanning(true);
    setError(null);
    try {
      const res = await tauriClient.scanModels(true);
      setSummary(res);
      setModels(await tauriClient.listModels());
    } catch (err) {
      setError(
        isAppErrorPayload(err)
          ? t(`errors.${err.code}`, { defaultValue: err.message })
          : t("errors.ERR_INTERNAL"),
      );
    } finally {
      setScanning(false);
    }
  };

  const handleConfirmDelete = async () => {
    if (!deleteTarget) return;
    setDeleting(true);
    setError(null);
    try {
      await tauriClient.deleteModel(deleteTarget.id);
      setDeleteTarget(null);
      await loadData();
    } catch (err) {
      setError(
        isAppErrorPayload(err)
          ? t(`errors.${err.code}`, { defaultValue: err.message })
          : t("errors.ERR_INTERNAL"),
      );
    } finally {
      setDeleting(false);
    }
  };

  return (
    <div className="space-y-4">
      <Card className="space-y-3 p-4">
        <div className="flex flex-col gap-2 sm:flex-row">
          <input
            type="text"
            value={dirInput}
            onChange={(e) => setDirInput(e.target.value)}
            placeholder={t("models.addDirPlaceholder")}
            className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm outline-none focus:border-[var(--accent)]"
          />
          <Button onClick={() => void handleBrowseDir()}>
            <FolderOpen className="h-4 w-4" />
            {t("common.browse")}
          </Button>
          <Button onClick={() => void handleAddDir()}>
            <FolderPlus className="h-4 w-4" />
            {t("models.addDir")}
          </Button>
          <Button variant="primary" onClick={() => void handleScanAll()} disabled={scanning}>
            <Radar className={`h-4 w-4 ${scanning ? "animate-spin" : ""}`} />
            {scanning ? t("models.scanning") : t("models.scanAll")}
          </Button>
        </div>

        {error && (
          <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-2.5 text-xs text-red-700 dark:text-red-300">
            {error}
          </div>
        )}

        {summary && (
          <div className="rounded-xl border border-emerald-500/30 bg-emerald-500/10 p-2.5 text-xs text-emerald-800 dark:text-emerald-200">
            {t("models.scanSummary", {
              total: summary.models.length,
              custom: summary.customCount,
              ollama: summary.ollamaCount,
              lmstudio: summary.lmstudioCount,
              skipped: summary.skippedCount,
            })}
          </div>
        )}

        {dirs.length > 0 && (
          <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-3">
            <div className="flex items-center justify-between text-[11px] text-[var(--text-muted)]">
              <span className="font-medium uppercase tracking-wider">{t("models.mountedDirs")}</span>
              <span>{t("models.removeIndexNote")}</span>
            </div>
            {dirs.map((d) => (
              <div
                key={d.id}
                className="flex items-center justify-between gap-2 rounded-lg bg-[var(--bg-muted)] px-3 py-1.5 text-xs"
              >
                <span className="truncate font-mono">{d.path}</span>
                <Button variant="ghost" size="sm" onClick={() => void handleRemoveDir(d.id)}>
                  <Trash2 className="h-3.5 w-3.5 text-red-500" />
                  {t("common.remove")}
                </Button>
              </div>
            ))}
          </div>
        )}
      </Card>

      <Card className="p-4">
        {models.length === 0 ? (
          <div className="flex flex-col items-center gap-2 py-10 text-center text-sm text-[var(--text-muted)]">
            <HardDrive className="h-8 w-8 opacity-40" />
            <p>{t("models.noLocalModels")}</p>
          </div>
        ) : (
          <div className="overflow-x-auto rounded-xl border border-[var(--border-subtle)]">
            <table className="w-full border-collapse text-xs">
              <thead className="bg-[var(--bg-muted)]/70 text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
                <tr>
                  <th className="px-3.5 py-2 text-left font-medium">{t("models.colModel")}</th>
                  <th className="whitespace-nowrap px-3 py-2 text-left font-medium">
                    {t("models.colSource")}
                  </th>
                  <th className="whitespace-nowrap px-3 py-2 text-right font-medium">
                    {t("models.colSize")}
                  </th>
                  <th className="whitespace-nowrap px-3 py-2 text-left font-medium">
                    {t("models.colQuant")}
                  </th>
                  <th className="whitespace-nowrap px-3 py-2 text-left font-medium">
                    {t("models.colArch")}
                  </th>
                  <th className="whitespace-nowrap px-3.5 py-2 text-right font-medium">
                    {t("models.colActions")}
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)]">
                {models.map((m) => (
                  <tr key={m.id} className="transition hover:bg-[var(--bg-muted)]/45">
                    <td className="w-full min-w-[200px] max-w-0 px-3.5 py-2.5">
                      <div className="truncate text-xs font-semibold text-[var(--text-primary)]">
                        {m.displayName}
                      </div>
                      <div
                        title={m.path}
                        className="truncate font-mono text-[10px] text-[var(--text-muted)]"
                      >
                        {m.path}
                      </div>
                    </td>

                    <td className="whitespace-nowrap px-3 py-2.5">
                      <Badge>{t(`models.source.${m.sourceType}`)}</Badge>
                    </td>

                    <td className="whitespace-nowrap px-3 py-2.5 text-right font-mono tabular-nums text-[var(--text-secondary)]">
                      {formatGiB(m.fileSizeBytes)}
                      {m.shardCount > 1 && (
                        <span className="ml-1 text-[10px] text-[var(--text-muted)]">
                          ×{m.shardCount}
                        </span>
                      )}
                    </td>

                    <td className="whitespace-nowrap px-3 py-2.5">
                      {m.quantLabel ? (
                        <Badge className={quantBadgeClass(m.quantQualityTier)}>
                          {m.quantLabel}
                        </Badge>
                      ) : (
                        <span className="text-[var(--text-muted)]">—</span>
                      )}
                    </td>

                    <td className="whitespace-nowrap px-3 py-2.5">
                      <Badge>{m.isMoe ? t("models.moeTag") : t("models.denseTag")}</Badge>
                    </td>

                    <td className="whitespace-nowrap px-3.5 py-2.5 text-right">
                      <div className="inline-flex flex-nowrap items-center justify-end gap-1.5">
                        {m.sourceType === "downloaded" && (
                          <Button variant="ghost" size="sm" onClick={() => setDeleteTarget(m)}>
                            <Trash2 className="h-3.5 w-3.5 text-red-500" />
                            {t("common.delete")}
                          </Button>
                        )}
                        <Button
                          variant="primary"
                          size="sm"
                          onClick={() => onSelectModelToLaunch(m.id)}
                        >
                          <Play className="h-3.5 w-3.5" />
                          {t("models.launchInChat")}
                        </Button>
                      </div>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </Card>

      <Modal
        open={deleteTarget !== null}
        title={t("common.delete")}
        closeLabel={t("common.close")}
        onClose={() => setDeleteTarget(null)}
      >
        <div className="space-y-4 text-sm">
          <p className="text-[var(--text-secondary)]">
            {t("models.deleteModelConfirm", { name: deleteTarget?.displayName ?? "" })}
          </p>
          <div className="flex justify-end gap-2">
            <Button size="sm" onClick={() => setDeleteTarget(null)}>
              {t("common.cancel")}
            </Button>
            <Button
              size="sm"
              variant="danger"
              disabled={deleting}
              onClick={() => void handleConfirmDelete()}
            >
              {t("common.confirm")}
            </Button>
          </div>
        </div>
      </Modal>
    </div>
  );
}
