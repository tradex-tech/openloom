import { useEffect, useRef, useState } from "react";
import { useTranslation } from "react-i18next";
import {
  ArrowDown,
  Send,
  SlidersHorizontal,
  Sparkles,
  Square,
  Terminal,
  Zap,
} from "lucide-react";
import { Button } from "@/core/components/Button";
import { BarcodeTickMeter } from "@/core/components/TelemetryWidgets";
import { OnboardingBanner } from "@/features/onboarding/OnboardingBanner";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";
import { ChatSidebar } from "./ChatSidebar";
import { EngineLogDrawer } from "./EngineLogDrawer";
import { MessageBubble } from "./MessageBubble";
import { SamplingPopover } from "./SamplingPopover";
import { useChatStore } from "./useChatStore";

interface ChatPageProps {
  sidebarOpen: boolean;
  onNavigate?: (id: "models" | "hardware") => void;
  onOpenLauncher: () => void;
}

export function ChatPage({ sidebarOpen, onNavigate, onOpenLauncher }: ChatPageProps) {
  const { t } = useTranslation();
  const [input, setInput] = useState("");
  const [showSampling, setShowSampling] = useState(false);
  const [showLogs, setShowLogs] = useState(false);
  const [showJumpBtn, setShowJumpBtn] = useState(false);

  const scrollRef = useRef<HTMLDivElement>(null);
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  const stickToBottomRef = useRef(true);

  const runtimeStatus = useRuntimeStore((s) => s.status);
  const {
    projects,
    conversations,
    activeConversationId,
    messages,
    streamingRequestId,
    streamingContent,
    streamingThinking,
    samplingOverrides,
    error,
    setSamplingOverrides,
    loadProjects,
    createProject,
    updateProject,
    deleteProject,
    moveConversationToProject,
    loadConversations,
    selectConversation,
    createConversation,
    updateConversation,
    deleteConversation,
    deleteMessage,
    sendMessage,
    regenerateLast,
    abort,
    initListeners,
  } = useChatStore();

  useEffect(() => {
    void loadProjects();
    void loadConversations();
    let cleanup: (() => void) | undefined;
    void initListeners().then((fn) => {
      cleanup = fn;
    });
    return () => {
      cleanup?.();
    };
  }, [initListeners, loadConversations, loadProjects]);

  // Esc aborts active streaming generation (when drawers/popovers are closed).
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && streamingRequestId && !showLogs && !showSampling) {
        e.preventDefault();
        void abort();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [abort, showLogs, showSampling, streamingRequestId]);

  // Smart auto-scroll pauses when user scrolls up to read history.
  useEffect(() => {
    const el = scrollRef.current;
    if (!el || !stickToBottomRef.current) return;
    el.scrollTop = el.scrollHeight;
  }, [messages.length, streamingContent, streamingThinking]);

  // Auto-grow composer height up to ~160px.
  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight, 160)}px`;
  }, [input]);

  const handleScroll = () => {
    const el = scrollRef.current;
    if (!el) return;
    const distanceFromBottom = el.scrollHeight - el.scrollTop - el.clientHeight;
    const atBottom = distanceFromBottom < 80;
    stickToBottomRef.current = atBottom;
    setShowJumpBtn(!atBottom);
  };

  const jumpToBottom = () => {
    const el = scrollRef.current;
    if (!el) return;
    stickToBottomRef.current = true;
    setShowJumpBtn(false);
    el.scrollTo({ top: el.scrollHeight, behavior: "smooth" });
  };

  const handleSend = () => {
    if (!input.trim() || streamingRequestId) return;
    const text = input;
    setInput("");
    stickToBottomRef.current = true;
    void sendMessage(text);
  };

  const activeConv = conversations.find((c) => c.id === activeConversationId) ?? null;
  const activeProject = activeConv?.projectId
    ? projects.find((p) => p.id === activeConv.projectId) ?? null
    : null;
  const isRunning = runtimeStatus.state === "running";
  const lastAssistantIdx = (() => {
    for (let i = messages.length - 1; i >= 0; i -= 1) {
      if (messages[i].role === "assistant") return i;
    }
    return -1;
  })();

  const plan = runtimeStatus.plan;
  const gpuRatio =
    plan && plan.totalSystemRamBytes > 0
      ? Math.min(1, plan.estimatedGpuBytes / plan.totalSystemRamBytes)
      : 0;
  const ramRatio =
    plan && plan.totalSystemRamBytes > 0
      ? Math.min(1, plan.estimatedRamBytes / plan.totalSystemRamBytes)
      : 0;

  return (
    <div className="flex h-full min-h-0 overflow-hidden bg-[var(--bg-canvas)]">
      {/* Single Collapsible Session Sidebar with Projects / Groups */}
      {sidebarOpen && (
        <ChatSidebar
          projects={projects}
          conversations={conversations}
          activeConversationId={activeConversationId}
          onSelectConversation={(id) => void selectConversation(id)}
          onCreateConversation={(projectId) =>
            void createConversation(undefined, undefined, projectId)
          }
          onDeleteConversation={(id) => void deleteConversation(id)}
          onMoveConversation={(convId, projectId) =>
            void moveConversationToProject(convId, projectId)
          }
          onCreateProject={createProject}
          onUpdateProject={updateProject}
          onDeleteProject={deleteProject}
        />
      )}

      {/* Main Zero-Occlusion Chat Column */}
      <div className="relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        {/* Scrollable Message Viewport */}
        <div
          ref={scrollRef}
          onScroll={handleScroll}
          className="min-h-0 flex-1 overflow-y-auto px-4 py-6 sm:px-6"
        >
          <div className="mx-auto flex w-full max-w-[780px] flex-col gap-5">
            {onNavigate && <OnboardingBanner onNavigate={onNavigate} />}

            {messages.length === 0 && !streamingRequestId ? (
              <div className="flex flex-col items-center justify-center py-16 text-center sm:py-24">
                <div className="mb-4 flex h-12 w-12 items-center justify-center rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] shadow-xs">
                  <Sparkles className="h-5 w-5 text-[var(--accent)]" />
                </div>
                <h1 className="text-xl font-semibold tracking-tight text-[var(--text-primary)]">
                  {isRunning
                    ? runtimeStatus.activeModelName ?? t("chat.emptyReadyTitle")
                    : t("chat.emptyIdleTitle")}
                </h1>
                <p className="mt-2 max-w-md text-sm text-[var(--text-muted)]">
                  {isRunning ? t("chat.emptyReadyDesc") : t("chat.noModelBanner")}
                </p>
                {!isRunning && (
                  <div className="mt-5 flex flex-wrap items-center justify-center gap-2">
                    <Button variant="primary" size="sm" onClick={onOpenLauncher}>
                      <Zap className="h-3.5 w-3.5" />
                      {t("chat.openLauncherBtn")}
                    </Button>
                    {onNavigate && (
                      <Button size="sm" onClick={() => onNavigate("models")}>
                        {t("chat.onboardingActionModel")}
                      </Button>
                    )}
                  </div>
                )}
              </div>
            ) : (
              messages.map((m, idx) => (
                <MessageBubble
                  key={m.id}
                  role={m.role}
                  content={m.content}
                  thinkingContent={m.thinkingContent}
                  metrics={m.metrics}
                  canRegenerate={idx === lastAssistantIdx && !streamingRequestId && isRunning}
                  onRegenerate={() => void regenerateLast()}
                  onDelete={() => void deleteMessage(m.id)}
                />
              ))
            )}

            {streamingRequestId && (
              <MessageBubble
                role="assistant"
                content={streamingContent}
                thinkingContent={streamingThinking}
                streaming
              />
            )}

            {error && (
              <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-3 text-xs text-red-700 dark:text-red-300">
                {t(`errors.${error}`, { defaultValue: error })}
              </div>
            )}
          </div>
        </div>

        {/* Floating Jump-to-Bottom Pill */}
        {showJumpBtn && (
          <button
            type="button"
            onClick={jumpToBottom}
            className="bento-card absolute bottom-36 left-1/2 z-20 flex -translate-x-1/2 items-center gap-1.5 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-surface)] px-3.5 py-1.5 text-xs font-medium text-[var(--text-primary)] transition hover:bg-[var(--bg-muted)] cursor-pointer"
          >
            <ArrowDown className="h-3.5 w-3.5" />
            <span>{t("chat.jumpToBottom")}</span>
          </button>
        )}

        {/* Pinned Bottom Composer Surface */}
        <div className="shrink-0 px-4 pb-4 pt-2 sm:px-6">
          <div className="relative mx-auto w-full max-w-[780px]">
            {/* Tier-2 Upward Floating Sampling Popover */}
            <SamplingPopover
              open={showSampling}
              onClose={() => setShowSampling(false)}
              conversation={activeConv}
              inheritedProjectPrompt={activeProject?.systemPrompt ?? null}
              overrides={samplingOverrides}
              onChangeOverrides={setSamplingOverrides}
              onSaveSystemPrompt={async (sys) => {
                if (!activeConv) return;
                await updateConversation(activeConv.id, { systemPrompt: sys });
              }}
            />

            <div className="bento-card rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-3 transition focus-within:border-[var(--accent)]/60">
              <textarea
                ref={textareaRef}
                rows={1}
                value={input}
                onChange={(e) => setInput(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && !e.shiftKey) {
                    e.preventDefault();
                    handleSend();
                  }
                }}
                placeholder={
                  isRunning ? t("chat.placeholder") : t("chat.placeholderIdle")
                }
                className="max-h-40 min-h-[40px] w-full resize-none bg-transparent px-1.5 py-1 text-sm leading-relaxed text-[var(--text-primary)] outline-none placeholder:text-[var(--text-muted)]"
              />

              {/* Compact Inline Toolbar */}
              <div className="mt-2 flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-2">
                <div className="flex flex-wrap items-center gap-1.5">
                  <button
                    type="button"
                    onClick={() => setShowSampling((v) => !v)}
                    className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium transition cursor-pointer ${
                      showSampling
                        ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                        : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)]"
                    }`}
                  >
                    <SlidersHorizontal className="h-3.5 w-3.5" />
                    <span>{t("chat.sampling")}</span>
                  </button>

                  <button
                    type="button"
                    onClick={() => setShowLogs(true)}
                    className={`inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-xs font-medium transition cursor-pointer ${
                      showLogs
                        ? "bg-[var(--accent-soft)] text-[var(--accent)]"
                        : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)]"
                    }`}
                  >
                    <Terminal className="h-3.5 w-3.5" />
                    <span>{t("chat.engineLogs")}</span>
                  </button>

                  {isRunning && plan && (
                    <button
                      type="button"
                      onClick={onOpenLauncher}
                      title={t("shell.openRuntimeDrawer")}
                      className="hidden items-center gap-2 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-1 text-[11px] text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] sm:inline-flex cursor-pointer"
                    >
                      <div className="w-12">
                        <BarcodeTickMeter
                          ticks={12}
                          heightClass="h-2.5"
                          segments={[
                            { ratio: gpuRatio, color: "var(--accent-sky)" },
                            { ratio: ramRatio, color: "var(--accent-amber)" },
                          ]}
                        />
                      </div>
                      <span className="font-mono tabular-nums">
                        {plan.contextLength >= 1024
                          ? `${Math.round(plan.contextLength / 1024)}K`
                          : plan.contextLength}
                      </span>
                    </button>
                  )}
                </div>

                <div className="flex items-center gap-2">
                  <span className="hidden text-[11px] text-[var(--text-muted)] md:inline">
                    {t("chat.composerHint")}
                  </span>
                  {streamingRequestId ? (
                    <Button variant="danger" size="sm" onClick={() => void abort()}>
                      <Square className="h-3.5 w-3.5" />
                      {t("chat.abort")}
                    </Button>
                  ) : (
                    <Button
                      variant="primary"
                      size="sm"
                      disabled={!input.trim()}
                      onClick={handleSend}
                    >
                      <Send className="h-3.5 w-3.5" />
                      {t("chat.send")}
                    </Button>
                  )}
                </div>
              </div>
            </div>
          </div>
        </div>

        {/* Right Slide-Over Engine Logs Drawer */}
        <EngineLogDrawer open={showLogs} onClose={() => setShowLogs(false)} />
      </div>
    </div>
  );
}
