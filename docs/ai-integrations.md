# OpenBudget in outside AI apps

Researched 4 December 2026. The goal: anyone can use OpenBudget from the AI
subscription they already have, with the same behaviour and rules as the
in-app Money guide, or use OpenBudget's own model, or bring their own.

What is built is in [agent-mcp.md](agent-mcp.md) (the server) and
[integrations/README.md](../integrations/README.md) (setup per app).

## One server, every app

Every major assistant now takes remote MCP servers, so OpenBudget ships one
MCP server and one OAuth server rather than an integration per vendor. The
differences between vendors are all in sign-in and packaging, and the server
satisfies all of them at once:

| App                | How it connects                                        | Sign-in needs                                                                                      |
| ------------------ | ------------------------------------------------------ | -------------------------------------------------------------------------------------------------- |
| Claude (web, apps) | Custom connector, then the directory                   | Client ID metadata document, else DCR; starts on a 401; callback `claude.ai/api/mcp/auth_callback` |
| Claude Code        | `claude mcp add`, or a plugin with skills              | Loopback redirect on any port                                                                      |
| ChatGPT and Codex  | Apps SDK app over MCP; plugins bundle apps and skills  | CIMD `chatgpt.com/oauth/client.json`, `iss` in every response, per-tool `securitySchemes`          |
| Gemini app         | Connected apps → Custom apps, or developer mode        | DCR with a client secret, Google redirects, a refresh token that does not rotate                   |
| Gemini CLI         | Extension with `gemini-extension.json` and `GEMINI.md` | Automatic OAuth discovery                                                                          |
| Grok               | grok.com custom connector; xAI API remote MCP tool     | OAuth, or a bearer token in the API                                                                |
| Meta Muse          | Connector on the Muse developer platform, MCP or API   | OAuth client details or an API key, a read-only option, a test account without codes               |

"Muse" is Meta's Muse assistant from Meta Superintelligence Labs, which
added third-party connectors this year. Its requirements here come mostly
from secondary write-ups; check the platform docs before submitting.

### Sources

- MCP: [specification](https://modelcontextprotocol.io/specification) and
  [authorization](https://modelcontextprotocol.io/specification/draft/basic/authorization).
- Claude: [connector authentication](https://claude.com/docs/connectors/building/authentication),
  [directory publishing](https://claude.com/docs/directory/publish),
  [plugin pre-submission checklist](https://claude.com/docs/plugins/pre-submission-checklist).
- OpenAI: [plugin auth](https://developers.openai.com/plugins/build/auth),
  [MCP server](https://developers.openai.com/plugins/build/mcp-server),
  [packaging](https://developers.openai.com/plugins/build/plugins),
  [submission](https://developers.openai.com/plugins/deploy/submission),
  [guidelines](https://developers.openai.com/plugins/plugin-guidelines).
- Google: [Connected apps OAuth](https://developers.google.com/connected-apps/mcp/oauth),
  [developer mode](https://developers.google.com/connected-apps/mcp/dev-mode),
  [Gemini custom apps](https://support.google.com/gemini/answer/17209137),
  [Gemini CLI extensions](https://google-gemini.github.io/gemini-cli/docs/extensions).
- xAI: [Grok connectors](https://docs.grok.com/grok/connector-management),
  [remote MCP in the API](https://docs.grok.com/developers/tools/remote-mcp).
- Meta: [Muse developer platform](https://platform.muse.ai),
  [docs](https://platform.muse.ai/docs), [connector terms](https://platform.muse.ai/terms),
  [a secondary overview](https://9io.ai/blog/meta-muse-connectors).

## Same behaviour everywhere

The in-app guide's rules live in `MoneyGuidePrompt.staticRules`.
`AgentMcpGuide` reuses them for outside models, swapping the in-app view
rules for MCP ones and adding a Changes section for the connection's level.
They reach each model three ways, because clients differ in what they read:

1. Server instructions, which every MCP client shows its model.
2. The `money_guide` prompt and `openbudget://guide/rules` resource.
3. The plugin's skill (`SKILL.md`) and Gemini's `GEMINI.md`, generated from
   the same text by `scripts/generate-integrations.py` and
   checked in CI.

The knowledge cards are resources and `search_knowledge` results, so every
model cites the same checked sources. The never-suggest list and the debt
rule (strategies side by side, the person picks) hold for every model.

## Changes: who decides

Each connection has a level, chosen by the person on the connect screen:
read only, suggest changes (applied in OpenBudget), or full control. The
screen starts at suggest changes even when an app asks for more. A delete takes
two calls on the server: the first shows what would go and deletes nothing. See
[Deletes take two calls](agent-mcp.md#deletes-take-two-calls). Deletes and tools
that write over something are also marked destructive, so an app that follows the
mark asks the person before it calls them.

## Hosting the connection endpoints

The OAuth endpoints apps connect through are rate limited per caller
address. The hosted deployment sits behind Google Cloud's external HTTPS
load balancer, which appends the caller's address and its own to
`X-Forwarded-For`, so it sets `OPENBUDGET_OAUTH_TRUSTED_PROXY_HOPS=2`.
Left unset, the server trusts no forwarded address: every caller behind the
balancer then shares one limit, and the server logs a warning the first time
a forwarded request arrives. A server reached directly leaves it unset. See
[the MCP guide](agent-mcp.md) for the limits themselves.

## Bring your own model

The server already resolves the in-app guide's model through
`AgentProviderResolver`: a person's own OpenAI-compatible endpoint, model and
key (stored encrypted with AES-GCM by `agent.saveProviderSettings`) wins;
otherwise OpenBudget's DeepSeek V4.1 Flash on OpenCode Zen. An OpenCode Zen or
OpenRouter key works as a bring-your-own provider because both speak the
OpenAI API. The Rust app has no screen for it yet; it is the natural next
step after this work.

Using an outside app through MCP costs OpenBudget no model tokens at all: the
person's own subscription runs the model, and OpenBudget serves only data.

## Paying for it: options

Not decided; these are the shapes that fit what is built.

- **Free MCP, paid in-app guide.** Connecting an outside app costs only API
  reads, so it can be free on every plan; the in-app guide on OpenBudget's
  model stays the paid allowance. Simple, and it makes OpenBudget the data
  layer for whatever assistant people prefer.
- **MCP write access on paid plans.** Read and suggest for everyone; full
  control for subscribers. The level system already gates this.
- **Bring your own model as a discount.** A plan without the AI allowance
  for people who use their own key or an outside app.
- **Directory placement.** Claude, ChatGPT and Gemini directories are free
  to list in and are a discovery channel rather than revenue.
