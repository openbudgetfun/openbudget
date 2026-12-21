---
openbudget: feat
---

# Connect AI apps and manage sign-in natively

AI apps can now connect. The `leptoskit_idp` authorization server now
serves discovery, token, revocation and registration endpoints, knows the
`openbudget.read`, `openbudget.propose` and `openbudget.write` scopes, and
hands sign-in to the `/connect` screen, where the person picks an access
level. The approval call also accepts a list of budgets; the app's connect
screen does not offer that choice yet, so a connection made there reaches
every budget the person can read. A connection limited to some budgets is
refused every other budget by the shared membership checks that tool calls
and resource reads go through, and a connection with no stored budget choice
reaches nothing. Approving a lower access level than an app holds
disconnects it first, so its earlier tokens stop.

`/mcp` accepts only personal access tokens and tokens issued for it, checks
both on every request, and stops a revoked token, a disconnected app or a
disabled account at once on every server. Malformed
`OPENBUDGET_AGENT_OAUTH_APP_SCHEMES` or `OPENBUDGET_OAUTH_TRUSTED_PROXY_HOPS`
values stop the server from starting.

Personal access tokens are limited to ten unrevoked per person, named with 1
to 60 characters, and listed without their secret; revoking someone else's
token is "not found". Saved views are kept 90 days, at most 200 per person,
with size limits, and disappear when their budget is no longer readable.

Removing or demoting a budget member takes effect at once for every write
and every AI app call, on every server; only the app's read-only requests may
use the ten-second membership cache.

People can list their signed-in devices, sign one out, sign out other
devices or everywhere, and see which sign-in methods their account has.
Signing out everywhere or resetting the password also revokes every personal
access token and disconnects every AI app; signing one device out does not.
Apple's notices that someone withdrew consent or deleted their Apple account
sign the linked account out everywhere. A deleted Apple account is also
unlinked and its personal access tokens and AI apps end. Notices more than a
day old are refused, and each notice is applied once.

Emailed registration and password-reset codes are kept in the database, so
they survive a restart and work on any server. Only keyed hashes of the
codes are stored, and the address only as a keyed hash and encrypted. Each
code works once, expires after 15 minutes and allows five guesses, even when
the guesses arrive together. A new code replaces the address's earlier
unused codes of the same kind, and an address gets 20 wrong guesses per kind
in a day across all its codes. Registering with an address that already has
an account sends a note saying so, with no code, and never changes that
account's password.
