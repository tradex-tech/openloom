import type { ReactNode } from "react";
import { Cpu } from "lucide-react";
import { Card } from "@/core/components/Card";
import { ProgressBar } from "@/core/components/ProgressBar";

interface EngineStatusToolbarProps {
  engineName: string;
  installed: boolean;
  statusText: string;
  description: string;
  actions: ReactNode;
  installProgress?: {
    label: string;
    percent: number;
  } | null;
  children?: ReactNode;
}

/**
 * Normalized top engine & local library toolbar card shared across
 * LLM (`llama.cpp`), Image & Edit (`stable-diffusion.cpp`), and future domains.
 */
export function EngineStatusToolbar({
  engineName,
  installed,
  statusText,
  description,
  actions,
  installProgress,
  children,
}: EngineStatusToolbarProps) {
  return (
    <Card className="space-y-3 p-4">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div className="flex min-w-0 items-center gap-3">
          <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-muted)]">
            <Cpu className="h-4 w-4 text-[var(--text-primary)]" />
          </div>
          <div className="min-w-0">
            <div className="flex flex-wrap items-center gap-2 text-sm font-semibold text-[var(--text-primary)]">
              <span>{engineName}</span>
              <span
                className={`h-2 w-2 shrink-0 rounded-full ${
                  installed ? "bg-emerald-500" : "bg-slate-400"
                }`}
              />
              <span className="text-xs font-normal text-[var(--text-muted)]">{statusText}</span>
            </div>
            <p className="mt-0.5 text-xs text-[var(--text-secondary)]">{description}</p>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">{actions}</div>
      </div>

      {installProgress && (
        <div className="space-y-1.5 border-t border-[var(--border-subtle)] pt-3">
          <div className="flex items-center justify-between text-xs">
            <span className="font-medium text-[var(--text-primary)]">{installProgress.label}</span>
            <span className="tabular-nums text-[var(--text-muted)]">
              {Math.round(installProgress.percent)}%
            </span>
          </div>
          <ProgressBar value={installProgress.percent} max={100} />
        </div>
      )}

      {children}
    </Card>
  );
}
