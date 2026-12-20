---
openbudget: feat
---

# Serve public privacy, support and account-deletion pages from the app server

The root server now answers unauthenticated GET requests for `/privacy`, `/support`, `/delete-account` and the `/account-deletion` alias, with or without a trailing slash. The pages are server-rendered HTML with no JavaScript, use the print-run brand styling in light and dark mode, and carry a per-response nonce CSP and security headers.

Copy names OpenBudgetFun as the app and KickJump Limited as its operator, and follows what the backend actually supports: account deletion is requested by email to `support@kickjump.co` from the account address, requires review and identity verification, and email alone deletes nothing. The pages describe the data a request can cover and the shared-budget and retention questions to discuss, without promising timelines, automatic revocation or backup behaviour. Existing app, auth and backend routes are unchanged.
