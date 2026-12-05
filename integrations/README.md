# Connect OpenBudget to AI apps

OpenBudget runs one MCP server at `https://app.openbudget.app/mcp` (staging
and self-hosted servers serve it at `<web server>/mcp`). Every AI app below
connects to that same server, signs in with OAuth, and gets the same tools,
prompts and Money guide rules. The plugin in [openbudget/](openbudget/README.md)
packages the server with the rules for the apps that take plugins.

Research behind each step, with sources, is in
[docs/ai-integrations.md](../docs/ai-integrations.md). The server side is in
[docs/agent-mcp.md](../docs/agent-mcp.md).

## Claude

- **claude.ai and the Claude apps**: Settings → Connectors → Add custom
  connector, URL `https://app.openbudget.app/mcp`. Claude signs in through
  OpenBudget's connect screen.
- **Claude Code**: `claude mcp add --transport http openbudget
  https://app.openbudget.app/mcp`, or install the plugin with the Money guide
  skill:

  ```sh
  claude plugin marketplace add openbudgetfun/openbudget
  claude plugin install openbudget@openbudget
  ```

- **Directory**: submit the connector and plugin at
  [claude.ai/directory/manage](https://claude.ai/directory/manage) once the
  production server is live. Check
  [the pre-submission checklist](https://claude.com/docs/plugins/pre-submission-checklist)
  first.

## ChatGPT and Codex

- **ChatGPT developer mode**: Settings → Apps → Create, with the MCP URL and
  OAuth. ChatGPT registers itself with a client ID metadata document, which
  the server accepts.
- **Codex and ChatGPT plugins**: the folder is a portable plugin
  (`plugin.json`, `mcp.json`, `skills/`). This repository's
  `.agents/plugins/marketplace.json` lists it for local testing; see
  [Package your plugin](https://developers.openai.com/plugins/build/plugins).
- **Directory**: submission needs a verified domain
  (`/.well-known/openai-apps-challenge`), a demo video, a test account and
  five positive and three negative test prompts. See
  [Submit your plugin](https://developers.openai.com/plugins/deploy/submission).

## Gemini

- **Gemini app**: Settings → Connected apps → Custom apps, or Gemini's
  [developer mode](https://developers.google.com/connected-apps/mcp/dev-mode).
  Google registers with dynamic client registration as a confidential client
  (`client_secret_post`) and redirects to
  `oauth-redirect.googleusercontent.com`; OpenBudget gives it a client secret
  and a refresh token that does not rotate, as Google asks. Public clients
  always rotate.
- **Gemini CLI**: `gemini extensions link ./integrations/openbudget` from a
  checkout installs `gemini-extension.json` with `GEMINI.md`.

## Grok

- **grok.com**: [Connectors](https://grok.com/connectors) → Add a custom
  connector, with the MCP URL. Business and Enterprise admins add it in the
  console.
- **xAI API**: in the [Responses API](https://docs.grok.com/developers/tools/remote-mcp),
  pass the server as a remote MCP tool. `authorization` becomes the
  Authorization header, so give it a personal access token or a token from a
  completed sign-in:

  ```json
  {
    "tools": [
      {
        "type": "mcp",
        "server_url": "https://app.openbudget.app/mcp",
        "server_label": "openbudget",
        "authorization": "Bearer <token>"
      }
    ]
  }
  ```

## Meta Muse

Meta's Muse agent takes connectors through the
[Muse developer platform](https://platform.muse.ai). The submission asks for:

- OAuth client details: register a client with
  `POST https://app.openbudget.app/oauth/register` and enter its ID.
- Each tool's class (read, write or sensitive write): use the Class column in
  [TOOLS.md](openbudget/TOOLS.md). Deletes are sensitive writes, which Muse
  confirms every time.
- A read-only option: the Read only level on OpenBudget's connect screen.
- A test account that signs in without SMS, email or authenticator codes.

Muse's requirements come mostly from secondary write-ups; check
[the platform docs](https://platform.muse.ai/docs) before submitting.
