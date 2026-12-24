import type { ReactNode } from "react";

interface BadgeProps {
  className?: string;
  children: ReactNode;
}

export function Badge({ className = "", children }: BadgeProps) {
  return (
    <span
      className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[11px] font-medium whitespace-nowrap tabular-nums ${
        className ||
        "border-[var(--border-subtle)] bg-[var(--bg-muted)] text-[var(--text-secondary)]"
      }`}
    >
      {children}
    </span>
  );
}
