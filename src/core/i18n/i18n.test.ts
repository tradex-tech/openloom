import { describe, expect, it } from "vitest";
import enUS from "./en-US.json";
import zhCN from "./zh-CN.json";
import zhTW from "./zh-TW.json";

function collectLeafKeys(obj: Record<string, unknown>, prefix = ""): string[] {
  const keys: string[] = [];
  for (const [k, v] of Object.entries(obj)) {
    const full = prefix ? `${prefix}.${k}` : k;
    if (v !== null && typeof v === "object" && !Array.isArray(v)) {
      keys.push(...collectLeafKeys(v as Record<string, unknown>, full));
    } else {
      keys.push(full);
      expect(String(v).trim().length, `Empty i18n value for key ${full}`).toBeGreaterThan(0);
    }
  }
  return keys.sort();
}

describe("i18n dictionaries", () => {
  it("have identical key sets and non-empty values across zh-CN, zh-TW, and en-US", () => {
    const enKeys = collectLeafKeys(enUS);
    const cnKeys = collectLeafKeys(zhCN);
    const twKeys = collectLeafKeys(zhTW);
    expect(cnKeys).toEqual(enKeys);
    expect(twKeys).toEqual(enKeys);
  });
});
