import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { Cpu, Layers } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Card } from "@/core/components/Card";
import { BarcodeTickMeter } from "@/core/components/TelemetryWidgets";
import { formatGiB } from "@/core/components/format";
import { tauriClient } from "@/core/ipc/tauriClient";
import type { HardwareBudgetSummary } from "@/core/types/ipc";

export function HardwareBudgetBanner() {
  const { t } = useTranslation();
  const [budget, setBudget] = useState<HardwareBudgetSummary | null>(null);

  useEffect(() => {
    void tauriClient
      .getHardwareBudget()
      .then(setBudget)
      .catch(() => {
        // Ignore outside Tauri runtime.
      });
  }, []);

  if (!budget) return null;

  const maxCap = Math.max(budget.maxSmoothMoeBytes, budget.maxFastModelBytes, 1);
  const fastRatio = Math.min(1, budget.maxFastModelBytes / maxCap);
  const moeOnlyRatio = Math.max(0, (budget.maxSmoothMoeBytes - budget.maxFastModelBytes) / maxCap);

  return (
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
          <Badge className="border-amber-500/25 bg-amber-500/12 text-[var(--accent-amber)]">
            {t("models.moeTag")}
          </Badge>
        </div>
        <div className="flex items-baseline justify-between gap-2">
          <span className="whitespace-nowrap text-xl font-semibold tracking-tight tabular-nums text-[var(--text-primary)]">
            {formatGiB(budget.maxSmoothMoeBytes)}
          </span>
          <span className="text-[11px] text-[var(--text-muted)]">GPU + RAM</span>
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
  );
}
