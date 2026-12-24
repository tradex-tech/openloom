import { useEffect, useState, type DragEvent } from "react";
import { useTranslation } from "react-i18next";
import {
  Check,
  ChevronDown,
  ChevronRight,
  Folder,
  FolderInput,
  FolderOpen,
  FolderPlus,
  MessageSquarePlus,
  Pencil,
  Plus,
  Trash2,
} from "lucide-react";
import { Button } from "@/core/components/Button";
import { Modal } from "@/core/components/Modal";
import type { Conversation, Project } from "@/core/types/ipc";

interface ChatSidebarProps {
  projects: Project[];
  conversations: Conversation[];
  activeConversationId: string | null;
  onSelectConversation: (id: string) => void;
  onCreateConversation: (projectId?: string) => void;
  onDeleteConversation: (id: string) => void;
  onMoveConversation: (conversationId: string, projectId: string | null) => void;
  onCreateProject: (name: string, systemPrompt?: string) => Promise<Project | null>;
  onUpdateProject: (
    id: string,
    patch: { name?: string | null; systemPrompt?: string | null },
  ) => Promise<void>;
  onDeleteProject: (id: string) => Promise<void>;
}

const UNGROUPED_DROP_KEY = "__ungrouped__";

export function ChatSidebar({
  projects,
  conversations,
  activeConversationId,
  onSelectConversation,
  onCreateConversation,
  onDeleteConversation,
  onMoveConversation,
  onCreateProject,
  onUpdateProject,
  onDeleteProject,
}: ChatSidebarProps) {
  const { t } = useTranslation();
  const [expandedIds, setExpandedIds] = useState<Record<string, boolean>>({});
  const [moveMenuConvId, setMoveMenuConvId] = useState<string | null>(null);
  const [dragConvId, setDragConvId] = useState<string | null>(null);
  const [dropTargetKey, setDropTargetKey] = useState<string | null>(null);

  const [projectModalMode, setProjectModalMode] = useState<"create" | "edit" | null>(null);
  const [editingProject, setEditingProject] = useState<Project | null>(null);
  const [nameDraft, setNameDraft] = useState("");
  const [promptDraft, setPromptDraft] = useState("");
  const [savingProject, setSavingProject] = useState(false);

  const [deleteTarget, setDeleteTarget] = useState<Project | null>(null);

  const activeConv = conversations.find((c) => c.id === activeConversationId) ?? null;

  // Auto-expand the active conversation's parent project.
  useEffect(() => {
    const pid = activeConv?.projectId;
    if (pid) {
      setExpandedIds((prev) => (prev[pid] ? prev : { ...prev, [pid]: true }));
    }
  }, [activeConv?.projectId]);

  const toggleProject = (id: string) => {
    setExpandedIds((prev) => ({ ...prev, [id]: !prev[id] }));
  };

  const openCreateModal = () => {
    setProjectModalMode("create");
    setEditingProject(null);
    setNameDraft("");
    setPromptDraft("");
  };

  const openEditModal = (project: Project) => {
    setProjectModalMode("edit");
    setEditingProject(project);
    setNameDraft(project.name);
    setPromptDraft(project.systemPrompt ?? "");
  };

  const handleSaveProject = async () => {
    const trimmed = nameDraft.trim();
    if (!trimmed) return;
    setSavingProject(true);
    try {
      if (projectModalMode === "create") {
        const created = await onCreateProject(trimmed, promptDraft.trim() || undefined);
        if (created) {
          setExpandedIds((prev) => ({ ...prev, [created.id]: true }));
        }
      } else if (projectModalMode === "edit" && editingProject) {
        await onUpdateProject(editingProject.id, {
          name: trimmed,
          systemPrompt: promptDraft.trim() || "",
        });
      }
      setProjectModalMode(null);
      setEditingProject(null);
    } finally {
      setSavingProject(false);
    }
  };

  const handleConfirmDeleteProject = async () => {
    if (!deleteTarget) return;
    await onDeleteProject(deleteTarget.id);
    setDeleteTarget(null);
  };

  const handleDragStart = (e: DragEvent<HTMLDivElement>, convId: string) => {
    setDragConvId(convId);
    e.dataTransfer.setData("text/plain", convId);
    e.dataTransfer.effectAllowed = "move";
  };

  const handleDragOver = (e: DragEvent<HTMLElement>, key: string) => {
    if (!dragConvId) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "move";
    if (dropTargetKey !== key) setDropTargetKey(key);
  };

  const handleDrop = (e: DragEvent<HTMLElement>, projectId: string | null) => {
    e.preventDefault();
    const convId = dragConvId || e.dataTransfer.getData("text/plain");
    setDragConvId(null);
    setDropTargetKey(null);
    if (!convId) return;
    const conv = conversations.find((c) => c.id === convId);
    if (!conv || (conv.projectId ?? null) === projectId) return;
    onMoveConversation(convId, projectId);
    if (projectId) {
      setExpandedIds((prev) => ({ ...prev, [projectId]: true }));
    }
  };

  const ungrouped = conversations.filter((c) => !c.projectId);

  const renderConversationRow = (conv: Conversation) => {
    const active = conv.id === activeConversationId;
    const menuOpen = moveMenuConvId === conv.id;
    return (
      <div key={conv.id} className="relative">
        <div
          draggable
          onDragStart={(e) => handleDragStart(e, conv.id)}
          onDragEnd={() => {
            setDragConvId(null);
            setDropTargetKey(null);
          }}
          className={`group flex items-center justify-between gap-1 rounded-xl px-2.5 py-1.5 text-xs transition ${
            active
              ? "bg-[var(--bg-muted)] font-semibold text-[var(--text-primary)]"
              : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)]/60 hover:text-[var(--text-primary)]"
          } ${dragConvId === conv.id ? "opacity-50" : ""}`}
        >
          <button
            type="button"
            onClick={() => onSelectConversation(conv.id)}
            className="min-w-0 flex-1 truncate text-left cursor-pointer"
          >
            {conv.title}
          </button>

          <div className="flex shrink-0 items-center gap-0.5 opacity-0 transition group-hover:opacity-100">
            {projects.length > 0 && (
              <button
                type="button"
                onClick={(e) => {
                  e.stopPropagation();
                  setMoveMenuConvId(menuOpen ? null : conv.id);
                }}
                title={t("chat.projects.moveToProject")}
                aria-label={t("chat.projects.moveToProject")}
                className="rounded-md p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <FolderInput className="h-3 w-3" />
              </button>
            )}
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                onDeleteConversation(conv.id);
              }}
              aria-label={t("common.delete")}
              className="rounded-md p-0.5 text-[var(--text-muted)] hover:text-red-500 cursor-pointer"
            >
              <Trash2 className="h-3 w-3" />
            </button>
          </div>
        </div>

        {/* Inline compact move menu */}
        {menuOpen && (
          <div className="bento-card absolute right-1 top-full z-30 mt-1 w-48 space-y-0.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-1.5 text-xs shadow-xl">
            <button
              type="button"
              onClick={() => {
                onMoveConversation(conv.id, null);
                setMoveMenuConvId(null);
              }}
              className="flex w-full items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-left text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <span className="truncate">{t("chat.projects.moveToUngrouped")}</span>
              {!conv.projectId && <Check className="h-3 w-3 shrink-0 text-[var(--accent)]" />}
            </button>
            {projects.map((p) => (
              <button
                key={p.id}
                type="button"
                onClick={() => {
                  onMoveConversation(conv.id, p.id);
                  setExpandedIds((prev) => ({ ...prev, [p.id]: true }));
                  setMoveMenuConvId(null);
                }}
                className="flex w-full items-center justify-between gap-2 rounded-lg px-2 py-1.5 text-left text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <span className="truncate">{p.name}</span>
                {conv.projectId === p.id && (
                  <Check className="h-3 w-3 shrink-0 text-[var(--accent)]" />
                )}
              </button>
            ))}
          </div>
        )}
      </div>
    );
  };

  return (
    <aside className="flex w-60 shrink-0 flex-col border-r border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3 py-3">
      {/* Top action row */}
      <div className="mb-3 flex items-center gap-1.5">
        <Button
          variant="primary"
          size="sm"
          className="min-w-0 flex-1 justify-center"
          onClick={() => onCreateConversation(activeConv?.projectId ?? undefined)}
        >
          <MessageSquarePlus className="h-3.5 w-3.5 shrink-0" />
          <span className="truncate">{t("chat.newChat")}</span>
        </Button>
        <button
          type="button"
          onClick={openCreateModal}
          title={t("chat.projects.newProject")}
          aria-label={t("chat.projects.newProject")}
          className="inline-flex h-8 w-8 shrink-0 items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] cursor-pointer"
        >
          <FolderPlus className="h-3.5 w-3.5" />
        </button>
      </div>

      {/* Scrollable projects & conversations */}
      <div
        className="min-h-0 flex-1 space-y-3 overflow-y-auto pr-0.5"
        onClick={() => {
          if (moveMenuConvId) setMoveMenuConvId(null);
        }}
      >
        {/* Projects Section */}
        {projects.length > 0 && (
          <div className="space-y-1">
            <div className="px-2 text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              {t("chat.projects.projectsHeader")}
            </div>

            {projects.map((project) => {
              const items = conversations.filter((c) => c.projectId === project.id);
              const expanded = Boolean(expandedIds[project.id]);
              const isDropOver = dropTargetKey === project.id;
              return (
                <div
                  key={project.id}
                  onDragOver={(e) => handleDragOver(e, project.id)}
                  onDragLeave={() => {
                    if (dropTargetKey === project.id) setDropTargetKey(null);
                  }}
                  onDrop={(e) => handleDrop(e, project.id)}
                  className={`rounded-xl transition ${
                    isDropOver
                      ? "bg-[var(--accent-soft)] ring-1 ring-[var(--accent)]"
                      : ""
                  }`}
                >
                  <div className="group flex items-center gap-1 rounded-xl px-1.5 py-1.5 text-xs text-[var(--text-primary)] hover:bg-[var(--bg-muted)]/60">
                    <button
                      type="button"
                      onClick={() => toggleProject(project.id)}
                      className="flex min-w-0 flex-1 items-center gap-1.5 text-left cursor-pointer"
                    >
                      {expanded ? (
                        <ChevronDown className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                      ) : (
                        <ChevronRight className="h-3 w-3 shrink-0 text-[var(--text-muted)]" />
                      )}
                      {expanded ? (
                        <FolderOpen className="h-3.5 w-3.5 shrink-0 text-[var(--accent)]" />
                      ) : (
                        <Folder className="h-3.5 w-3.5 shrink-0 text-[var(--text-muted)]" />
                      )}
                      <span className="min-w-0 flex-1 truncate font-medium">{project.name}</span>
                      <span className="shrink-0 rounded-full bg-[var(--bg-muted)] px-1.5 text-[10px] tabular-nums text-[var(--text-muted)] group-hover:hidden">
                        {items.length}
                      </span>
                    </button>

                    <div className="hidden shrink-0 items-center gap-0.5 group-hover:flex">
                      <button
                        type="button"
                        onClick={() => {
                          setExpandedIds((prev) => ({ ...prev, [project.id]: true }));
                          onCreateConversation(project.id);
                        }}
                        title={t("chat.projects.newChatInProject")}
                        aria-label={t("chat.projects.newChatInProject")}
                        className="rounded-md p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] cursor-pointer"
                      >
                        <Plus className="h-3 w-3" />
                      </button>
                      <button
                        type="button"
                        onClick={() => openEditModal(project)}
                        title={t("chat.projects.editProject")}
                        aria-label={t("chat.projects.editProject")}
                        className="rounded-md p-0.5 text-[var(--text-muted)] hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] cursor-pointer"
                      >
                        <Pencil className="h-3 w-3" />
                      </button>
                      <button
                        type="button"
                        onClick={() => setDeleteTarget(project)}
                        title={t("chat.projects.deleteProject")}
                        aria-label={t("chat.projects.deleteProject")}
                        className="rounded-md p-0.5 text-[var(--text-muted)] hover:text-red-500 cursor-pointer"
                      >
                        <Trash2 className="h-3 w-3" />
                      </button>
                    </div>
                  </div>

                  {expanded && (
                    <div className="ml-3.5 space-y-0.5 border-l border-[var(--border-subtle)] pl-2 pt-0.5 pb-1">
                      {items.length === 0 ? (
                        <p className="px-2 py-1 text-[11px] text-[var(--text-muted)]">
                          {t("chat.projects.emptyProject")}
                        </p>
                      ) : (
                        items.map(renderConversationRow)
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}

        {/* Ungrouped / General Section */}
        <div
          onDragOver={(e) => handleDragOver(e, UNGROUPED_DROP_KEY)}
          onDragLeave={() => {
            if (dropTargetKey === UNGROUPED_DROP_KEY) setDropTargetKey(null);
          }}
          onDrop={(e) => handleDrop(e, null)}
          className={`space-y-0.5 rounded-xl transition ${
            dropTargetKey === UNGROUPED_DROP_KEY
              ? "bg-[var(--accent-soft)] ring-1 ring-[var(--accent)]"
              : ""
          }`}
        >
          {projects.length > 0 && (
            <div className="px-2 pb-0.5 text-[10px] font-semibold uppercase tracking-wider text-[var(--text-muted)]">
              {t("chat.projects.ungroupedHeader")}
            </div>
          )}

          {conversations.length === 0 ? (
            <p className="px-2 py-8 text-center text-xs text-[var(--text-muted)]">
              {t("chat.noConversations")}
            </p>
          ) : (
            ungrouped.map(renderConversationRow)
          )}
        </div>
      </div>

      <div className="mt-2 border-t border-[var(--border-subtle)] px-2 pt-2 text-[10px] text-[var(--text-muted)]">
        {t("chat.sidebarHint")}
      </div>

      {/* Create / Edit Project Modal */}
      <Modal
        open={projectModalMode !== null}
        onClose={() => {
          setProjectModalMode(null);
          setEditingProject(null);
        }}
        closeLabel={t("common.close")}
        title={
          projectModalMode === "edit"
            ? t("chat.projects.editProject")
            : t("chat.projects.newProject")
        }
      >
        <div className="space-y-4 text-xs">
          <label className="block space-y-1.5">
            <span className="font-medium text-[var(--text-secondary)]">
              {t("chat.projects.projectName")}
            </span>
            <input
              type="text"
              autoFocus
              value={nameDraft}
              onChange={(e) => setNameDraft(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter" && nameDraft.trim()) {
                  void handleSaveProject();
                }
              }}
              placeholder={t("chat.projects.projectNamePlaceholder")}
              className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm outline-none focus:border-[var(--accent)]"
            />
          </label>

          <label className="block space-y-1.5">
            <span className="font-medium text-[var(--text-secondary)]">
              {t("chat.projects.projectPrompt")}
            </span>
            <textarea
              rows={3}
              value={promptDraft}
              onChange={(e) => setPromptDraft(e.target.value)}
              placeholder={t("chat.projects.projectPromptPlaceholder")}
              className="w-full resize-none rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-xs outline-none focus:border-[var(--accent)]"
            />
          </label>

          <div className="flex justify-end gap-2">
            <Button
              size="sm"
              onClick={() => {
                setProjectModalMode(null);
                setEditingProject(null);
              }}
            >
              {t("common.cancel")}
            </Button>
            <Button
              size="sm"
              variant="primary"
              disabled={!nameDraft.trim() || savingProject}
              onClick={() => void handleSaveProject()}
            >
              {t("common.save")}
            </Button>
          </div>
        </div>
      </Modal>

      {/* Delete Project Confirmation Modal */}
      <Modal
        open={deleteTarget !== null}
        onClose={() => setDeleteTarget(null)}
        closeLabel={t("common.close")}
        title={t("chat.projects.deleteProject")}
      >
        <div className="space-y-4 text-sm">
          <p className="text-[var(--text-secondary)]">
            {t("chat.projects.deleteProjectConfirm", { name: deleteTarget?.name ?? "" })}
          </p>
          <div className="flex justify-end gap-2">
            <Button size="sm" onClick={() => setDeleteTarget(null)}>
              {t("common.cancel")}
            </Button>
            <Button
              size="sm"
              variant="danger"
              onClick={() => void handleConfirmDeleteProject()}
            >
              {t("common.delete")}
            </Button>
          </div>
        </div>
      </Modal>
    </aside>
  );
}
