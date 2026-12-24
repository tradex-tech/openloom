import type { ExperienceRating, QuantQualityTier } from "@/core/types/ipc";

export const GIB = 1024 ** 3;
export const MIB = 1024 ** 2;

export function formatGiB(bytes: number): string {
  return `${(bytes / GIB).toFixed(2)} GiB`;
}

export function formatBytes(bytes: number): string {
  if (bytes >= GIB) return `${(bytes / GIB).toFixed(2)} GiB`;
  if (bytes >= MIB) return `${(bytes / MIB).toFixed(1)} MiB`;
  if (bytes >= 1024) return `${(bytes / 1024).toFixed(0)} KiB`;
  return `${bytes} B`;
}

export function formatSpeed(bps: number): string {
  if (bps <= 0) return "0 B/s";
  if (bps >= MIB) return `${(bps / MIB).toFixed(1)} MB/s`;
  if (bps >= 1024) return `${(bps / 1024).toFixed(0)} KB/s`;
  return `${bps} B/s`;
}

export function formatDurationMs(ms: number): string {
  if (ms >= 1000) return `${(ms / 1000).toFixed(2)}s`;
  return `${Math.round(ms)}ms`;
}

export function formatEta(remainingBytes: number, speedBps: number): string {
  if (speedBps <= 0 || remainingBytes <= 0) return "--";
  const secs = Math.ceil(remainingBytes / speedBps);
  if (secs < 60) return `${secs}s`;
  const mins = Math.floor(secs / 60);
  const rem = secs % 60;
  if (mins < 60) return `${mins}m ${rem}s`;
  const hours = Math.floor(mins / 60);
  const rmins = mins % 60;
  return `${hours}h ${rmins}m`;
}

export function ratingBadgeClass(rating: ExperienceRating): string {
  switch (rating) {
    case "fast":
      return "bg-emerald-500/12 text-[var(--accent-emerald)] border-emerald-500/25";
    case "smooth":
      return "bg-sky-500/12 text-[var(--accent)] border-sky-500/25";
    case "usable_slow":
      return "bg-amber-500/12 text-[var(--accent-amber)] border-amber-500/25";
    case "not_recommended":
      return "bg-red-500/12 text-red-700 dark:text-red-300 border-red-500/25";
  }
}

export function quantBadgeClass(tier: QuantQualityTier): string {
  switch (tier) {
    case "lossless":
      return "bg-emerald-500/12 text-[var(--accent-emerald)] border-emerald-500/25";
    case "dynamic_imatrix":
      return "bg-sky-500/12 text-[var(--accent)] border-sky-500/25";
    case "balanced_recommended":
      return "bg-[var(--bg-muted)] text-[var(--text-secondary)] border-[var(--border-subtle)]";
    case "degraded_warning":
      return "bg-red-500/12 text-red-700 dark:text-red-300 border-red-500/25";
  }
}

export function formatCliCommand(args: string[]): string {
  return `llama-server ${args.map((a) => (a.includes(" ") ? `"${a}"` : a)).join(" ")}`;
}
