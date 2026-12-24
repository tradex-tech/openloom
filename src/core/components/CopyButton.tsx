import { useState } from "react";
import { useTranslation } from "react-i18next";
import { Check, Copy } from "lucide-react";
import { Button } from "./Button";

interface CopyButtonProps {
  text: string;
  label?: string;
  copiedLabel?: string;
  size?: "sm" | "md";
}

export function CopyButton({ text, label, copiedLabel, size = "sm" }: CopyButtonProps) {
  const { t } = useTranslation();
  const [copied, setCopied] = useState(false);

  const handleCopy = async () => {
    try {
      await navigator.clipboard.writeText(text);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1600);
    } catch {
      // Clipboard API may be unavailable in restricted contexts.
    }
  };

  return (
    <Button variant="secondary" size={size} onClick={() => void handleCopy()}>
      {copied ? (
        <>
          <Check className="h-3.5 w-3.5 text-emerald-500" />
          {copiedLabel ?? t("common.copied")}
        </>
      ) : (
        <>
          <Copy className="h-3.5 w-3.5" />
          {label ?? t("common.copy")}
        </>
      )}
    </Button>
  );
}
