import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { open as openDialog } from "@tauri-apps/plugin-dialog";
import { FolderOpen, KeyRound, Save, ShieldCheck } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { MirrorId } from "@/core/types/ipc";
import { useAppStore, type LanguageSetting, type ThemeMode } from "./useAppStore";

export function SettingsPage() {
  const { t } = useTranslation();
  const {
    theme,
    language,
    defaultMirror,
    managedModelsDir,
    minimizeToTray,
    hfTokenSet,
    setTheme,
    setLanguage,
    setDefaultMirror,
    setManagedModelsDir,
    setMinimizeToTray,
    setHfToken,
  } = useAppStore();

  const [dirDraft, setDirDraft] = useState(managedModelsDir);
  const [savedDir, setSavedDir] = useState(false);
  const [tokenDraft, setTokenDraft] = useState("");
  const [savedToken, setSavedToken] = useState(false);

  useEffect(() => {
    setDirDraft(managedModelsDir);
  }, [managedModelsDir]);

  const handleBrowseDir = async () => {
    try {
      const selected = await openDialog({ directory: true, multiple: false });
      if (typeof selected === "string" && selected.trim()) {
        setDirDraft(selected);
      }
    } catch {
      // cancelled
    }
  };

  const handleSaveDir = async () => {
    await setManagedModelsDir(dirDraft.trim());
    setSavedDir(true);
    window.setTimeout(() => setSavedDir(false), 1500);
  };

  const handleSaveToken = async () => {
    await setHfToken(tokenDraft);
    setTokenDraft("");
    setSavedToken(true);
    window.setTimeout(() => setSavedToken(false), 1500);
  };

  return (
    <div className="mx-auto max-w-3xl space-y-5">
      <Card className="space-y-5">
        <h2 className="text-base font-semibold">{t("settings.title")}</h2>

        <div className="grid gap-4 sm:grid-cols-2">
          <label className="space-y-1.5 text-xs">
            <span className="font-medium text-[var(--text-secondary)]">
              {t("settings.language")}
            </span>
            <select
              value={language}
              onChange={(e) => void setLanguage(e.target.value as LanguageSetting)}
              className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm"
            >
              <option value="system">{t("app.lang.system")}</option>
              <option value="zh-TW">{t("app.lang.zh-TW")}</option>
              <option value="zh-CN">{t("app.lang.zh-CN")}</option>
              <option value="en-US">{t("app.lang.en-US")}</option>
            </select>
          </label>

          <label className="space-y-1.5 text-xs">
            <span className="font-medium text-[var(--text-secondary)]">
              {t("settings.theme")}
            </span>
            <select
              value={theme}
              onChange={(e) => void setTheme(e.target.value as ThemeMode)}
              className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm"
            >
              <option value="system">{t("app.theme.system")}</option>
              <option value="light">{t("app.theme.light")}</option>
              <option value="dark">{t("app.theme.dark")}</option>
            </select>
          </label>
        </div>

        <label className="block space-y-1.5 text-xs">
          <span className="font-medium text-[var(--text-secondary)]">
            {t("settings.defaultMirror")}
          </span>
          <select
            value={defaultMirror}
            onChange={(e) => void setDefaultMirror(e.target.value as MirrorId)}
            className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm sm:max-w-xs"
          >
            <option value="huggingface">HuggingFace</option>
            <option value="hf-mirror">hf-mirror</option>
            <option value="modelscope">ModelScope</option>
          </select>
        </label>

        <div className="space-y-1.5 text-xs">
          <span className="font-medium text-[var(--text-secondary)]">
            {t("settings.managedModelsDir")}
          </span>
          <div className="flex flex-col gap-2 sm:flex-row">
            <input
              type="text"
              value={dirDraft}
              onChange={(e) => setDirDraft(e.target.value)}
              placeholder={managedModelsDir}
              className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 font-mono text-xs"
            />
            <Button size="sm" onClick={() => void handleBrowseDir()}>
              <FolderOpen className="h-3.5 w-3.5" />
              {t("common.browse")}
            </Button>
            <Button variant="primary" size="sm" onClick={() => void handleSaveDir()}>
              <Save className="h-3.5 w-3.5" />
              {savedDir ? t("common.saved") : t("common.save")}
            </Button>
          </div>
        </div>

        <div className="border-t border-[var(--border-subtle)] pt-4">
          <label className="flex items-start gap-2.5 text-xs cursor-pointer">
            <input
              type="checkbox"
              checked={minimizeToTray}
              onChange={(e) => void setMinimizeToTray(e.target.checked)}
              className="mt-0.5 h-4 w-4 rounded accent-[var(--accent)]"
            />
            <div>
              <div className="font-medium text-[var(--text-primary)]">
                {t("settings.minimizeToTray")}
              </div>
              <div className="mt-0.5 text-[var(--text-muted)]">
                {t("settings.minimizeToTrayDesc")}
              </div>
            </div>
          </label>
        </div>

        <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-4 text-xs">
          <div className="flex items-center gap-2">
            <KeyRound className="h-3.5 w-3.5 text-[var(--accent)]" />
            <span className="font-medium text-[var(--text-secondary)]">
              {t("settings.hfToken")}
            </span>
            {hfTokenSet && (
              <Badge className="border-emerald-500/30 bg-emerald-500/15 text-emerald-700 dark:text-emerald-300">
                {t("common.active")}
              </Badge>
            )}
          </div>
          <p className="text-[var(--text-muted)]">{t("settings.hfTokenDesc")}</p>
          <div className="flex flex-col gap-2 sm:flex-row">
            <input
              type="password"
              value={tokenDraft}
              onChange={(e) => setTokenDraft(e.target.value)}
              placeholder={t("settings.hfTokenPlaceholder")}
              className="flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 font-mono text-xs"
            />
            <Button variant="primary" size="sm" onClick={() => void handleSaveToken()}>
              <Save className="h-3.5 w-3.5" />
              {savedToken ? t("common.saved") : t("common.save")}
            </Button>
          </div>
        </div>
      </Card>

      <Card className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <h3 className="text-sm font-semibold">{t("settings.logsTitle")}</h3>
          <p className="mt-0.5 text-xs text-[var(--text-muted)]">{t("settings.logsDesc")}</p>
        </div>
        <Button size="sm" onClick={() => void tauriClient.openLogsDir()}>
          <FolderOpen className="h-3.5 w-3.5" />
          {t("settings.openLogs")}
        </Button>
      </Card>

      <Card className="flex items-start gap-3 border-emerald-500/25 bg-emerald-500/6">
        <ShieldCheck className="mt-0.5 h-5 w-5 shrink-0 text-[var(--accent-emerald)]" />
        <div>
          <h3 className="text-sm font-semibold">{t("settings.privacyTitle")}</h3>
          <p className="mt-0.5 text-xs text-[var(--text-secondary)]">{t("settings.privacyDesc")}</p>
        </div>
      </Card>
    </div>
  );
}
