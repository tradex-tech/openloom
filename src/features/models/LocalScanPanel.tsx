import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import {
  Download,
  FolderPlus,
  FolderSearch,
  HardDrive,
  Play,
  Trash2,
  Upload,
} from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { Modal } from "@/core/components/Modal";
import { ArchBadge, HelpIconTooltip, QuantBadge } from "@/core/components/QuantBadge";
import { formatGiB } from "@/core/components/format";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type {
  BackendKind,
  EngineRecord,
  ModelDirectory,
  ModelRecord,
  ScanSummary,
} from "@/core/types/ipc";
import { isTauriRuntime } from "@/features/studio/studioUtils";
import { EngineStatusToolbar } from "./EngineStatusToolbar";

interface EngineInstallProgressEvent {
  releaseId: string;
  downloadedBytes: number;
  totalBytes: number;
  phase: string;
}

interface LocalScanPanelProps {
  onSelectModelToLaunch: (modelId: string) => void;
}

export function LocalScanPanel({ onSelectModelToLaunch }: LocalScanPanelProps) {
  const { t } = useTranslation();
  const [engines, setEngines] = useState<EngineRecord[]>([]);
  const [recBackend, setRecBackend] = useState<BackendKind>("vulkan");
  const [dirs, setDirs] = useState<ModelDirectory[]>([]);
  const [models, setModels] = useState<ModelRecord[]>([]);
  const [scanning, setScanning] = useState(false);
  const [installingEngine, setInstallingEngine] = useState(false);
  const [installProgress, setInstallProgress] = useState<{ label: string; percent: number } | null>(
    null,
  );
  const [summary, setSummary] = useState<ScanSummary | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [deleteTarget, setDeleteTarget] = useState<ModelRecord | null>(null);
  const [deleting, setDeleting] = useState(false);

  const activeEngine = engines.find((e) => e.isActive) ?? engines[0] ?? null;

  const loadData = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const [d, m, engList, hw] = await Promise.all([
        tauriClient.listModelDirectories(),
        tauriClient.listModels(),
        tauriClient.listEngines(),
        tauriClient.getHardwareSnapshot(),
      ]);
      setDirs(d);
      setModels(m);
      setEngines(engList);
      setRecBackend(hw.recommendedBackend);
    } catch {
      // ignore outside Tauri
    }
  }, []);

  useEffect(() => {
    void loadData();
    if (!isTauriRuntime()) return undefined;
    let unlistenModels: (() => void) | undefined;
    let unlistenProgress: (() => void) | undefined;
    void tauriClient
      .listen("hub://models-updated", () => {
        void loadData();
      })
      .then((fn) => {
        unlistenModels = fn;
      });
    void tauriClient
      .listen<EngineInstallProgressEvent>("engine://install-progress", (evt) => {
        const pct =
          evt.totalBytes > 0 ? Math.min(99, (evt.downloadedBytes / evt.totalBytes) * 100) : 0;
        const label =
          evt.phase === "extracting"
            ? t("studio.job.phase.extracting")
            : evt.phase === "verifying"
              ? t("common.loading")
              : "llama.cpp";
        setInstallProgress({ label, percent: evt.phase === "extracting" ? 90 : pct });
      })
      .then((fn) => {
        unlistenProgress = fn;
      });
    return () => {
      unlistenModels?.();
      unlistenProgress?.();
    };
  }, [loadData, t]);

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

  const handleAddDirectory = async () => {
    try {
      const selected = await openDialog({ directory: true, multiple: false });
      if (typeof selected !== "string" || !selected.trim()) return;
      setError(null);
      await tauriClient.addModelDirectory(selected.trim());
      await loadData();
      await handleScanAll();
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

  const handleImportZip = async () => {
    const selected = await openDialog({
      multiple: false,
      filters: [{ name: "ZIP Archive", extensions: ["zip"] }],
    });
    if (typeof selected !== "string" || !selected) return;
    setError(null);
    try {
      await tauriClient.importEngineZip(selected, recBackend);
      await loadData();
    } catch (err) {
      setError(
        isAppErrorPayload(err)
          ? t(`errors.${err.code}`, { defaultValue: err.message })
          : t("errors.ERR_INTERNAL"),
      );
    }
  };

  const handleInstallEngine = async () => {
    setInstallingEngine(true);
    setInstallProgress({ label: "llama.cpp", percent: 0 });
    setError(null);
    try {
      const releases = await tauriClient.fetchAvailableEngineReleases("llama.cpp");
      const picked =
        releases.find((r) => r.backend === recBackend) ??
        releases.find((r) => r.backend === "vulkan") ??
        releases.find((r) => r.backend === "cpu") ??
        releases[0];
      if (!picked) {
        throw new Error(t("studio.models.engineNotInstalled"));
      }
      await tauriClient.installEngine(picked.releaseId, picked.backend);
      await loadData();
    } catch (err) {
      setError(
        isAppErrorPayload(err)
          ? t(`errors.${err.code}`, { defaultValue: err.message })
          : err instanceof Error
            ? err.message
            : t("errors.ERR_NETWORK"),
      );
    } finally {
      setInstallingEngine(false);
      setInstallProgress(null);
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
      <EngineStatusToolbar
        engineName="llama.cpp"
        installed={Boolean(activeEngine)}
        statusText={
          activeEngine
            ? `${activeEngine.version} (${activeEngine.backend})`
            : t("studio.models.engineNotInstalled")
        }
        description={t("models.engineDesc")}
        installProgress={installingEngine ? installProgress : null}
        actions={
          <>
            <Button
              variant="secondary"
              size="sm"
              disabled={scanning}
              onClick={() => void handleScanAll()}
            >
              <FolderSearch className="h-3.5 w-3.5" />
              <span>{scanning ? t("models.scanning") : t("studio.models.scanLocal")}</span>
            </Button>
            <Button variant="secondary" size="sm" onClick={() => void handleAddDirectory()}>
              <FolderPlus className="h-3.5 w-3.5" />
              <span>{t("models.addDir")}</span>
            </Button>
            <Button variant="secondary" size="sm" onClick={() => void handleImportZip()}>
              <Upload className="h-3.5 w-3.5" />
              <span>{t("studio.models.importZip")}</span>
            </Button>
            <Button
              variant="primary"
              size="sm"
              disabled={installingEngine}
              onClick={() => void handleInstallEngine()}
            >
              <Download className="h-3.5 w-3.5" />
              <span>
                {activeEngine
                  ? t("studio.models.updateEngine")
                  : t("studio.models.installEngine")}
              </span>
            </Button>
          </>
        }
      >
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
              <span className="font-medium uppercase tracking-wider">
                {t("models.mountedDirs")}
              </span>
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
      </EngineStatusToolbar>

      <Card className="overflow-hidden p-0!">
        <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-5 py-3.5">
          <h2 className="text-sm font-semibold text-[var(--text-primary)]">
            {t("models.installedTitle")}
          </h2>
          <Badge>{models.length}</Badge>
        </div>

        {models.length === 0 ? (
          <div className="flex flex-col items-center gap-2 px-5 py-12 text-center text-sm text-[var(--text-muted)]">
            <HardDrive className="h-8 w-8 opacity-40" />
            <p>{t("models.noLocalModels")}</p>
          </div>
        ) : (
          <div className="overflow-x-auto">
            <table className="w-full min-w-[820px] table-fixed border-collapse text-xs">
              <colgroup>
                <col />
                <col className="w-[104px]" />
                <col className="w-[100px]" />
                <col className="w-[136px]" />
                <col className="w-[104px]" />
                <col className="w-[196px]" />
              </colgroup>
              <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-muted)]/55 text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
                <tr>
                  <th className="px-5 py-2.5 text-left font-medium">{t("models.colModel")}</th>
                  <th className="whitespace-nowrap px-3.5 py-2.5 text-left font-medium">
                    {t("models.colSource")}
                  </th>
                  <th className="whitespace-nowrap px-3.5 py-2.5 text-left font-medium">
                    {t("models.colSize")}
                  </th>
                  <th className="whitespace-nowrap px-3.5 py-2.5 text-left font-medium">
                    <span className="inline-flex items-center gap-1">
                      {t("models.colQuant")}
                      <HelpIconTooltip
                        title={t("models.quantHelp.headerTitle")}
                        body={t("models.quantHelp.headerBody")}
                      />
                    </span>
                  </th>
                  <th className="whitespace-nowrap px-3.5 py-2.5 text-left font-medium">
                    {t("models.colArch")}
                  </th>
                  <th className="whitespace-nowrap px-5 py-2.5 text-right font-medium">
                    {t("models.colActions")}
                  </th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)]">
                {models.map((m) => (
                  <tr key={m.id} className="transition hover:bg-[var(--bg-muted)]/45">
                    <td className="px-5 py-3.5 text-left">
                      <div className="truncate text-[13px] font-semibold leading-snug text-[var(--text-primary)]">
                        {m.displayName}
                      </div>
                      <div
                        title={m.path}
                        className="mt-1.5 truncate font-mono text-[11px] leading-normal text-[var(--text-muted)]"
                      >
                        {m.path}
                      </div>
                    </td>

                    <td className="whitespace-nowrap px-3.5 py-3.5 text-left">
                      <Badge>{t(`models.source.${m.sourceType}`)}</Badge>
                    </td>

                    <td className="whitespace-nowrap px-3.5 py-3.5 text-left font-mono tabular-nums text-[var(--text-secondary)]">
                      {formatGiB(m.fileSizeBytes)}
                      {m.shardCount > 1 && (
                        <span className="ml-1 text-[10px] text-[var(--text-muted)]">
                          ×{m.shardCount}
                        </span>
                      )}
                    </td>

                    <td className="whitespace-nowrap px-3.5 py-3.5 text-left">
                      {m.quantLabel ? (
                        <QuantBadge label={m.quantLabel} tier={m.quantQualityTier} />
                      ) : (
                        <span className="text-[var(--text-muted)]">—</span>
                      )}
                    </td>

                    <td className="whitespace-nowrap px-3.5 py-3.5 text-left">
                      <ArchBadge isMoe={m.isMoe} />
                    </td>

                    <td className="whitespace-nowrap px-5 py-3.5 text-right">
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
