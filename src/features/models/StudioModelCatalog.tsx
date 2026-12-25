import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";
import {
  ChevronDown,
  ChevronUp,
  Cpu,
  Download,
  FolderSearch,
  Search,
  Star,
  Trash2,
  Upload,
  X,
} from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { InfoTooltip } from "@/core/components/InfoTooltip";
import { ProgressBar } from "@/core/components/ProgressBar";
import { HelpIconTooltip, QuantBadge } from "@/core/components/QuantBadge";
import { ratingBadgeClass } from "@/core/components/format";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type {
  BackendKind,
  ExperienceRating,
  MirrorId,
  StudioCatalogItem,
  StudioEngineStatus,
  StudioJobProgressEvent,
  StudioModelRecord,
  StudioRemoteModelResult,
} from "@/core/types/ipc";
import { useAppStore } from "@/features/settings/useAppStore";
import { formatBytesCompact, isTauriRuntime } from "@/features/studio/studioUtils";
import { ImageRankingsBoard } from "./ModelRankingsBoard";
import { basenameOf, formatDownloads } from "./groupResults";

interface StudioModelCatalogProps {
  mode: "local" | "discover";
  onDownloadStarted?: () => void;
}

function ratingDotClass(rating: ExperienceRating): string {
  switch (rating) {
    case "fast":
      return "bg-emerald-500";
    case "smooth":
      return "bg-sky-500";
    case "usable_slow":
      return "bg-amber-500";
    case "not_recommended":
    default:
      return "bg-red-500";
  }
}

