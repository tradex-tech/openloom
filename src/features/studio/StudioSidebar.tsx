import { useState } from "react";
import { useTranslation } from "react-i18next";
import {
  Folder,
  FolderOpen,
  FolderPlus,
  History,
  Layers,
  Pencil,
  Plus,
  Star,
  Trash2,
} from "lucide-react";
import { Button } from "@/core/components/Button";
import { Modal } from "@/core/components/Modal";
import type { StudioAsset, StudioCollection } from "@/core/types/ipc";
import { resolveAssetUrl } from "./studioUtils";

interface StudioSidebarProps {
  viewMode: "canvas" | "library";
  libraryScope: string;
  collections: StudioCollection[];
  allAssetsCount: number;
  inboxCount: number;
  favoritesCount: number;
  lineage: StudioAsset[];
  activeAssetId: string | null;
  onNewCanvas: () => void;
  onSelectLineageVersion: (asset: StudioAsset) => void;
  onOpenLibraryScope: (scope: string) => void;
  onCreateCollection: (name: string) => Promise<StudioCollection | null>;
  onRenameCollection: (id: string, name: string) => Promise<void>;
  onDeleteCollection: (id: string) => Promise<void>;
  onDeleteAsset: (assetId: string) => Promise<void>;
  onRevealCollection: (id: string) => void;
}

