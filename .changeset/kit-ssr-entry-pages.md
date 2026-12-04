---
openbudget_app: perf
---

# The server draws the entry pages, compressed

Sign-ins live in browser storage, which the server cannot read, so it answered every page with the "Opening OpenBudget…" status and the page stayed blank until the whole client had downloaded. The browser now keeps an `openbudget_signed_in` cookie (no credential, only `1`) in step with whether it holds a saved sign-in (`services::session::hint`). Without it, the server and the browser's first render draw the home, sign-in, sign-up, reset-password and not-found pages while a restore runs; with it, they wait as before. The sign-in form draws the "keep me signed in" choice on the server too, and hides the memory-only note until the restore has read storage, so the page hydrates without a mismatch.

The SSR server now compresses its HTML (`tower-http`, `text/html` only; built files keep their precompressed copies). On slow 4G, largest contentful paint goes from 9.39 s to 0.38 s on `/login` and from 9.48 s to 0.38 s on `/`, while the client finishes about 0.4 s later because the fonts now download beside it.
