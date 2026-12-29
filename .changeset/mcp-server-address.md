---
openbudget: fix
---

# Point AI app setup at the MCP address that answers

The setup guides, plugin manifests and server default sent AI apps to `https://app.openbudget.app/mcp`, which refuses HTTPS. They now use `https://openbudget.fun/mcp`, set once as `server.url` in the MCP `catalog.json`. `scripts/generate-integrations.py` copies it, along with the tool, prompt and resource counts, into the guides, and `--check` fails when one differs. `/.well-known/mcp-connect.json` now reports that OAuth and personal access tokens both work; it said neither did.
