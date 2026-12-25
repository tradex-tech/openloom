import { useCallback, useEffect, useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Award,
  CheckCircle2,
  Download,
  ExternalLink,
  Eye,
  Loader2,
  Play,
  RefreshCw,
} from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { InfoTooltip } from "@/core/components/InfoTooltip";
import { ArchBadge, HelpIconTooltip, QuantBadge } from "@/core/components/QuantBadge";
import { formatGiB, ratingBadgeClass } from "@/core/components/format";
import { tauriClient } from "@/core/ipc/tauriClient";
import type {
  DownloadTask,
  ExperienceRating,
  MirrorId,
  RankedImageItem,
  RankedLlmItem,
  RankingsSnapshot,
  RemoteModelResult,
  StudioCatalogItem,
  StudioDownloadTask,
} from "@/core/types/ipc";
import { isTauriRuntime } from "@/features/studio/studioUtils";
import {
  ActiveDownloadButton,
  findActiveLlmTask,
  findActiveStudioTask,
} from "./downloadMatch";

type LlmSortKey = "overall" | "coding" | "reasoning" | "lightweight";
type ImageSortKey = "overall" | "t2i" | "edit";
type HardwareScope = "fast_smooth" | "include_slow" | "all";

function ratingMatchesScope(rating: ExperienceRating | undefined, scope: HardwareScope): boolean {
  if (scope === "all") return true;
  if (!rating) return false;
  if (scope === "fast_smooth") return rating === "fast" || rating === "smooth";
  return rating === "fast" || rating === "smooth" || rating === "usable_slow";
}

function ratingTooltipKeys(rating: ExperienceRating, reasonCode?: string | null) {
  const isStretch = rating === "usable_slow" && reasonCode === "HINT_STRETCH_RAM_OR_MMAP";
  const titleKey =
    rating === "fast"
      ? "models.ratingHelp.fastTitle"
      : rating === "smooth"
        ? "models.ratingHelp.smoothTitle"
        : rating === "usable_slow"
          ? "models.ratingHelp.usableSlowTitle"
          : "models.ratingHelp.notRecommendedTitle";
  const bodyKey =
    rating === "fast"
      ? "models.ratingHelp.fastBody"
      : rating === "smooth"
        ? "models.ratingHelp.smoothBody"
        : rating === "usable_slow"
          ? isStretch
            ? "models.ratingHelp.usableSlowStretchBody"
            : "models.ratingHelp.usableSlowBody"
          : "models.ratingHelp.notRecommendedBody";
  return { titleKey, bodyKey };
}

function useRankings(mirror: MirrorId) {
  const [snapshot, setSnapshot] = useState<RankingsSnapshot | null>(null);
  const [loading, setLoading] = useState(false);
  const [refreshing, setRefreshing] = useState(false);

  const load = useCallback(
    async (forceRefresh = false) => {
      if (!isTauriRuntime()) return;
      if (forceRefresh) setRefreshing(true);
      else setLoading(true);
      try {
        const res = await tauriClient.getModelRankings({ mirror, forceRefresh });
        setSnapshot(res);
      } catch {
        // Ignore outside Tauri or transient offline error; bundled fallback runs server-side.
      } finally {
        setLoading(false);
        setRefreshing(false);
      }
    },
    [mirror],
  );

  useEffect(() => {
    void load(false);
  }, [load]);

  return { snapshot, loading, refreshing, refresh: () => void load(true) };
}

function RankingsFooter({
  snapshot,
  refreshing,
  onRefresh,
}: {
  snapshot: RankingsSnapshot;
  refreshing: boolean;
  onRefresh: () => void;
}) {
  const { t } = useTranslation();
  return (
    <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] bg-[var(--bg-muted)]/35 px-5 py-2.5 text-[11px] text-[var(--text-muted)]">
      <div className="flex flex-wrap items-center gap-x-3 gap-y-1">
        <span>{t("rankings.sourcesLabel")}:</span>
        {snapshot.sources.map((src) => (
          <a
            key={src.id}
            href={src.url}
            target="_blank"
            rel="noreferrer"
            className="inline-flex items-center gap-1 hover:text-[var(--accent)] hover:underline"
          >
            {src.name}
            <ExternalLink className="h-2.5 w-2.5" />
          </a>
        ))}
        <span className="tabular-nums">
          {t("rankings.updatedAt", { date: snapshot.updatedAt })}
        </span>
      </div>

      <button
        type="button"
        onClick={onRefresh}
        disabled={refreshing}
        className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-2.5 py-1 text-[11px] font-medium text-[var(--text-secondary)] transition hover:text-[var(--text-primary)] disabled:opacity-50 cursor-pointer"
      >
        <RefreshCw className={`h-3 w-3 ${refreshing ? "animate-spin" : ""}`} />
        {t("rankings.refreshBtn")}
      </button>
    </div>
  );
}

