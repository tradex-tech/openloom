# Local API Gateway Integration Guide

OpenLoom runs a unified localhost API gateway at **`http://127.0.0.1:11435`** supporting both **OpenAI** and **Anthropic Messages** protocols simultaneously.

## Supported Endpoints

| Protocol | Endpoints |
| :--- | :--- |
| **OpenAI Compatible** | `GET /v1/models`, `POST /v1/chat/completions`, `POST /v1/completions`, `POST /v1/embeddings` |
| **Anthropic Messages** | `POST /v1/messages` (supports `tools`, `tool_choice`, `tool_use`, `tool_result`, and `thinking` SSE streaming) |

## Recommended Background Settings

1. Open **Settings** (top-right gear icon) → enable **Minimize to System Tray on Close** so OpenLoom stays quietly ready in the background.
2. Open **API Gateway** → enable **Auto-Wake model when Harness / API sends a request**.
3. Set **Idle Auto-Unload** (e.g. `10` minutes) so VRAM/RAM is automatically released when you finish coding.
4. *(Optional)* Configure an API Key if you want token authentication even on localhost.

---

## Tool Setup Snippets

OpenLoom's **API Gateway** page also provides **1-click copy buttons** pre-filled with your current port, key, and active model.

### OpenCode (`opencode.json`)

```json
{
  "$schema": "https://opencode.ai/config.json",
  "provider": {
    "openloom": {
      "npm": "@ai-sdk/openai-compatible",
      "name": "OpenLoom Local",
      "options": {
        "baseURL": "http://127.0.0.1:11435/v1",
        "apiKey": "openloom-local"
      },
      "models": {
        "Qwen3-8B-Q4_K_M": {
          "name": "Qwen3-8B-Q4_K_M"
        }
      }
    }
  }
}
```

### CC Switch / Claude Code (Anthropic Messages)

Point the Anthropic base URL to **`http://127.0.0.1:11435`** (without `/v1` — the client appends `/v1/messages`):

```json
{
  "ANTHROPIC_BASE_URL": "http://127.0.0.1:11435",
  "ANTHROPIC_AUTH_TOKEN": "openloom-local",
  "ANTHROPIC_MODEL": "Qwen3-8B-Q4_K_M"
}
```

### Cursor (OpenAI Override)

1. Open **Cursor Settings → Models**.
2. Enable **Override OpenAI Base URL** and set:
   ```text
   http://127.0.0.1:11435/v1
   ```
3. Set **OpenAI API Key** to `openloom-local` (or your configured key).
4. Add your loaded model name (matching `GET /v1/models`).

### Quick `curl` Smoke Test

```bash
curl http://127.0.0.1:11435/v1/chat/completions \
  -H "Content-Type: application/json" \
  -d '{
    "model": "Qwen3-8B-Q4_K_M",
    "messages": [{ "role": "user", "content": "Say hi in one sentence." }]
  }'
```