export function StudioSidebar({
  viewMode,
  libraryScope,
  collections,
  allAssetsCount,
  inboxCount,
  favoritesCount,
  lineage,
  activeAssetId,
  onNewCanvas,
  onSelectLineageVersion,
  onOpenLibraryScope,
  onCreateCollection,
  onRenameCollection,
  onDeleteCollection,
  onDeleteAsset,
  onRevealCollection,
}: StudioSidebarProps) {
  const { t } = useTranslation();
  const [modalMode, setModalMode] = useState<"create" | "rename" | null>(null);
  const [editingCol, setEditingCol] = useState<StudioCollection | null>(null);
  const [nameDraft, setNameDraft] = useState("");
  const [saving, setSaving] = useState(false);
  const [deleteTarget, setDeleteTarget] = useState<StudioCollection | null>(null);
  const [deleteAssetTarget, setDeleteAssetTarget] = useState<StudioAsset | null>(null);

  const openCreate = () => {
    setModalMode("create");
    setEditingCol(null);
    setNameDraft("");
  };

  const openRename = (col: StudioCollection) => {
    setModalMode("rename");
    setEditingCol(col);
    setNameDraft(col.name);
  };

  const handleSave = async () => {
    const trimmed = nameDraft.trim();
    if (!trimmed) return;
    setSaving(true);
    try {
      if (modalMode === "create") {
        await onCreateCollection(trimmed);
      } else if (modalMode === "rename" && editingCol) {
        await onRenameCollection(editingCol.id, trimmed);
      }
      setModalMode(null);
      setEditingCol(null);
    } finally {
      setSaving(false);
    }
  };

  const isScopeActive = (scope: string) => viewMode === "library" && libraryScope === scope;

  return (
    <aside className="flex w-60 shrink-0 flex-col border-r border-[var(--border-subtle)] bg-[var(--bg-surface)]">
      <div className="p-3">
        <button
          type="button"
          onClick={onNewCanvas}
          className="flex w-full items-center justify-center gap-2 rounded-lg bg-[var(--cta)] px-3 py-2 text-xs font-medium text-[var(--on-cta)] transition hover:bg-[var(--cta-hover)] cursor-pointer"
        >
          <Plus className="h-3.5 w-3.5" />
          <span>{t("studio.newCanvas")}</span>
        </button>
      </div>

      <div className="flex-1 overflow-y-auto px-3 pb-3 space-y-5">
        {/* Upper: Current Version Lineage */}
        <section>
          <div className="mb-2 flex items-center gap-1.5 px-1 text-[11px] font-medium uppercase tracking-wider text-[var(--text-muted)]">
            <History className="h-3.5 w-3.5" />
            <span>{t("studio.lineageTitle")}</span>
          </div>
          {lineage.length === 0 ? (
            <div className="rounded-lg border border-dashed border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-4 text-center text-xs text-[var(--text-muted)]">
              {t("studio.lineageEmpty")}
            </div>
          ) : (
            <ul className="space-y-1">
              {[...lineage].reverse().map((item) => {
                const active = viewMode === "canvas" && activeAssetId === item.id;
                const thumbUrl = resolveAssetUrl(item.thumbPath ?? item.filePath);
                return (
                  <li key={item.id} className="group relative">
                    <button
                      type="button"
                      onClick={() => onSelectLineageVersion(item)}
                      className={`flex w-full items-center gap-2.5 rounded-lg border px-2 py-1.5 pr-7 text-left transition cursor-pointer ${
                        active
                          ? "border-[var(--accent)] bg-[var(--accent-soft)]/50 text-[var(--text-primary)]"
                          : "border-transparent hover:bg-[var(--bg-muted)] text-[var(--text-secondary)]"
                      }`}
                    >
                      <div className="h-9 w-9 shrink-0 overflow-hidden rounded-md border border-[var(--border-subtle)] bg-[var(--bg-canvas)]">
                        {thumbUrl && (
                          <img
                            src={thumbUrl}
                            alt={`V${item.versionIndex}`}
                            className="h-full w-full object-cover"
                          />
                        )}
                      </div>
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1.5">
                          <span className="rounded bg-[var(--bg-well)] px-1 py-0.5 text-[10px] font-semibold tabular-nums text-[var(--text-primary)]">
                            V{item.versionIndex}
                          </span>
                          <span className="truncate text-xs font-medium text-[var(--text-primary)]">
                            {t(`studio.ops.${item.operation}`)}
                          </span>
                        </div>
                        <div className="truncate text-[10px] tabular-nums text-[var(--text-muted)]">
                          {item.width} x {item.height}
                        </div>
                      </div>
                    </button>
                    <button
                      type="button"
                      title={t("common.delete")}
                      aria-label={t("common.delete")}
                      onClick={(e) => {
                        e.stopPropagation();
                        setDeleteAssetTarget(item);
                      }}
                      className="absolute top-1/2 right-1.5 -translate-y-1/2 rounded p-1 text-[var(--text-muted)] opacity-0 transition hover:bg-red-500/15 hover:text-red-500 group-hover:opacity-100 cursor-pointer"
                    >
                      <Trash2 className="h-3 w-3" />
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </section>

        {/* Lower: Collections synced to real OS folders */}
        <section>
          <div className="mb-2 flex items-center justify-between px-1">
            <div className="flex items-center gap-1.5 text-[11px] font-medium uppercase tracking-wider text-[var(--text-muted)]">
              <Folder className="h-3.5 w-3.5" />
              <span>{t("studio.collectionsTitle")}</span>
            </div>
            <button
              type="button"
              onClick={openCreate}
              title={t("studio.createCollection")}
              aria-label={t("studio.createCollection")}
              className="rounded-md p-1 text-[var(--text-muted)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <FolderPlus className="h-3.5 w-3.5" />
            </button>
          </div>

          <ul className="space-y-0.5 text-xs">
            <li>
              <button
                type="button"
                onClick={() => void onOpenLibraryScope("all")}
                className={`flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 transition cursor-pointer ${
                  isScopeActive("all")
                    ? "bg-[var(--bg-muted)] font-medium text-[var(--text-primary)]"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)]/60"
                }`}
              >
                <span className="flex items-center gap-2">
                  <Layers className="h-3.5 w-3.5" />
                  <span>{t("studio.allAssets")}</span>
                </span>
                <span className="tabular-nums text-[var(--text-muted)]">{allAssetsCount}</span>
              </button>
            </li>
            <li>
              <button
                type="button"
                onClick={() => void onOpenLibraryScope("inbox")}
                className={`flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 transition cursor-pointer ${
                  isScopeActive("inbox")
                    ? "bg-[var(--bg-muted)] font-medium text-[var(--text-primary)]"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)]/60"
                }`}
              >
                <span className="flex items-center gap-2">
                  <Folder className="h-3.5 w-3.5" />
                  <span>{t("studio.inbox")}</span>
                </span>
                <span className="tabular-nums text-[var(--text-muted)]">{inboxCount}</span>
              </button>
            </li>
            <li>
              <button
                type="button"
                onClick={() => void onOpenLibraryScope("favorites")}
                className={`flex w-full items-center justify-between rounded-lg px-2.5 py-1.5 transition cursor-pointer ${
                  isScopeActive("favorites")
                    ? "bg-[var(--bg-muted)] font-medium text-[var(--text-primary)]"
                    : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)]/60"
                }`}
              >
                <span className="flex items-center gap-2">
                  <Star className="h-3.5 w-3.5" />
                  <span>{t("studio.favorites")}</span>
                </span>
                <span className="tabular-nums text-[var(--text-muted)]">{favoritesCount}</span>
              </button>
            </li>
          </ul>

          {collections.length > 0 && (
            <ul className="mt-2 space-y-0.5 border-t border-[var(--border-subtle)] pt-2 text-xs">
              {collections.map((col) => (
                <li
                  key={col.id}
                  className={`group flex items-center gap-1 rounded-lg px-2 py-1.5 transition ${
                    isScopeActive(col.id)
                      ? "bg-[var(--bg-muted)] font-medium text-[var(--text-primary)]"
                      : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)]/60"
                  }`}
                >
                  <button
                    type="button"
                    onClick={() => void onOpenLibraryScope(col.id)}
                    className="flex min-w-0 flex-1 items-center gap-2 text-left cursor-pointer"
                  >
                    <FolderOpen className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                    <span className="truncate">{col.name}</span>
                  </button>
                  <span className="tabular-nums text-[var(--text-muted)] group-hover:hidden">
                    {col.assetCount}
                  </span>
                  <div className="hidden items-center gap-0.5 group-hover:flex">
                    <button
                      type="button"
                      onClick={() => onRevealCollection(col.id)}
                      title={t("studio.openFolder")}
                      className="rounded p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                      <FolderOpen className="h-3 w-3" />
                    </button>
                    <button
                      type="button"
                      onClick={() => openRename(col)}
                      title={t("studio.renameCollection")}
                      className="rounded p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] cursor-pointer"
                    >
                      <Pencil className="h-3 w-3" />
                    </button>
                    <button
                      type="button"
                      onClick={() => setDeleteTarget(col)}
                      title={t("common.delete")}
                      className="rounded p-0.5 text-[var(--text-muted)] hover:bg-red-500/15 hover:text-red-500 cursor-pointer"
                    >
                      <Trash2 className="h-3 w-3" />
                    </button>
                  </div>
                </li>
              ))}
            </ul>
          )}
        </section>
      </div>

      {/* Create / Rename Collection Modal */}
      <Modal
        open={modalMode !== null}
        title={
          modalMode === "create"
            ? t("studio.createCollection")
            : t("studio.renameCollection")
        }
        onClose={() => setModalMode(null)}
        closeLabel={t("common.close")}
      >
        <div className="space-y-4">
          <label className="block space-y-1.5 text-xs">
            <span className="text-[var(--text-secondary)]">{t("studio.collectionName")}</span>
            <input
              type="text"
              value={nameDraft}
              onChange={(e) => setNameDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") void handleSave();
              }}
              placeholder={t("studio.collectionNamePlaceholder")}
              autoFocus
              className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm text-[var(--text-primary)] outline-none focus:border-[var(--accent)]"
            />
          </label>
          <p className="text-xs text-[var(--text-muted)]">{t("studio.collectionFolderHint")}</p>
          <div className="flex justify-end gap-2">
            <Button variant="secondary" onClick={() => setModalMode(null)}>
              {t("common.cancel")}
            </Button>
            <Button disabled={!nameDraft.trim() || saving} onClick={() => void handleSave()}>
              {t("common.save")}
            </Button>
          </div>
        </div>
      </Modal>

      {/* Delete Collection Confirmation Modal */}
      <Modal
        open={deleteTarget !== null}
        title={t("studio.deleteCollectionTitle")}
        onClose={() => setDeleteTarget(null)}
        closeLabel={t("common.close")}
      >
        <div className="space-y-4">
          <p className="text-sm text-[var(--text-secondary)]">
            {t("studio.deleteCollectionDesc", { name: deleteTarget?.name ?? "" })}
          </p>
          <div className="flex justify-end gap-2">
            <Button variant="secondary" onClick={() => setDeleteTarget(null)}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="danger"
              onClick={async () => {
                if (deleteTarget) {
                  await onDeleteCollection(deleteTarget.id);
                }
                setDeleteTarget(null);
              }}
            >
              {t("common.delete")}
            </Button>
          </div>
        </div>
      </Modal>

      {/* Delete Asset Version Confirmation Modal */}
      <Modal
        open={deleteAssetTarget !== null}
        title={t("studio.deleteAssetTitle")}
        onClose={() => setDeleteAssetTarget(null)}
        closeLabel={t("common.close")}
      >
        <div className="space-y-4">
          <p className="text-sm text-[var(--text-secondary)]">
            {t("studio.deleteAssetDesc")}
          </p>
          <div className="flex justify-end gap-2">
            <Button variant="secondary" onClick={() => setDeleteAssetTarget(null)}>
              {t("common.cancel")}
            </Button>
            <Button
              variant="danger"
              onClick={async () => {
                const target = deleteAssetTarget;
                setDeleteAssetTarget(null);
                if (target) await onDeleteAsset(target.id);
              }}
            >
              {t("common.delete")}
            </Button>
          </div>
        </div>
      </Modal>
    </aside>
  );
}
