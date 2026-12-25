import { useCallback, useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Activity, Cpu, HelpCircle, Layers, Loader2, RefreshCw } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { InfoTooltip } from "@/core/components/InfoTooltip";
import { Modal } from "@/core/components/Modal";
import { BarcodeTickMeter } from "@/core/components/TelemetryWidgets";
import { formatBytes, formatGiB } from "@/core/components/format";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { HardwareBudgetSummary, MemoryUsageReport } from "@/core/types/ipc";

export function HardwareBudgetBanner() {
  const { t } = useTranslation();
  const [budget, setBudget] = useState<HardwareBudgetSummary | null>(null);
  const [refreshing, setRefreshing] = useState(false);
  const [inspectorOpen, setInspectorOpen] = useState(false);
  const [report, setReport] = useState<MemoryUsageReport | null>(null);
  const [reportLoading, setReportLoading] = useState(false);

  const fetchBudget = useCallback(async () => {
    setRefreshing(true);
    try {
      const next = await tauriClient.getHardwareBudget();
      setBudget(next);
    } catch {
      // Ignore outside Tauri runtime.
    } finally {
      setRefreshing(false);
    }
  }, []);

  const fetchReport = useCallback(async () => {
    setReportLoading(true);
    try {
      const next = await tauriClient.getTopMemoryProcesses(8);
      setReport(next);
    } catch {
      // Ignore outside Tauri runtime.
    } finally {
      setReportLoading(false);
    }
  }, []);

  useEffect(() => {
    void fetchBudget();
  }, [fetchBudget]);

  const openInspector = useCallback(() => {
    setInspectorOpen(true);
    void fetchReport();
  }, [fetchReport]);

  const handleRefreshAll = useCallback(() => {
    void Promise.all([fetchBudget(), fetchReport()]);
  }, [fetchBudget, fetchReport]);

  if (!budget) return null;

  const maxCap = Math.max(budget.maxSmoothMoeBytes, budget.maxFastModelBytes, 1);
  const fastRatio = Math.min(1, budget.maxFastModelBytes / maxCap);
  const moeOnlyRatio = Math.max(0, (budget.maxSmoothMoeBytes - budget.maxFastModelBytes) / maxCap);
  const isRamConstrained =
    budget.isUnifiedMemory &&
    budget.maxFastModelBytes > 0 &&
    budget.maxSmoothMoeBytes <= budget.maxFastModelBytes;

  const usedRatio =
    report && report.totalRamBytes > 0
      ? Math.min(100, Math.round((report.usedRamBytes / report.totalRamBytes) * 100))
      : 0;
  const maxProcessBytes =
    report && report.topProcesses.length > 0 ? Math.max(report.topProcesses[0].memoryBytes, 1) : 1;

  return (
    <>
      <div className="grid gap-3 md:grid-cols-2">
        <Card className="flex flex-col justify-between gap-2 p-4">
          <div className="flex items-center justify-between gap-2">
            <span className="flex items-center gap-1.5 text-xs font-medium text-[var(--text-muted)]">
              <Cpu className="h-3.5 w-3.5 text-[var(--accent-sky)]" />
              {t("models.budgetFast")}
            </span>
            <div className="flex items-center gap-1.5">
              <Badge className="font-mono uppercase">{budget.recommendedBackend}</Badge>
              <Badge>
                {budget.isUnifiedMemory ? t("models.budgetUnified") : t("models.budgetDiscrete")}
              </Badge>
            </div>
          </div>
          <div className="flex items-baseline justify-between gap-2">
            <span className="whitespace-nowrap text-xl font-semibold tracking-tight tabular-nums text-[var(--text-primary)]">
              {formatGiB(budget.maxFastModelBytes)}
            </span>
            <span className="text-[11px] text-[var(--text-muted)]">{t("models.budgetTitle")}</span>
          </div>
          <BarcodeTickMeter
            ticks={28}
            heightClass="h-2.5"
            segments={[{ ratio: fastRatio, color: "var(--accent-sky)" }]}
          />
        </Card>

        <Card className="flex flex-col justify-between gap-2 p-4">
          <div className="flex items-center justify-between gap-2">
            <span className="flex items-center gap-1.5 text-xs font-medium text-[var(--text-muted)]">
              <Layers className="h-3.5 w-3.5 text-[var(--accent-amber)]" />
              {t("models.budgetMoe")}
            </span>
            <div className="flex items-center gap-1.5">
              <button
                type="button"
                onClick={openInspector}
                className="inline-flex items-center gap-1 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2.5 py-0.5 text-[11px] font-medium text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] cursor-pointer"
              >
                <Activity className="h-3 w-3" />
                {t("models.memoryInspectorBtn")}
              </button>
              <button
                type="button"
                onClick={() => void fetchBudget()}
                disabled={refreshing}
                title={t("models.budgetRefresh")}
                aria-label={t("models.budgetRefresh")}
                className="inline-flex h-6 w-6 items-center justify-center rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)] transition hover:bg-[var(--bg-well)] hover:text-[var(--text-primary)] disabled:opacity-50 cursor-pointer"
              >
                <RefreshCw className={`h-3 w-3 ${refreshing ? "animate-spin" : ""}`} />
              </button>
              <Badge className="border-amber-500/25 bg-amber-500/12 text-[var(--accent-amber)]">
                {t("models.moeTag")}
              </Badge>
            </div>
          </div>
          <div className="flex items-baseline justify-between gap-2">
            <span className="whitespace-nowrap text-xl font-semibold tracking-tight tabular-nums text-[var(--text-primary)]">
              {formatGiB(budget.maxSmoothMoeBytes)}
            </span>
            {isRamConstrained ? (
              <InfoTooltip
                title={t("models.budgetRamConstrainedTitle")}
                body={t("models.budgetRamConstrainedBody")}
                hint={t("models.budgetRamConstrainedHint")}
              >
                <button
                  type="button"
                  onClick={openInspector}
                  className="inline-flex items-center gap-1 text-[11px] font-medium text-[var(--accent-amber)] hover:underline cursor-pointer"
                >
                  <HelpCircle className="h-3 w-3 shrink-0" />
                  {t("models.budgetRamConstrained")}
                </button>
              </InfoTooltip>
            ) : (
              <span className="text-[11px] text-[var(--text-muted)]">GPU + RAM</span>
            )}
          </div>
          <BarcodeTickMeter
            ticks={28}
            heightClass="h-2.5"
            segments={[
              { ratio: fastRatio, color: "var(--accent-sky)" },
              { ratio: moeOnlyRatio, color: "var(--accent-amber)" },
            ]}
          />
        </Card>
      </div>

      <Modal
        open={inspectorOpen}
        title={t("models.memoryInspectorTitle")}
        onClose={() => setInspectorOpen(false)}
        closeLabel={t("common.close")}
      >
        <div className="space-y-4">
          {report && (
            <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 p-3.5">
              <div className="flex items-center justify-between gap-2 text-xs">
                <span className="font-medium text-[var(--text-primary)] tabular-nums">
                  {t("models.memoryInspectorSummary", {
                    free: formatGiB(report.freeRamBytes),
                    total: formatGiB(report.totalRamBytes),
                    used: formatGiB(report.usedRamBytes),
                  })}
                </span>
                <span className="font-mono text-[11px] tabular-nums text-[var(--text-muted)]">
                  {usedRatio}%
                </span>
              </div>
              <div className="mt-2 h-2 w-full overflow-hidden rounded-full bg-[var(--bg-well)]">
                <div
                  className="h-full rounded-full bg-[var(--accent-amber)] transition-all duration-300"
                  style={{ width: `${usedRatio}%` }}
                />
              </div>
            </div>
          )}

          {reportLoading && !report ? (
            <div className="flex items-center justify-center gap-2 py-8 text-sm text-[var(--text-muted)]">
              <Loader2 className="h-4 w-4 animate-spin" />
              <span>{t("common.loading")}</span>
            </div>
          ) : report && report.topProcesses.length > 0 ? (
            <div className="divide-y divide-[var(--border-subtle)] rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-surface)]">
              {report.topProcesses.map((proc) => {
                const barPct = Math.max(4, Math.round((proc.memoryBytes / maxProcessBytes) * 100));
                return (
                  <div key={proc.processName} className="space-y-1.5 px-3.5 py-2.5">
                    <div className="flex items-center justify-between gap-3 text-xs">
                      <div className="flex min-w-0 items-center gap-2">
                        <span className="truncate font-medium text-[var(--text-primary)]">
                          {proc.name}
                        </span>
                        <span className="shrink-0 rounded-full border border-[var(--border-subtle)] bg-[var(--bg-muted)] px-2 py-0.5 text-[10px] tabular-nums text-[var(--text-muted)]">
                          {t("models.memoryInspectorProcs", { count: proc.processCount })}
                        </span>
                      </div>
                      <span className="shrink-0 font-mono text-xs font-medium tabular-nums text-[var(--text-primary)]">
                        {formatBytes(proc.memoryBytes)}
                      </span>
                    </div>
                    <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--bg-muted)]">
                      <div
                        className="h-full rounded-full bg-[var(--accent-sky)]/80 transition-all duration-300"
                        style={{ width: `${barPct}%` }}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          ) : (
            <div className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/40 px-4 py-6 text-center text-xs text-[var(--text-muted)]">
              {t("models.memoryInspectorEmpty")}
            </div>
          )}

          <p className="rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/40 px-3.5 py-2.5 text-[11px] leading-relaxed text-[var(--text-secondary)]">
            {t("models.memoryInspectorSafeNote")}
          </p>

          <div className="flex items-center justify-end gap-2 pt-1">
            <Button variant="secondary" size="sm" onClick={() => setInspectorOpen(false)}>
              {t("common.close")}
            </Button>
            <Button
              variant="primary"
              size="sm"
              onClick={handleRefreshAll}
              disabled={refreshing || reportLoading}
            >
              <RefreshCw
                className={`h-3.5 w-3.5 ${refreshing || reportLoading ? "animate-spin" : ""}`}
              />
              {t("models.memoryInspectorRefresh")}
            </Button>
          </div>
        </div>
      </Modal>
    </>
  );
}
