---
openbudget_server: feat
---

# Serve `/mcp` from the app server with LeptosKit

The MCP server now runs in `openbudget_kit` on LeptosKit's `leptoskit_mcp`, which handles protocol versions, `server/discover`, level-filtered tool lists, step-up challenges, browser origins, body limits and auditing. Serverpod keeps the OAuth authorization server, personal access tokens and every tool, prompt and resource, which the app server reaches through a token-authenticated JSON-RPC gateway at `POST /agent/v1/mcp-gateway` (`AgentMcpGateway`, replacing `AgentMcpHandler`). The gateway re-checks the token and its level on every call and answers `caller/get` so the app server can verify bearer tokens. `tool/generate_integrations.dart` also writes `openbudget_kit_backend/src/mcp/catalog.json`, and `--check` keeps it in step. Deployments route `/mcp` and `/.well-known/mcp-connect.json` to the app server and set `OPENBUDGET_MCP_PUBLIC_URL` to the same URL as `mcpPublicUrl`; `OPENBUDGET_MCP_ALLOWED_ORIGINS` on the app server replaces the `mcpAllowedOrigins` password.
