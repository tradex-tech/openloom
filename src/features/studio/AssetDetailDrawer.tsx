import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  FolderOpen,
  History,
  PenTool,
  Plus,
  Repeat,
  Star,
  Trash2,
  X,
} from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { SlideOverDrawer } from "@/core/components/SlideOverDrawer";
import type { StudioAsset, StudioCollection } from "@/core/types/ipc";
import { formatBytesCompact, resolveAssetUrl } from "./studioUtils";

interface AssetDetailDrawerProps {
  asset: StudioAsset | null;
  lineage: StudioAsset[];
  collections: StudioCollection[];
  onClose: () => void;
  onSelectVersion: (asset: StudioAsset) => void;
  onOpenInCanvas: (asset: StudioAsset) => void;
  onRemix: (asset: StudioAsset) => void;
  onReveal: (assetId: string) => void;
  onDelete: (assetId: string) => void;
  onMove: (assetId: string, collectionId: string | null) => void;
  onToggleFavorite: (assetId: string) => void;
  onUpdateTags: (assetId: string, tags: string[]) => void;
}

export function AssetDetailDrawer({
  asset,
  lineage,
  collections,
  onClose,
  onSelectVersion,
  onOpenInCanvas,
  onRemix,
  onReveal,
  onDelete,
  onMove,
  onToggleFavorite,
  onUpdateTags,
}: AssetDetailDrawerProps) {
  const { t } = useTranslation();
  const [tagDraft, setTagDraft] = useState("");

  if (!asset) return null;

  const url = resolveAssetUrl(asset.filePath);

  const handleAddTag = () => {
    const clean = tagDraft.trim();
    if (!clean || asset.tags.includes(clean)) return;
    onUpdateTags(asset.id, [...asset.tags, clean]);
    setTagDraft("");
  };

  const handleRemoveTag = (tg: string) => {
    onUpdateTags(
      asset.id,
      asset.tags.filter((x) => x !== tg),
    );
  };

  return (
    <SlideOverDrawer
      open={true}
      onClose={onClose}
      closeLabel={t("common.close")}
      title={t(`studio.ops.${asset.operation}`)}
      subtitle={`V${asset.versionIndex} · ${asset.width} x ${asset.height}`}
      widthClass="w-full max-w-[440px]"
      headerActions={
        <button
          type="button"
          onClick={() => onToggleFavorite(asset.id)}
          className={`rounded-full p-1.5 transition cursor-pointer ${
            asset.isFavorite
              ? "bg-amber-500/15 text-amber-500"
              : "text-[var(--text-muted)] hover:bg-[var(--bg-muted)]"
          }`}
        >
          <Star className={`h-4 w-4 ${asset.isFavorite ? "fill-current" : ""}`} />
        </button>
      }
    >
      <div className="space-y-5 text-xs">
        {/* Preview */}
        <div className="overflow-hidden rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
          {url && (
            <img src={url} alt={asset.operation} className="max-h-72 w-full object-contain" />
          )}
        </div>

        {/* Primary actions */}
        <div className="grid grid-cols-2 gap-2">
          <Button size="sm" onClick={() => onOpenInCanvas(asset)}>
            <PenTool className="h-3.5 w-3.5" />
            <span>{t("studio.detail.editInCanvas")}</span>
          </Button>
          <Button variant="secondary" size="sm" onClick={() => onRemix(asset)}>
            <Repeat className="h-3.5 w-3.5" />
            <span>{t("studio.detail.remix")}</span>
          </Button>
          <Button variant="secondary" size="sm" onClick={() => onReveal(asset.id)}>
            <FolderOpen className="h-3.5 w-3.5" />
            <span>{t("studio.openFolder")}</span>
          </Button>
          <Button variant="danger" size="sm" onClick={() => onDelete(asset.id)}>
            <Trash2 className="h-3.5 w-3.5" />
            <span>{t("common.delete")}</span>
          </Button>
        </div>

        {/* Collection selector */}
        <label className="block space-y-1">
          <span className="text-[11px] font-medium text-[var(--text-muted)]">
            {t("studio.archive")}
          </span>
          <select
            value={asset.collectionId ?? ""}
            onChange={(e) => onMove(asset.id, e.target.value || null)}
            className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-1.5 text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
          >
            <option value="">{t("studio.inbox")}</option>
            {collections.map((c) => (
              <option key={c.id} value={c.id}>
                {c.name}
              </option>
            ))}
          </select>
        </label>

        {/* Metadata */}
        <div className="grid grid-cols-2 gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3">
          <div>
            <div className="text-[10px] text-[var(--text-muted)]">{t("studio.detail.resolution")}</div>
            <div className="font-medium tabular-nums text-[var(--text-primary)]">
              {asset.width} x {asset.height}
            </div>
          </div>
          <div>
            <div className="text-[10px] text-[var(--text-muted)]">{t("studio.detail.size")}</div>
            <div className="font-medium tabular-nums text-[var(--text-primary)]">
              {formatBytesCompact(Number(asset.fileSizeBytes))}
            </div>
          </div>
          <div>
            <div className="text-[10px] text-[var(--text-muted)]">{t("studio.detail.elapsed")}</div>
            <div className="font-medium tabular-nums text-[var(--text-primary)]">
              {asset.elapsedMs !== null ? `${(Number(asset.elapsedMs) / 1000).toFixed(2)} s` : "-"}
            </div>
          </div>
          <div>
            <div className="text-[10px] text-[var(--text-muted)]">{t("studio.detail.format")}</div>
            <div className="font-medium uppercase text-[var(--text-primary)]">
              {asset.mimeType.replace("image/", "")}
            </div>
          </div>
        </div>

        {/* Prompt recipe */}
        {(asset.prompt || asset.enhancedPrompt) && (
          <div className="space-y-1.5">
            <span className="text-[11px] font-medium text-[var(--text-muted)]">
              {t("studio.detail.recipe")}
            </span>
            <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3 text-[var(--text-secondary)]">
              {asset.prompt}
            </div>
          </div>
        )}

        {/* Tags */}
        <div className="space-y-2">
          <span className="text-[11px] font-medium text-[var(--text-muted)]">
            {t("studio.detail.tags")}
          </span>
          <div className="flex flex-wrap gap-1.5">
            {asset.tags.map((tg) => (
              <Badge key={tg}>
                <span>{tg}</span>
                <button
                  type="button"
                  onClick={() => handleRemoveTag(tg)}
                  className="ml-0.5 text-[var(--text-muted)] hover:text-red-500 cursor-pointer"
                >
                  <X className="h-3 w-3" />
                </button>
              </Badge>
            ))}
          </div>
          <div className="flex gap-1.5">
            <input
              type="text"
              value={tagDraft}
              onChange={(e) => setTagDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") handleAddTag();
              }}
              placeholder={t("studio.detail.addTagPlaceholder")}
              className="min-w-0 flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-2.5 py-1 outline-none focus:border-[var(--accent)]"
            />
            <Button variant="secondary" size="sm" onClick={handleAddTag}>
              <Plus className="h-3.5 w-3.5" />
            </Button>
          </div>
        </div>

        {/* Lineage tree */}
        <div className="space-y-2">
          <div className="flex items-center gap-1.5 text-[11px] font-medium text-[var(--text-muted)]">
            <History className="h-3.5 w-3.5" />
            <span>{t("studio.lineageTitle")}</span>
          </div>
          <ul className="space-y-1">
            {lineage.map((item) => {
              const tUrl = resolveAssetUrl(item.thumbPath ?? item.filePath);
              const active = item.id === asset.id;
              return (
                <li key={item.id}>
                  <button
                    type="button"
                    onClick={() => onSelectVersion(item)}
                    className={`flex w-full items-center gap-2 rounded-lg border px-2 py-1.5 text-left transition cursor-pointer ${
                      active
                        ? "border-[var(--accent)] bg-[var(--accent-soft)]/50"
                        : "border-transparent hover:bg-[var(--bg-muted)]"
                    }`}
                  >
                    <div className="h-8 w-8 shrink-0 overflow-hidden rounded border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
                      {tUrl && (
                        <img
                          src={tUrl}
                          alt={`V${item.versionIndex}`}
                          className="h-full w-full object-cover"
                        />
                      )}
                    </div>
                    <span className="rounded bg-[var(--bg-well)] px-1 py-0.5 text-[10px] font-semibold tabular-nums">
                      V{item.versionIndex}
                    </span>
                    <span className="truncate font-medium text-[var(--text-primary)]">
                      {t(`studio.ops.${item.operation}`)}
                    </span>
                    <span className="ml-auto tabular-nums text-[10px] text-[var(--text-muted)]">
                      {item.width}x{item.height}
                    </span>
                  </button>
                </li>
              );
            })}
          </ul>
        </div>
      </div>
    </SlideOverDrawer>
  );
}
