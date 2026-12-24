import { useTranslation } from "react-i18next";
import { Cpu, Monitor, RefreshCw } from "lucide-react";
import { Badge } from "@/core/components/Badge";
import { Button } from "@/core/components/Button";
import { Card } from "@/core/components/Card";
import { ArcGauge, BarcodeTickMeter } from "@/core/components/TelemetryWidgets";
import { formatBytes, formatGiB } from "@/core/components/format";
import type { HardwareSnapshot } from "@/core/types/ipc";

interface HardwareCardProps {
  snapshot: HardwareSnapshot | null;
  loading: boolean;
  error: string | null;
  liveVram: { usedBytes: number; budgetBytes: number } | null;
  onRefreshMemory: () => void;
}

export function HardwareCard({
  snapshot,
  loading,
  error,
  liveVram,
  onRefreshMemory,
}: HardwareCardProps) {
  const { t } = useTranslation();

  const primaryGpu =
    snapshot && snapshot.gpus.length > 0
      ? snapshot.gpus.find((g) => g.index === snapshot.selectedGpuIndex) ?? snapshot.gpus[0]
      : null;
  const secondaryGpus =
    snapshot && primaryGpu
      ? snapshot.gpus.filter((g) => g.index !== primaryGpu.index)
      : [];

  const totalRam = snapshot?.totalRamBytes ?? 0;
  const freeRam = snapshot?.freeRamBytes ?? 0;
  const usedRam = Math.max(0, totalRam - freeRam);
  const freeRamPct = totalRam > 0 ? Math.round((freeRam / totalRam) * 100) : 0;
  const usedRamRatio = totalRam > 0 ? Math.min(1, usedRam / totalRam) : 0;

  const vramUsed = liveVram?.usedBytes ?? 0;
  const vramBudget = liveVram?.budgetBytes ?? 0;
  const vramPct = vramBudget > 0 ? Math.round((vramUsed / vramBudget) * 100) : 0;

  return (
    <section className="space-y-4">
      {/* Compact Page Header Row */}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="min-w-0">
          <h1 className="text-lg font-semibold tracking-tight text-[var(--text-primary)]">
            {t("nav.hardware")}
          </h1>
          <p className="mt-0.5 truncate text-xs text-[var(--text-muted)]">
            {snapshot
              ? `${snapshot.os} (${snapshot.arch}) · ${snapshot.cpuBrand}`
              : loading
                ? t("hardware.loading")
                : ""}
          </p>
        </div>
        <Button size="sm" onClick={onRefreshMemory} disabled={loading}>
          <RefreshCw className={`h-3.5 w-3.5 ${loading ? "animate-spin" : ""}`} />
          {t("hardware.refresh")}
        </Button>
      </div>

      {error && (
        <div className="rounded-xl border border-red-500/30 bg-red-500/10 p-3 text-xs text-red-700 dark:text-red-300">
          {error}
        </div>
      )}

      {/* 2 Symmetrical Live Telemetry Hero Cards */}
      <div className="grid gap-4 md:grid-cols-2">
        {/* Card 1: Primary GPU & Live VRAM */}
        <Card className="flex flex-col justify-between gap-4 p-5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex min-w-0 items-center gap-2">
              <Monitor className="h-4 w-4 shrink-0 text-[var(--accent)]" />
              <span className="truncate text-sm font-semibold text-[var(--text-primary)]">
                {primaryGpu ? primaryGpu.name : t("hardware.noGpu")}
              </span>
            </div>
            <div className="flex shrink-0 items-center gap-1.5">
              {primaryGpu && (
                <Badge>{primaryGpu.isIntegrated ? t("hardware.igpu") : t("hardware.dgpu")}</Badge>
              )}
              {snapshot && (
                <Badge className="border-transparent bg-[var(--cta)] font-mono uppercase text-[var(--on-cta)]">
                  {snapshot.recommendedBackend}
                </Badge>
              )}
            </div>
          </div>

          <div className="flex items-center justify-between gap-4">
            <div className="min-w-0 space-y-1">
              <div className="text-xs font-medium text-[var(--text-muted)]">
                {t("hardware.liveVram")}
              </div>
              <div className="whitespace-nowrap text-2xl font-semibold tracking-tight tabular-nums text-[var(--text-primary)]">
                {liveVram && vramBudget > 0
                  ? `${(vramUsed / 1024 ** 3).toFixed(1)} / ${(vramBudget / 1024 ** 3).toFixed(1)} GiB`
                  : "--"}
              </div>
            </div>
            <ArcGauge
              value={vramUsed}
              max={vramBudget || 1}
              size={62}
              strokeWidth={5.5}
              centerLabel={`${vramPct}%`}
            />
          </div>

          <div className="space-y-2 border-t border-[var(--border-subtle)] pt-3">
            <div className="flex flex-wrap items-center justify-between gap-x-4 gap-y-1 text-xs tabular-nums text-[var(--text-secondary)]">
              <span className="whitespace-nowrap">
                {t("hardware.dedicatedVram")}:{" "}
                <strong className="text-[var(--text-primary)]">
                  {primaryGpu ? formatBytes(primaryGpu.dedicatedVramBytes) : "—"}
                </strong>
              </span>
              <span className="whitespace-nowrap">
                {t("hardware.sharedVram")}:{" "}
                <strong className="text-[var(--text-primary)]">
                  {primaryGpu ? formatGiB(primaryGpu.sharedSystemMemoryBytes) : "—"}
                </strong>
              </span>
            </div>

            {secondaryGpus.length > 0 && (
              <div className="flex flex-wrap gap-1.5">
                {secondaryGpus.map((gpu) => (
                  <Badge key={gpu.index}>
                    {gpu.name} · {gpu.isIntegrated ? t("hardware.igpu") : t("hardware.dgpu")}
                  </Badge>
                ))}
              </div>
            )}
          </div>
        </Card>

        {/* Card 2: System RAM & CPU */}
        <Card className="flex flex-col justify-between gap-4 p-5">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Cpu className="h-4 w-4 shrink-0 text-[var(--accent)]" />
              <span className="text-sm font-semibold text-[var(--text-primary)]">
                {t("hardware.kpiFreeRam")}
              </span>
            </div>
            <Badge className="tabular-nums">
              {freeRamPct}% {t("hardware.ramAvailable")}
            </Badge>
          </div>

          <div className="space-y-2.5">
            <div className="flex flex-wrap items-baseline gap-x-2 gap-y-1">
              <span className="whitespace-nowrap text-2xl font-semibold tracking-tight tabular-nums text-[var(--text-primary)]">
                {snapshot ? formatGiB(freeRam) : "--"}
              </span>
              <span className="whitespace-nowrap text-xs tabular-nums text-[var(--text-muted)]">
                / {snapshot ? formatGiB(totalRam) : "--"}
                {snapshot ? ` · ${t("hardware.ramUsed")} ${formatGiB(usedRam)}` : ""}
              </span>
            </div>
            <BarcodeTickMeter
              ticks={32}
              heightClass="h-3"
              segments={[{ ratio: usedRamRatio, color: "var(--accent-sky)" }]}
            />
          </div>

          <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--border-subtle)] pt-3 text-xs">
            <span className="text-[var(--text-secondary)]">
              {snapshot
                ? t("hardware.coresUnit", {
                    physical: snapshot.physicalCores,
                    pCores: snapshot.pCoreCount,
                    logical: snapshot.logicalCores,
                  })
                : "—"}
            </span>
            {snapshot && (
              <div className="flex flex-wrap items-center gap-1">
                {snapshot.availableBackends.map((b) => (
                  <Badge key={b} className="font-mono uppercase">
                    {b}
                  </Badge>
                ))}
              </div>
            )}
          </div>
        </Card>
      </div>
    </section>
  );
}
