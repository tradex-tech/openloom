import { describe, expect, it } from "vitest";
import type { RemoteModelResult } from "@/core/types/ipc";
import { basenameOf, formatDownloads, groupRemoteResultsByRepo } from "./groupResults";

function makeItem(overrides: Partial<RemoteModelResult>): RemoteModelResult {
  return {
    repoId: "unsloth/Qwen3-8B-GGUF",
    filename: "Qwen3-8B-Q4_K_M.gguf",
    sizeBytes: 5_000_000_000,
    shardCount: 1,
    quantLabel: "Q4_K_M",
    quantQualityTier: "balanced_recommended",
    downloads: 12000,
    mirror: "huggingface",
    isBestForHardware: false,
    fit: {
      rating: "fast",
      fitScore: 95,
      quantTier: "balanced_recommended",
      isBestForHardware: false,
      isLikelyMoe: false,
      reasonCode: null,
    },
    ...overrides,
  };
}

describe("groupRemoteResultsByRepo", () => {
  it("groups variants by repo, pins bestItem, and sorts repos cleanly", () => {
    const items: RemoteModelResult[] = [
      makeItem({
        repoId: "bartowski/Qwen3-8B-GGUF",
        filename: "Qwen3-8B-Q5_K_M.gguf",
        sizeBytes: 6_000_000_000,
        downloads: 5000,
        isBestForHardware: false,
        fit: {
          rating: "fast",
          fitScore: 92,
          quantTier: "balanced_recommended",
          isBestForHardware: false,
          isLikelyMoe: false,
          reasonCode: null,
        },
      }),
      makeItem({
        repoId: "unsloth/Qwen3-8B-GGUF",
        filename: "Q8_0/Qwen3-8B-Q8_0.gguf",
        sizeBytes: 8_700_000_000,
        downloads: 25000,
        isBestForHardware: false,
        fit: {
          rating: "fast",
          fitScore: 93,
          quantTier: "lossless",
          isBestForHardware: false,
          isLikelyMoe: false,
          reasonCode: null,
        },
      }),
      makeItem({
        repoId: "unsloth/Qwen3-8B-GGUF",
        filename: "Qwen3-8B-UD-Q4_K_XL.gguf",
        sizeBytes: 5_200_000_000,
        downloads: 25000,
        isBestForHardware: true,
        fit: {
          rating: "fast",
          fitScore: 100,
          quantTier: "dynamic_imatrix",
          isBestForHardware: true,
          isLikelyMoe: false,
          reasonCode: null,
        },
      }),
    ];

    const groups = groupRemoteResultsByRepo(items);
    expect(groups).toHaveLength(2);
    expect(groups[0].repoId).toBe("unsloth/Qwen3-8B-GGUF");
    expect(groups[0].author).toBe("unsloth");
    expect(groups[0].repoName).toBe("Qwen3-8B-GGUF");
    expect(groups[0].bestItem.filename).toBe("Qwen3-8B-UD-Q4_K_XL.gguf");
    expect(groups[0].variants).toHaveLength(2);
    expect(groups[0].variants[1].filename).toBe("Q8_0/Qwen3-8B-Q8_0.gguf");
    expect(groups[1].repoId).toBe("bartowski/Qwen3-8B-GGUF");

    expect(basenameOf("Q8_0/Qwen3-8B-Q8_0.gguf")).toBe("Qwen3-8B-Q8_0.gguf");
    expect(formatDownloads(1_250_000)).toBe("1.3M");
    expect(formatDownloads(25_400)).toBe("25.4k");
    expect(formatDownloads(420)).toBe("420");
  });
});
