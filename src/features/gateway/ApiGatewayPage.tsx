import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Network, Save } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { isAppErrorPayload, tauriClient } from "@/core/ipc/tauriClient";
import type { GatewayStatus } from "@/core/types/ipc";
import { CopyConfigCard } from "./CopyConfigCard";
import { buildGatewaySnippets } from "./snippets";

function formatCountdown(secs: number): string {
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${String(m).padStart(2, "0")}:${String(s).padStart(2, "0")}`;
}

export function ApiGatewayPage() {
  const { t } = useTranslation();
  const [status, setStatus] = useState<GatewayStatus | null>(null);
  const [port, setPort] = useState(11435);
  const [apiKey, setApiKey] = useState("");
  const [idleMinutes, setIdleMinutes] = useState(10);
  const [autoLoad, setAutoLoad] = useState(true);
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    let active = true;
    const fetchStatus = () => {
      void tauriClient
        .getGatewayStatus()
        .then((st) => {
          if (!active) return;
          setStatus((prev) => {
            if (!prev) {
              setPort(st.port);
              setIdleMinutes(st.idleUnloadMinutes);
              setAutoLoad(st.autoLoadEnabled);
            }
            return st;
          });
        })
        .catch(() => {
          // ignore outside Tauri
        });
    };
    fetchStatus();
    const timer = window.setInterval(fetchStatus, 5000);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, []);

  const handleApply = async () => {
    setSaving(true);
    setError(null);
    setMessage(null);
    try {
      const next = await tauriClient.updateGatewayConfig({
        port,
        apiKey: apiKey.trim() || null,
        idleUnloadMinutes: Math.max(0, idleMinutes),
        autoLoadEnabled: autoLoad,
      });
      setStatus(next);
      setMessage(t("common.saved"));
    } catch (err) {
      setError(
        isAppErrorPayload(err)
          ? t(`errors.${err.code}`, { defaultValue: err.message })
          : t("errors.ERR_INTERNAL"),
      );
    } finally {
      setSaving(false);
    }
  };

  const baseUrl = status?.baseUrl ?? `http://127.0.0.1:${port}`;
  const snippets = buildGatewaySnippets({
    baseUrl,
    apiKey,
    modelName: status?.activeModelName ?? "openloom-local",
  });

  return (
    <div className="mx-auto max-w-[1360px] space-y-4">
      <Card className="space-y-4 p-5">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div>
            <h2 className="flex items-center gap-2 text-base font-semibold tracking-tight">
              <Network className="h-4 w-4 text-[var(--accent)]" />
              {t("gateway.title")}
            </h2>
            <p className="mt-0.5 text-xs text-[var(--text-muted)]">{t("gateway.subtitle")}</p>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <span className="rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-3 py-1 font-mono text-xs tabular-nums text-[var(--text-secondary)]">
              {baseUrl}
            </span>
            <Badge
              className={
                status?.running
                  ? "border-emerald-500/25 bg-emerald-500/12 text-[var(--accent-emerald)]"
                  : "border-red-500/25 bg-red-500/12 text-red-700 dark:text-red-300"
              }
            >
              {status?.running ? t("gateway.running") : t("gateway.stopped")}
            </Badge>
          </div>
        </div>

        <div className="grid gap-3 sm:grid-cols-3 text-xs">
          <label className="space-y-1">
            <span className="text-[var(--text-muted)]">{t("gateway.port")}</span>
            <input
              type="number"
              min={1024}
              max={65535}
              value={port}
              onChange={(e) => setPort(Number(e.target.value) || 11435)}
              className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm"
            />
          </label>
          <label className="space-y-1">
            <span className="text-[var(--text-muted)]">{t("gateway.apiKey")}</span>
            <input
              type="password"
              value={apiKey}
              onChange={(e) => setApiKey(e.target.value)}
              placeholder={t("gateway.apiKeyPlaceholder")}
              className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm"
            />
          </label>
          <label className="space-y-1">
            <span className="text-[var(--text-muted)]">{t("gateway.idleUnload")}</span>
            <input
              type="number"
              min={0}
              max={240}
              value={idleMinutes}
              onChange={(e) => setIdleMinutes(Number(e.target.value) || 0)}
              className="w-full rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm"
            />
          </label>
        </div>

        <label className="inline-flex items-center gap-2 text-xs cursor-pointer">
          <input
            type="checkbox"
            checked={autoLoad}
            onChange={(e) => setAutoLoad(e.target.checked)}
            className="h-3.5 w-3.5 rounded accent-[var(--accent)]"
          />
          <span className="text-[var(--text-secondary)]">{t("gateway.autoLoadLabel")}</span>
        </label>

        {error && (
          <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-2.5 text-xs text-red-700 dark:text-red-300">
            {error}
          </div>
        )}
        {message && (
          <div className="rounded-xl border border-emerald-500/30 bg-emerald-500/10 p-2.5 text-xs text-emerald-700 dark:text-emerald-300">
            {message}
          </div>
        )}

        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-3">
          <div className="flex flex-wrap items-center gap-3 text-xs text-[var(--text-muted)]">
            <span>
              {t("gateway.activeModel")}:{" "}
              <strong className="text-[var(--text-primary)]">
                {status?.activeModelName ?? t("common.none")}
              </strong>
            </span>
            {status?.idleSecondsRemaining !== null && status?.idleSecondsRemaining !== undefined && (
              <Badge className="font-mono">
                {t("gateway.idleCountdown", {
                  time: formatCountdown(status.idleSecondsRemaining),
                })}
              </Badge>
            )}
            <span>
              {t("gateway.requestCount")}:{" "}
              <strong className="font-mono text-[var(--text-primary)]">
                {status?.requestCount ?? 0}
              </strong>
            </span>
          </div>
          <Button variant="primary" size="sm" disabled={saving} onClick={() => void handleApply()}>
            <Save className="h-3.5 w-3.5" />
            {saving ? t("gateway.applying") : t("gateway.apply")}
          </Button>
        </div>
      </Card>

      <div className="space-y-3">
        <h3 className="text-sm font-semibold">{t("gateway.snippetsTitle")}</h3>
        <div className="grid gap-4 lg:grid-cols-2">
          {snippets.map((sn) => (
            <CopyConfigCard key={sn.id} snippet={sn} />
          ))}
        </div>
      </div>
    </div>
  );
}
