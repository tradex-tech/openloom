import { useTranslation } from "react-i18next";
import { Badge } from "@/core/components/Badge";
import { Card } from "@/core/components/Card";
import { CopyButton } from "@/core/components/CopyButton";
import type { ToolSnippet } from "./snippets";

interface CopyConfigCardProps {
  snippet: ToolSnippet;
}

export function CopyConfigCard({ snippet }: CopyConfigCardProps) {
  const { t } = useTranslation();

  return (
    <Card className="flex flex-col justify-between gap-3 p-4">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <span className="text-sm font-semibold">{t(snippet.titleKey)}</span>
        <div className="flex items-center gap-2">
          <Badge>{t(snippet.protocolKey)}</Badge>
          <CopyButton text={snippet.content} />
        </div>
      </div>
      <pre
        className="overflow-x-auto rounded-xl border border-[var(--border-subtle)] p-3 font-mono text-[11px] leading-relaxed"
        style={{ backgroundColor: "var(--code-bg)", color: "var(--on-code)" }}
      >
        {snippet.content}
      </pre>
    </Card>
  );
}
