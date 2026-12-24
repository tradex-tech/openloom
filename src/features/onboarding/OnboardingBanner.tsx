import { useEffect, useState } from "react";
import { useTranslation } from "react-i18next";
import { ArrowRight, CheckCircle2, Circle } from "lucide-react";
import { Button } from "@/core/components/Button";
import { tauriClient } from "@/core/ipc/tauriClient";

interface OnboardingBannerProps {
  onNavigate: (id: "models" | "hardware") => void;
}

export function OnboardingBanner({ onNavigate }: OnboardingBannerProps) {
  const { t } = useTranslation();
  const [hasEngine, setHasEngine] = useState<boolean | null>(null);
  const [hasModel, setHasModel] = useState<boolean | null>(null);

  useEffect(() => {
    void Promise.all([tauriClient.listEngines(), tauriClient.listModels()])
      .then(([engines, models]) => {
        setHasEngine(engines.length > 0);
        setHasModel(models.length > 0);
      })
      .catch(() => {
        setHasEngine(true);
        setHasModel(true);
      });
  }, []);

  if (hasEngine === null || hasModel === null || (hasEngine && hasModel)) {
    return null;
  }

  return (
    <div className="bento-card rounded-2xl border border-[var(--border-subtle)] bg-[var(--bg-surface)] p-4 text-xs">
      <div className="mb-2.5 text-sm font-semibold text-[var(--text-primary)]">
        {t("chat.onboardingTitle")}
      </div>
      <div className="flex flex-wrap items-center gap-3">
        <div className="flex items-center gap-2">
          {hasEngine ? (
            <CheckCircle2 className="h-4 w-4 text-[var(--accent-emerald)]" />
          ) : (
            <Circle className="h-4 w-4 text-[var(--text-muted)]" />
          )}
          <span className="text-[var(--text-secondary)]">
            {hasEngine ? t("chat.onboardingEngineDone") : t("chat.onboardingEngine")}
          </span>
          {!hasEngine && (
            <Button size="sm" variant="primary" onClick={() => onNavigate("hardware")}>
              {t("chat.onboardingActionEngine")}
              <ArrowRight className="h-3 w-3" />
            </Button>
          )}
        </div>
        <div className="flex items-center gap-2">
          {hasModel ? (
            <CheckCircle2 className="h-4 w-4 text-[var(--accent-emerald)]" />
          ) : (
            <Circle className="h-4 w-4 text-[var(--text-muted)]" />
          )}
          <span className="text-[var(--text-secondary)]">
            {hasModel ? t("chat.onboardingModelDone") : t("chat.onboardingModel")}
          </span>
          {!hasModel && (
            <Button size="sm" variant="primary" onClick={() => onNavigate("models")}>
              {t("chat.onboardingActionModel")}
              <ArrowRight className="h-3 w-3" />
            </Button>
          )}
        </div>
      </div>
    </div>
  );
}
