interface ProgressBarProps {
  value: number;
  max: number;
  className?: string;
}

export function ProgressBar({ value, max, className = "" }: ProgressBarProps) {
  const pct = max > 0 ? Math.min(100, Math.max(0, (value / max) * 100)) : 0;
  return (
    <div
      className={`h-2 w-full overflow-hidden rounded-full bg-[var(--bg-well)] ${className}`}
    >
      <div
        className="h-full rounded-full bg-[var(--accent-sky)] transition-all duration-150"
        style={{ width: `${pct}%` }}
      />
    </div>
  );
}
