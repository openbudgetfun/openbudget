---
openbudget: fix
---

# Default the web app's API URL to the origin that served it

A web build with no `OPENBUDGET_API_URL` or `API_URL` called `https://openbudget-ifiok.leptoskit.dev/` from every domain. On any other domain the browser blocked those requests, because the API answers no CORS preflight. Such a build now calls its own origin. Build-time URLs still win, and server, native and browser extension builds keep the production default. CORS, CSP and credential handling are unchanged.
