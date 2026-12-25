import { convertFileSrc } from "@tauri-apps/api/core";

export const isTauriRuntime = (): boolean =>
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

export function resolveAssetUrl(filePath: string | null | undefined): string {
  if (!filePath) return "";
  if (
    filePath.startsWith("data:") ||
    filePath.startsWith("blob:") ||
    filePath.startsWith("http://") ||
    filePath.startsWith("https://")
  ) {
    return filePath;
  }
  return isTauriRuntime() ? convertFileSrc(filePath) : filePath;
}

export function fileToBase64DataUrl(
  file: File,
): Promise<{ dataUrl: string; mimeType: string }> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => {
      const res = typeof reader.result === "string" ? reader.result : "";
      if (!res) {
        reject(new Error("Failed reading image file"));
        return;
      }
      resolve({ dataUrl: res, mimeType: file.type || "image/png" });
    };
    reader.onerror = () => reject(reader.error ?? new Error("File read error"));
    reader.readAsDataURL(file);
  });
}

export async function copyImageUrlToClipboard(
  url: string,
  bgFillHex?: string | null,
): Promise<void> {
  if (!url || typeof ClipboardItem === "undefined" || !navigator.clipboard?.write) {
    throw new Error("Clipboard image write not supported in this context");
  }
  const img = new Image();
  img.crossOrigin = "anonymous";
  await new Promise<void>((resolve, reject) => {
    img.onload = () => resolve();
    img.onerror = () => reject(new Error("Failed loading image for clipboard"));
    img.src = url;
  });

  const canvas = document.createElement("canvas");
  canvas.width = img.naturalWidth || img.width;
  canvas.height = img.naturalHeight || img.height;
  const ctx = canvas.getContext("2d");
  if (!ctx) throw new Error("Canvas context unavailable");

  if (bgFillHex && bgFillHex !== "checkerboard") {
    ctx.fillStyle = bgFillHex;
    ctx.fillRect(0, 0, canvas.width, canvas.height);
  }
  ctx.drawImage(img, 0, 0);

  const blob = await new Promise<Blob | null>((resolve) =>
    canvas.toBlob((b) => resolve(b), "image/png"),
  );
  if (!blob) throw new Error("Failed encoding clipboard PNG");
  await navigator.clipboard.write([new ClipboardItem({ "image/png": blob })]);
}

export function formatBytesCompact(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  const mb = kb / 1024;
  return `${mb.toFixed(2)} MB`;
}

export function formatAssetMeta(w: number, h: number, sizeBytes: number): string {
  return `${w} x ${h} · ${formatBytesCompact(sizeBytes)}`;
}

export type StudioAspectRatio = "1:1" | "16:9" | "9:16" | "4:3" | "3:4";

export function aspectRatioToSize(ratio: StudioAspectRatio): {
  width: number;
  height: number;
} {
  switch (ratio) {
    case "16:9":
      return { width: 1344, height: 768 };
    case "9:16":
      return { width: 768, height: 1344 };
    case "4:3":
      return { width: 1152, height: 896 };
    case "3:4":
      return { width: 896, height: 1152 };
    case "1:1":
    default:
      return { width: 1024, height: 1024 };
  }
}

export const CHECKERBOARD_STYLE: Record<string, string> = {
  backgroundImage:
    "linear-gradient(45deg, rgba(148,163,184,0.22) 25%, transparent 25%), " +
    "linear-gradient(-45deg, rgba(148,163,184,0.22) 25%, transparent 25%), " +
    "linear-gradient(45deg, transparent 75%, rgba(148,163,184,0.22) 75%), " +
    "linear-gradient(-45deg, transparent 75%, rgba(148,163,184,0.22) 75%)",
  backgroundSize: "16px 16px",
  backgroundPosition: "0 0, 0 8px, 8px -8px, -8px 0",
};
