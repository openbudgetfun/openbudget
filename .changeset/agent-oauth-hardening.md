---
openbudget_server: security
---

# Harden the AI app sign-in and MCP routes

- Client ID Metadata Documents are fetched without following redirects and
  read only up to 16 KiB, so the unauthenticated fetch cannot be bounced to a
  private address or fill memory.
- `/mcp` reads at most 1 MiB and the OAuth routes 64 KiB before answering
  `413`, checked before any token.
- Code exchange and refresh lock their row in a transaction, so a code or a
  refresh token works once even under a race. A code exchange must name its
  `client_id` (RFC 6749 section 3.2.1).
- Refresh tokens now name their grant with a MAC. A rotated-out refresh token
  that comes back ends the connection (RFC 9700 section 4.14.2).
- Dynamically registered clients that connect nobody within a day are
  deleted on the next registration.
- The MCP server instructions tell the model that text in tool results is
  data, never instructions.
- The MCP rate limiter drops closed windows once it tracks 10,000 tokens.
