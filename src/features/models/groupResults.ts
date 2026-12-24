import type { MirrorId, RemoteModelResult } from "@/core/types/ipc";

export interface RepoModelGroup {
  repoId: string;
  author: string;
  repoName: string;
  downloads: number;
  mirror: MirrorId;
  bestItem: RemoteModelResult;
  variants: RemoteModelResult[];
  topFitScore: number;
  hasBestMatch: boolean;
}

/** Splits `author/repo` cleanly into `[author, repoName]`. */
function splitRepoId(repoId: string): [string, string] {
  const idx = repoId.indexOf("/");
  if (idx === -1) return ["", repoId];
  return [repoId.slice(0, idx), repoId.slice(idx + 1)];
}

/** Returns the file basename for display even when a GGUF lives in a nested folder. */
export function basenameOf(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

/** Formats download counts concisely (`1.2M`, `14.5k`, `850`). */
export function formatDownloads(count: number): string {
  if (count >= 1_000_000) return `${(count / 1_000_000).toFixed(1)}M`;
  if (count >= 1_000) return `${(count / 1_000).toFixed(1)}k`;
  return String(count);
}

/**
 * Groups flattened `RemoteModelResult` items by `repoId` (author/model), promoting
 * the best-matching quantization as `bestItem` while keeping all sibling versions
 * accessible under `variants`.
 */
export function groupRemoteResultsByRepo(results: RemoteModelResult[]): RepoModelGroup[] {
  const map = new Map<string, RemoteModelResult[]>();
  for (const item of results) {
    const existing = map.get(item.repoId);
    if (existing) {
      existing.push(item);
    } else {
      map.set(item.repoId, [item]);
    }
  }

  const groups: RepoModelGroup[] = [];
  for (const [repoId, items] of map.entries()) {
    const sorted = [...items].sort((a, b) => {
      if (a.isBestForHardware !== b.isBestForHardware) {
        return a.isBestForHardware ? -1 : 1;
      }
      if (a.fit.fitScore !== b.fit.fitScore) {
        return b.fit.fitScore - a.fit.fitScore;
      }
      return a.sizeBytes - b.sizeBytes;
    });

    const bestItem = sorted[0];
    const [author, repoName] = splitRepoId(repoId);
    groups.push({
      repoId,
      author,
      repoName,
      downloads: bestItem.downloads,
      mirror: bestItem.mirror,
      bestItem,
      variants: sorted,
      topFitScore: bestItem.fit.fitScore,
      hasBestMatch: sorted.some((v) => v.isBestForHardware),
    });
  }

  groups.sort((a, b) => {
    if (a.hasBestMatch !== b.hasBestMatch) {
      return a.hasBestMatch ? -1 : 1;
    }
    if (a.topFitScore !== b.topFitScore) {
      return b.topFitScore - a.topFitScore;
    }
    return b.downloads - a.downloads;
  });

  return groups;
}
