interface OpenLoomLogoProps {
  className?: string;
}

/**
 * Official flat 2D pure-vector OpenLoom brand mark (45° woven diamond).
 * Scales cleanly from 16px system tray / titlebar to 512px display icons.
 */
export function OpenLoomLogo({ className = "h-6 w-6 shrink-0" }: OpenLoomLogoProps) {
  return (
    <svg viewBox="0 0 64 64" className={className} aria-hidden="true">
      <rect width="64" height="64" rx="14" fill="var(--cta)" />
      <g transform="translate(32 32) rotate(45)">
        {/* Base vertical (sky-blue) strands */}
        <rect x="-12.4" y="-17.5" width="5.2" height="35" rx="1.3" fill="var(--accent-sky)" />
        <rect x="-2.6" y="-17.5" width="5.2" height="35" rx="1.3" fill="var(--accent-sky)" />
        <rect x="7.2" y="-17.5" width="5.2" height="35" rx="1.3" fill="var(--accent-sky)" />

        {/* Base horizontal (contrast) strands */}
        <rect x="-17.5" y="-12.4" width="35" height="5.2" rx="1.3" fill="var(--on-cta)" />
        <rect x="-17.5" y="-2.6" width="35" height="5.2" rx="1.3" fill="var(--on-cta)" />
        <rect x="-17.5" y="7.2" width="35" height="5.2" rx="1.3" fill="var(--on-cta)" />

        {/* Seamless over-crossing vertical (sky-blue) weave bridges */}
        <g>
          <rect x="-13.6" y="-2.6" width="7.6" height="5.2" fill="var(--cta)" />
          <rect x="-12.4" y="-4.1" width="5.2" height="8.2" fill="var(--accent-sky)" />

          <rect x="-3.8" y="-12.4" width="7.6" height="5.2" fill="var(--cta)" />
          <rect x="-2.6" y="-13.9" width="5.2" height="8.2" fill="var(--accent-sky)" />

          <rect x="-3.8" y="7.2" width="7.6" height="5.2" fill="var(--cta)" />
          <rect x="-2.6" y="5.7" width="5.2" height="8.2" fill="var(--accent-sky)" />

          <rect x="6.0" y="-2.6" width="7.6" height="5.2" fill="var(--cta)" />
          <rect x="7.2" y="-4.1" width="5.2" height="8.2" fill="var(--accent-sky)" />
        </g>

        {/* Seamless over-crossing horizontal (contrast) weave bridges */}
        <g>
          <rect x="-12.4" y="-13.6" width="5.2" height="7.6" fill="var(--cta)" />
          <rect x="-13.9" y="-12.4" width="8.2" height="5.2" fill="var(--on-cta)" />

          <rect x="-12.4" y="6.0" width="5.2" height="7.6" fill="var(--cta)" />
          <rect x="-13.9" y="7.2" width="8.2" height="5.2" fill="var(--on-cta)" />

          <rect x="-2.6" y="-3.8" width="5.2" height="7.6" fill="var(--cta)" />
          <rect x="-4.1" y="-2.6" width="8.2" height="5.2" fill="var(--on-cta)" />

          <rect x="7.2" y="-13.6" width="5.2" height="7.6" fill="var(--cta)" />
          <rect x="5.7" y="-12.4" width="8.2" height="5.2" fill="var(--on-cta)" />

          <rect x="7.2" y="6.0" width="5.2" height="7.6" fill="var(--cta)" />
          <rect x="5.7" y="7.2" width="8.2" height="5.2" fill="var(--on-cta)" />
        </g>
      </g>
    </svg>
  );
}
