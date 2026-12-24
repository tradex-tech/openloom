import { describe, expect, it } from "vitest";
import { buildGatewaySnippets } from "./snippets";

describe("gateway config snippets", () => {
  it("generates valid configs for OpenCode, CC Switch, Magpie, and Cursor", () => {
    const list = buildGatewaySnippets({
      baseUrl: "http://127.0.0.1:11435",
      apiKey: "secret-k",
      modelName: "Qwen3-8B",
    });
    expect(list.map((s) => s.id)).toEqual(["opencode", "ccswitch", "magpie", "cursor"]);

    const opencodeJson = JSON.parse(list[0].content);
    expect(opencodeJson.provider.openloom.options.baseURL).toBe("http://127.0.0.1:11435/v1");
    expect(opencodeJson.provider.openloom.options.apiKey).toBe("secret-k");
    expect(opencodeJson.provider.openloom.models["Qwen3-8B"].name).toBe("Qwen3-8B");
    expect(list[1].content).toContain("Anthropic Messages");
    expect(list[2].content).toContain("ANTHROPIC_BASE_URL=http://127.0.0.1:11435");
    expect(list[3].content).toContain("Override OpenAI Base URL: http://127.0.0.1:11435/v1");
  });
});
