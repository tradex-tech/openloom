import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { Download, FolderInput, FolderOpen, Gauge, Package, RefreshCw } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { MemoryTierBar } from "@/core/components/MemoryTierBar";
import { Modal } from "@/core/components/Modal";
import { ProgressBar } from "@/core/components/ProgressBar";
import { MetricRangeBar } from "@/core/components/TelemetryWidgets";
import { formatBytes, formatDurationMs } from "@/core/components/format";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type {
  BackendKind,
  BenchmarkResult,
  EngineRecord,
  EngineReleaseInfo,
  HardwareSnapshot,
} from "@/core/types/ipc";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";
import { HardwareCard } from "./HardwareCard";

interface InstallProgressEvent {
  releaseId: string;
  downloadedBytes: number;
  totalBytes: number;
  phase: "downloading" | "verifying" | "extracting" | "done";
}

export function HardwareEnginesPage() {
  const { t } = useTranslation();
  const runtimeStatus = useRuntimeStore((s) => s.status);

  const [snapshot, setSnapshot] = useState<HardwareSnapshot | null>(null);
  const [liveVram, setLiveVram] = useState<{ usedBytes: number; budgetBytes: number } | null>(null);
  const [hwLoading, setHwLoading] = useState(true);
  const [hwError, setHwError] = useState<string | null>(null);

  const [installed, setInstalled] = useState<EngineRecord[]>([]);
  const [releases, setReleases] = useState<EngineReleaseInfo[]>([]);
  const [engineTab, setEngineTab] = useState<"installed" | "available">("installed");
  const [fetching, setFetching] = useState(false);
  const [engineError, setEngineError] = useState<string | null>(null);
  const [progress, setProgress] = useState<InstallProgressEvent | null>(null);

  const [zipModalOpen, setZipModalOpen] = useState(false);
  const [zipPath, setZipPath] = useState("");
  const [zipBackend, setZipBackend] = useState<BackendKind>("vulkan");

  const [benchRunning, setBenchRunning] = useState(false);
  const [benchResult, setBenchResult] = useState<BenchmarkResult | null>(null);
  const [benchError, setBenchError] = useState<string | null>(null);

  const translateErr = useCallback(
    (err: unknown): string => {
      if (isAppErrorPayload(err)) {
        const key = `errors.${err.code}`;
        const translated = t(key);
        return translated === key ? err.message : translated;
      }
      return t("errors.ERR_INTERNAL");
    },
    [t],
  );

  const loadAll = useCallback(async () => {
    setHwLoading(true);
    setHwError(null);
    try {
      const [snap, engines, mem] = await Promise.all([
        tauriClient.getHardwareSnapshot(),
        tauriClient.listEngines(),
        tauriClient.refreshMemory(),
      ]);
      setSnapshot(snap);
      setInstalled(engines);
      setZipBackend(snap.recommendedBackend);
      if (mem.gpuVramUsedBytes !== null && mem.gpuVramBudgetBytes !== null) {
        setLiveVram({
          usedBytes: mem.gpuVramUsedBytes,
          budgetBytes: mem.gpuVramBudgetBytes,
        });
      }
    } catch (err) {
      setHwError(translateErr(err));
    } finally {
      setHwLoading(false);
    }
  }, [translateErr]);

  useEffect(() => {
    void loadAll();
    let unlisten: (() => void) | undefined;
    void tauriClient
      .listen<InstallProgressEvent>("engine://install-progress", (payload) => {
        setProgress(payload.phase === "done" ? null : payload);
      })
      .then((fn) => {
        unlisten = fn;
      });
    return () => {
      unlisten?.();
    };
  }, [loadAll]);

  const handleRefreshMemory = async () => {
    try {
      const reading = await tauriClient.refreshMemory();
      setSnapshot((prev) =>
        prev
          ? {
              ...prev,
              totalRamBytes: reading.totalRamBytes,
              freeRamBytes: reading.freeRamBytes,
              capturedAtMs: reading.capturedAtMs,
            }
          : prev,
      );
      if (reading.gpuVramUsedBytes !== null && reading.gpuVramBudgetBytes !== null) {
        setLiveVram({
          usedBytes: reading.gpuVramUsedBytes,
          budgetBytes: reading.gpuVramBudgetBytes,
        });
      }
    } catch (err) {
      setHwError(translateErr(err));
    }
  };

  const handleFetchReleases = async () => {
    setFetching(true);
    setEngineError(null);
    try {
      const list = await tauriClient.fetchAvailableEngineReleases("llama.cpp");
      const trimmed = list.slice(0, 12);
      setReleases(trimmed);
      if (trimmed.length > 0) setEngineTab("available");
    } catch (err) {
      setEngineError(translateErr(err));
    } finally {
      setFetching(false);
    }
  };

  const handleInstall = async (rel: EngineReleaseInfo) => {
    setEngineError(null);
    try {
      await tauriClient.installEngine(rel.releaseId, rel.backend);
      setInstalled(await tauriClient.listEngines());
      setEngineTab("installed");
    } catch (err) {
      setEngineError(translateErr(err));
    } finally {
      setProgress(null);
    }
  };

  const handleSetActive = async (id: string) => {
    setEngineError(null);
    try {
      await tauriClient.setActiveEngine(id);
      setInstalled(await tauriClient.listEngines());
    } catch (err) {
      setEngineError(translateErr(err));
    }
  };

  const handleBrowseZip = async () => {
    try {
      const selected = await openDialog({
        multiple: false,
        filters: [{ name: "Zip Archive", extensions: ["zip"] }],
      });
      if (typeof selected === "string" && selected.trim()) {
        setZipPath(selected);
      }
    } catch {
      // cancelled or outside Tauri
    }
  };

  const handleImportZip = async () => {
    if (!zipPath.trim()) {
      setEngineError(t("errors.ERR_INVALID_ARGUMENT"));
      return;
    }
    setEngineError(null);
    try {
      await tauriClient.importEngineZip(zipPath.trim(), zipBackend);
      setZipPath("");
      setZipModalOpen(false);
      setInstalled(await tauriClient.listEngines());
      setEngineTab("installed");
    } catch (err) {
      setEngineError(translateErr(err));
    }
  };

  const handleRunBenchmark = async () => {
    setBenchRunning(true);
    setBenchError(null);
    try {
      const res = await tauriClient.runQuickBenchmark();
      setBenchResult(res);
    } catch (err) {
      setBenchError(translateErr(err));
    } finally {
      setBenchRunning(false);
    }
  };

  const activeEngine = installed.find((e) => e.isActive) ?? installed[0] ?? null;
  const showRunningPlan = runtimeStatus.state === "running" && runtimeStatus.plan !== null;

  return (
    <div className="mx-auto max-w-[1120px] space-y-5">
      {/* Row 1: Hardware Overview (Header + 2 Symmetrical Hero Cards) */}
      <HardwareCard
        snapshot={snapshot}
        loading={hwLoading}
        error={hwError}
        liveVram={liveVram}
        onRefreshMemory={() => void handleRefreshMemory()}
      />

      {/* Row 2: Active Model Memory Tiering (shown only while a model is running) */}
      {showRunningPlan && runtimeStatus.plan && (
        <Card className="p-4">
          <MemoryTierBar plan={runtimeStatus.plan} />
        </Card>
      )}

      {/* Row 3: Full-Width Inference Engine Manager (llama.cpp) */}
      <Card className="space-y-4 p-5">
        <div className="flex flex-wrap items-start justify-between gap-3">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <Package className="h-4 w-4 shrink-0 text-[var(--accent)]" />
              <h2 className="text-sm font-semibold text-[var(--text-primary)]">
                {t("engines.title")}
              </h2>
              {activeEngine && (
                <Badge className="border-emerald-500/25 bg-emerald-500/12 text-[var(--accent-emerald)]">
                  {activeEngine.version} · {activeEngine.backend.toUpperCase()}
                </Badge>
              )}
            </div>
            <p className="mt-1 text-xs text-[var(--text-muted)]">{t("engines.subtitle")}</p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Button size="sm" onClick={() => setZipModalOpen(true)}>
              <FolderInput className="h-3.5 w-3.5" />
              {t("engines.offlineImport")}
            </Button>
            <Button
              variant="primary"
              size="sm"
              onClick={() => void handleFetchReleases()}
              disabled={fetching}
            >
              <RefreshCw className={`h-3.5 w-3.5 ${fetching ? "animate-spin" : ""}`} />
              {fetching ? t("engines.fetching") : t("engines.fetchReleases")}
            </Button>
          </div>
        </div>

        {engineError && (
          <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-2.5 text-xs text-red-700 dark:text-red-300">
            {engineError}
          </div>
        )}

        {progress && (
          <div className="space-y-1.5 rounded-xl border border-[var(--accent)]/30 bg-[var(--accent-soft)] p-3">
            <div className="flex items-center justify-between text-xs font-medium tabular-nums">
              <span>
                {progress.releaseId} · {t(`engines.phase.${progress.phase}`)}
              </span>
              <span className="whitespace-nowrap">
                {formatBytes(progress.downloadedBytes)} / {formatBytes(progress.totalBytes)}
              </span>
            </div>
            <ProgressBar value={progress.downloadedBytes} max={progress.totalBytes || 1} />
          </div>
        )}

        {releases.length > 0 && (
          <div className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] p-1">
            <button
              type="button"
              onClick={() => setEngineTab("installed")}
              className={`rounded-full px-3.5 py-1 text-xs font-medium whitespace-nowrap transition cursor-pointer ${
                engineTab === "installed"
                  ? "bg-[var(--cta)] text-[var(--on-cta)] shadow-xs"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              {t("engines.installed")} ({installed.length})
            </button>
            <button
              type="button"
              onClick={() => setEngineTab("available")}
              className={`rounded-full px-3.5 py-1 text-xs font-medium whitespace-nowrap transition cursor-pointer ${
                engineTab === "available"
                  ? "bg-[var(--cta)] text-[var(--on-cta)] shadow-xs"
                  : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
              }`}
            >
              {t("engines.tabAvailable")} ({releases.length})
            </button>
          </div>
        )}

        {engineTab === "installed" || releases.length === 0 ? (
          <div className="overflow-x-auto rounded-xl border border-[var(--border-subtle)]">
            <table className="w-full border-collapse text-xs">
              <thead className="bg-[var(--bg-muted)]/70 text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
                <tr>
                  <th className="px-4 py-2.5 text-left font-medium">{t("engines.colVersion")}</th>
                  <th className="px-4 py-2.5 text-left font-medium">{t("engines.colBackend")}</th>
                  <th className="px-4 py-2.5 text-left font-medium">{t("engines.colPath")}</th>
                  <th className="px-4 py-2.5 text-right font-medium">{t("engines.colStatus")}</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)]">
                {installed.length === 0 ? (
                  <tr>
                    <td colSpan={4} className="px-4 py-8 text-center text-[var(--text-muted)]">
                      {t("engines.noInstalled")}
                    </td>
                  </tr>
                ) : (
                  installed.map((rec) => (
                    <tr key={rec.id} className="transition hover:bg-[var(--bg-muted)]/40">
                      <td className="whitespace-nowrap px-4 py-3 font-semibold text-[var(--text-primary)]">
                        {rec.version}
                      </td>
                      <td className="px-4 py-3">
                        <Badge className="font-mono uppercase">{rec.backend}</Badge>
                      </td>
                      <td className="max-w-[380px] truncate px-4 py-3 font-mono text-[11px] text-[var(--text-muted)]">
                        {rec.binaryPath}
                      </td>
                      <td className="whitespace-nowrap px-4 py-3 text-right">
                        {rec.isActive ? (
                          <Badge className="border-emerald-500/25 bg-emerald-500/12 text-[var(--accent-emerald)]">
                            {t("engines.activeBadge")}
                          </Badge>
                        ) : (
                          <Button size="sm" onClick={() => void handleSetActive(rec.id)}>
                            {t("engines.useVersion")}
                          </Button>
                        )}
                      </td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>
        ) : (
          <div className="max-h-72 overflow-auto rounded-xl border border-[var(--border-subtle)]">
            <table className="w-full border-collapse text-xs">
              <thead className="sticky top-0 bg-[var(--bg-muted)] text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
                <tr>
                  <th className="px-4 py-2.5 text-left font-medium">{t("engines.colVersion")}</th>
                  <th className="px-4 py-2.5 text-left font-medium">{t("engines.colBackend")}</th>
                  <th className="px-4 py-2.5 text-right font-medium">{t("engines.colSize")}</th>
                  <th className="px-4 py-2.5 text-right font-medium">{t("engines.colStatus")}</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-[var(--border-subtle)]">
                {releases.map((rel) => {
                  const isInstalled = installed.some((i) => i.id === rel.releaseId);
                  const isBusy = progress?.releaseId === rel.releaseId;
                  return (
                    <tr key={rel.releaseId} className="transition hover:bg-[var(--bg-muted)]/40">
                      <td className="whitespace-nowrap px-4 py-2.5 font-semibold text-[var(--text-primary)]">
                        {rel.version}
                      </td>
                      <td className="px-4 py-2.5">
                        <Badge className="font-mono uppercase">{rel.backend}</Badge>
                      </td>
                      <td className="whitespace-nowrap px-4 py-2.5 text-right font-mono tabular-nums text-[var(--text-muted)]">
                        {formatBytes(rel.sizeBytes)}
                      </td>
                      <td className="whitespace-nowrap px-4 py-2.5 text-right">
                        <Button
                          size="sm"
                          variant={isInstalled ? "secondary" : "primary"}
                          disabled={isBusy || progress !== null}
                          onClick={() => void handleInstall(rel)}
                        >
                          <Download className="h-3.5 w-3.5" />
                          {isBusy
                            ? t("engines.installing", {
                                phase: t(`engines.phase.${progress.phase}`),
                              })
                            : isInstalled
                              ? t("common.refresh")
                              : t("engines.install")}
                        </Button>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </Card>

      {/* Row 4: Full-Width Compact Quick Local Benchmark */}
      <Card className="space-y-4 p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2">
              <Gauge className="h-4 w-4 shrink-0 text-[var(--accent)]" />
              <h2 className="text-sm font-semibold text-[var(--text-primary)]">
                {t("hardware.benchmarkTitle")}
              </h2>
              {runtimeStatus.state !== "running" && (
                <span className="text-xs text-[var(--text-muted)]">
                  · {t("hardware.benchmarkNeedModel")}
                </span>
              )}
            </div>
            <p className="mt-1 text-xs text-[var(--text-muted)]">{t("hardware.benchmarkDesc")}</p>
          </div>
          <Button
            variant="primary"
            size="sm"
            disabled={benchRunning || runtimeStatus.state !== "running"}
            onClick={() => void handleRunBenchmark()}
          >
            <Gauge className={`h-3.5 w-3.5 ${benchRunning ? "animate-pulse" : ""}`} />
            {benchRunning ? t("hardware.benchmarkRunning") : t("hardware.benchmarkRun")}
          </Button>
        </div>

        {benchError && (
          <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-2.5 text-xs text-red-700 dark:text-red-300">
            {benchError}
          </div>
        )}

        {benchResult && (
          <div className="grid items-center gap-5 border-t border-[var(--border-subtle)] pt-4 md:grid-cols-5">
            <div className="space-y-3 md:col-span-3">
              <MetricRangeBar
                label={t("hardware.benchmarkPrefill")}
                valueLabel={`${benchResult.promptTokensPerSec.toFixed(1)} tok/s`}
                value={benchResult.promptTokensPerSec}
                max={Math.max(benchResult.promptTokensPerSec, 800)}
                color="var(--accent-sky)"
              />
              <MetricRangeBar
                label={t("hardware.benchmarkDecode")}
                valueLabel={`${benchResult.decodeTokensPerSec.toFixed(1)} tok/s`}
                value={benchResult.decodeTokensPerSec}
                max={Math.max(benchResult.decodeTokensPerSec, 120)}
                color="var(--accent-emerald)"
              />
            </div>
            <div className="grid grid-cols-3 gap-2.5 text-center md:col-span-2">
              <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 p-3">
                <div className="text-[11px] text-[var(--text-muted)]">
                  {t("hardware.benchmarkTtft")}
                </div>
                <div className="mt-1 font-mono text-sm font-semibold tabular-nums">
                  {formatDurationMs(benchResult.ttftMs)}
                </div>
              </div>
              <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 p-3">
                <div className="text-[11px] text-[var(--text-muted)]">
                  {t("hardware.benchmarkVram")}
                </div>
                <div className="mt-1 font-mono text-sm font-semibold tabular-nums">
                  {benchResult.peakVramMb !== null
                    ? `${(benchResult.peakVramMb / 1024).toFixed(1)} GiB`
                    : "—"}
                </div>
              </div>
              <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 p-3">
                <div className="text-[11px] text-[var(--text-muted)]">
                  {t("hardware.benchmarkRam")}
                </div>
                <div className="mt-1 font-mono text-sm font-semibold tabular-nums">
                  {benchResult.peakRamMb !== null
                    ? `${(benchResult.peakRamMb / 1024).toFixed(1)} GiB`
                    : "—"}
                </div>
              </div>
            </div>
          </div>
        )}
      </Card>

      {/* Offline .zip Import Modal */}
      <Modal
        open={zipModalOpen}
        onClose={() => setZipModalOpen(false)}
        closeLabel={t("common.close")}
        title={t("engines.offlineTitle")}
      >
        <div className="space-y-4 text-xs">
          <div className="flex flex-col gap-2 sm:flex-row">
            <input
              type="text"
              value={zipPath}
              onChange={(e) => setZipPath(e.target.value)}
              placeholder={t("engines.offlinePlaceholder")}
              className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm outline-none focus:border-[var(--accent)]"
            />
            <Button onClick={() => void handleBrowseZip()}>
              <FolderOpen className="h-4 w-4" />
              {t("common.browse")}
            </Button>
          </div>
          <div className="flex items-center justify-between gap-3">
            <select
              value={zipBackend}
              onChange={(e) => setZipBackend(e.target.value as BackendKind)}
              className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm outline-none"
            >
              <option value="vulkan">Vulkan</option>
              <option value="cuda">CUDA</option>
              <option value="cpu">CPU</option>
            </select>
            <div className="flex gap-2">
              <Button size="sm" onClick={() => setZipModalOpen(false)}>
                {t("common.cancel")}
              </Button>
              <Button variant="primary" size="sm" onClick={() => void handleImportZip()}>
                {t("engines.offlineImport")}
              </Button>
            </div>
          </div>
        </div>
      </Modal>
    </div>
  );
}
