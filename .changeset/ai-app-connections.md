---
openbudget_server: feat
---

# Connect AI apps to the MCP server with OAuth and full budget control

`/mcp` now signs in Claude, ChatGPT, Gemini, Grok, Muse and other MCP clients with OAuth 2.1: protected resource and authorization server metadata, client ID metadata documents and dynamic registration, PKCE `S256`, resource indicators, `iss` on every redirect, rotating refresh tokens (non-rotating for Google's redirects) and revocation. People approve a connection at `read`, `propose` or `write` on the app's new `/connect` screen and disconnect it under Settings through `AgentOAuthEndpoint`. The handler speaks stateless MCP `2026-07-28` alongside `initialize` for older versions, adds 33 account, transaction, envelope, goal, schedule and proposal tools gated by level with annotations and `securitySchemes`, and serves the Money guide as server instructions, six prompts and resources for the rules, the never-suggest list, every knowledge card and a per-budget brief. Personal access tokens gain `canWrite` and `createAccessTokenWithLevel`. One migration adds `agent_oauth_client`, `agent_oauth_request` and `agent_oauth_grant`. `integrations/openbudget/` packages the server as a Claude plugin, a portable ChatGPT and Codex plugin and a Gemini CLI extension; `tool/generate_integrations.dart --check` keeps its skill and tool table in step with the server in CI.
