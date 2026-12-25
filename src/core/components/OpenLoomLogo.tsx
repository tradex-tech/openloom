import { useId } from "react";

interface OpenLoomLogoProps {
  className?: string;
}

/**
 * Official flat 2D pure-vector OpenLoom brand mark (45° woven diamond).
 * Transparent background with genuine cutout weave gaps; enlarged to ~96%
 * full-bleed inside the viewBox and adapts cleanly across light/dark themes.
 */
export function OpenLoomLogo({ className = "h-6 w-6 shrink-0" }: OpenLoomLogoProps) {
  const uid = useId().replace(/:/g, "");
  const maskV = `openloom-v-${uid}`;
  const maskH = `openloom-h-${uid}`;

  return (
    <svg viewBox="0 0 64 64" className={className} aria-hidden="true">
      <defs>
        <mask id={maskV} maskUnits="userSpaceOnUse" x="-32" y="-32" width="64" height="64">
          <rect x="-32" y="-32" width="64" height="64" fill="#ffffff" />
          {/* 5 horizontal-over-vertical crossings cut out cleanly */}
          <rect x="-20.1" y="-20.1" width="11.4" height="11.4" fill="#000000" />
          <rect x="-20.1" y="8.7" width="11.4" height="11.4" fill="#000000" />
          <rect x="-5.7" y="-5.7" width="11.4" height="11.4" fill="#000000" />
          <rect x="8.7" y="-20.1" width="11.4" height="11.4" fill="#000000" />
          <rect x="8.7" y="8.7" width="11.4" height="11.4" fill="#000000" />
        </mask>
        <mask id={maskH} maskUnits="userSpaceOnUse" x="-32" y="-32" width="64" height="64">
          <rect x="-32" y="-32" width="64" height="64" fill="#ffffff" />
          {/* 4 vertical-over-horizontal crossings cut out cleanly */}
          <rect x="-20.1" y="-5.7" width="11.4" height="11.4" fill="#000000" />
          <rect x="-5.7" y="-20.1" width="11.4" height="11.4" fill="#000000" />
          <rect x="-5.7" y="8.7" width="11.4" height="11.4" fill="#000000" />
          <rect x="8.7" y="-5.7" width="11.4" height="11.4" fill="#000000" />
        </mask>
      </defs>

      <g transform="translate(32 32) rotate(45)">
        <g mask={`url(#${maskV})`}>
          <rect x="-18.3" y="-25.5" width="7.8" height="51" rx="2" fill="var(--accent-sky)" />
          <rect x="-3.9" y="-25.5" width="7.8" height="51" rx="2" fill="var(--accent-sky)" />
          <rect x="10.5" y="-25.5" width="7.8" height="51" rx="2" fill="var(--accent-sky)" />
        </g>

        <g mask={`url(#${maskH})`}>
          <rect x="-25.5" y="-18.3" width="51" height="7.8" rx="2" fill="var(--text-primary)" />
          <rect x="-25.5" y="-3.9" width="51" height="7.8" rx="2" fill="var(--text-primary)" />
          <rect x="-25.5" y="10.5" width="51" height="7.8" rx="2" fill="var(--text-primary)" />
        </g>
      </g>
    </svg>
  );
}
