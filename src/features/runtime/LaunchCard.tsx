import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { AlertTriangle, Play, RefreshCw, Square, Zap } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { MemoryTierBar } from "@/core/components/MemoryTierBar";
import { ratingBadgeClass } from "@/core/components/format";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { ModelRecord } from "@/core/types/ipc";
import { ExpertDrawer } from "./ExpertDrawer";
import { useRuntimeStore } from "./useRuntimeStore";

interface LaunchCardProps {
  embedded?: boolean;
  onStarted?: () => void;
}

export function LaunchCard({ embedded = false, onStarted }: LaunchCardProps) {
  const { t } = useTranslation();
  const [models, setModels] = useState<ModelRecord[]>([]);
  const [drawerOpen, setDrawerOpen] = useState(false);

  const {
    status,
    selectedModelId,
    overrides,
    previewPlan,
    loadingPlan,
    starting,
    error,
    errorDetail,
    setSelectedModelId,
    setOverrides,
    startModel,
    stopModel,
  } = useRuntimeStore();

  const loadModels = useCallback(async () => {
    try {
      const list = await tauriClient.listModels();
      setModels(list);
      if (list.length > 0 && !useRuntimeStore.getState().selectedModelId) {
        setSelectedModelId(list[0].id);
      }
    } catch {
      // ignore outside Tauri
    }
  }, [setSelectedModelId]);

  useEffect(() => {
    void loadModels();
    let unlisten: (() => void) | undefined;
    void tauriClient
      .listen("hub://models-updated", () => {
        void loadModels();
      })
      .then((fn) => {
        unlisten = fn;
      })
      .catch(() => {
        // ignore outside Tauri
      });
    return () => {
      unlisten?.();
    };
  }, [loadModels]);

  const isRunning = status.state === "running";
  const hasOverrides = Object.keys(overrides).some(
    (k) => overrides[k as keyof typeof overrides] !== undefined,
  );
  const switchingOrModified =
    isRunning &&
    Boolean(selectedModelId) &&
    (selectedModelId !== status.activeModelId || hasOverrides);

  const handleStart = async () => {
    const ok = await startModel();
    if (ok) onStarted?.();
  };

  const handleSwitchRestart = async () => {
    await stopModel();
    const ok = await startModel();
    if (ok) onStarted?.();
  };

  const body = (
    <div className="space-y-4">
      <div className="flex flex-wrap items-center justify-between gap-2.5">
        <div className="flex items-center gap-2">
          <Zap className="h-4 w-4 text-[var(--accent)]" />
          <h3 className="text-sm font-semibold">{t("planner.title")}</h3>
          <Badge
            className={
              isRunning
                ? "border-emerald-500/30 bg-emerald-500/12 text-[var(--accent-emerald)]"
                : undefined
            }
          >
            {t(`planner.state.${status.state}`)}
          </Badge>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {isRunning ? (
            <>
              {switchingOrModified && (
                <Button
                  variant="primary"
                  size="sm"
                  disabled={starting || loadingPlan}
                  onClick={() => void handleSwitchRestart()}
                >
                  <RefreshCw className="h-3.5 w-3.5" />
                  {starting ? t("planner.starting") : t("planner.switchAndRestart")}
                </Button>
              )}
              <Button variant="danger" size="sm" onClick={() => void stopModel()}>
                <Square className="h-3.5 w-3.5" />
                {t("planner.stopModel")}
              </Button>
            </>
          ) : (
            <Button
              variant="primary"
              size="sm"
              disabled={!selectedModelId || starting || loadingPlan}
              onClick={() => void handleStart()}
            >
              <Play className="h-3.5 w-3.5" />
              {starting ? t("planner.starting") : t("planner.startModel")}
            </Button>
          )}
        </div>
      </div>

      {models.length === 0 ? (
        <p className="rounded-xl border border-dashed border-[var(--border-subtle)] bg-[var(--bg-muted)]/50 p-4 text-sm text-[var(--text-muted)]">
          {t("planner.noModels")}
        </p>
      ) : (
        <div className="space-y-3">
          <div className="flex flex-wrap items-center gap-2">
            <select
              value={selectedModelId}
              onChange={(e) => setSelectedModelId(e.target.value)}
              aria-label={t("planner.selectModel")}
              className="min-w-0 flex-1 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] px-3 py-2 text-sm outline-none transition focus:border-[var(--accent)]"
            >
              {models.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.displayName} {m.quantLabel ? `(${m.quantLabel})` : ""}
                </option>
              ))}
            </select>
            {previewPlan && (
              <Badge className={ratingBadgeClass(previewPlan.experienceRating)}>
                {t(`planner.ratings.${previewPlan.experienceRating}`)}
              </Badge>
            )}
          </div>

          {error && (
            <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-2.5 text-xs text-red-700 dark:text-red-300">
              <div>{t(`errors.${error}`, { defaultValue: error })}</div>
              {errorDetail && errorDetail !== t(`errors.${error}`, { defaultValue: error }) && (
                <div className="mt-1 break-words font-mono text-[11px] opacity-85">
                  {errorDetail}
                </div>
              )}
            </div>
          )}

          {previewPlan && (
            <>
              <MemoryTierBar plan={previewPlan} compact={embedded} />

              {previewPlan.warnings.length > 0 && (
                <div className="space-y-1.5">
                  {previewPlan.warnings.map((w) => (
                    <div
                      key={w}
                      className="flex items-start gap-2 rounded-xl border border-amber-500/30 bg-amber-500/10 p-2.5 text-xs text-amber-800 dark:text-amber-200"
                    >
                      <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" />
                      <span>{t(`planner.warnings.${w}`, { defaultValue: w })}</span>
                    </div>
                  ))}
                </div>
              )}

              <ExpertDrawer
                open={drawerOpen}
                onToggle={() => setDrawerOpen((v) => !v)}
                plan={previewPlan}
                overrides={overrides}
                onChangeOverrides={setOverrides}
              />
            </>
          )}
        </div>
      )}
    </div>
  );

  if (embedded) return body;
  return <Card>{body}</Card>;
}
