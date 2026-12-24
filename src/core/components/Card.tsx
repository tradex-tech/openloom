import type { ReactNode } from "react";

interface CardProps {
  className?: string;
  children: ReactNode;
}

export function Card({ className = "", children }: CardProps) {
  return (
    <div
      className={`bento-card rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-5 ${className}`}
    >
      {children}
    </div>
  );
}
