import { create } from "zustand";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type {
  ChatMetrics,
  Conversation,
  MessageRecord,
  Project,
  SamplingOverrides,
} from "@/core/types/ipc";

interface ChatTokenEvent {
  requestId: string;
  deltaContent: string;
  deltaThinking: string;
}

interface ChatDoneEvent {
  requestId: string;
  messageId: string;
  metrics: ChatMetrics;
}

interface ChatErrorEvent {
  requestId: string;
  error: { code: string; message: string };
}

interface ChatStoreState {
  projects: Project[];
  conversations: Conversation[];
  activeConversationId: string | null;
  messages: MessageRecord[];
  streamingRequestId: string | null;
  streamingContent: string;
  streamingThinking: string;
  samplingOverrides: SamplingOverrides;
  error: string | null;
  setSamplingOverrides: (next: SamplingOverrides) => void;
  loadProjects: () => Promise<void>;
  createProject: (name: string, systemPrompt?: string) => Promise<Project | null>;
  updateProject: (
    id: string,
    patch: { name?: string | null; systemPrompt?: string | null },
  ) => Promise<void>;
  deleteProject: (id: string) => Promise<void>;
  moveConversationToProject: (
    conversationId: string,
    projectId: string | null,
  ) => Promise<void>;
  loadConversations: () => Promise<void>;
  selectConversation: (id: string) => Promise<void>;
  createConversation: (
    title?: string,
    modelId?: string,
    projectId?: string,
  ) => Promise<Conversation | null>;
  updateConversation: (
    id: string,
    patch: { title?: string | null; systemPrompt?: string | null },
  ) => Promise<void>;
  deleteConversation: (id: string) => Promise<void>;
  deleteMessage: (messageId: string) => Promise<void>;
  sendMessage: (content: string) => Promise<void>;
  regenerateLast: () => Promise<void>;
  abort: () => Promise<void>;
  initListeners: () => Promise<() => void>;
}

