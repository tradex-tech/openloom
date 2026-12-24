export interface GatewaySnippetParams {
  baseUrl: string;
  apiKey: string;
  modelName: string;
}

export interface ToolSnippet {
  id: "opencode" | "ccswitch" | "magpie" | "cursor";
  titleKey: string;
  protocolKey: string;
  content: string;
}

export function buildGatewaySnippets(params: GatewaySnippetParams): ToolSnippet[] {
  const base = params.baseUrl.replace(/\/$/, "");
  const key = params.apiKey.trim() || "openloom-local";
  const model = params.modelName.trim() || "openloom-local";

  const opencode = JSON.stringify(
    {
      provider: {
        openloom: {
          npm: "@ai-sdk/openai-compatible",
          name: "OpenLoom Local",
          options: {
            baseURL: `${base}/v1`,
            apiKey: key,
          },
          models: {
            [model]: { name: model },
          },
        },
      },
    },
    null,
    2,
  );

  const ccswitch = [
    `Base URL: ${base}`,
    `Format: Anthropic Messages (tools + tool_use + thinking SSE supported)`,
    `OpenAI Compatible: ${base}/v1 (chat, completions, embeddings)`,
    `API Key: ${key}`,
    `Model: ${model}`,
  ].join("\n");

  const magpie = [
    `OPENAI_BASE_URL=${base}/v1`,
    `ANTHROPIC_BASE_URL=${base}`,
    `API_KEY=${key}`,
    `MODEL=${model}`,
  ].join("\n");

  const cursor = [
    `Override OpenAI Base URL: ${base}/v1`,
    `OpenAI API Key: ${key}`,
    `Model Name: ${model}`,
  ].join("\n");

  return [
    {
      id: "opencode",
      titleKey: "gateway.tools.opencode",
      protocolKey: "gateway.protocolOpenAi",
      content: opencode,
    },
    {
      id: "ccswitch",
      titleKey: "gateway.tools.ccswitch",
      protocolKey: "gateway.protocolAnthropic",
      content: ccswitch,
    },
    {
      id: "magpie",
      titleKey: "gateway.tools.magpie",
      protocolKey: "gateway.protocolBoth",
      content: magpie,
    },
    {
      id: "cursor",
      titleKey: "gateway.tools.cursor",
      protocolKey: "gateway.protocolOpenAi",
      content: cursor,
    },
  ];
}
