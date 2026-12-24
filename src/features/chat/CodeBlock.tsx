import type { CSSProperties, ReactNode } from "react";
import { useTranslation } from "react-i18next";
import { Download } from "lucide-react";
import { Button } from "@/core/components/Button";
import { CopyButton } from "@/core/components/CopyButton";
import { extensionForLanguage } from "./markdown";

interface CodeBlockProps {
  language: string;
  code: string;
}

const TOKEN_REGEX =
  /(\/\/[^\n]*|#[^\n]*|--[^\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|`(?:\\.|[^`\\])*`|\b(?:fn|let|mut|pub|struct|enum|impl|match|if|else|for|while|loop|return|async|await|use|mod|const|var|function|export|import|from|class|extends|interface|type|def|elif|pass|with|as|try|except|finally|SELECT|FROM|WHERE|INSERT|UPDATE|DELETE|CREATE|TABLE|JOIN|ORDER|BY|true|false|null|None|Some|Ok|Err|self|Self)\b|\b\d+(?:\.\d+)?\b)/g;

function highlightCode(code: string): ReactNode[] {
  const parts: ReactNode[] = [];
  let lastIndex = 0;
  TOKEN_REGEX.lastIndex = 0;
  let match: RegExpExecArray | null = TOKEN_REGEX.exec(code);
  let key = 0;

  while (match !== null) {
    if (match.index > lastIndex) {
      parts.push(code.slice(lastIndex, match.index));
    }
    const tok = match[0];
    let style: CSSProperties = { color: "var(--syn-keyword)" };
    if (tok.startsWith("//") || tok.startsWith("#") || tok.startsWith("--")) {
      style = { color: "var(--syn-comment)", fontStyle: "italic" };
    } else if (tok.startsWith('"') || tok.startsWith("'") || tok.startsWith("`")) {
      style = { color: "var(--syn-string)" };
    } else if (/^\d/.test(tok)) {
      style = { color: "var(--syn-number)" };
    } else if (/^(true|false|null|None|Some|Ok|Err)$/.test(tok)) {
      style = { color: "var(--syn-fn)" };
    }
    parts.push(
      <span key={key++} style={style}>
        {tok}
      </span>,
    );
    lastIndex = match.index + tok.length;
    match = TOKEN_REGEX.exec(code);
  }

  if (lastIndex < code.length) {
    parts.push(code.slice(lastIndex));
  }
  return parts;
}

export function CodeBlock({ language, code }: CodeBlockProps) {
  const { t } = useTranslation();

  const handleDownload = () => {
    const ext = extensionForLanguage(language);
    const blob = new Blob([code], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = `snippet.${ext}`;
    a.click();
    URL.revokeObjectURL(url);
  };

  return (
    <div
      className="my-2 overflow-hidden rounded-xl border border-[var(--border-subtle)]"
      style={{ backgroundColor: "var(--code-bg)", color: "var(--on-code)" }}
    >
      <div className="flex items-center justify-between border-b border-[var(--border-subtle)] bg-[var(--bg-muted)]/60 px-3.5 py-1.5 text-[11px]">
        <span className="font-mono font-medium uppercase tracking-wide text-[var(--text-muted)]">
          {language || "text"}
        </span>
        <div className="flex items-center gap-1">
          <CopyButton text={code} size="sm" />
          <Button size="sm" variant="ghost" onClick={handleDownload}>
            <Download className="h-3.5 w-3.5" />
            {t("chat.downloadCode")}
          </Button>
        </div>
      </div>
      <pre className="overflow-x-auto p-3.5 font-mono text-xs leading-relaxed">
        <code>{highlightCode(code)}</code>
      </pre>
    </div>
  );
}