export const useChatStore = create<ChatStoreState>((set, get) => ({
  projects: [],
  conversations: [],
  activeConversationId: null,
  messages: [],
  streamingRequestId: null,
  streamingContent: "",
  streamingThinking: "",
  samplingOverrides: {},
  error: null,

  setSamplingOverrides: (next) => set({ samplingOverrides: next }),

  loadProjects: async () => {
    try {
      const list = await tauriClient.listProjects();
      set({ projects: list });
    } catch {
      // ignore outside Tauri
    }
  },

  createProject: async (name, systemPrompt) => {
    const trimmed = name.trim();
    if (!trimmed) return null;
    try {
      const proj = await tauriClient.createProject(trimmed, systemPrompt);
      set((s) => ({ projects: [proj, ...s.projects] }));
      return proj;
    } catch {
      return null;
    }
  },

  updateProject: async (id, patch) => {
    try {
      const updated = await tauriClient.updateProject({
        projectId: id,
        name: patch.name,
        systemPrompt: patch.systemPrompt,
      });
      set((s) => ({
        projects: s.projects.map((p) => (p.id === id ? updated : p)),
      }));
    } catch {
      // ignore
    }
  },

  deleteProject: async (id) => {
    try {
      await tauriClient.deleteProject(id);
      set((s) => ({
        projects: s.projects.filter((p) => p.id !== id),
        conversations: s.conversations.map((c) =>
          c.projectId === id ? { ...c, projectId: null } : c,
        ),
      }));
    } catch {
      // ignore
    }
  },

  moveConversationToProject: async (conversationId, projectId) => {
    try {
      const updated = await tauriClient.moveConversationToProject(conversationId, projectId);
      set((s) => ({
        conversations: s.conversations.map((c) => (c.id === conversationId ? updated : c)),
      }));
    } catch {
      // ignore
    }
  },

  loadConversations: async () => {
    try {
      const list = await tauriClient.listConversations();
      set({ conversations: list });
      if (list.length > 0 && !get().activeConversationId) {
        await get().selectConversation(list[0].id);
      }
    } catch {
      // ignore outside Tauri
    }
  },

  selectConversation: async (id) => {
    set({ activeConversationId: id, error: null });
    try {
      const messages = await tauriClient.getMessages(id);
      set({ messages });
    } catch {
      set({ messages: [] });
    }
  },

  createConversation: async (title, modelId, projectId) => {
    try {
      const conv = await tauriClient.createConversation(title, modelId, undefined, projectId);
      set((s) => ({
        conversations: [conv, ...s.conversations],
        activeConversationId: conv.id,
        messages: [],
        error: null,
      }));
      return conv;
    } catch {
      return null;
    }
  },

  updateConversation: async (id, patch) => {
    try {
      const updated = await tauriClient.updateConversation({
        conversationId: id,
        title: patch.title,
        systemPrompt: patch.systemPrompt,
      });
      set((s) => ({
        conversations: s.conversations.map((c) => (c.id === id ? updated : c)),
      }));
    } catch {
      // ignore
    }
  },

  deleteConversation: async (id) => {
    try {
      await tauriClient.deleteConversation(id);
      const nextList = get().conversations.filter((c) => c.id !== id);
      const nextActive =
        get().activeConversationId === id ? (nextList[0]?.id ?? null) : get().activeConversationId;
      set({ conversations: nextList, activeConversationId: nextActive });
      if (nextActive) {
        await get().selectConversation(nextActive);
      } else {
        set({ messages: [] });
      }
    } catch {
      // ignore
    }
  },

  deleteMessage: async (messageId) => {
    try {
      await tauriClient.deleteMessage(messageId);
      set((s) => ({ messages: s.messages.filter((m) => m.id !== messageId) }));
    } catch {
      // ignore
    }
  },

  sendMessage: async (content) => {
    const trimmed = content.trim();
    if (!trimmed || get().streamingRequestId) return;

    let convId = get().activeConversationId;
    if (!convId) {
      const created = await get().createConversation(trimmed.slice(0, 42));
      if (!created) return;
      convId = created.id;
    }

    const tempUserMsg: MessageRecord = {
      id: `tmp-${Date.now()}`,
      conversationId: convId,
      role: "user",
      content: trimmed,
      thinkingContent: null,
      modelId: null,
      metrics: null,
      createdAt: Date.now(),
    };
    set((s) => ({
      messages: [...s.messages, tempUserMsg],
      streamingContent: "",
      streamingThinking: "",
      error: null,
    }));

    try {
      const ov = get().samplingOverrides;
      const hasOv = Object.values(ov).some((v) => v !== undefined);
      const requestId = await tauriClient.sendChatMessage(
        convId,
        trimmed,
        hasOv ? ov : undefined,
      );
      set({ streamingRequestId: requestId });
      // Refresh conversation list in case backend auto-titled "New Chat".
      void tauriClient
        .listConversations()
        .then((list) => set({ conversations: list }))
        .catch(() => {});
    } catch (err) {
      set((s) => ({
        messages: s.messages.filter((m) => m.id !== tempUserMsg.id),
        error: isAppErrorPayload(err) ? err.code : "ERR_INTERNAL",
      }));
    }
  },

  regenerateLast: async () => {
    const convId = get().activeConversationId;
    if (!convId || get().streamingRequestId) return;
    set({ streamingContent: "", streamingThinking: "", error: null });
    try {
      const ov = get().samplingOverrides;
      const hasOv = Object.values(ov).some((v) => v !== undefined);
      const requestId = await tauriClient.regenerateLastMessage(convId, hasOv ? ov : undefined);
      const msgs = await tauriClient.getMessages(convId);
      set({ messages: msgs, streamingRequestId: requestId });
    } catch (err) {
      set({ error: isAppErrorPayload(err) ? err.code : "ERR_INTERNAL" });
    }
  },

  abort: async () => {
    const reqId = get().streamingRequestId;
    if (!reqId) return;
    try {
      await tauriClient.abortGeneration(reqId);
    } catch {
      // ignore
    }
  },

  initListeners: async () => {
    // 60fps requestAnimationFrame token batcher keeps UI silky even at 120+ tok/s.
    let pendingContent = "";
    let pendingThinking = "";
    let rafId: number | null = null;

    const flushPending = () => {
      rafId = null;
      if (!pendingContent && !pendingThinking) return;
      const dc = pendingContent;
      const dt = pendingThinking;
      pendingContent = "";
      pendingThinking = "";
      set((s) => ({
        streamingContent: s.streamingContent + dc,
        streamingThinking: s.streamingThinking + dt,
      }));
    };

    const unToken = await tauriClient.listen<ChatTokenEvent>("chat://token", (evt) => {
      if (evt.requestId !== get().streamingRequestId) return;
      pendingContent += evt.deltaContent;
      pendingThinking += evt.deltaThinking;
      if (rafId === null) {
        rafId = window.requestAnimationFrame(flushPending);
      }
    });
    const unDone = await tauriClient.listen<ChatDoneEvent>("chat://done", (evt) => {
      if (evt.requestId !== get().streamingRequestId) return;
      if (rafId !== null) {
        window.cancelAnimationFrame(rafId);
        rafId = null;
      }
      pendingContent = "";
      pendingThinking = "";
      const convId = get().activeConversationId;
      set({
        streamingRequestId: null,
        streamingContent: "",
        streamingThinking: "",
      });
      if (convId) {
        void get().selectConversation(convId);
      }
    });
    const unErr = await tauriClient.listen<ChatErrorEvent>("chat://error", (evt) => {
      if (evt.requestId !== get().streamingRequestId) return;
      if (rafId !== null) {
        window.cancelAnimationFrame(rafId);
        rafId = null;
      }
      pendingContent = "";
      pendingThinking = "";
      set({
        streamingRequestId: null,
        streamingContent: "",
        streamingThinking: "",
        error: evt.error.code,
      });
    });
    return () => {
      if (rafId !== null) {
        window.cancelAnimationFrame(rafId);
      }
      unToken();
      unDone();
      unErr();
    };
  },
}));
