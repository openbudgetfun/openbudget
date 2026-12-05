---
openbudget_server: security
---

# Limit the OAuth routes per client address

`/oauth/register`, `/oauth/authorize`, `/oauth/token` and `/oauth/revoke`
need no credential, so they now allow 60, 30, 600 and 120 calls per minute
per client address on each server instance, and answer `429` with
`Retry-After` beyond that. Behind a load balancer, set the new
`oauthTrustedProxyHops` password (`2` on Google Cloud's HTTPS load balancer)
so the client's address is read from `X-Forwarded-For`. `docs/agent-mcp.md`
adds a Cloud Armor rule for a limit across instances.
