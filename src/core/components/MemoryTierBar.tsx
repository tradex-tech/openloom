import { useTranslation } from "react-i18next";
import type { LaunchPlan } from "@/core/types/ipc";
import { BarcodeTickMeter } from "./TelemetryWidgets";
import { formatBytes, formatGiB } from "./format";

interface MemoryTierBarProps {
  plan: LaunchPlan;
  compact?: boolean;
}

export function MemoryTierBar({ plan, compact = false }: MemoryTierBarProps) {
  const { t } = useTranslation();
  const denom = Math.max(
    plan.totalSystemRamBytes,
    plan.estimatedGpuBytes + plan.estimatedRamBytes + plan.osReserveBytes,
    1,
  );
  const gpuRatio = Math.min(1, plan.estimatedGpuBytes / denom);
  const ramRatio = Math.min(1, plan.estimatedRamBytes / denom);
  const osRatio = Math.min(1, plan.osReserveBytes / denom);

  return (
    <div
      className={`rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 ${
        compact ? "p-3" : "p-3.5"
      }`}
    >
      <div className="mb-2.5 flex flex-wrap items-center justify-between gap-2 text-xs font-medium">
        <span className="text-[var(--text-primary)]">{t("planner.memoryBar")}</span>
        <span className="whitespace-nowrap tabular-nums text-[var(--text-muted)]">
          {t("planner.kvCache", {
            type: plan.kvCacheType,
            ctx: plan.contextLength,
          })}
          : {formatBytes(plan.estimatedKvCacheBytes)}
        </span>
      </div>
      <BarcodeTickMeter
        ticks={compact ? 28 : 40}
        heightClass="h-3.5"
        segments={[
          { ratio: gpuRatio, color: "var(--accent-sky)" },
          { ratio: ramRatio, color: "var(--accent-amber)" },
          { ratio: osRatio, color: "var(--accent-emerald)" },
        ]}
      />
      <div className="mt-2.5 flex flex-wrap gap-x-5 gap-y-1 text-[11px] text-[var(--text-secondary)]">
        <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
          <span
            className="h-2 w-2 rounded-full"
            style={{ backgroundColor: "var(--accent-sky)" }}
          />
          {t("planner.gpuPool")}:{" "}
          <strong className="tabular-nums text-[var(--text-primary)]">
            {formatGiB(plan.estimatedGpuBytes)}
          </strong>
        </span>
        <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
          <span
            className="h-2 w-2 rounded-full"
            style={{ backgroundColor: "var(--accent-amber)" }}
          />
          {t("planner.ramPool")}:{" "}
          <strong className="tabular-nums text-[var(--text-primary)]">
            {formatGiB(plan.estimatedRamBytes)}
          </strong>
        </span>
        <span className="inline-flex items-center gap-1.5 whitespace-nowrap">
          <span
            className="h-2 w-2 rounded-full"
            style={{ backgroundColor: "var(--accent-emerald)" }}
          />
          {t("planner.osReserve")}:{" "}
          <strong className="tabular-nums text-[var(--text-primary)]">
            {formatGiB(plan.osReserveBytes)}
          </strong>
        </span>
      </div>
    </div>
  );
}
