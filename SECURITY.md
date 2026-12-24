# Security Policy

## Reporting a Vulnerability

If you discover a security vulnerability in **OpenLoom**, please **do not** disclose it in a public GitHub issue.

Instead, report it privately to **Tradex CO., LTD. (躍創科技股份有限公司)**:

- **Email**: [service@tradex-tech.com](mailto:service@tradex-tech.com)
- **Phone**: +886-2-7742-0441 (`02-7742-0441`)
- **Subject**: `[OpenLoom Security] <short summary>`

Please include the affected version, OS/environment details, reproduction steps, and potential impact. We aim to acknowledge reports within **3 business days** and share a remediation timeline after triage.

## Security & Privacy Design Principles

- **100% Local-First, Zero Telemetry**: OpenLoom never uploads conversation content, hardware specifications, hardware fingerprints, or usage telemetry.
- **Localhost-Only Gateway by Default**: The API gateway binds strictly to `127.0.0.1` with optional API key authentication.
- **Read-Only External Model Scanning**: Mounted local folders and Ollama / LM Studio directories are strictly read-only; OpenLoom only deletes files explicitly downloaded into its managed models directory.
- **Engine Integrity**: Downloaded `llama.cpp` release archives are verified against SHA-256 digests when published by upstream releases.
- **Scoped Credentials**: Optional HuggingFace tokens are stored locally in SQLite and sent solely to `huggingface.co` / `hf-mirror.com` — never to ModelScope and never written to logs.
- **Clean Process Lifecycle**: On Windows, spawned `llama-server` subprocesses are bound to a `JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE` Job Object so they terminate cleanly with OpenLoom.
