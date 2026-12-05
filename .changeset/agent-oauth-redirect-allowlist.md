---
openbudget_server: security
---

# Allow only known desktop apps' redirect schemes

OAuth redirect URIs must be HTTPS or loopback HTTP, as the MCP authorization
spec requires, or use the scheme of a known desktop app (`cursor`, `vscode`,
`vscode-insiders`, `windsurf`). Before, any scheme outside a short blocklist
was accepted. The `agentOAuthAppSchemes` password adds schemes per
deployment, and sign-in refuses a stored redirect that no longer qualifies.
