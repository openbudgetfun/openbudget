---
openbudget: feat
---

# Connect AI apps and manage sign-in natively

AI apps can now connect. The `leptoskit_idp` authorization server now
serves discovery, token, revocation and registration endpoints, knows the
`openbudget.read`, `openbudget.propose` and `openbudget.write` scopes, and
hands sign-in to the `/connect` screen. There the person picks an access level
and, optionally, the budgets the app may reach; every MCP call is confined to
those budgets. `/mcp` accepts only personal access tokens and tokens issued
for it, checks both on every request, and stops a revoked token or
disconnected app at once on every server. Malformed
`OPENBUDGET_AGENT_OAUTH_APP_SCHEMES` or `OPENBUDGET_OAUTH_TRUSTED_PROXY_HOPS`
values stop the server from starting.

Personal access tokens are limited to ten unrevoked per person, named with 1
to 60 characters, and listed without their secret; revoking someone else's
token is "not found". Saved views are kept 90 days, at most 200 per person,
with size limits, and disappear when their budget is no longer readable.

Removing or demoting a budget member, signing out everywhere or ending a
session now takes effect at once for every write and every AI app call, on
every server; only read-only requests may use the ten-second cache.

People can list their signed-in devices, sign one out, sign out other
devices or everywhere, and see which sign-in methods their account has.
Apple's notices that someone withdrew consent or deleted their Apple account
sign the linked account out everywhere, and a deleted Apple account is
unlinked.

Emailed registration and password-reset codes are kept in the database, so
they survive a restart and work on any server. Only keyed hashes of the
codes are stored. Each code works once, expires after 15 minutes and allows
five guesses, even when the guesses arrive together. Registering with an
address that already has an account sends a note saying so, with no code, and
never changes that account's password. A password reset still signs out
every device.
