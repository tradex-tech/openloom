import { lazy, Suspense, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { SlideOverDrawer } from "@/core/components/SlideOverDrawer";
import { ChatPage } from "@/features/chat/ChatPage";
import { useChatStore } from "@/features/chat/useChatStore";
import { LaunchCard } from "@/features/runtime/LaunchCard";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";
import { applyThemeToDocument, useAppStore } from "@/features/settings/useAppStore";
import { AppLayout } from "./AppLayout";
import type { NavId } from "./navRegistry";

const StudioPage = lazy(() =>
  import("@/features/studio/StudioPage").then((m) => ({ default: m.StudioPage })),
);
const ModelsPage = lazy(() =>
  import("@/features/models/ModelsPage").then((m) => ({ default: m.ModelsPage })),
);
const HardwareEnginesPage = lazy(() =>
  import("@/features/hardware/HardwareEnginesPage").then((m) => ({
    default: m.HardwareEnginesPage,
  })),
);
const ApiGatewayPage = lazy(() =>
  import("@/features/gateway/ApiGatewayPage").then((m) => ({ default: m.ApiGatewayPage })),
);
const SettingsPage = lazy(() =>
  import("@/features/settings/SettingsPage").then((m) => ({ default: m.SettingsPage })),
);

export function App() {
  const { t } = useTranslation();
  const [activeNav, setActiveNav] = useState<NavId>("chat");
  const [modelsDomain, setModelsDomain] = useState<"llm" | "image">("llm");
  const [launcherOpen, setLauncherOpen] = useState(false);
  const [chatSidebarOpen, setChatSidebarOpen] = useState(true);
  const [studioSidebarOpen, setStudioSidebarOpen] = useState(true);

  const hydrateFromBackend = useAppStore((s) => s.hydrateFromBackend);
  const theme = useAppStore((s) => s.theme);
  const runtimeStatus = useRuntimeStore((s) => s.status);
  const refreshStatus = useRuntimeStore((s) => s.refreshStatus);
  const initRuntimeListeners = useRuntimeStore((s) => s.initListeners);
  const setSelectedModelId = useRuntimeStore((s) => s.setSelectedModelId);
  const createConversation = useChatStore((s) => s.createConversation);

  useEffect(() => {
    void hydrateFromBackend();
    void refreshStatus();
    let cleanup: (() => void) | undefined;
    void initRuntimeListeners().then((fn) => {
      cleanup = fn;
    });
    return () => {
      cleanup?.();
    };
  }, [hydrateFromBackend, initRuntimeListeners, refreshStatus]);

  useEffect(() => {
    applyThemeToDocument(theme);
    if (theme !== "system" || typeof window === "undefined") return undefined;
    const mq = window.matchMedia?.("(prefers-color-scheme: dark)");
    if (!mq) return undefined;
    const onChange = () => applyThemeToDocument("system");
    mq.addEventListener("change", onChange);
    return () => mq.removeEventListener("change", onChange);
  }, [theme]);

  // Global shortcuts: Ctrl+N new chat, Ctrl+B toggle Chat sidebar.
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return;
      const key = e.key.toLowerCase();
      if (key === "n") {
        e.preventDefault();
        setActiveNav("chat");
        void createConversation();
      } else if (key === "b" && activeNav === "chat") {
        e.preventDefault();
        setChatSidebarOpen((v) => !v);
      } else if (key === "b" && activeNav === "studio") {
        e.preventDefault();
        setStudioSidebarOpen((v) => !v);
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [activeNav, createConversation]);

  const handleLaunchModelFromHub = (modelId: string) => {
    setSelectedModelId(modelId);
    setActiveNav("chat");
    setLauncherOpen(true);
  };

  const currentSidebarOpen = activeNav === "studio" ? studioSidebarOpen : chatSidebarOpen;
  const handleToggleSidebar = () => {
    if (activeNav === "studio") {
      setStudioSidebarOpen((v) => !v);
    } else {
      setChatSidebarOpen((v) => !v);
    }
  };

  return (
    <AppLayout
      activeNav={activeNav}
      onSelectNav={setActiveNav}
      sidebarOpen={currentSidebarOpen}
      onToggleSidebar={handleToggleSidebar}
      onOpenLauncher={() => setLauncherOpen(true)}
    >
      <Suspense
        fallback={
          <div className="py-12 text-center text-sm text-[var(--text-muted)]">
            {t("common.loading")}
          </div>
        }
      >
        {activeNav === "chat" && (
          <ChatPage
            sidebarOpen={chatSidebarOpen}
            onNavigate={(id) => setActiveNav(id)}
            onOpenLauncher={() => setLauncherOpen(true)}
          />
        )}
        {activeNav === "studio" && (
          <StudioPage
            sidebarOpen={studioSidebarOpen}
            onOpenImageModels={() => {
              setModelsDomain("image");
              setActiveNav("models");
            }}
          />
        )}
        {activeNav === "models" && (
          <ModelsPage
            onLaunchModel={handleLaunchModelFromHub}
            initialDomain={modelsDomain}
          />
        )}
        {activeNav === "hardware" && <HardwareEnginesPage />}
        {activeNav === "gateway" && <ApiGatewayPage />}
        {activeNav === "settings" && <SettingsPage />}
      </Suspense>

      <SlideOverDrawer
        open={launcherOpen}
        onClose={() => setLauncherOpen(false)}
        closeLabel={t("common.close")}
        title={t("planner.title")}
        subtitle={
          runtimeStatus.activeModelName ?? t(`planner.state.${runtimeStatus.state}`)
        }
        widthClass="w-full max-w-[460px]"
      >
        <LaunchCard embedded onStarted={() => setLauncherOpen(false)} />
      </SlideOverDrawer>
    </AppLayout>
  );
}
