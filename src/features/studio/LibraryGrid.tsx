import { useMemo, useState } from "react";
import { useTranslation } from "react-i18next";
import { ArrowLeft, FolderOpen, ImagePlus, Maximize2, Search, Star, Trash2 } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Modal } from "@/core/components/Modal";
import type { StudioAsset, StudioCollection, StudioMediaType } from "@/core/types/ipc";
import { resolveAssetUrl } from "./studioUtils";

interface LibraryGridProps {
  scope: string;
  collections: StudioCollection[];
  assets: StudioAsset[];
  mediaFilter: StudioMediaType | null;
  query: string;
  tagFilter: string | null;
  onChangeMediaFilter: (media: StudioMediaType | null) => void;
  onChangeQuery: (q: string) => void;
  onChangeTagFilter: (tag: string | null) => void;
  onBackToCanvas: () => void;
  onSelectAsset: (asset: StudioAsset) => void;
  onOpenAssetInCanvas: (asset: StudioAsset) => void;
  onToggleFavorite: (assetId: string) => void;
  onDeleteAsset: (assetId: string) => Promise<void>;
  onRevealFolder: () => void;
  onImportClick: () => void;
}

interface AssetGroup {
  rootId: string;
  latest: StudioAsset;
  count: number;
}

export function LibraryGrid({
  scope,
  collections,
  assets,
  mediaFilter,
  query,
  tagFilter,
  onChangeMediaFilter,
  onChangeQuery,
  onChangeTagFilter,
  onBackToCanvas,
  onSelectAsset,
  onOpenAssetInCanvas,
  onToggleFavorite,
  onDeleteAsset,
  onRevealFolder,
  onImportClick,
}: LibraryGridProps) {
  const { t } = useTranslation();
  const [deleteTarget, setDeleteTarget] = useState<StudioAsset | null>(null);

  const scopeTitle = useMemo(() => {
    if (scope === "all") return t("studio.allAssets");
    if (scope === "inbox") return t("studio.inbox");
    if (scope === "favorites") return t("studio.favorites");
    return collections.find((c) => c.id === scope)?.name ?? t("studio.collectionsTitle");
  }, [scope, collections, t]);

  const groups = useMemo<AssetGroup[]>(() => {
    const map = new Map<string, { latest: StudioAsset; count: number }>();
    for (const a of assets) {
      const existing = map.get(a.rootAssetId);
      if (!existing) {
        map.set(a.rootAssetId, { latest: a, count: 1 });
      } else {
        existing.count += 1;
        if (
          a.versionIndex > existing.latest.versionIndex ||
          (a.versionIndex === existing.latest.versionIndex &&
            a.createdAtMs > existing.latest.createdAtMs)
        ) {
          existing.latest = a;
        }
      }
    }
    return [...map.entries()]
      .map(([rootId, v]) => ({ rootId, ...v }))
      .sort((a, b) => Number(b.latest.createdAtMs) - Number(a.latest.createdAtMs));
  }, [assets]);

  const allTags = useMemo(() => {
    const set = new Set<string>();
    for (const a of assets) {
      for (const tg of a.tags) set.add(tg);
    }
    return [...set].sort();
  }, [assets]);

  const filterPill = (active: boolean) =>
    `rounded-full px-2.5 py-1 text-xs font-medium transition cursor-pointer ${
      active
        ? "bg-[var(--cta)] text-[var(--on-cta)]"
        : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)]"
    }`;

  return (
    <div className="flex h-full min-h-0 flex-1 flex-col overflow-hidden">
      {/* Header & filter bar */}
      <div className="shrink-0 space-y-3 border-b border-[var(--border-subtle)] px-5 py-4 lg:px-7">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2.5">
            <h1 className="text-base font-semibold tracking-tight text-[var(--text-primary)]">
              {scopeTitle}
            </h1>
            <Badge>{groups.length}</Badge>
          </div>
          <div className="flex items-center gap-2">
            <Button variant="secondary" size="sm" onClick={onBackToCanvas}>
              <ArrowLeft className="h-3.5 w-3.5" />
              <span>{t("studio.backToCanvas")}</span>
            </Button>
            <Button variant="secondary" size="sm" onClick={onRevealFolder}>
              <FolderOpen className="h-3.5 w-3.5" />
              <span>{t("studio.openFolder")}</span>
            </Button>
            <Button size="sm" onClick={onImportClick}>
              <ImagePlus className="h-3.5 w-3.5" />
              <span>{t("studio.importImage")}</span>
            </Button>
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="relative w-full max-w-xs">
            <Search className="pointer-events-none absolute top-1/2 left-2.5 h-3.5 w-3.5 -translate-y-1/2 text-[var(--text-muted)]" />
            <input
              type="text"
              value={query}
              onChange={(e) => onChangeQuery(e.target.value)}
              placeholder={t("studio.library.searchPlaceholder")}
              className="w-full rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] py-1.5 pr-3 pl-8 text-xs outline-none focus:border-[var(--accent)]"
            />
          </div>

          <div className="flex items-center gap-0.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-0.5">
            <button
              type="button"
              onClick={() => onChangeMediaFilter(null)}
              className={filterPill(mediaFilter === null)}
            >
              {t("studio.library.allMedia")}
            </button>
            <button
              type="button"
              onClick={() => onChangeMediaFilter("image")}
              className={filterPill(mediaFilter === "image")}
            >
              {t("studio.library.imagesOnly")}
            </button>
            <button
              type="button"
              onClick={() => onChangeMediaFilter("video")}
              className={filterPill(mediaFilter === "video")}
            >
              {t("studio.library.videosOnly")}
            </button>
          </div>
        </div>

        {allTags.length > 0 && (
          <div className="flex flex-wrap items-center gap-1.5">
            {tagFilter && (
              <button
                type="button"
                onClick={() => onChangeTagFilter(null)}
                className="rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-0.5 text-[11px] text-[var(--text-secondary)] cursor-pointer"
              >
                {t("studio.library.clearTag")}
              </button>
            )}
            {allTags.map((tg) => (
              <button
                key={tg}
                type="button"
                onClick={() => onChangeTagFilter(tagFilter === tg ? null : tg)}
                className={`rounded-full border px-2.5 py-0.5 text-[11px] transition cursor-pointer ${
                  tagFilter === tg
                    ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                    : "border-[var(--border-subtle)] bg-[var(--bg-surface)] text-[var(--text-secondary)] hover:bg-[var(--bg-muted)]"
                }`}
              >
                {tg}
              </button>
            ))}
          </div>
        )}
      </div>

      {/* Bento Asset Grid */}
      <div className="min-h-0 flex-1 overflow-y-auto px-5 py-5 lg:px-7">
        {groups.length === 0 ? (
          <div className="flex h-64 items-center justify-center rounded-2xl border border-dashed border-[var(--border-subtle)] bg-[var(--bg-surface)]/50 text-xs text-[var(--text-muted)]">
            {t("studio.library.empty")}
          </div>
        ) : (
          <div className="grid grid-cols-2 gap-4 sm:grid-cols-3 lg:grid-cols-4 xl:grid-cols-5">
            {groups.map(({ rootId, latest, count }) => {
              const url = resolveAssetUrl(latest.thumbPath ?? latest.filePath);
              return (
                <div
                  key={rootId}
                  onClick={() => onSelectAsset(latest)}
                  onDoubleClick={() => onOpenAssetInCanvas(latest)}
                  className="bento-card group overflow-hidden rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] transition hover:border-[var(--accent)]/60 cursor-pointer"
                >
                  <div className="relative aspect-square overflow-hidden bg-[var(--bg-canvas)]">
                    {url && (
                      <img
                        src={url}
                        alt={latest.prompt ?? latest.operation}
                        className="h-full w-full object-cover transition duration-200 group-hover:scale-[1.03]"
                      />
                    )}
                    <div className="absolute top-2 right-2 flex items-center gap-1">
                      <button
                        type="button"
                        title={t("studio.openInCanvas")}
                        onClick={(e) => {
                          e.stopPropagation();
                          onOpenAssetInCanvas(latest);
                        }}
                        className="rounded-full bg-black/40 p-1.5 text-white opacity-0 backdrop-blur-xs transition hover:bg-black/65 group-hover:opacity-100 cursor-pointer"
                      >
                        <Maximize2 className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        title={t("common.delete")}
                        onClick={(e) => {
                          e.stopPropagation();
                          setDeleteTarget(latest);
                        }}
                        className="rounded-full bg-black/40 p-1.5 text-white opacity-0 backdrop-blur-xs transition hover:bg-red-500/90 group-hover:opacity-100 cursor-pointer"
                      >
                        <Trash2 className="h-3.5 w-3.5" />
                      </button>
                      <button
                        type="button"
                        onClick={(e) => {
                          e.stopPropagation();
                          onToggleFavorite(latest.id);
                        }}
                        className={`rounded-full p-1.5 backdrop-blur-xs transition cursor-pointer ${
                          latest.isFavorite
                            ? "bg-amber-500/90 text-white"
                            : "bg-black/40 text-white opacity-0 group-hover:opacity-100"
                        }`}
                      >
                        <Star className={`h-3.5 w-3.5 ${latest.isFavorite ? "fill-current" : ""}`} />
                      </button>
                    </div>
                    {count > 1 && (
                      <span className="absolute bottom-2 left-2 rounded-full bg-black/60 px-2 py-0.5 text-[10px] font-medium tabular-nums text-white">
                        V{count}
                      </span>
                    )}
                  </div>
                  <div className="flex items-center justify-between gap-2 px-3 py-2 text-[11px]">
                    <span className="truncate font-medium text-[var(--text-primary)]">
                      {t(`studio.ops.${latest.operation}`)}
                    </span>
                    <span className="shrink-0 tabular-nums text-[var(--text-muted)]">
                      {latest.width}x{latest.height}
                    </span>
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      <Modal
        open={deleteTarget !== null}
        title={t("studio.deleteAssetTitle")}
        onClose={() => setDeleteTarget(null)}
        closeLabel={t("common.close")}
      >
        <div className="space-y-4">
          <p className="text-sm text-[var(--text-secondary)]">
            {t("studio.deleteAssetDesc")}
          </p>
          <div className="flex justify-end gap-2">
            <Button variant="secondary" onClick={() => setDeleteTarget(null)}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="danger"
              onClick={async () => {
                const target = deleteTarget;
                setDeleteTarget(null);
                if (target) await onDeleteAsset(target.id);
              }}
            >
              {t("common.delete")}
            </Button>
          </div>
        </div>
      </Modal>
    </div>
  );
}
