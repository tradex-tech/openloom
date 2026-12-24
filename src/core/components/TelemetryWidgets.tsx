import type { ReactNode } from "react";

interface SparklineChartProps {
  values: number[];
  color?: string;
  height?: number;
  className?: string;
}

/**
 * Lightweight inline SVG sparkline with soft translucent area wash.
 * Used inside Bento KPI cards for subtle telemetry visualization.
 */
export function SparklineChart({
  values,
  color = "var(--accent-sky)",
  height = 36,
  className = "",
}: SparklineChartProps) {
  const safe = values.length >= 2 ? values : [0, 0];
  const width = 120;
  const max = Math.max(...safe, 1);
  const min = Math.min(...safe, 0);
  const range = Math.max(max - min, 1);

  const points = safe.map((v, idx) => {
    const x = (idx / (safe.length - 1)) * width;
    const y = height - 4 - ((v - min) / range) * (height - 8);
    return `${x.toFixed(1)},${y.toFixed(1)}`;
  });

  const linePath = `M ${points.join(" L ")}`;
  const areaPath = `${linePath} L ${width},${height} L 0,${height} Z`;

  return (
    <svg
      viewBox={`0 0 ${width} ${height}`}
      className={`w-full overflow-visible ${className}`}
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <path d={areaPath} fill={color} fillOpacity="0.12" />
      <path
        d={linePath}
        fill="none"
        stroke={color}
        strokeWidth="1.75"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

interface ArcGaugeProps {
  value: number;
  max: number;
  size?: number;
  strokeWidth?: number;
  color?: string;
  centerLabel?: ReactNode;
}

/**
 * Semi-circular arc gauge for GPU VRAM / utilization readouts.
 */
export function ArcGauge({
  value,
  max,
  size = 64,
  strokeWidth = 6,
  color = "var(--accent-sky)",
  centerLabel,
}: ArcGaugeProps) {
  const pct = max > 0 ? Math.min(1, Math.max(0, value / max)) : 0;
  const r = (size - strokeWidth) / 2;
  const cx = size / 2;
  const cy = size / 2;
  const circ = 2 * Math.PI * r;
  const dash = circ * pct;

  return (
    <div className="relative inline-flex shrink-0 items-center justify-center" style={{ width: size, height: size }}>
      <svg width={size} height={size} viewBox={`0 0 ${size} ${size}`} className="-rotate-90">
        <circle
          cx={cx}
          cy={cy}
          r={r}
          fill="none"
          stroke="var(--bg-well)"
          strokeWidth={strokeWidth}
        />
        <circle
          cx={cx}
          cy={cy}
          r={r}
          fill="none"
          stroke={color}
          strokeWidth={strokeWidth}
          strokeLinecap="round"
          strokeDasharray={`${dash} ${circ}`}
          className="transition-all duration-300"
        />
      </svg>
      {centerLabel !== undefined && (
        <span className="absolute text-[11px] font-semibold tabular-nums text-[var(--text-primary)]">
          {centerLabel}
        </span>
      )}
    </div>
  );
}

export interface BarcodeSegment {
  ratio: number;
  color: string;
}

interface BarcodeTickMeterProps {
  segments: BarcodeSegment[];
  ticks?: number;
  heightClass?: string;
  className?: string;
}

/**
 * Northwind-inspired segmented barcode tick meter.
 * Replaces flat progress bars with crisp discrete vertical ticks.
 */
export function BarcodeTickMeter({
  segments,
  ticks = 32,
  heightClass = "h-3.5",
  className = "",
}: BarcodeTickMeterProps) {
  const thresholds: Array<{ end: number; color: string }> = [];
  let cursor = 0;
  for (const seg of segments) {
    if (seg.ratio <= 0) continue;
    cursor = Math.min(1, cursor + seg.ratio);
    thresholds.push({ end: cursor, color: seg.color });
  }

  return (
    <div
      className={`flex w-full items-center gap-[2px] ${heightClass} ${className}`}
      aria-hidden="true"
    >
      {Array.from({ length: ticks }).map((_, idx) => {
        const pos = (idx + 0.5) / ticks;
        const match = thresholds.find((th) => pos <= th.end);
        return (
          <span
            key={idx}
            className="h-full flex-1 rounded-[2px] transition-colors duration-200"
            style={{
              backgroundColor: match ? match.color : "var(--bg-well)",
            }}
          />
        );
      })}
    </div>
  );
}

interface MetricRangeBarProps {
  label: string;
  valueLabel: string;
  value: number;
  max: number;
  color?: string;
  sublabel?: string;
}

/**
 * Clinova-inspired comparative horizontal metric bar for benchmark & budget readouts.
 */
export function MetricRangeBar({
  label,
  valueLabel,
  value,
  max,
  color = "var(--accent-sky)",
  sublabel,
}: MetricRangeBarProps) {
  const pct = max > 0 ? Math.min(100, Math.max(2, (value / max) * 100)) : 0;
  return (
    <div className="space-y-1.5">
      <div className="flex items-baseline justify-between gap-2 text-xs">
        <span className="font-medium text-[var(--text-secondary)]">{label}</span>
        <span className="whitespace-nowrap font-semibold tabular-nums text-[var(--text-primary)]">
          {valueLabel}
        </span>
      </div>
      <div className="h-2 w-full overflow-hidden rounded-full bg-[var(--bg-muted)]">
        <div
          className="h-full rounded-full transition-all duration-300"
          style={{ width: `${pct}%`, backgroundColor: color }}
        />
      </div>
      {sublabel && <p className="text-[11px] text-[var(--text-muted)]">{sublabel}</p>}
    </div>
  );
}