interface LlmRankingsBoardProps {
  mirror: MirrorId;
  activeDownloads?: DownloadTask[];
  onGoToDownloads?: () => void;
  onPreview: (item: RemoteModelResult) => void;
  onDownload: (item: RemoteModelResult) => void;
  onLaunchModel?: (modelId: string) => void;
}

export function LlmRankingsBoard({
  mirror,
  activeDownloads = [],
  onGoToDownloads,
  onPreview,
  onDownload,
  onLaunchModel,
}: LlmRankingsBoardProps) {
  const { t } = useTranslation();
  const { snapshot, loading, refreshing, refresh } = useRankings(mirror);
  const [sortBy, setSortBy] = useState<LlmSortKey>("overall");
  const [scope, setScope] = useState<HardwareScope>("fast_smooth");
  const [showClosed, setShowClosed] = useState(false);

  const visibleItems = useMemo<RankedLlmItem[]>(() => {
    if (!snapshot) return [];
    const filtered = snapshot.llm.filter((item) => {
      if (!item.isOpenWeight) return showClosed;
      return ratingMatchesScope(item.bestVariant?.fit.rating, scope);
    });
    return [...filtered].sort((a, b) => {
      if (sortBy === "coding") return (b.codingScore ?? -1) - (a.codingScore ?? -1);
      if (sortBy === "reasoning") return (b.reasoningScore ?? -1) - (a.reasoningScore ?? -1);
      if (sortBy === "lightweight") {
        // Favor Fast models under ~6 GiB first, then higher overall score.
        const aFast = a.bestVariant?.fit.rating === "fast" ? 1 : 0;
        const bFast = b.bestVariant?.fit.rating === "fast" ? 1 : 0;
        if (aFast !== bFast) return bFast - aFast;
        const aSize = a.bestVariant?.sizeBytes ?? Number.MAX_SAFE_INTEGER;
        const bSize = b.bestVariant?.sizeBytes ?? Number.MAX_SAFE_INTEGER;
        const aCompact = aSize <= 6_500_000_000 ? 1 : 0;
        const bCompact = bSize <= 6_500_000_000 ? 1 : 0;
        if (aCompact !== bCompact) return bCompact - aCompact;
        return b.overallScore - a.overallScore;
      }
      return b.overallScore - a.overallScore;
    });
  }, [snapshot, sortBy, scope, showClosed]);

  if (loading && !snapshot) {
    return (
      <Card>
        <div className="flex items-center justify-center gap-2 py-10 text-sm text-[var(--text-muted)]">
          <Loader2 className="h-4 w-4 animate-spin" />
          <span>{t("common.loading")}</span>
        </div>
      </Card>
    );
  }
  if (!snapshot) return null;

  return (
    <Card className="overflow-hidden p-0!">
      {/* Header + Controls */}
      <div className="space-y-3 border-b border-[var(--border-subtle)] px-5 py-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <Award className="h-4 w-4 text-[var(--accent)]" />
            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
              {t("rankings.llmTitle")}
            </h3>
            <Badge>{visibleItems.length}</Badge>
          </div>

          {/* 3-segment hardware scope toggle */}
          <div className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] p-0.5 text-[11px]">
            {(["fast_smooth", "include_slow", "all"] as const).map((s) => (
              <button
                key={s}
                type="button"
                onClick={() => setScope(s)}
                className={`rounded-full px-3 py-1 font-medium whitespace-nowrap transition cursor-pointer ${
                  scope === s
                    ? "bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                {t(`rankings.scope.${s}`)}
              </button>
            ))}
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3">
          {/* Sort pills */}
          <div className="flex flex-wrap items-center gap-1.5">
            {(["overall", "coding", "reasoning", "lightweight"] as const).map((key) => (
              <button
                key={key}
                type="button"
                onClick={() => setSortBy(key)}
                className={`rounded-full border px-3 py-1 text-xs font-medium whitespace-nowrap transition cursor-pointer ${
                  sortBy === key
                    ? "border-transparent bg-[var(--cta)] text-[var(--on-cta)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                {t(`rankings.llmSort.${key}`)}
              </button>
            ))}
          </div>

          <label className="inline-flex items-center gap-2 text-xs text-[var(--text-secondary)] cursor-pointer">
            <input
              type="checkbox"
              checked={showClosed}
              onChange={(e) => setShowClosed(e.target.checked)}
              className="accent-[var(--accent)]"
            />
            <span>{t("rankings.showClosed")}</span>
          </label>
        </div>
      </div>

      {/* Rankings Table */}
      <div className="overflow-x-auto">
        {visibleItems.length === 0 ? (
          <div className="flex flex-col items-center justify-center gap-3 py-10 text-center">
            <p className="text-sm text-[var(--text-muted)]">{t("rankings.emptyScope")}</p>
            {scope === "fast_smooth" && (
              <Button size="sm" variant="secondary" onClick={() => setScope("include_slow")}>
                {t("rankings.scope.include_slow")}
              </Button>
            )}
          </div>
        ) : (
          <table className="w-full min-w-[920px] table-fixed border-collapse text-xs">
            <colgroup>
              <col className="w-[52px]" />
              <col />
              <col className="w-[72px]" />
              <col className="w-[72px]" />
              <col className="w-[72px]" />
              <col className="w-[178px]" />
              <col className="w-[124px]" />
              <col className="w-[186px]" />
            </colgroup>
            <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-muted)]/55 text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
              <tr>
                <th className="px-4 py-2.5 text-left font-medium">#</th>
                <th className="px-3 py-2.5 text-left font-medium">{t("models.colModel")}</th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  <span className="inline-flex items-center gap-1">
                    {t("rankings.colOverall")}
                    <HelpIconTooltip
                      title={t("rankings.scoreHelp.title")}
                      body={t("rankings.scoreHelp.llmBody")}
                    />
                  </span>
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colCoding")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colReasoning")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colRecommendedQuant")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  <span className="inline-flex items-center gap-1">
                    {t("models.colRating")}
                    <HelpIconTooltip
                      title={t("models.ratingHelp.headerTitle")}
                      body={t("models.ratingHelp.headerBody")}
                    />
                  </span>
                </th>
                <th className="whitespace-nowrap px-5 py-2.5 text-right font-medium">
                  {t("models.colActions")}
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border-subtle)]">
              {visibleItems.map((item, idx) => {
                const variant = item.bestVariant;
                const isClosed = !item.isOpenWeight;
                return (
                  <tr
                    key={item.id}
                    className={`transition ${
                      isClosed
                        ? "bg-[var(--bg-muted)]/35 opacity-80"
                        : "hover:bg-[var(--bg-muted)]/45"
                    }`}
                  >
                    <td className="px-4 py-3 text-left font-mono text-xs font-semibold tabular-nums text-[var(--text-muted)]">
                      {idx + 1}
                    </td>

                    <td className="px-3 py-3 text-left">
                      <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                        <span className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
                          {item.name}
                        </span>
                        {item.isNew && (
                          <Badge className="border-sky-500/25 bg-sky-500/12 text-[10px] text-[var(--accent)]">
                            {t("rankings.newBadge")}
                          </Badge>
                        )}
                        {item.isMoe && <ArchBadge isMoe />}
                        {isClosed && (
                          <Badge className="text-[10px]">{t("rankings.closedBadge")}</Badge>
                        )}
                      </div>
                      <div className="mt-0.5 truncate text-[11px] text-[var(--text-muted)]">
                        {item.provider} · {item.paramsLabel}
                      </div>
                    </td>

                    <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs font-semibold tabular-nums text-[var(--text-primary)]">
                      <InfoTooltip title={item.name} body={item.sourceNote}>
                        <span className="cursor-help border-b border-dotted border-[var(--border-subtle)]">
                          {Math.round(item.overallScore)}
                        </span>
                      </InfoTooltip>
                    </td>
                    <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-secondary)]">
                      {item.codingScore !== null ? (
                        Math.round(item.codingScore)
                      ) : (
                        <span className="text-[var(--text-muted)]">—</span>
                      )}
                    </td>
                    <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-secondary)]">
                      {item.reasoningScore !== null ? (
                        Math.round(item.reasoningScore)
                      ) : (
                        <span className="text-[var(--text-muted)]">—</span>
                      )}
                    </td>

                    <td className="whitespace-nowrap px-3 py-3 text-left">
                      {variant ? (
                        <div className="inline-flex items-center gap-2">
                          <QuantBadge label={variant.quantLabel} tier={variant.quantQualityTier} />
                          <span className="font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
                            {formatGiB(variant.sizeBytes)}
                          </span>
                        </div>
                      ) : (
                        <span className="text-[var(--text-muted)]">—</span>
                      )}
                    </td>

                    <td className="whitespace-nowrap px-3 py-3 text-left">
                      {isClosed ? (
                        <Badge>{t("rankings.cloudOnly")}</Badge>
                      ) : variant ? (
                        (() => {
                          const { titleKey, bodyKey } = ratingTooltipKeys(
                            variant.fit.rating,
                            variant.fit.reasonCode,
                          );
                          return (
                            <InfoTooltip title={t(titleKey)} body={t(bodyKey)}>
                              <Badge
                                className={`${ratingBadgeClass(variant.fit.rating)} cursor-help`}
                              >
                                {t(`planner.ratings.${variant.fit.rating}`)}
                              </Badge>
                            </InfoTooltip>
                          );
                        })()
                      ) : (
                        <span className="text-[var(--text-muted)]">—</span>
                      )}
                    </td>

                    <td className="whitespace-nowrap px-5 py-3 text-right">
                      {isClosed || !variant ? (
                        <span className="text-[var(--text-muted)]">—</span>
                      ) : item.installedModelId && onLaunchModel ? (
                        <Button
                          variant="primary"
                          size="sm"
                          onClick={() => onLaunchModel(item.installedModelId!)}
                        >
                          <Play className="h-3.5 w-3.5" />
                          {t("models.launchInChat")}
                        </Button>
                      ) : (
                        <div className="inline-flex flex-nowrap items-center justify-end gap-1.5">
                          <Button
                            size="sm"
                            title={t("models.preflightBtn")}
                            onClick={() => onPreview(variant)}
                          >
                            <Eye className="h-3.5 w-3.5" />
                            {t("models.preflightShort")}
                          </Button>
                          {(() => {
                            const active = findActiveLlmTask(
                              activeDownloads,
                              variant.repoId,
                              variant.filename,
                            );
                            if (active && onGoToDownloads) {
                              return (
                                <ActiveDownloadButton state={active} onClick={onGoToDownloads} />
                              );
                            }
                            return (
                              <Button
                                variant="primary"
                                size="sm"
                                onClick={() => onDownload(variant)}
                              >
                                <Download className="h-3.5 w-3.5" />
                                {t("common.download")}
                              </Button>
                            );
                          })()}
                        </div>
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>

      <RankingsFooter snapshot={snapshot} refreshing={refreshing} onRefresh={refresh} />
    </Card>
  );
}