export function StudioModelCatalog({ mode, onDownloadStarted }: StudioModelCatalogProps) {
  const { t } = useTranslation();
  const defaultMirror = useAppStore((s) => s.defaultMirror);
  const [engine, setEngine] = useState<StudioEngineStatus | null>(null);
  const [installed, setInstalled] = useState<StudioModelRecord[]>([]);
  const [catalog, setCatalog] = useState<StudioCatalogItem[]>([]);
  const [mirror, setMirror] = useState<MirrorId>(defaultMirror);
  const [recBackend, setRecBackend] = useState<BackendKind>("vulkan");
  const [busyJob, setBusyJob] = useState<StudioJobProgressEvent | null>(null);
  const [installingEngine, setInstallingEngine] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  // Remote search state
  const [query, setQuery] = useState("");
  const [lastQuery, setLastQuery] = useState("");
  const [onlyFitting, setOnlyFitting] = useState(false);
  const [searching, setSearching] = useState(false);
  const [hasSearched, setHasSearched] = useState(false);
  const [remoteResults, setRemoteResults] = useState<StudioRemoteModelResult[]>([]);
  const [expandedRepos, setExpandedRepos] = useState<Record<string, boolean>>({});

  const reload = useCallback(async () => {
    if (!isTauriRuntime()) return;
    try {
      const [eng, list, cat, hw] = await Promise.all([
        tauriClient.studioGetEngineStatus(),
        tauriClient.studioListModels(),
        tauriClient.studioGetCatalog(),
        tauriClient.getHardwareSnapshot(),
      ]);
      setEngine(eng);
      setInstalled(list);
      setCatalog(cat);
      setRecBackend(hw.recommendedBackend);
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    }
  }, []);

  useEffect(() => {
    void reload();
    if (!isTauriRuntime()) return undefined;
    let disposed = false;
    const unsubs: Array<() => void> = [];
    void Promise.all([
      tauriClient.onStudioJobProgress((p) => {
        if (!disposed) setBusyJob(p);
      }),
      tauriClient.onStudioJobDone(() => {
        if (!disposed) {
          setBusyJob(null);
          void reload();
        }
      }),
      tauriClient.onStudioJobError((e) => {
        if (!disposed) {
          setBusyJob(null);
          setErrorMsg(e.error.message);
        }
      }),
      tauriClient.onStudioAssetsUpdated(() => {
        if (!disposed) void reload();
      }),
    ]).then((fns) => {
      for (const fn of fns) {
        if (disposed) fn();
        else unsubs.push(fn);
      }
    });
    return () => {
      disposed = true;
      for (const fn of unsubs) fn();
    };
  }, [reload]);

  const groupedRemote = useMemo(() => {
    const map = new Map<
      string,
      {
        repoId: string;
        author: string;
        repoName: string;
        downloads: number;
        items: StudioRemoteModelResult[];
        bestItem: StudioRemoteModelResult;
      }
    >();
    for (const item of remoteResults) {
      let g = map.get(item.repoId);
      if (!g) {
        const parts = item.repoId.split("/");
        g = {
          repoId: item.repoId,
          author: parts.length > 1 ? parts[0] : "",
          repoName: parts.length > 1 ? parts.slice(1).join("/") : item.repoId,
          downloads: Number(item.downloads),
          items: [],
          bestItem: item,
        };
        map.set(item.repoId, g);
      }
      g.items.push(item);
      if (item.isBestForHardware) {
        g.bestItem = item;
      }
    }
    return Array.from(map.values()).sort((a, b) => b.downloads - a.downloads);
  }, [remoteResults]);

  const runSearch = async (opts?: {
    query?: string;
    mirror?: MirrorId;
    onlyFitting?: boolean;
  }) => {
    const q = (opts?.query ?? query).trim();
    if (!q) return;
    const nextMirror = opts?.mirror ?? mirror;
    const nextFit = opts?.onlyFitting ?? onlyFitting;
    if (opts?.query !== undefined) setQuery(opts.query);
    setLastQuery(q);
    setSearching(true);
    setHasSearched(true);
    setExpandedRepos({});
    setErrorMsg(null);
    try {
      const list = await tauriClient.studioSearchRemoteModels({
        query: q,
        mirror: nextMirror,
        limit: 12,
        onlyFitting: nextFit,
      });
      setRemoteResults(list);
    } catch (err) {
      setErrorMsg(
        isAppErrorPayload(err)
          ? t(`errors.${err.code}`, { defaultValue: err.message })
          : t("errors.ERR_NETWORK"),
      );
      setRemoteResults([]);
    } finally {
      setSearching(false);
    }
  };

  const handleInstallEngine = async () => {
    setInstallingEngine(true);
    setErrorMsg(null);
    try {
      const st = await tauriClient.studioInstallSdcppEngine(recBackend);
      setEngine(st);
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    } finally {
      setInstallingEngine(false);
      setBusyJob(null);
    }
  };

  const handleImportZip = async () => {
    const selected = await open({
      multiple: false,
      filters: [{ name: "ZIP Archive", extensions: ["zip"] }],
    });
    if (typeof selected !== "string" || !selected) return;
    setErrorMsg(null);
    try {
      const st = await tauriClient.studioImportSdcppZip(selected, recBackend);
      setEngine(st);
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    }
  };

  const handleScanLocal = async () => {
    const selected = await open({ directory: true });
    if (typeof selected !== "string" || !selected) return;
    setErrorMsg(null);
    try {
      await tauriClient.studioScanLocalModels(selected);
      await reload();
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    }
  };

  const handleDownloadCatalog = async (item: StudioCatalogItem) => {
    setErrorMsg(null);
    try {
      await tauriClient.studioDownloadCatalogModel(item.id, mirror);
      onDownloadStarted?.();
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    }
  };

  const handleDownloadRemote = async (item: StudioRemoteModelResult) => {
    setErrorMsg(null);
    try {
      await tauriClient.studioDownloadRemoteModel({
        repoId: item.repoId,
        filename: item.filename,
        mirror: item.mirror,
      });
      onDownloadStarted?.();
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    }
  };

  const handleDelete = async (id: string) => {
    setErrorMsg(null);
    try {
      await tauriClient.studioDeleteModel(id);
      await reload();
    } catch (err) {
      setErrorMsg(isAppErrorPayload(err) ? err.message : String(err));
    }
  };

  const renderAutoPairBadge = (item: StudioRemoteModelResult) => {
    if (item.autoPairMode === "self_contained") {
      return (
        <InfoTooltip
          title={t("studio.models.autoPairHelp.selfContainedTitle")}
          body={t("studio.models.autoPairHelp.selfContainedBody")}
        >
          <Badge className="cursor-help border-dashed border-emerald-500/25 bg-emerald-500/10 text-[var(--accent-emerald)]">
            {t("studio.models.autoPairSelfContained")}
          </Badge>
        </InfoTooltip>
      );
    }
    if (item.autoPairMode === "auto_paired") {
      const missing = Number(item.missingCompanionBytes);
      if (missing === 0) {
        return (
          <InfoTooltip
            title={t("studio.models.autoPairHelp.readyTitle")}
            body={t("studio.models.autoPairHelp.readyBody")}
          >
            <Badge className="cursor-help border-dashed border-emerald-500/25 bg-emerald-500/10 text-[var(--accent-emerald)]">
              {t("studio.models.autoPairReady")}
            </Badge>
          </InfoTooltip>
        );
      }
      return (
        <InfoTooltip
          title={t("studio.models.autoPairHelp.missingTitle")}
          body={t("studio.models.autoPairHelp.missingBody")}
        >
          <Badge className="cursor-help border-dashed border-sky-500/25 bg-sky-500/10 text-[var(--accent-sky)]">
            {t("studio.models.autoPairMissing", { size: formatBytesCompact(missing) })}
          </Badge>
        </InfoTooltip>
      );
    }
    return (
      <InfoTooltip
        title={t("studio.models.autoPairHelp.manualTitle")}
        body={t("studio.models.autoPairHelp.manualBody")}
      >
        <Badge className="cursor-help border-dashed border-amber-500/25 bg-amber-500/10 text-[var(--accent-amber)]">
          {t("studio.models.autoPairManual")}
        </Badge>
      </InfoTooltip>
    );
  };

  return (
    <div className="space-y-4">
      {errorMsg && (
        <div className="flex items-center justify-between gap-2 rounded-xl border border-red-500/30 bg-red-500/10 px-3 py-2 text-xs text-red-600 dark:text-red-400">
          <span className="truncate">{errorMsg}</span>
          <button type="button" onClick={() => setErrorMsg(null)} className="cursor-pointer">
            <X className="h-3.5 w-3.5" />
          </button>
        </div>
      )}

      {installingEngine && busyJob && (
        <Card className="space-y-1.5 p-4">
          <div className="flex items-center justify-between text-xs">
            <span className="font-medium text-[var(--text-primary)]">
              {t(`studio.job.phase.${busyJob.phase}`, { defaultValue: busyJob.phase })}
            </span>
            <span className="tabular-nums text-[var(--text-muted)]">
              {Math.round(busyJob.percent)}%
            </span>
          </div>
          <ProgressBar value={busyJob.percent} max={100} />
        </Card>
      )}

      {mode === "local" ? (
        <div className="space-y-4">
          {/* Compact Engine & Local Folder Toolbar */}
          <Card className="flex flex-wrap items-center justify-between gap-3 p-4">
            <div className="flex items-center gap-3">
              <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]">
                <Cpu className="h-4 w-4 text-[var(--text-primary)]" />
              </div>
              <div>
                <div className="flex flex-wrap items-center gap-2 text-sm font-semibold text-[var(--text-primary)]">
                  <span>stable-diffusion.cpp</span>
                  <span
                    className={`h-2 w-2 rounded-full ${
                      engine?.installed ? "bg-emerald-500" : "bg-slate-400"
                    }`}
                  />
                  <span className="text-xs font-normal text-[var(--text-muted)]">
                    {engine?.installed
                      ? `${engine.version ?? "installed"} (${engine.backend ?? recBackend})`
                      : t("studio.models.engineNotInstalled")}
                  </span>
                </div>
                <p className="mt-0.5 text-xs text-[var(--text-secondary)]">
                  {t("studio.models.engineDesc")}
                </p>
              </div>
            </div>

            <div className="flex flex-wrap items-center gap-2">
              <Button variant="secondary" size="sm" onClick={() => void handleScanLocal()}>
                <FolderSearch className="h-3.5 w-3.5" />
                <span>{t("studio.models.scanLocal")}</span>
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
                  {engine?.installed
                    ? t("studio.models.updateEngine")
                    : t("studio.models.installEngine")}
                </span>
              </Button>
            </div>
          </Card>

          {/* Installed Image & Edit Models — Single Flush Card */}
          <Card className="overflow-hidden p-0!">
            <div className="flex items-center justify-between border-b border-[var(--border-subtle)] px-5 py-3.5">
              <h2 className="text-sm font-semibold text-[var(--text-primary)]">
                {t("studio.models.installedTitle")}
              </h2>
              <Badge>{installed.length}</Badge>
            </div>

            {installed.length === 0 ? (
              <p className="px-5 py-12 text-center text-xs text-[var(--text-muted)]">
                {t("studio.models.installedEmpty")}
              </p>
            ) : (
              <div className="divide-y divide-[var(--border-subtle)]">
                {installed.map((m) => (
                  <div
                    key={m.id}
                    className="flex flex-wrap items-center justify-between gap-3 px-5 py-3.5 text-xs transition hover:bg-[var(--bg-muted)]/45"
                  >
                    <div className="min-w-0 flex-1">
                      <div className="flex flex-wrap items-center gap-2">
                        <span className="h-2 w-2 shrink-0 rounded-full bg-emerald-500" />
                        <span className="truncate text-[13px] font-semibold leading-snug text-[var(--text-primary)]">
                          {m.displayName}
                        </span>
                        <Badge>{m.role}</Badge>
                        {m.quantLabel && <QuantBadge label={m.quantLabel} />}
                        <span className="tabular-nums text-[var(--text-muted)]">
                          {formatBytesCompact(Number(m.totalSizeBytes))}
                        </span>
                      </div>
                      <div
                        title={m.primaryPath}
                        className="mt-1.5 truncate pl-4 font-mono text-[11px] leading-normal text-[var(--text-muted)]"
                      >
                        {m.primaryPath}
                      </div>
                    </div>
                    <Button variant="ghost" size="sm" onClick={() => void handleDelete(m.id)}>
                      <Trash2 className="h-3.5 w-3.5 text-red-500" />
                      <span>{t("common.remove")}</span>
                    </Button>
                  </div>
                ))}
              </div>
            )}
          </Card>
        </div>
      ) : (
        <div className="space-y-4">
          {/* Online Search Bar */}
          <Card className="space-y-3 p-4">
            <div className="flex flex-col gap-2 sm:flex-row">
              <select
                value={mirror}
                onChange={(e) => {
                  const next = e.target.value as MirrorId;
                  setMirror(next);
                  if (lastQuery) void runSearch({ query: lastQuery, mirror: next });
                }}
                aria-label={t("models.mirror")}
                className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm outline-none"
              >
                <option value="huggingface">HuggingFace</option>
                <option value="hf-mirror">hf-mirror</option>
                <option value="modelscope">ModelScope</option>
              </select>
              <input
                type="text"
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") void runSearch();
                }}
                placeholder={t("studio.models.searchPlaceholder")}
                className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3.5 py-2 text-sm outline-none focus:border-[var(--accent)]"
              />
              <Button variant="primary" disabled={searching} onClick={() => void runSearch()}>
                <Search className="h-4 w-4" />
                {searching ? t("models.searching") : t("models.searchBtn")}
              </Button>
            </div>

            {hasSearched && (
              <div className="flex flex-wrap items-center justify-between gap-3 pt-0.5 text-xs text-[var(--text-secondary)]">
                <label className="inline-flex items-center gap-2 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={onlyFitting}
                    onChange={(e) => {
                      const checked = e.target.checked;
                      setOnlyFitting(checked);
                      if (lastQuery) void runSearch({ query: lastQuery, onlyFitting: checked });
                    }}
                    className="accent-[var(--accent)]"
                  />
                  <span>{t("models.onlyFitting")}</span>
                </label>
                <div className="flex flex-wrap items-center gap-3">
                  <span className="text-[11px] text-[var(--text-muted)]">
                    {t("studio.models.searchHint")}
                  </span>
                  <button
                    type="button"
                    onClick={() => {
                      setHasSearched(false);
                      setQuery("");
                      setLastQuery("");
                      setRemoteResults([]);
                    }}
                    className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-3 py-1 text-[11px] font-medium text-[var(--text-secondary)] hover:text-[var(--text-primary)] cursor-pointer"
                  >
                    <X className="h-3 w-3" />
                    {t("rankings.backToBoard")}
                  </button>
                </div>
              </div>
            )}
          </Card>

          {!hasSearched && (
            <ImageRankingsBoard
              mirror={mirror}
              catalog={catalog}
              onDownloadCatalog={(item) => void handleDownloadCatalog(item)}
            />
          )}

          {/* Author-Grouped Collapsible Search Results matching LLM RemoteSearch UX */}
          {hasSearched && (
            <div className="space-y-3">
              {groupedRemote.length === 0 ? (
                <Card>
                  <p className="py-8 text-center text-sm text-[var(--text-muted)]">
                    {searching ? t("models.searching") : t("studio.models.noSearchResults")}
                  </p>
                </Card>
              ) : (
                groupedRemote.map((group) => {
                  const expanded = Boolean(expandedRepos[group.repoId]);
                  const visibleRows = expanded ? group.items : [group.bestItem];
                  const hasMore = group.items.length > 1;
                  return (
                    <Card key={group.repoId} className="overflow-hidden p-0!">
                      <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-5 py-3.5">
                        <div className="flex min-w-0 flex-wrap items-center gap-2">
                          {group.author && (
                            <Badge className="font-mono text-[11px]">{group.author}</Badge>
                          )}
                          <h3 className="truncate text-sm font-semibold text-[var(--text-primary)]">
                            {group.repoName}
                          </h3>
                          <span className="whitespace-nowrap text-xs tabular-nums text-[var(--text-muted)]">
                            {t("models.downloadsCount", {
                              count: formatDownloads(group.downloads),
                            })}
                          </span>
                          <Badge>{t("models.variantCount", { count: group.items.length })}</Badge>
                        </div>

                        {hasMore && (
                          <Button
                            size="sm"
                            variant="ghost"
                            onClick={() =>
                              setExpandedRepos((prev) => ({
                                ...prev,
                                [group.repoId]: !prev[group.repoId],
                              }))
                            }
                          >
                            {expanded ? (
                              <ChevronUp className="h-3.5 w-3.5" />
                            ) : (
                              <ChevronDown className="h-3.5 w-3.5" />
                            )}
                            {expanded
                              ? t("models.hideVariants")
                              : t("models.showAllVariants", { count: group.items.length })}
                          </Button>
                        )}
                      </div>

                      <div className="overflow-x-auto">
                        <table className="w-full min-w-[820px] table-fixed border-collapse text-xs">
                          <colgroup>
                            <col />
                            <col className="w-[100px]" />
                            <col className="w-[132px]" />
                            <col className="w-[160px]" />
                            <col className="w-[124px]" />
                          </colgroup>
                          <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-muted)]/55 text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
                            <tr>
                              <th className="px-5 py-2.5 text-left font-medium">
                                {t("models.colVersion")}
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
                                {t("models.colRating")}
                              </th>
                              <th className="whitespace-nowrap px-5 py-2.5 text-right font-medium">
                                {t("models.colActions")}
                              </th>
                            </tr>
                          </thead>
                          <tbody className="divide-y divide-[var(--border-subtle)]">
                            {visibleRows.map((item) => (
                              <tr
                                key={`${item.repoId}/${item.filename}`}
                                className={`transition hover:bg-[var(--bg-muted)]/45 ${
                                  item.isBestForHardware ? "bg-[var(--accent-soft)]/50" : ""
                                }`}
                              >
                                <td className="px-5 py-3 text-left">
                                  <div className="flex min-w-0 flex-wrap items-center gap-2">
                                    {item.isBestForHardware ? (
                                      <span title={t("models.bestMatch")} className="shrink-0">
                                        <Star className="h-3.5 w-3.5 fill-[var(--accent)] text-[var(--accent)]" />
                                      </span>
                                    ) : (
                                      <span className="h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                                    )}
                                    <span
                                      title={item.filename}
                                      className="truncate font-mono text-xs font-semibold text-[var(--text-primary)]"
                                    >
                                      {basenameOf(item.filename)}
                                    </span>
                                    {renderAutoPairBadge(item)}
                                  </div>
                                </td>
                                <td className="whitespace-nowrap px-3.5 py-3 text-left font-mono tabular-nums text-[var(--text-secondary)]">
                                  {formatBytesCompact(Number(item.sizeBytes))}
                                </td>
                                <td className="whitespace-nowrap px-3.5 py-3 text-left">
                                  {item.quantLabel ? (
                                    <QuantBadge label={item.quantLabel} />
                                  ) : (
                                    <span className="text-[var(--text-muted)]">—</span>
                                  )}
                                </td>
                                <td className="whitespace-nowrap px-3.5 py-3 text-left">
                                  <div className="inline-flex items-center gap-2">
                                    <Badge className={ratingBadgeClass(item.fit.rating)}>
                                      {t(`planner.ratings.${item.fit.rating}`)}
                                    </Badge>
                                    {item.fit.estimatedSeconds !== null && (
                                      <span className="font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
                                        ~{item.fit.estimatedSeconds}s
                                      </span>
                                    )}
                                  </div>
                                </td>
                                <td className="whitespace-nowrap px-5 py-3 text-right">
                                  <Button
                                    variant="primary"
                                    size="sm"
                                    onClick={() => void handleDownloadRemote(item)}
                                  >
                                    <Download className="h-3.5 w-3.5" />
                                    <span>{t("common.download")}</span>
                                  </Button>
                                </td>
                              </tr>
                            ))}
                          </tbody>
                        </table>
                      </div>
                    </Card>
                  );
                })
              )}
            </div>
          )}

          {/* Curated Ready-to-Use Bundles (jargon-free, auto-paired) */}
          <Card className="overflow-hidden p-0!">
            <div className="flex flex-wrap items-center justify-between gap-2 border-b border-[var(--border-subtle)] px-5 py-3.5">
              <h2 className="text-sm font-semibold text-[var(--text-primary)]">
                {t("studio.models.catalogTitle")}
              </h2>
              <Badge>{catalog.length}</Badge>
            </div>

            <div className="divide-y divide-[var(--border-subtle)]">
              {catalog.map((item) => (
                <div
                  key={item.id}
                  className="flex flex-wrap items-center justify-between gap-3 px-5 py-3.5 text-xs transition hover:bg-[var(--bg-muted)]/45"
                >
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center gap-2">
                      <span
                        className={`h-2 w-2 shrink-0 rounded-full ${ratingDotClass(item.fit.rating)}`}
                      />
                      <span className="text-[13px] font-semibold leading-snug text-[var(--text-primary)]">
                        {item.displayName}
                      </span>
                      <Badge>{item.role}</Badge>
                      {item.quantLabel && <QuantBadge label={item.quantLabel} />}
                      <span className="tabular-nums text-[var(--text-muted)]">
                        {formatBytesCompact(Number(item.totalSizeBytes))}
                      </span>
                      <span className="tabular-nums text-[var(--text-muted)]">
                        {item.components.length} {t("studio.models.files")}
                      </span>
                      {item.fit.estimatedSeconds !== null && (
                        <span className="tabular-nums text-[var(--text-muted)]">
                          ~{item.fit.estimatedSeconds}s
                        </span>
                      )}
                    </div>
                    <p className="mt-1.5 truncate pl-4 text-[11px] leading-normal text-[var(--text-secondary)]">
                      {t(item.descriptionKey)}
                    </p>
                  </div>

                  <div className="shrink-0">
                    {item.installed ? (
                      <Badge>{t("studio.models.installedBadge")}</Badge>
                    ) : (
                      <Button
                        variant="primary"
                        size="sm"
                        onClick={() => void handleDownloadCatalog(item)}
                      >
                        <Download className="h-3.5 w-3.5" />
                        <span>{t("common.download")}</span>
                      </Button>
                    )}
                  </div>
                </div>
              ))}
            </div>
          </Card>
        </div>
      )}
    </div>
  );
}
