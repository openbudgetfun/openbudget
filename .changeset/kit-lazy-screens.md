---
openbudget_app: perf
---

# The web client downloads the screens behind sign-in after the page works

The web client was one WebAssembly module, so the sign-in page answered nothing until every screen had downloaded. It now calls the generated router's `render` only from a function marked `#[leptos::lazy(fallible)]` (`navigation::later`), which wasm-split moves into `split_screen_*.wasm` with every screen only it reaches; the entry pages are drawn by their own code. The client starts that download once it has hydrated, and a screen behind sign-in shows "Opening OpenBudget…" until it arrives, or an error with Try again if it fails. Server rendering, the native hosts, the extension and tests are unchanged.

On slow 4G, the first module goes from 1.77 MiB to 547 KiB brotli and `/login` works after 3.49 s instead of 9.67 s. `tools/perf/web_load.mjs` reports the later modules as `laterMs`.
