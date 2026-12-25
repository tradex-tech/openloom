import { writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { parquetReadObjects } from "hyparquet";
import { compressors } from "hyparquet-compressors";

const DATASET_BASE =
  "https://huggingface.co/datasets/lmarena-ai/leaderboard-dataset/resolve/main";
const USER_AGENT = "OpenLoom-Rankings-Sync/2.0";
const MIN_GGUF_BYTES = 50 * 1024 * 1024;
const MIB = 1024 * 1024;

const EXCLUDED_GGUF_RE =
  /(^|\/)(mmproj|mtp|dflash|draft|eagle|medusa|engram|patch)/i;

const ORG_LABELS = {
  openai: "OpenAI",
  google: "Google",
  anthropic: "Anthropic",
  meta: "Meta",
  xai: "xAI",
  "microsoft-ai": "Microsoft AI",
  microsoft: "Microsoft",
  alibaba: "Alibaba",
  deepseek: "DeepSeek",
  mistral: "Mistral",
  zai: "Zhipu AI",
  nvidia: "NVIDIA",
  ibm: "IBM",
  moonshot: "Moonshot",
  xiaomi: "Xiaomi",
  minimax: "MiniMax",
  tencent: "Tencent",
  bytedance: "ByteDance",
  midjourney: "Midjourney",
  bfl: "Black Forest Labs",
  "stability-ai": "Stability AI",
};

const LOCAL_LLM_CURATION = [
  {
    id: "gemma-4-31b",
    matches: ["Gemma 4 31B"],
    repoId: "unsloth/gemma-4-31B-it-GGUF",
    paramsLabel: "31B",
    isMoe: false,
    isNew: true,
  },
  {
    id: "qwen3.8-27b",
    matches: ["Qwen3.8-27B"],
    repoId: "unsloth/Qwen3.8-27B-GGUF",
    paramsLabel: "27B",
    isMoe: false,
    isNew: true,
  },
  {
    id: "gemma-4-26b-a4b",
    matches: ["Gemma 4 26B A4B"],
    repoId: "unsloth/gemma-4-26B-A4B-it-GGUF",
    paramsLabel: "26B-A4B",
    isMoe: true,
    isNew: true,
  },
  {
    id: "qwen3.5-27b",
    matches: ["Qwen3.5-27B"],
    repoId: "unsloth/Qwen3.5-27B-GGUF",
    paramsLabel: "27B",
    isMoe: false,
    isNew: true,
  },
  {
    id: "qwen3.5-35b-a3b",
    matches: ["Qwen3.5-35B-A3B"],
    repoId: "unsloth/Qwen3.5-35B-A3B-GGUF",
    paramsLabel: "35B-A3B",
    isMoe: true,
    isNew: true,
  },
  {
    id: "qwen3-30b-a3b-2507",
    matches: ["Qwen3-30B-A3B-Instruct (2507)"],
    repoId: "unsloth/Qwen3-30B-A3B-Instruct-2507-GGUF",
    paramsLabel: "30B-A3B",
    isMoe: true,
    isNew: false,
  },
  {
    id: "gemma-3-27b-it",
    matches: ["Gemma 3 27B IT"],
    repoId: "unsloth/gemma-3-27b-it-GGUF",
    paramsLabel: "27B",
    isMoe: false,
    isNew: false,
  },
  {
    id: "glm-4.7-flash",
    matches: ["GLM-4.7-Flash"],
    repoId: "unsloth/GLM-4.7-Flash-GGUF",
    paramsLabel: "30B-A3B",
    isMoe: true,
    isNew: true,
  },
  {
    id: "nemotron-3-nano-30b-a3b",
    matches: ["NVIDIA-Nemotron-3-Nano-30B-A3B (BF16)"],
    repoId: "unsloth/Nemotron-3-Nano-30B-A3B-GGUF",
    paramsLabel: "30B-A3B",
    isMoe: true,
    isNew: true,
  },
  {
    id: "qwen3-32b",
    matches: ["Qwen3-32B"],
    repoId: "unsloth/Qwen3-32B-GGUF",
    paramsLabel: "32B",
    isMoe: false,
    isNew: false,
  },
  {
    id: "mistral-small-3.2-24b",
    matches: ["Mistral Small 3.2 (2506)"],
    repoId: "unsloth/Mistral-Small-3.2-24B-Instruct-2506-GGUF",
    paramsLabel: "24B",
    isMoe: false,
    isNew: false,
  },
  {
    id: "gemma-3-12b-it",
    matches: ["Gemma 3 12B IT"],
    repoId: "unsloth/gemma-3-12b-it-GGUF",
    paramsLabel: "12B",
    isMoe: false,
    isNew: false,
  },
  {
    id: "granite-4.2-8b",
    matches: ["Granite 4.2 8B"],
    repoId: "ibm-granite/granite-4.2-8b-GGUF",
    paramsLabel: "8B",
    isMoe: false,
    isNew: true,
  },
  {
    id: "gemma-3n-e4b-it",
    matches: ["Gemma 3n E4B IT"],
    repoId: "unsloth/gemma-3n-E4B-it-GGUF",
    paramsLabel: "E4B",
    isMoe: false,
    isNew: false,
  },
  {
    id: "granite-4.2-3b",
    matches: ["Granite 4.2 3B"],
    repoId: "ibm-granite/granite-4.2-3b-GGUF",
    paramsLabel: "3B",
    isMoe: false,
    isNew: true,
  },
  {
    id: "gemma-3-4b-it",
    matches: ["Gemma 3 4B IT"],
    repoId: "unsloth/gemma-3-4b-it-GGUF",
    paramsLabel: "4B",
    isMoe: false,
    isNew: false,
  },
  {
    id: "gpt-oss-20b",
    matches: ["gpt-oss-20b"],
    repoId: "unsloth/gpt-oss-20b-GGUF",
    paramsLabel: "20B-A3.6B",
    isMoe: true,
    isNew: false,
  },
  {
    id: "llama-3.3-70b-instruct",
    matches: ["Llama 3.3 70B Instruct"],
    repoId: "bartowski/Llama-3.3-70B-Instruct-GGUF",
    paramsLabel: "70B",
    isMoe: false,
    isNew: false,
  },
  {
    id: "qwen2.5-coder-32b",
    matches: ["Qwen2.5-Coder-32B-Instruct"],
    repoId: "bartowski/Qwen2.5-Coder-32B-Instruct-GGUF",
    paramsLabel: "32B",
    isMoe: false,
    isNew: false,
  },
  {
    id: "phi-4",
    matches: ["Phi-4"],
    repoId: "unsloth/phi-4-GGUF",
    paramsLabel: "14B",
    isMoe: false,
    isNew: false,
  },
];

const STUDIO_IMAGE_CURATION = [
  {
    id: "qwen-image-2.1-q4",
    catalogId: "qwen-image-2.1-q4",
    name: "Qwen-Image-2.1",
    provider: "Alibaba / leejet",
    matches: ["Qwen-Image-2.1"],
    sizeBytes: 10_547 * MIB,
    role: "t2i",
    isNew: true,
    allowArchive: false,
  },
  {
    id: "qwen-image-edit-q4",
    catalogId: "qwen-image-edit-q4",
    name: "Qwen-Image-Edit",
    provider: "Alibaba / QuantStack",
    matches: ["Qwen-Image-Edit"],
    sizeBytes: 19_084 * MIB,
    role: "edit",
    isNew: false,
    allowArchive: false,
  },
  {
    id: "qwen-image-edit-2511-q4",
    catalogId: "qwen-image-edit-2511-q4",
    name: "Qwen-Image-Edit (2511)",
    provider: "Alibaba / Unsloth",
    matches: ["Qwen-Image-Edit (2511)"],
    sizeBytes: 18_532 * MIB,
    role: "edit",
    isNew: true,
    allowArchive: false,
  },
  {
    id: "flux2-dev-q4",
    catalogId: "flux2-dev-q4",
    name: "FLUX.2 [dev]",
    provider: "Black Forest Labs / Unsloth",
    matches: ["FLUX.2 [dev]"],
    sizeBytes: 32_864 * MIB,
    role: "t2i",
    isNew: true,
    allowArchive: false,
  },
  {
    id: "flux2-klein-9b-q4",
    catalogId: "flux2-klein-9b-q4",
    name: "FLUX.2 [klein] 9B",
    provider: "Black Forest Labs / Unsloth",
    matches: ["FLUX.2 [klein] 9B"],
    sizeBytes: 10_527 * MIB,
    role: "t2i",
    isNew: true,
    allowArchive: false,
  },
  {
    id: "qwen-image-2512-q4",
    catalogId: "qwen-image-2512-q4",
    name: "Qwen-Image (2512)",
    provider: "Alibaba / Unsloth",
    matches: ["Qwen-Image (2512)"],
    sizeBytes: 17_617 * MIB,
    role: "t2i",
    isNew: true,
    allowArchive: false,
  },
  {
    id: "flux2-klein-4b-q4",
    catalogId: "flux2-klein-4b-q4",
    name: "FLUX.2 [klein] 4B",
    provider: "Black Forest Labs / Unsloth",
    matches: ["FLUX.2 [klein] 4B"],
    sizeBytes: 5_187 * MIB,
    role: "t2i",
    isNew: true,
    allowArchive: false,
  },
  {
    id: "z-image-turbo-q4",
    catalogId: "z-image-turbo-q4",
    name: "Z-Image-Turbo",
    provider: "Alibaba / jayn7",
    matches: ["Z-Image-Turbo"],
    sizeBytes: 7_035 * MIB,
    role: "t2i",
    isNew: false,
    allowArchive: false,
  },
  {
    id: "qwen-image-q4",
    catalogId: "qwen-image-q4",
    name: "Qwen-Image",
    provider: "Alibaba / city96",
    matches: ["Qwen-Image"],
    sizeBytes: 17_734 * MIB,
    role: "t2i",
    isNew: false,
    allowArchive: false,
  },
  {
    id: "flux1-kontext-dev-q4",
    catalogId: "flux1-kontext-dev-q4",
    name: "FLUX.1 Kontext [dev]",
    provider: "Black Forest Labs / QuantStack",
    matches: ["FLUX.1 Kontext [dev]"],
    sizeBytes: 11_953 * MIB,
    role: "edit",
    isNew: false,
    allowArchive: false,
  },
  {
    id: "flux1-dev-q4",
    catalogId: "flux1-dev-q4",
    name: "FLUX.1 [dev]",
    provider: "Black Forest Labs / city96",
    matches: ["FLUX.1 [dev] (FP8)", "FLUX.1 [dev]"],
    sizeBytes: 11_962 * MIB,
    role: "t2i",
    isNew: false,
    allowArchive: false,
  },
];

// Variant priority buckets (up to 4 distinct quants per model)
const QUANT_BUCKETS = [
  { key: "UD-Q4_K_XL", regex: /(?:^|[-_/])UD-Q4_K_XL(?=[-_/.\s]|$)/i },
  { key: "Q4_K_M", regex: /(?:^|[-_/])(?:UD-)?Q4_K_M(?=[-_/.\s]|$)/i },
  { key: "MXFP4_MOE", regex: /(?:^|[-_/])MXFP4_MOE(?=[-_/.\s]|$)/i },
  { key: "UD-IQ4_XS", regex: /(?:^|[-_/])UD-IQ4_XS(?=[-_/.\s]|$)/i },
  { key: "Q8_0", regex: /(?:^|[-_/])Q8_0(?=[-_/.\s]|$)/i },
];

function round1(value) {
  return Math.round(Number(value) * 10) / 10;
}

function normalizeDate(val) {
  if (!val) return "";
  if (val instanceof Date) return val.toISOString().slice(0, 10);
  const str = String(val).trim();
  const match = str.match(/^(\d{4}-\d{2}-\d{2})/);
  return match ? match[1] : str;
}

function slugify(input) {
  return String(input)
    .toLowerCase()
    .replace(/[^a-z0-9.]+/g, "-")
    .replace(/^-+|-+$/g, "");
}

function formatProvider(org) {
  if (!org) return "Unknown";
  const key = String(org).toLowerCase();
  if (ORG_LABELS[key]) return ORG_LABELS[key];
  return String(org)
    .split(/[-_\s]+/)
    .filter(Boolean)
    .map((p) => p.charAt(0).toUpperCase() + p.slice(1))
    .join(" ");
}

function formatOpenProvider(org, repoId) {
  const lab = formatProvider(org);
  const publisher = repoId.split("/")[0] || "";
  if (!publisher) return lab;
  const pubLower = publisher.toLowerCase();
  if (lab.toLowerCase() === pubLower || pubLower.includes(lab.toLowerCase())) {
    return lab;
  }
  const nicePub =
    pubLower === "unsloth"
      ? "Unsloth"
      : pubLower === "bartowski"
        ? "Bartowski"
        : pubLower === "ibm-granite"
          ? "IBM"
          : publisher;
  if (nicePub.toLowerCase() === lab.toLowerCase()) return lab;
  return `${lab} / ${nicePub}`;
}

async function fetchParquetRows(relPath) {
  const url = `${DATASET_BASE}/${relPath}`;
  const res = await fetch(url, { headers: { "User-Agent": USER_AGENT } });
  if (!res.ok) {
    throw new Error(`Failed to fetch ${url}: HTTP ${res.status}`);
  }
  const buf = await res.arrayBuffer();
  const file = {
    byteLength: buf.byteLength,
    slice: (start, end) => buf.slice(start, end),
  };
  return parquetReadObjects({ file, compressors });
}

function indexByCategoryBest(rows, categoryName) {
  const map = new Map();
  for (const row of rows) {
    if (row.category !== categoryName) continue;
    const name = String(row.model_name ?? "").trim();
    const rating = Number(row.rating);
    if (!name || !Number.isFinite(rating)) continue;
    const prev = map.get(name);
    if (!prev || rating > Number(prev.rating)) {
      map.set(name, {
        ...row,
        model_name: name,
        rating,
        rank: Number(row.rank ?? 0),
        leaderboard_publish_date: normalizeDate(row.leaderboard_publish_date),
      });
    }
  }
  return map;
}

function findMatchingRow(indexMap, matchers) {
  for (const candidate of matchers) {
    if (indexMap.has(candidate)) return indexMap.get(candidate);
  }
  const lowerMap = new Map();
  for (const [k, v] of indexMap.entries()) {
    lowerMap.set(k.toLowerCase(), v);
  }
  for (const candidate of matchers) {
    const hit = lowerMap.get(candidate.toLowerCase());
    if (hit) return hit;
  }
  return null;
}

function findLatestArchiveRow(rows, matchers) {
  const targets = new Set(matchers.map((m) => m.toLowerCase()));
  let best = null;
  for (const row of rows) {
    if (row.category !== "overall") continue;
    const name = String(row.model_name ?? "").trim();
    const lower = name.toLowerCase();
    if (!targets.has(lower)) continue;
    const date = normalizeDate(row.leaderboard_publish_date);
    const rating = Number(row.rating);
    if (!Number.isFinite(rating)) continue;
    if (!best || date > best.leaderboard_publish_date || (date === best.leaderboard_publish_date && rating > best.rating)) {
      best = {
        ...row,
        model_name: name,
        rating,
        rank: Number(row.rank ?? 0),
        leaderboard_publish_date: date,
      };
    }
  }
  return best;
}

async function fetchRepoTree(repoId) {
  const url = `https://huggingface.co/api/models/${repoId}/tree/main?recursive=true`;
  const res = await fetch(url, { headers: { "User-Agent": USER_AGENT } });
  if (!res.ok) {
    throw new Error(`HF tree API returned HTTP ${res.status} for ${repoId}`);
  }
  return res.json();
}

function extractGgufVariants(repoId, tree) {
  const ggufFiles = tree.filter((entry) => {
    if (entry.type !== "file") return false;
    const p = String(entry.path ?? "");
    if (!p.toLowerCase().endsWith(".gguf")) return false;
    if (EXCLUDED_GGUF_RE.test(p)) return false;
    return true;
  });

  // Group single-file and multi-shard GGUF candidates
  const candidates = [];
  const shardGroups = new Map();

  for (const f of ggufFiles) {
    const p = String(f.path);
    const size = Number(f.size ?? 0);
    const shardMatch = p.match(/^(.*)-(\d{5})-of-(\d{5})\.gguf$/i);
    if (shardMatch) {
      const prefix = shardMatch[1];
      const shardIdx = Number(shardMatch[2]);
      const shardTotal = Number(shardMatch[3]);
      if (!shardGroups.has(prefix)) {
        shardGroups.set(prefix, { shardTotal, files: new Map() });
      }
      shardGroups.get(prefix).files.set(shardIdx, { path: p, size });
    } else if (size >= MIN_GGUF_BYTES) {
      candidates.push({
        repoId,
        filename: p,
        sizeBytes: size,
        shardCount: 1,
      });
    }
  }

  for (const [, group] of shardGroups.entries()) {
    if (group.shardTotal < 2 || group.files.size !== group.shardTotal) continue;
    const first = group.files.get(1);
    if (!first) continue;
    let totalSize = 0;
    for (const part of group.files.values()) {
      totalSize += part.size;
    }
    if (totalSize < MIN_GGUF_BYTES) continue;
    candidates.push({
      repoId,
      filename: first.path,
      sizeBytes: totalSize,
      shardCount: group.shardTotal,
    });
  }

  const picked = [];
  const usedFilenames = new Set();

  for (const bucket of QUANT_BUCKETS) {
    if (picked.length >= 4) break;
    // Prefer exact bucket match; among matches prefer shortest path (root over nested)
    const hits = candidates
      .filter((c) => !usedFilenames.has(c.filename) && bucket.regex.test(c.filename))
      .sort((a, b) => a.filename.length - b.filename.length || a.sizeBytes - b.sizeBytes);
    if (hits.length > 0) {
      const chosen = hits[0];
      // Prefer Q4_K_M over UD-Q4_K_M only if both match? Actually sort above picks standard root file first.
      picked.push(chosen);
      usedFilenames.add(chosen.filename);
    }
  }

  return picked;
}

async function main() {
  console.log("Fetching official LMArena parquet snapshots from Hugging Face...");
  const [textRows, t2iRows, editRows] = await Promise.all([
    fetchParquetRows("text/latest-00000-of-00001.parquet"),
    fetchParquetRows("text_to_image/latest-00000-of-00001.parquet"),
    fetchParquetRows("image_edit/latest-00000-of-00001.parquet"),
  ]);

  console.log(
    `Loaded rows -> text: ${textRows.length}, text_to_image: ${t2iRows.length}, image_edit: ${editRows.length}`,
  );

  // 1. Index LMArena text categories
  const textOverall = indexByCategoryBest(textRows, "overall");
  const textCoding = indexByCategoryBest(textRows, "coding");
  const textHardPrompts = indexByCategoryBest(textRows, "hard_prompts");

  let updatedAt = "";
  for (const r of textOverall.values()) {
    if (r.leaderboard_publish_date > updatedAt) {
      updatedAt = r.leaderboard_publish_date;
    }
  }
  if (!updatedAt) {
    updatedAt = new Date().toISOString().slice(0, 10);
  }

  // Helper to format exact official ranks across all 3 LLM sub-arenas
  function formatLlmSourceNote(overallRow, codingRow, hardRow, suffix) {
    const parts = [`Overall #${overallRow.rank}`];
    if (codingRow) parts.push(`Coding #${codingRow.rank}`);
    if (hardRow) parts.push(`Hard Prompts #${hardRow.rank}`);
    return `LMArena Text Arena Elo (${parts.join(", ")}, ${overallRow.leaderboard_publish_date}). ${suffix}`;
  }

  // 2. Auto-generate LLM closed-source baselines (multi-dimension union, zero hardcoding)
  // Union of:
  //   - Top 3 proprietary models in each of overall / coding / hard_prompts
  //   - Top 1 proprietary model per distinct organization (top 4 orgs) in each of overall / coding / hard_prompts
  const closedLlmNames = new Set();
  for (const catMap of [textOverall, textCoding, textHardPrompts]) {
    const propSorted = [...catMap.values()]
      .filter((r) => String(r.license ?? "").trim() === "Proprietary")
      .sort((a, b) => b.rating - a.rating);
    for (const row of propSorted.slice(0, 3)) {
      closedLlmNames.add(row.model_name);
    }
    const seenOrgs = new Set();
    for (const row of propSorted) {
      const orgKey = String(row.organization ?? "").toLowerCase();
      if (!orgKey || seenOrgs.has(orgKey)) continue;
      seenOrgs.add(orgKey);
      closedLlmNames.add(row.model_name);
      if (seenOrgs.size >= 4) break;
    }
  }

  const llmClosed = [...closedLlmNames]
    .map((name) => {
      const overallRow = textOverall.get(name);
      if (!overallRow) return null;
      const codingRow = textCoding.get(name);
      const hardRow = textHardPrompts.get(name);
      return {
        id: slugify(overallRow.model_name),
        name: overallRow.model_name,
        provider: formatProvider(overallRow.organization),
        paramsLabel: "Cloud",
        isOpenWeight: false,
        isMoe: false,
        isNew: true,
        overallScore: round1(overallRow.rating),
        codingScore: codingRow ? round1(codingRow.rating) : null,
        reasoningScore: hardRow ? round1(hardRow.rating) : null,
        sourceNote: formatLlmSourceNote(
          overallRow,
          codingRow,
          hardRow,
          "Closed-source cloud baseline.",
        ),
        variants: [],
      };
    })
    .filter(Boolean)
    .sort((a, b) => b.overallScore - a.overallScore)
    .slice(0, 8);

  // 3. Sync open-weight local LLMs (LMArena Elo + live HF GGUF tree)
  const llmOpen = [];
  const missingLlm = [];
  const treeCache = new Map();

  for (const spec of LOCAL_LLM_CURATION) {
    const overallRow = findMatchingRow(textOverall, spec.matches);
    if (!overallRow) {
      missingLlm.push(`${spec.id} (not found in LMArena text/overall: ${spec.matches.join(", ")})`);
      continue;
    }

    if (!treeCache.has(spec.repoId)) {
      treeCache.set(spec.repoId, await fetchRepoTree(spec.repoId));
    }
    const variants = extractGgufVariants(spec.repoId, treeCache.get(spec.repoId));
    if (variants.length === 0) {
      missingLlm.push(`${spec.id} (0 valid GGUF variants found in ${spec.repoId})`);
      continue;
    }

    const codingRow = textCoding.get(overallRow.model_name);
    const hardRow = textHardPrompts.get(overallRow.model_name);

    llmOpen.push({
      id: spec.id,
      name: overallRow.model_name,
      provider: formatOpenProvider(overallRow.organization, spec.repoId),
      paramsLabel: spec.paramsLabel,
      isOpenWeight: true,
      isMoe: spec.isMoe,
      isNew: spec.isNew,
      overallScore: round1(overallRow.rating),
      codingScore: codingRow ? round1(codingRow.rating) : null,
      reasoningScore: hardRow ? round1(hardRow.rating) : null,
      sourceNote: formatLlmSourceNote(
        overallRow,
        codingRow,
        hardRow,
        `GGUF verified from ${spec.repoId}.`,
      ),
      variants,
    });
  }

  if (missingLlm.length > 0) {
    throw new Error(`Missing LLM entries during sync:\n- ${missingLlm.join("\n- ")}`);
  }

  const llm = [...llmClosed, ...llmOpen].sort((a, b) => b.overallScore - a.overallScore);

  // 4. Join Image & Edit leaderboards
  const t2iOverall = indexByCategoryBest(t2iRows, "overall");
  const editOverall = indexByCategoryBest(editRows, "overall");

  const imageModelNames = new Set([...t2iOverall.keys(), ...editOverall.keys()]);
  const imageClosedCandidates = [];
  for (const name of imageModelNames) {
    const tRow = t2iOverall.get(name);
    const eRow = editOverall.get(name);
    const ref = tRow ?? eRow;
    if (String(ref.license ?? "").trim() !== "Proprietary") continue;
    const tScore = tRow ? round1(tRow.rating) : null;
    const eScore = eRow ? round1(eRow.rating) : null;
    const overallScore =
      tScore !== null && eScore !== null
        ? round1((tScore + eScore) / 2)
        : (tScore ?? eScore);
    if (overallScore === null) continue;
    const dateParts = [];
    if (tRow) dateParts.push(`T2I #${tRow.rank} (${tRow.leaderboard_publish_date})`);
    if (eRow) dateParts.push(`Edit #${eRow.rank} (${eRow.leaderboard_publish_date})`);
    imageClosedCandidates.push({
      id: slugify(name),
      name,
      organization: String(ref.organization ?? "").toLowerCase(),
      provider: formatProvider(ref.organization),
      isOpenWeight: false,
      isNew: true,
      overallScore,
      t2iScore: tScore,
      editScore: eScore,
      sourceNote: `LMArena Image Elo (${dateParts.join(", ")}). Closed-source cloud baseline.`,
      catalogId: null,
      repoId: null,
      filename: null,
      sizeBytes: 0,
      role: eScore !== null && (tScore === null || eScore > tScore) ? "edit" : "t2i",
    });
  }

  // Union of top #1 proprietary per org (top 5 orgs) in combined overall, text_to_image, and image_edit
  const selectedImgNames = new Set();
  for (const sortKey of ["overallScore", "t2iScore", "editScore"]) {
    const ranked = imageClosedCandidates
      .filter((c) => c[sortKey] !== null)
      .sort((a, b) => b[sortKey] - a[sortKey]);
    const seenOrgs = new Set();
    for (const cand of ranked) {
      if (!cand.organization || seenOrgs.has(cand.organization)) continue;
      seenOrgs.add(cand.organization);
      selectedImgNames.add(cand.name);
      if (seenOrgs.size >= 5) break;
    }
  }

  const imageClosed = imageClosedCandidates
    .filter((c) => selectedImgNames.has(c.name))
    .sort((a, b) => b.overallScore - a.overallScore)
    .slice(0, 6)
    .map(({ organization: _org, ...item }) => item);

  // Open-weight Studio catalog models (with optional archive lookup for retired models)
  const needsArchive = STUDIO_IMAGE_CURATION.some(
    (s) => s.allowArchive && !findMatchingRow(t2iOverall, s.matches) && !findMatchingRow(editOverall, s.matches),
  );
  let t2iArchiveRows = [];
  if (needsArchive) {
    console.log("Fetching LMArena text_to_image historical archive for retired Studio models...");
    t2iArchiveRows = await fetchParquetRows("text_to_image/full-00000-of-00001.parquet");
  }

  const imageOpen = [];
  for (const spec of STUDIO_IMAGE_CURATION) {
    const tRow = findMatchingRow(t2iOverall, spec.matches);
    const eRow = findMatchingRow(editOverall, spec.matches);

    if (tRow || eRow) {
      const tScore = tRow ? round1(tRow.rating) : null;
      const eScore = eRow ? round1(eRow.rating) : null;
      const overallScore =
        tScore !== null && eScore !== null
          ? round1((tScore + eScore) / 2)
          : (tScore ?? eScore);
      const dateParts = [];
      if (tRow) dateParts.push(`T2I #${tRow.rank} (${tRow.leaderboard_publish_date})`);
      if (eRow) dateParts.push(`Edit #${eRow.rank} (${eRow.leaderboard_publish_date})`);
      imageOpen.push({
        id: spec.id,
        name: spec.name,
        provider: spec.provider,
        isOpenWeight: true,
        isNew: spec.isNew,
        overallScore,
        t2iScore: tScore,
        editScore: eScore,
        sourceNote: `LMArena Image Elo (${dateParts.join(", ")}). Ready in OpenLoom Studio catalog.`,
        catalogId: spec.catalogId,
        repoId: null,
        filename: null,
        sizeBytes: spec.sizeBytes,
        role: spec.role,
      });
      continue;
    }

    if (spec.allowArchive && t2iArchiveRows.length > 0) {
      const arch = findLatestArchiveRow(t2iArchiveRows, spec.matches);
      if (arch) {
        const score = round1(arch.rating);
        imageOpen.push({
          id: spec.id,
          name: spec.name,
          provider: spec.provider,
          isOpenWeight: true,
          isNew: false,
          overallScore: score,
          t2iScore: score,
          editScore: null,
          sourceNote: `LMArena Text-to-Image archive Elo (#${arch.rank}, last published ${arch.leaderboard_publish_date}). Ready in OpenLoom Studio catalog.`,
          catalogId: spec.catalogId,
          repoId: null,
          filename: null,
          sizeBytes: spec.sizeBytes,
          role: spec.role,
        });
        continue;
      }
    }

    console.log(`Skipping Studio catalog model "${spec.id}" (no genuine LMArena entry found).`);
  }

  const image = [...imageClosed, ...imageOpen].sort((a, b) => b.overallScore - a.overallScore);

  // 5. Safety guard assertions before writing rankings.json
  if (llmClosed.length < 3) {
    throw new Error(`Safety guard failed: expected >= 3 LLM closed baselines, got ${llmClosed.length}`);
  }
  if (llmOpen.length < 15) {
    throw new Error(`Safety guard failed: expected >= 15 open-weight LLMs, got ${llmOpen.length}`);
  }
  if (imageClosed.length < 3) {
    throw new Error(`Safety guard failed: expected >= 3 image closed baselines, got ${imageClosed.length}`);
  }
  if (imageOpen.length < 10) {
    throw new Error(`Safety guard failed: expected >= 10 open-weight image models, got ${imageOpen.length}`);
  }

  for (const item of [...llm, ...image]) {
    if (!Number.isFinite(item.overallScore) || item.overallScore < 500) {
      throw new Error(`Safety guard failed: invalid overallScore ${item.overallScore} for ${item.id}`);
    }
  }

  const dataset = {
    version: 1,
    updatedAt,
    sources: [
      {
        id: "lmarena",
        name: "LMArena",
        url: "https://lmarena.ai",
      },
      {
        id: "lmarena-dataset",
        name: "LMArena Dataset (HF)",
        url: "https://huggingface.co/datasets/lmarena-ai/leaderboard-dataset",
      },
      {
        id: "huggingface",
        name: "Hugging Face GGUF",
        url: "https://huggingface.co",
      },
    ],
    llm,
    image,
  };

  const outPath = resolve(process.cwd(), "data/rankings.json");
  writeFileSync(outPath, `${JSON.stringify(dataset, null, 2)}\n`, "utf8");

  console.log(`\nSynced data/rankings.json (updatedAt: ${updatedAt})`);
  console.log(`LLM closed baselines (${llmClosed.length}):`);
  for (const m of llmClosed) {
    console.log(`  - ${m.name} [${m.provider}]: overall=${m.overallScore}, coding=${m.codingScore ?? "—"}, reasoning=${m.reasoningScore ?? "—"}`);
  }
  console.log(`LLM open-weight local (${llmOpen.length}):`);
  for (const m of llmOpen.slice(0, 8)) {
    console.log(`  - ${m.name} (${m.paramsLabel}): overall=${m.overallScore}, coding=${m.codingScore ?? "—"}, reasoning=${m.reasoningScore ?? "—"}, variants=${m.variants.length}`);
  }
  console.log(`Image closed baselines (${imageClosed.length}):`);
  for (const m of imageClosed) {
    console.log(`  - ${m.name} [${m.provider}]: overall=${m.overallScore}, t2i=${m.t2iScore ?? "—"}, edit=${m.editScore ?? "—"}`);
  }
  console.log(`Image open-weight catalog (${imageOpen.length}):`);
  for (const m of imageOpen) {
    console.log(`  - ${m.name}: overall=${m.overallScore}, t2i=${m.t2iScore ?? "—"}, edit=${m.editScore ?? "—"}`);
  }
}

main().catch((err) => {
  console.error("Rankings sync failed:", err);
  process.exit(1);
});
