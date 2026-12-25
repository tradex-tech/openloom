import { useState } from "react";
import { useTranslation } from "react-i18next";
import { open } from "@tauri-apps/plugin-dialog";
import { FolderOpen, Layers, X } from "lucide-react";
import { Button } from "@/core/components/Button";
import { Modal } from "@/core/components/Modal";
import { ProgressBar } from "@/core/components/ProgressBar";
import type { UpscalePreset } from "@/core/types/ipc";
import type { ActiveStudioJob } from "./useStudioStore";

interface BatchQueueModalProps {
  open: boolean;
  onClose: () => void;
  activeJob: ActiveStudioJob | null;
  onStartBatch: (params: {
    paths: string[];
    tool: "bg_remove" | "upscale";
    outputDir: string;
    scale?: 2 | 4;
    preset?: UpscalePreset;
  }) => Promise<void>;
  onCancel: () => Promise<void>;
}

export function BatchQueueModal({
  open: isOpen,
  onClose,
  activeJob,
  onStartBatch,
  onCancel,
}: BatchQueueModalProps) {
  const { t } = useTranslation();
  const [paths, setPaths] = useState<string[]>([]);
  const [outputDir, setOutputDir] = useState("");
  const [tool, setTool] = useState<"bg_remove" | "upscale">("bg_remove");
  const [scale, setScale] = useState<2 | 4>(2);
  const [preset, setPreset] = useState<UpscalePreset>("photo");

  const runningBatch = activeJob?.batchId !== undefined;

  const pickFiles = async () => {
    const selected = await open({
      multiple: true,
      filters: [{ name: "Images", extensions: ["png", "jpg", "jpeg", "webp"] }],
    });
    if (Array.isArray(selected)) {
      setPaths(selected);
    } else if (typeof selected === "string") {
      setPaths([selected]);
    }
  };

  const pickOutputDir = async () => {
    const selected = await open({ directory: true });
    if (typeof selected === "string") {
      setOutputDir(selected);
    }
  };

  const handleStart = async () => {
    if (paths.length === 0 || !outputDir) return;
    await onStartBatch({ paths, tool, outputDir, scale, preset });
  };

  return (
    <Modal
      open={isOpen}
      title={t("studio.batch.title")}
      onClose={onClose}
      closeLabel={t("common.close")}
    >
      <div className="space-y-4 text-xs">
        <p className="text-[var(--text-secondary)]">{t("studio.batch.desc")}</p>

        {/* Tool selector */}
        <div className="grid grid-cols-2 gap-2">
          <button
            type="button"
            onClick={() => setTool("bg_remove")}
            className={`rounded-xl border px-3 py-2 text-left font-medium transition cursor-pointer ${
              tool === "bg_remove"
                ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                : "border-[var(--border-subtle)] text-[var(--text-secondary)]"
            }`}
          >
            {t("studio.tools.bgRemove")}
          </button>
          <button
            type="button"
            onClick={() => setTool("upscale")}
            className={`rounded-xl border px-3 py-2 text-left font-medium transition cursor-pointer ${
              tool === "upscale"
                ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                : "border-[var(--border-subtle)] text-[var(--text-secondary)]"
            }`}
          >
            {t("studio.tools.upscale")}
          </button>
        </div>

        {tool === "upscale" && (
          <div className="flex flex-wrap items-center gap-3 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3">
            <div className="flex items-center gap-1">
              {([2, 4] as const).map((s) => (
                <button
                  key={s}
                  type="button"
                  onClick={() => setScale(s)}
                  className={`rounded-lg border px-2.5 py-1 tabular-nums cursor-pointer ${
                    scale === s
                      ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                      : "border-[var(--border-subtle)] text-[var(--text-secondary)]"
                  }`}
                >
                  {s}x
                </button>
              ))}
            </div>
            <div className="flex items-center gap-1">
              {(["photo", "anime", "fast"] as const).map((p) => (
                <button
                  key={p}
                  type="button"
                  onClick={() => setPreset(p)}
                  className={`rounded-lg border px-2.5 py-1 cursor-pointer ${
                    preset === p
                      ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--text-primary)]"
                      : "border-[var(--border-subtle)] text-[var(--text-secondary)]"
                  }`}
                >
                  {t(`studio.upscale.${p}`)}
                </button>
              ))}
            </div>
          </div>
        )}

        {/* Source files */}
        <div className="flex items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3">
          <div className="flex min-w-0 items-center gap-2 text-[var(--text-secondary)]">
            <Layers className="h-4 w-4 shrink-0" />
            <span className="truncate tabular-nums">
              {paths.length > 0
                ? t("studio.batch.selectedFiles", { count: paths.length })
                : t("studio.batch.noFiles")}
            </span>
          </div>
          <Button variant="secondary" size="sm" onClick={() => void pickFiles()}>
            {t("studio.batch.pickFiles")}
          </Button>
        </div>

        {/* Output directory */}
        <div className="flex items-center justify-between gap-2 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3">
          <div className="flex min-w-0 items-center gap-2 text-[var(--text-secondary)]">
            <FolderOpen className="h-4 w-4 shrink-0" />
            <span className="truncate">{outputDir || t("studio.batch.noOutputDir")}</span>
          </div>
          <Button variant="secondary" size="sm" onClick={() => void pickOutputDir()}>
            {t("studio.batch.pickOutputDir")}
          </Button>
        </div>

        {runningBatch && activeJob && (
          <div className="space-y-1.5 rounded-xl border border-[var(--border-subtle)] bg-[var(--bg-canvas)] p-3">
            <div className="flex items-center justify-between text-[var(--text-secondary)]">
              <span className="tabular-nums">
                {activeJob.itemIndex ?? 0} / {activeJob.itemTotal ?? paths.length}
              </span>
              <span className="tabular-nums">{Math.round(activeJob.percent)}%</span>
            </div>
            <ProgressBar value={activeJob.percent} max={100} />
          </div>
        )}

        <div className="flex justify-end gap-2 pt-1">
          {runningBatch ? (
            <Button variant="danger" onClick={() => void onCancel()}>
              <X className="h-3.5 w-3.5" />
              <span>{t("studio.job.cancel")}</span>
            </Button>
          ) : (
            <>
              <Button variant="secondary" onClick={onClose}>
                {t("common.cancel")}
              </Button>
              <Button
                disabled={paths.length === 0 || !outputDir}
                onClick={() => void handleStart()}
              >
                {t("studio.batch.start")}
              </Button>
            </>
          )}
        </div>
      </div>
    </Modal>
  );
}
