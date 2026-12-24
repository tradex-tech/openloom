import { useEffect, useState, type ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { getCurrentWindow } from "@tauri-apps/api/window";
import {
  ChevronDown,
  Copy,
  Laptop,
  Minus,
  Moon,
  PanelLeft,
  PanelLeftClose,
  Settings,
  Square,
  Sun,
  X,
} from "lucide-react";
import { OomFallbackToast } from "@/features/runtime/OomFallbackToast";
import { useRuntimeStore } from "@/features/runtime/useRuntimeStore";
import { useAppStore, type ThemeMode } from "@/features/settings/useAppStore";
import { PRIMARY_NAV_ITEMS, type NavId } from "./navRegistry";

interface AppLayoutProps {
  activeNav: NavId;
  onSelectNav: (id: NavId) => void;
  chatSidebarOpen: boolean;
  onToggleChatSidebar: () => void;
  onOpenLauncher: () => void;
  children: ReactNode;
}

const isTauri = () => typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

function OpenLoomMark() {
  return (
    <svg
      viewBox="0 0 32 32"
      className="h-6 w-6 shrink-0 rounded-md"
      aria-hidden="true"
    >
      <rect width="32" height="32" rx="8" fill="var(--cta)" />
      <line
        x1="11"
        y1="8.5"
        x2="11"
        y2="23.5"
        stroke="var(--accent-sky)"
        strokeWidth="2.4"
        strokeLinecap="round"
      />
      <line
        x1="21"
        y1="8.5"
        x2="21"
        y2="23.5"
        stroke="var(--accent-sky)"
        strokeWidth="2.4"
        strokeLinecap="round"
      />
      <line
        x1="7.5"
        y1="12"
        x2="24.5"
        y2="12"
        stroke="var(--on-cta)"
        strokeWidth="2.4"
        strokeLinecap="round"
      />
      <line
        x1="7.5"
        y1="20"
        x2="24.5"
        y2="20"
        stroke="var(--on-cta)"
        strokeWidth="2.4"
        strokeLinecap="round"
      />
      <polygon points="16,12.8 19.2,16 16,19.2 12.8,16" fill="var(--accent-sky)" />
    </svg>
  );
}

export function AppLayout({
  activeNav,
  onSelectNav,
  chatSidebarOpen,
  onToggleChatSidebar,
  onOpenLauncher,
  children,
}: AppLayoutProps) {
  const { t } = useTranslation();
  const theme = useAppStore((s) => s.theme);
  const setTheme = useAppStore((s) => s.setTheme);
  const runtimeStatus = useRuntimeStore((s) => s.status);
  const [isMaximized, setIsMaximized] = useState(false);

  useEffect(() => {
    if (!isTauri()) return undefined;
    const appWindow = getCurrentWindow();
    let disposed = false;
    let unlisten: (() => void) | undefined;

    void appWindow
      .isMaximized()
      .then((max) => {
        if (!disposed) setIsMaximized(max);
      })
      .catch(() => {
        // ignore outside Tauri window context
      });

    void appWindow
      .onResized(async () => {
        try {
          const max = await appWindow.isMaximized();
          if (!disposed) setIsMaximized(max);
        } catch {
          // ignore
        }
      })
      .then((fn) => {
        if (disposed) {
          fn();
        } else {
          unlisten = fn;
        }
      })
      .catch(() => {
        // ignore
      });

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const handleMinimize = () => {
    if (!isTauri()) return;
    void getCurrentWindow().minimize();
  };

  const handleToggleMaximize = () => {
    if (!isTauri()) return;
    void getCurrentWindow().toggleMaximize();
  };

  const handleCloseWindow = () => {
    if (!isTauri()) return;
    void getCurrentWindow().close();
  };

  const cycleTheme = () => {
    const order: ThemeMode[] = ["light", "dark", "system"];
    const next = order[(order.indexOf(theme) + 1) % order.length];
    void setTheme(next);
  };

  const ThemeIcon = theme === "light" ? Sun : theme === "dark" ? Moon : Laptop;
  const isRunning = runtimeStatus.state === "running";
  const isBusy =
    runtimeStatus.state === "starting" || runtimeStatus.state === "falling_back";

  const statusDotClass = isRunning
    ? "bg-emerald-500"
    : isBusy
      ? "bg-amber-500 animate-pulse"
      : runtimeStatus.state === "error"
        ? "bg-red-500"
        : "bg-slate-400";

  const activePillText =
    runtimeStatus.activeModelName ?? t(`planner.state.${runtimeStatus.state}`);

  return (
    <div
      className={`flex h-screen flex-col overflow-hidden bg-[var(--bg-canvas)] text-[var(--text-primary)] ${
        isMaximized ? "" : "border border-[var(--border-subtle)]"
      }`}
    >
      {/* Unified 48px Frameless Custom Titlebar */}
      <header
        data-tauri-drag-region
        className="flex h-12 shrink-0 select-none items-center justify-between gap-2 border-b border-[var(--border-subtle)] bg-[var(--bg-surface)] pl-3"
      >
        {/* Left: Chat sidebar toggle + Brand (single occurrence in window) */}
        <div data-tauri-drag-region className="flex min-w-0 items-center gap-2">
          {activeNav === "chat" && (
            <button
              type="button"
              onClick={onToggleChatSidebar}
              title={`${t("shell.toggleSidebar")} (Ctrl+B)`}
              aria-label={t("shell.toggleSidebar")}
              className="rounded-full p-1.5 text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              {chatSidebarOpen ? (
                <PanelLeftClose className="h-4 w-4" />
              ) : (
                <PanelLeft className="h-4 w-4" />
              )}
            </button>
          )}
          <button
            type="button"
            onClick={() => onSelectNav("chat")}
            className="flex items-center gap-2 text-left cursor-pointer"
          >
            <OpenLoomMark />
            <span className="text-sm font-semibold tracking-tight text-[var(--text-primary)]">
              {t("app.name")}
            </span>
            <span className="hidden rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-1.5 py-0.5 text-[10px] font-medium tabular-nums text-[var(--text-muted)] sm:inline-flex">
              v0.1
            </span>
          </button>
        </div>

        {/* Center: Recessed Pill Tabs (surrounded by drag region) */}
        <div data-tauri-drag-region className="flex flex-1 items-center justify-center px-2">
          <nav
            aria-label={t("app.name")}
            className="flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] p-0.5"
          >
            {PRIMARY_NAV_ITEMS.map(({ id, labelKey, icon: Icon }) => {
              const active = activeNav === id;
              return (
                <button
                  key={id}
                  type="button"
                  onClick={() => onSelectNav(id)}
                  className={`inline-flex items-center gap-1.5 rounded-full px-3 py-1 text-xs font-medium whitespace-nowrap transition cursor-pointer ${
                    active
                      ? "bg-[var(--cta)] text-[var(--on-cta)] shadow-xs"
                      : "text-[var(--text-secondary)] hover:text-[var(--text-primary)]"
                  }`}
                >
                  <Icon className="h-3.5 w-3.5 shrink-0" />
                  <span className="hidden sm:inline">{t(labelKey)}</span>
                </button>
              );
            })}
          </nav>
        </div>

        {/* Right: Active Model Pill + Theme + Settings + Native-Feel Window Controls */}
        <div data-tauri-drag-region className="flex h-full shrink-0 items-center">
          <div data-tauri-drag-region className="flex items-center gap-1 pr-1.5">
            <button
              type="button"
              onClick={onOpenLauncher}
              title={t("shell.openRuntimeDrawer")}
              className={`inline-flex max-w-[175px] items-center gap-2 rounded-full border px-2.5 py-1 text-xs font-medium whitespace-nowrap transition cursor-pointer ${
                isRunning
                  ? "border-emerald-500/30 bg-emerald-500/10 text-[var(--text-primary)] hover:bg-emerald-500/15"
                  : "border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)] hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)]"
              }`}
            >
              <span className={`h-2 w-2 shrink-0 rounded-full ${statusDotClass}`} />
              <span className="truncate">{activePillText}</span>
              <ChevronDown className="h-3 w-3 shrink-0 opacity-70" />
            </button>

            <button
              type="button"
              onClick={cycleTheme}
              title={t(`app.theme.${theme}`)}
              aria-label={t(`app.theme.${theme}`)}
              className="rounded-full p-1.5 text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <ThemeIcon className="h-4 w-4" />
            </button>

            <button
              type="button"
              onClick={() => onSelectNav("settings")}
              title={t("nav.settings")}
              aria-label={t("nav.settings")}
              className={`rounded-full p-1.5 transition cursor-pointer ${
                activeNav === "settings"
                  ? "bg-[var(--cta)] text-[var(--on-cta)]"
                  : "text-[var(--text-secondary)] hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)]"
              }`}
            >
              <Settings className="h-4 w-4" />
            </button>
          </div>

          {/* Hairline divider + flush Windows controls */}
          <span aria-hidden="true" className="mx-1 h-5 w-px bg-[var(--border-subtle)]" />

          <div className="flex h-full items-stretch">
            <button
              type="button"
              onClick={handleMinimize}
              title={t("shell.minimize")}
              aria-label={t("shell.minimize")}
              className="inline-flex w-11 items-center justify-center text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              <Minus className="h-3.5 w-3.5" />
            </button>
            <button
              type="button"
              onClick={handleToggleMaximize}
              title={isMaximized ? t("shell.restore") : t("shell.maximize")}
              aria-label={isMaximized ? t("shell.restore") : t("shell.maximize")}
              className="inline-flex w-11 items-center justify-center text-[var(--text-secondary)] transition hover:bg-[var(--bg-muted)] hover:text-[var(--text-primary)] cursor-pointer"
            >
              {isMaximized ? (
                <Copy className="h-3 w-3 rotate-90" />
              ) : (
                <Square className="h-3 w-3" />
              )}
            </button>
            <button
              type="button"
              onClick={handleCloseWindow}
              title={t("shell.closeWindow")}
              aria-label={t("shell.closeWindow")}
              className="inline-flex w-11 items-center justify-center text-[var(--text-secondary)] transition hover:bg-red-500 hover:text-white cursor-pointer"
            >
              <X className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
      </header>

      {/* Main content area: fills exact remaining height beneath the 48px unified titlebar */}
      {activeNav === "chat" ? (
        <main className="min-h-0 flex-1 overflow-hidden">{children}</main>
      ) : (
        <main className="min-h-0 flex-1 overflow-y-auto px-5 py-5 lg:px-7">
          {children}
        </main>
      )}

      <OomFallbackToast />
    </div>
  );
}