interface ImageRankingsBoardProps {
  mirror: MirrorId;
  catalog: StudioCatalogItem[];
  activeStudioDownloads?: StudioDownloadTask[];
  onGoToDownloads?: () => void;
  onDownloadCatalog: (item: StudioCatalogItem) => void;
}

export function ImageRankingsBoard({
  mirror,
  catalog,
  activeStudioDownloads = [],
  onGoToDownloads,
  onDownloadCatalog,
}: ImageRankingsBoardProps) {
  const { t } = useTranslation();
  const { snapshot, loading, refreshing, refresh } = useRankings(mirror);
  const [sortBy, setSortBy] = useState<ImageSortKey>("overall");
  const [scope, setScope] = useState<HardwareScope>("fast_smooth");
  const [showClosed, setShowClosed] = useState(false);

  const catalogById = useMemo(() => {
    const map = new Map<string, StudioCatalogItem>();
    for (const c of catalog) map.set(c.id, c);
    return map;
  }, [catalog]);

  const visibleClassic = useMemo(() => {
    const rankedIds = new Set<string>();
    for (const item of snapshot?.image ?? []) {
      if (item.catalogId) rankedIds.add(item.catalogId);
    }
    return catalog.filter(
      (c) => !rankedIds.has(c.id) && ratingMatchesScope(c.fit.rating, scope),
    );
  }, [catalog, snapshot, scope]);

  const visibleItems = useMemo<RankedImageItem[]>(() => {
    if (!snapshot) return [];
    const filtered = snapshot.image.filter((item) => {
      if (!item.isOpenWeight) return showClosed;
      return ratingMatchesScope(item.fit?.rating, scope);
    });
    return [...filtered].sort((a, b) => {
      if (sortBy === "t2i") return (b.t2iScore ?? -1) - (a.t2iScore ?? -1);
      if (sortBy === "edit") return (b.editScore ?? -1) - (a.editScore ?? -1);
      return b.overallScore - a.overallScore;
    });
  }, [snapshot, sortBy, scope, showClosed]);

  if (loading && !snapshot) {
    return (
      <Card>
        <div className="flex items-center justify-center gap-2 py-10 text-sm text-[var(--text-muted)]">
          <Loader2 className="h-4 w-4 animate-spin" />
          <span>{t("common.loading")}</span>
        </div>
      </Card>
    );
  }
  if (!snapshot) return null;

  return (
    <Card className="overflow-hidden p-0!">
      <div className="space-y-3 border-b border-[var(--border-subtle)] px-5 py-4">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <Award className="h-4 w-4 text-[var(--accent)]" />
            <h3 className="text-sm font-semibold text-[var(--text-primary)]">
              {t("rankings.imageTitle")}
            </h3>
            <Badge>{visibleItems.length + visibleClassic.length}</Badge>
          </div>

          <div className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] p-0.5 text-[11px]">
            {(["fast_smooth", "include_slow", "all"] as const).map((s) => (
              <button
                key={s}
                type="button"
                onClick={() => setScope(s)}
                className={`rounded-full px-3 py-1 font-medium whitespace-nowrap transition cursor-pointer ${
                  scope === s
                    ? "bg-[var(--bg-surface)] text-[var(--text-primary)] shadow-xs"
                    : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                {t(`rankings.scope.${s}`)}
              </button>
            ))}
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex flex-wrap items-center gap-1.5">
            {(["overall", "t2i", "edit"] as const).map((key) => (
              <button
                key={key}
                type="button"
                onClick={() => setSortBy(key)}
                className={`rounded-full border px-3 py-1 text-xs font-medium whitespace-nowrap transition cursor-pointer ${
                  sortBy === key
                    ? "border-transparent bg-[var(--cta)] text-[var(--on-cta)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                }`}
              >
                {t(`rankings.imageSort.${key}`)}
              </button>
            ))}
          </div>

          <label className="inline-flex items-center gap-2 text-xs text-[var(--text-secondary)] cursor-pointer">
            <input
              type="checkbox"
              checked={showClosed}
              onChange={(e) => setShowClosed(e.target.checked)}
              className="accent-[var(--accent)]"
            />
            <span>{t("rankings.showClosed")}</span>
          </label>
        </div>
      </div>

      <div className="overflow-x-auto">
        {visibleItems.length === 0 && visibleClassic.length === 0 ? (
          <div className="flex flex-col items-center justify-center gap-3 py-10 text-center">
            <p className="text-sm text-[var(--text-muted)]">{t("rankings.emptyScope")}</p>
            {scope === "fast_smooth" && (
              <Button size="sm" variant="secondary" onClick={() => setScope("include_slow")}>
                {t("rankings.scope.include_slow")}
              </Button>
            )}
          </div>
        ) : (
          <table className="w-full min-w-[920px] table-fixed border-collapse text-xs">
            <colgroup>
              <col className="w-[52px]" />
              <col />
              <col className="w-[72px]" />
              <col className="w-[76px]" />
              <col className="w-[76px]" />
              <col className="w-[178px]" />
              <col className="w-[124px]" />
              <col className="w-[144px]" />
            </colgroup>
            <thead className="border-b border-[var(--border-subtle)] bg-[var(--bg-muted)]/55 text-[11px] uppercase tracking-wider text-[var(--text-muted)]">
              <tr>
                <th className="px-4 py-2.5 text-left font-medium">#</th>
                <th className="px-3 py-2.5 text-left font-medium">{t("models.colModel")}</th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  <span className="inline-flex items-center gap-1">
                    {t("rankings.colOverall")}
                    <HelpIconTooltip
                      title={t("rankings.scoreHelp.title")}
                      body={t("rankings.scoreHelp.imageBody")}
                    />
                  </span>
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colT2i")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colEdit")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  {t("rankings.colRecommendedQuant")}
                </th>
                <th className="whitespace-nowrap px-3 py-2.5 text-left font-medium">
                  <span className="inline-flex items-center gap-1">
                    {t("models.colRating")}
                    <HelpIconTooltip
                      title={t("models.ratingHelp.headerTitle")}
                      body={t("models.ratingHelp.headerBody")}
                    />
                  </span>
                </th>
                <th className="whitespace-nowrap px-5 py-2.5 text-right font-medium">
                  {t("models.colActions")}
                </th>
              </tr>
            </thead>
            <tbody className="divide-y divide-[var(--border-subtle)]">
              {visibleItems.map((item, idx) => {
                const isClosed = !item.isOpenWeight;
                const catItem = item.catalogId ? catalogById.get(item.catalogId) : undefined;
                return (
                  <tr
                    key={item.id}
                    className={`transition ${
                      isClosed
                        ? "bg-[var(--bg-muted)]/35 opacity-80"
                        : "hover:bg-[var(--bg-muted)]/45"
                    }`}
                  >
                    <td className="px-4 py-3 text-left font-mono text-xs font-semibold tabular-nums text-[var(--text-muted)]">
                      {idx + 1}
                    </td>

                    <td className="px-3 py-3 text-left">
                      <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                        <span className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
                          {item.name}
                        </span>
                        {item.isNew && (
                          <Badge className="border-sky-500/25 bg-sky-500/12 text-[10px] text-[var(--accent)]">
                            {t("rankings.newBadge")}
                          </Badge>
                        )}
                        {isClosed && (
                          <Badge className="text-[10px]">{t("rankings.closedBadge")}</Badge>
                        )}
                      </div>
                      <div className="mt-0.5 truncate text-[11px] text-[var(--text-muted)]">
                        {item.provider}
                        {catItem
                          ? ` · ${catItem.components.length} ${t("studio.models.files")}`
                          : ""}
                      </div>
                    </td>

                    <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs font-semibold tabular-nums text-[var(--text-primary)]">
                      <InfoTooltip title={item.name} body={item.sourceNote}>
                        <span className="cursor-help border-b border-dotted border-[var(--border-subtle)]">
                          {Math.round(item.overallScore)}
                        </span>
                      </InfoTooltip>
                    </td>
                    <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-secondary)]">
                      {item.t2iScore !== null ? (
                        Math.round(item.t2iScore)
                      ) : (
                        <span className="text-[var(--text-muted)]">—</span>
                      )}
                    </td>
                    <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-secondary)]">
                      {item.editScore !== null ? (
                        Math.round(item.editScore)
                      ) : (
                        <span className="text-[var(--text-muted)]">—</span>
                      )}
                    </td>
                    <td className="whitespace-nowrap px-3 py-3 text-left">
                      {item.sizeBytes > 0 ? (
                        <div className="inline-flex items-center gap-2">
                          {catItem?.quantLabel && <QuantBadge label={catItem.quantLabel} />}
                          <span className="font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
                            {formatGiB(item.sizeBytes)}
                          </span>
                        </div>
                      ) : (
                        <span className="text-[var(--text-muted)]">—</span>
                      )}
                    </td>

                    <td className="whitespace-nowrap px-3 py-3 text-left">
                      {isClosed ? (
                        <Badge>{t("rankings.cloudOnly")}</Badge>
                      ) : item.fit ? (
                        (() => {
                          const { titleKey, bodyKey } = ratingTooltipKeys(item.fit.rating, null);
                          return (
                            <InfoTooltip title={t(titleKey)} body={t(bodyKey)}>
                              <Badge className={`${ratingBadgeClass(item.fit.rating)} cursor-help`}>
                                {t(`planner.ratings.${item.fit.rating}`)}
                              </Badge>
                            </InfoTooltip>
                          );
                        })()
                      ) : (
                        <span className="text-[var(--text-muted)]">—</span>
                      )}
                    </td>

                    <td className="whitespace-nowrap px-5 py-3 text-right">
                      {isClosed ? (
                        <span className="text-[var(--text-muted)]">—</span>
                      ) : item.installed || catItem?.installed ? (
                        <Badge className="border-emerald-500/25 bg-emerald-500/10 text-[var(--accent-emerald)]">
                          <CheckCircle2 className="mr-1 h-3 w-3" />
                          {t("studio.models.installedBadge")}
                        </Badge>
                      ) : catItem ? (
                        (() => {
                          const active = findActiveStudioTask(activeStudioDownloads, catItem.id);
                          if (active && onGoToDownloads) {
                            return (
                              <ActiveDownloadButton
                                state={{
                                  status: active.status,
                                  downloadedBytes: Number(active.downloadedBytes),
                                  totalBytes: Number(active.totalBytes),
                                }}
                                onClick={onGoToDownloads}
                              />
                            );
                          }
                          return (
                            <Button
                              variant="primary"
                              size="sm"
                              onClick={() => onDownloadCatalog(catItem)}
                            >
                              <Download className="h-3.5 w-3.5" />
                              {t("common.download")}
                            </Button>
                          );
                        })()
                      ) : (
                        <span className="text-[var(--text-muted)]">—</span>
                      )}
                    </td>
                  </tr>
                );
              })}

              {visibleClassic.map((catItem) => {
                const { titleKey, bodyKey } = ratingTooltipKeys(catItem.fit.rating, null);
                return (
                  <tr
                    key={catItem.id}
                    className="transition hover:bg-[var(--bg-muted)]/45"
                  >
                    <td className="px-4 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-muted)]">
                      —
                    </td>

                    <td className="px-3 py-3 text-left">
                      <div className="flex min-w-0 flex-wrap items-center gap-1.5">
                        <span className="truncate text-[13px] font-semibold text-[var(--text-primary)]">
                          {catItem.displayName}
                        </span>
                        <Badge className="text-[10px]">{t("rankings.classicBadge")}</Badge>
                      </div>
                      <div className="mt-0.5 truncate text-[11px] text-[var(--text-muted)]">
                        {t(catItem.descriptionKey)} · {catItem.components.length}{" "}
                        {t("studio.models.files")}
                      </div>
                    </td>

                    <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-muted)]">
                      <InfoTooltip
                        title={catItem.displayName}
                        body={t("rankings.classicUnrankedNote")}
                      >
                        <span className="cursor-help border-b border-dotted border-[var(--border-subtle)]">
                          —
                        </span>
                      </InfoTooltip>
                    </td>
                    <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-muted)]">
                      —
                    </td>
                    <td className="whitespace-nowrap px-3 py-3 text-left font-mono text-xs tabular-nums text-[var(--text-muted)]">
                      —
                    </td>

                    <td className="whitespace-nowrap px-3 py-3 text-left">
                      <div className="inline-flex items-center gap-2">
                        {catItem.quantLabel && <QuantBadge label={catItem.quantLabel} />}
                        <span className="font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
                          {formatGiB(Number(catItem.totalSizeBytes))}
                        </span>
                      </div>
                    </td>

                    <td className="whitespace-nowrap px-3 py-3 text-left">
                      <InfoTooltip title={t(titleKey)} body={t(bodyKey)}>
                        <Badge className={`${ratingBadgeClass(catItem.fit.rating)} cursor-help`}>
                          {t(`planner.ratings.${catItem.fit.rating}`)}
                        </Badge>
                      </InfoTooltip>
                    </td>

                    <td className="whitespace-nowrap px-5 py-3 text-right">
                      {catItem.installed ? (
                        <Badge className="border-emerald-500/25 bg-emerald-500/10 text-[var(--accent-emerald)]">
                          <CheckCircle2 className="mr-1 h-3 w-3" />
                          {t("studio.models.installedBadge")}
                        </Badge>
                      ) : (
                        (() => {
                          const active = findActiveStudioTask(activeStudioDownloads, catItem.id);
                          if (active && onGoToDownloads) {
                            return (
                              <ActiveDownloadButton
                                state={{
                                  status: active.status,
                                  downloadedBytes: Number(active.downloadedBytes),
                                  totalBytes: Number(active.totalBytes),
                                }}
                                onClick={onGoToDownloads}
                              />
                            );
                          }
                          return (
                            <Button
                              variant="primary"
                              size="sm"
                              onClick={() => onDownloadCatalog(catItem)}
                            >
                              <Download className="h-3.5 w-3.5" />
                              {t("common.download")}
                            </Button>
                          );
                        })()
                      )}
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        )}
      </div>

      <RankingsFooter snapshot={snapshot} refreshing={refreshing} onRefresh={refresh} />
    </Card>
  );
}
