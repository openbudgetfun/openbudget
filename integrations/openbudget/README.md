# OpenBudget for AI apps

Use your [OpenBudget](https://openbudget.app) envelope budget from the AI app
you already pay for. This plugin connects Claude, ChatGPT, Codex, Gemini CLI
and other MCP clients to OpenBudget's MCP server at
`https://app.openbudget.app/mcp`, and teaches the model to answer the way
OpenBudget's own Money guide does: facts only from your data, rules only from
checked knowledge cards, and no picking of products or investments.

## What it can do

When you connect, OpenBudget asks you to choose one of three levels. You can
disconnect at any time under **Settings → AI apps** in OpenBudget.

- **Read only**: read your budgets, envelopes, accounts, transactions, goals,
  schedules, net worth, spending and tax reports.
- **Suggest changes**: also suggest moving money and tax categories. Nothing
  changes until you apply the suggestion in OpenBudget.
- **Full control**: also add, edit and delete transactions, accounts,
  envelopes, goals and schedules, and assign or move money.

[`TOOLS.md`](TOOLS.md) lists every tool and the level it needs.

## What is in this folder

| File                                      | For                                        |
| ----------------------------------------- | ------------------------------------------ |
| `.claude-plugin/plugin.json`, `.mcp.json` | Claude Code and Claude plugins             |
| `plugin.json`, `mcp.json`                 | Portable agent plugins: ChatGPT and Codex  |
| `gemini-extension.json`, `GEMINI.md`      | Gemini CLI extension                       |
| `skills/openbudget-money-guide/SKILL.md`  | The Money guide rules as an agent skill    |
| `TOOLS.md`                                | Every tool, its level and its review class |

`SKILL.md`, `GEMINI.md` and `TOOLS.md` are generated from the server by
`openbudget_server/tool/generate_integrations.dart`, so the plugin always
says what the server does. Do not edit them by hand.

## Privacy and safety

Signing in uses OAuth 2.1 with PKCE. The AI app never sees your password, and
OpenBudget stores only hashes of the tokens it issues. Answers are guidance,
not regulated financial, tax or investment advice. See the
[privacy policy](https://openbudget.app/privacy) and
[terms](https://openbudget.app/terms).

Setup for each AI app is in [../README.md](../README.md).
