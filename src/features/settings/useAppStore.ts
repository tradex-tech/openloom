import { create } from "zustand";
import { detectSystemLocale, setLocale as applyI18nLocale, type SupportedLocale } from "@/core/i18n";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { MirrorId } from "@/core/types/ipc";

export type ThemeMode = "system" | "light" | "dark";
export type LanguageSetting = "system" | SupportedLocale;

const THEME_STORAGE_KEY = "openloom-theme";

export function applyThemeToDocument(mode: ThemeMode): void {
  if (typeof window === "undefined") return;
  const prefersDark = window.matchMedia?.("(prefers-color-scheme: dark)").matches ?? false;
  const isDark = mode === "dark" || (mode === "system" && prefersDark);
  document.documentElement.classList.toggle("dark", isDark);
  window.localStorage.setItem(THEME_STORAGE_KEY, mode);
}

interface AppState {
  theme: ThemeMode;
  language: LanguageSetting;
  defaultMirror: MirrorId;
  downloadConcurrency: number;
  managedModelsDir: string;
  studioRoot: string;
  studioAutoUnloadLlm: boolean;
  minimizeToTray: boolean;
  hfTokenSet: boolean;
  initialized: boolean;
  hydrateFromBackend: () => Promise<void>;
  setTheme: (theme: ThemeMode) => Promise<void>;
  setLanguage: (lang: LanguageSetting) => Promise<void>;
  setDefaultMirror: (mirror: MirrorId) => Promise<void>;
  setDownloadConcurrency: (n: number) => Promise<void>;
  setManagedModelsDir: (dir: string) => Promise<void>;
  setStudioRoot: (dir: string) => Promise<void>;
  setStudioAutoUnloadLlm: (enabled: boolean) => Promise<void>;
  setMinimizeToTray: (enabled: boolean) => Promise<void>;
  setHfToken: (token: string) => Promise<void>;
}

function readInitialTheme(): ThemeMode {
  if (typeof window === "undefined") return "system";
  const saved = window.localStorage.getItem(THEME_STORAGE_KEY);
  return saved === "light" || saved === "dark" || saved === "system" ? saved : "system";
}

export const useAppStore = create<AppState>((set) => ({
  theme: readInitialTheme(),
  language: "system",
  defaultMirror: "huggingface",
  downloadConcurrency: 8,
  managedModelsDir: "",
  studioRoot: "",
  studioAutoUnloadLlm: true,
  minimizeToTray: false,
  hfTokenSet: false,
  initialized: false,

  hydrateFromBackend: async () => {
    try {
      const settings = await tauriClient.getAllSettings();
      const rawTheme = settings.theme;
      const theme: ThemeMode =
        rawTheme === "light" || rawTheme === "dark" || rawTheme === "system"
          ? rawTheme
          : readInitialTheme();
      applyThemeToDocument(theme);

      const rawLang = settings.language;
      const language: LanguageSetting =
        rawLang === "zh-TW" || rawLang === "zh-CN" || rawLang === "en-US" || rawLang === "system"
          ? rawLang
          : "system";
      if (language === "system") {
        applyI18nLocale(detectSystemLocale());
      } else {
        applyI18nLocale(language);
      }

      const rawMirror = settings.default_mirror;
      const defaultMirror: MirrorId =
        rawMirror === "huggingface" || rawMirror === "hf-mirror" || rawMirror === "modelscope"
          ? rawMirror
          : "huggingface";

      const rawConc = settings.download_concurrency;
      const downloadConcurrency =
        typeof rawConc === "number" && Number.isFinite(rawConc)
          ? Math.min(12, Math.max(1, Math.round(rawConc)))
          : 8;

      const managedModelsDir =
        typeof settings.managed_models_dir === "string" ? settings.managed_models_dir : "";
      const studioRoot = typeof settings.studio_root === "string" ? settings.studio_root : "";
      const studioAutoUnloadLlm = settings.studio_auto_unload_llm !== false;
      const minimizeToTray = settings.minimize_to_tray === true;
      const hfTokenSet =
        typeof settings.hf_token === "string" && settings.hf_token.trim().length > 0;

      set({
        theme,
        language,
        defaultMirror,
        downloadConcurrency,
        managedModelsDir,
        studioRoot,
        studioAutoUnloadLlm,
        minimizeToTray,
        hfTokenSet,
        initialized: true,
      });
    } catch {
      set({ initialized: true });
    }
  },

  setTheme: async (theme) => {
    applyThemeToDocument(theme);
    set({ theme });
    try {
      await tauriClient.setSetting("theme", theme);
    } catch {
      // Keep UI responsive even if backend isn't attached.
    }
  },

  setLanguage: async (language) => {
    set({ language });
    applyI18nLocale(language === "system" ? detectSystemLocale() : language);
    try {
      await tauriClient.setSetting("language", language);
    } catch {
      // ignore
    }
  },

  setDefaultMirror: async (defaultMirror) => {
    set({ defaultMirror });
    try {
      await tauriClient.setSetting("default_mirror", defaultMirror);
    } catch {
      // ignore
    }
  },

  setDownloadConcurrency: async (n) => {
    const clamped = Math.min(12, Math.max(1, Math.round(n)));
    set({ downloadConcurrency: clamped });
    try {
      await tauriClient.setSetting("download_concurrency", clamped);
    } catch {
      // ignore
    }
  },

  setManagedModelsDir: async (managedModelsDir) => {
    set({ managedModelsDir });
    try {
      await tauriClient.setSetting("managed_models_dir", managedModelsDir);
    } catch {
      // ignore
    }
  },

  setStudioRoot: async (studioRoot) => {
    set({ studioRoot });
    try {
      await tauriClient.setSetting("studio_root", studioRoot);
    } catch {
      // ignore
    }
  },

  setStudioAutoUnloadLlm: async (studioAutoUnloadLlm) => {
    set({ studioAutoUnloadLlm });
    try {
      await tauriClient.setSetting("studio_auto_unload_llm", studioAutoUnloadLlm);
    } catch {
      // ignore
    }
  },

  setMinimizeToTray: async (minimizeToTray) => {
    set({ minimizeToTray });
    try {
      await tauriClient.setSetting("minimize_to_tray", minimizeToTray);
    } catch {
      // ignore
    }
  },

  setHfToken: async (token) => {
    const trimmed = token.trim();
    set({ hfTokenSet: trimmed.length > 0 });
    try {
      await tauriClient.setSetting("hf_token", trimmed || null);
    } catch {
      // ignore
    }
  },
}));
