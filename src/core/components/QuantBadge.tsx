import { useTranslation } from "react-i18next";
import { HelpCircle } from "lucide-react";
import type { QuantQualityTier } from "@/core/types/ipc";
import { Badge } from "./Badge";
import { InfoTooltip } from "./InfoTooltip";
import { quantBadgeClass } from "./format";

export type QuantHelpGroup =
  | "q4Balanced"
  | "q4Light"
  | "dynamic"
  | "q5q6High"
  | "q8Lossless"
  | "fp16Raw"
  | "fp8Modern"
  | "q3Compact"
  | "degraded"
  | "unknown";

/** Maps any quantization label into a plain-language help category. */
export function classifyQuantHelpKey(label: string): QuantHelpGroup {
  const norm = label.toUpperCase().replace(/-/g, "_");
  if (!norm || norm === "UNKNOWN") return "unknown";
  if (
    norm.includes("UD_Q2_K") ||
    norm.includes("Q2_K") ||
    norm.includes("IQ2_") ||
    norm.includes("IQ1_") ||
    norm.includes("TQ1_") ||
    norm.includes("TQ2_")
  ) {
    return "degraded";
  }
  if (
    norm.includes("UD_") ||
    norm.includes("DYNAMIC") ||
    norm.includes("IMATRIX") ||
    norm.includes("IQ4_")
  ) {
    return "dynamic";
  }
  if (norm.includes("Q8_0") || norm.includes("Q8_1") || norm.includes("Q8_K")) {
    return "q8Lossless";
  }
  if (norm === "FP16" || norm === "BF16" || norm === "F16" || norm === "F32") {
    return "fp16Raw";
  }
  if (norm.includes("FP8") || norm.includes("MXFP4") || norm.includes("FP4")) {
    return "fp8Modern";
  }
  if (norm.includes("Q3_K") || norm.includes("IQ3_")) {
    return "q3Compact";
  }
  if (norm.includes("Q5_K") || norm.includes("Q5_0") || norm.includes("Q5_1") || norm.includes("Q6_K")) {
    return "q5q6High";
  }
  if (norm.includes("Q4_K_S") || norm === "Q4_0" || norm === "Q4_1") {
    return "q4Light";
  }
  if (norm.includes("Q4_K")) {
    return "q4Balanced";
  }
  return "unknown";
}

interface QuantBadgeProps {
  label: string;
  tier?: QuantQualityTier;
}

/** Renders a quantization badge with a plain-language hover tooltip. */
export function QuantBadge({ label, tier }: QuantBadgeProps) {
  const { t } = useTranslation();
  const group = classifyQuantHelpKey(label);
  const cls = tier ? quantBadgeClass(tier) : undefined;
  return (
    <InfoTooltip
      title={`${label} · ${t(`models.quantHelp.${group}.title`)}`}
      body={t(`models.quantHelp.${group}.body`)}
      hint={t(`models.quantHelp.${group}.hint`)}
    >
      <Badge
        className={`cursor-help border-dashed transition hover:brightness-95 dark:hover:brightness-110 ${cls ?? ""}`}
      >
        {label}
      </Badge>
    </InfoTooltip>
  );
}

interface ArchBadgeProps {
  isMoe: boolean;
}

/** Renders a MoE / Dense architecture badge with a plain-language hover tooltip. */
export function ArchBadge({ isMoe }: ArchBadgeProps) {
  const { t } = useTranslation();
  return (
    <InfoTooltip
      title={t(isMoe ? "models.archHelp.moeTitle" : "models.archHelp.denseTitle")}
      body={t(isMoe ? "models.archHelp.moeBody" : "models.archHelp.denseBody")}
    >
      <Badge className="cursor-help border-dashed transition hover:brightness-95 dark:hover:brightness-110">
        {isMoe ? t("models.moeTag") : t("models.denseTag")}
      </Badge>
    </InfoTooltip>
  );
}

interface HelpIconTooltipProps {
  title: string;
  body: string;
}

/** Subtle `?` icon tooltip for table column headers. */
export function HelpIconTooltip({ title, body }: HelpIconTooltipProps) {
  return (
    <InfoTooltip title={title} body={body} className="inline-flex cursor-help items-center align-middle">
      <HelpCircle className="h-3.5 w-3.5 text-[var(--text-muted)] transition hover:text-[var(--accent)]" />
    </InfoTooltip>
  );
}
