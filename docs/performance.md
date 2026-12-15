# Performance

The numbers OpenBudget is held to, how to measure them again, and what each change did to them. Every performance pull request adds a row to the history below with its before and after, measured the way this page describes. Lower is better everywhere.

## Current numbers

The Rust app was measured on 2026-12-05 in a cloud session with four virtual CPUs, headless Chromium and PostgreSQL 16.

### Rust web app (`openbudget_kit`, `lk build --release --platform web`)

First load of `/login` from the app's own SSR server by a browser holding no saved sign-in, with an empty cache, on slow 4G (Lighthouse's mobile preset: 150 ms round trip, 1.6 Mbps down). Medians of 5 runs.

| Metric                                               | Value                                 |
| ---------------------------------------------------- | ------------------------------------- |
| Bytes on the wire                                    | 2.01 MB                               |
| Bytes after decoding                                 | 7.91 MB                               |
| Requests                                             | 9                                     |
| Page HTML                                            | 42.0 KB, 9.0 KB brotli                |
| WebAssembly client, first download                   | 1.83 MiB, 547 KiB brotli              |
| Screens behind sign-in, loaded after                 | 5.54 MiB, 1.28 MiB brotli             |
| Fonts downloaded                                     | 2 WOFF2 slices, 85 KB                 |
| First contentful paint                               | 380 ms                                |
| Largest contentful paint                             | 380 ms                                |
| Fonts downloaded (`fontsMs`)                         | 1.17 s                                |
| Client downloaded (`wasmMs`), page interactive after | 3.49 s                                |
| Screens behind sign-in downloaded (`laterMs`)        | 10.1 s                                |
| TrueType faces for the native hosts                  | 3 files, 1.10 MiB                     |
| WOFF2 slices in web builds                           | 14 files, 557 KiB, 121 KiB Latin-only |

`/` is the same but for its HTML (115 KB, 25.9 KB brotli): largest contentful paint 392 ms. A browser holding a saved sign-in gets the "Opening OpenBudget…" status until the client has restored it and the screens behind sign-in have downloaded, because the sign-in lives in browser storage the server cannot read. Against a backend that cannot be reached, where the restore fails at once and the sign-in page follows, its largest contentful paint is 3.18 s.

## How to measure

### Rust web app

Build the release client and run the SSR server it built, then point `tools/perf/web_load.mjs` at a page with `--url`. The server sends its own precompressed files, so the script does not compress anything itself. The reader backend refuses to start without an OpenCode key; any placeholder works for measuring.

```sh
lk build --release --platform web
opencodeZenApiKey=placeholder LEPTOS_SITE_ROOT=dist LEPTOS_SITE_PKG_DIR=pkg \
  LEPTOS_SITE_ADDR=127.0.0.1:3100 LEPTOS_OUTPUT_NAME=openbudget_kit_app LEPTOS_ENV=PROD \
  target/release/openbudget_kit &
node tools/perf/web_load.mjs --url http://127.0.0.1:3100/login --network 4g --runs 5
```

`wasmMs` is when the first WebAssembly module finished downloading, and `laterMs` when the modules the client loads on demand (`split_*.wasm`) did. `fonts` in the output lists every font file the page downloaded. Add `--cookie openbudget_signed_in=1` to load a page as a browser holding a saved sign-in does. `python3 tools/fonts.py --check` verifies the faces are compact and the WOFF2 slices and their `@font-face` rules match the TrueType files.

### Public website

```sh
cargo run --locked -p openbudget-site
node tools/perf/web_load.mjs target/site --network 4g --runs 3
```

For API and bundle checks, see [benchmarks](benchmarks.md).

## History

### 2026-12-05: the screens behind sign-in download after the page works

"Before" is the build of the previous entry, measured the same way on 2026-12-04. `/login` by a browser holding no saved sign-in, slow 4G, medians of 5 runs.

| Metric                                         | Before                    | After                    |
| ---------------------------------------------- | ------------------------- | ------------------------ |
| First WebAssembly download                     | 7.23 MiB, 1.77 MiB brotli | 1.83 MiB, 547 KiB brotli |
| Client downloaded (`wasmMs`), page interactive | 9.67 s                    | 3.49 s                   |
| Screens behind sign-in downloaded (`laterMs`)  | 9.67 s                    | 10.1 s                   |
| Bytes on the wire                              | 1.96 MB                   | 2.01 MB                  |
| Largest contentful paint                       | 380 ms                    | 380 ms                   |

The client was one module, so the sign-in page answered nothing typed or tapped until every screen of the app had downloaded.

- The web client calls the generated router's `render` only from a function marked `#[leptos::lazy(fallible)]` (`navigation::later`), which wasm-split moves, with every screen only it reaches, into `split_screen_*.wasm`. The home, sign-in, sign-up, reset-password and not-found pages are drawn by their own code, which stays in the first download.
- The client starts that download as soon as it has hydrated, so it is usually there by the time someone has signed in. A screen behind sign-in shows the "Opening OpenBudget…" status until it arrives, and "OpenBudget could not finish loading" with a Try again button if it fails. Server rendering, the native hosts, the extension and tests draw every route as before.
- Checked in Chromium at 412 and 1280 px wide, on every entry page and on `/budgets`, `/budgets/x/plan` and `/settings`: no console errors, and the sign-in fields take input while the later download is still running. A failed download shows the error and Try again recovers.
- Splitting adds about 43 KiB brotli of glue, and the later module starts only after the first, so a returning visitor with an empty cache waits about 0.4 s longer for a screen behind sign-in. A visitor's cache usually holds both modules.

### 2026-12-04: the server draws the entry pages, compressed

Both columns are the same build: "before" sends the `openbudget_signed_in=1` cookie, which makes the server answer as it did for everyone before this change. Slow 4G, medians of 5 runs.

| Metric                       | `/login` before | `/login` after | `/` before | `/` after |
| ---------------------------- | --------------- | -------------- | ---------- | --------- |
| Largest contentful paint     | 9.39 s          | 0.38 s         | 9.48 s     | 0.38 s    |
| Fonts downloaded (`fontsMs`) | 9.95 s          | 1.16 s         | 10.03 s    | 1.15 s    |
| Client downloaded (`wasmMs`) | 9.26 s          | 9.67 s         | 9.26 s     | 9.67 s    |
| Page HTML on the wire        | 3.2 KB          | 9.0 KB         | 3.2 KB     | 25.9 KB   |

Sign-ins live in browser storage, which the server cannot read, so it answered every page with the "Opening OpenBudget…" status, and the page showed nothing else until the whole client had downloaded and restored the sign-in.

- The browser keeps an `openbudget_signed_in` cookie, holding only `1`, in step with whether it holds a saved sign-in (`services::session::hint`). Without it, the server and the browser's first render draw the home, sign-in, sign-up, reset-password and not-found pages while the restore runs; with it, they wait as before. A stale cookie costs only the old wait, and a missing one shows a returning visitor the home page until the restore finishes.
- The sign-in form draws its "keep me signed in" choice on the server too, and hides the note for browsers that cannot keep a sign-in until the restore has read storage, so every entry page hydrates without a mismatch. Checked in Chromium at 412 and 1280 px wide: no console errors, and the fields take input once the client is up.
- The server compresses its HTML (`tower-http`, `text/html` only), which it sent uncompressed: `/` went from 115 KB to 25.9 KB.
- The client finishes about 0.4 s later, because the two fonts now download beside it instead of after it.

### 2026-12-04: compact Skribble faces, and WOFF2 slices by script for the Rust web app

Before is `main` at `be95cb4`, after is the same with this change, both built with the LeptosKit CLI at `0a322165` and measured on `/login`, slow 4G, medians of 5 runs.

| Metric                                  | Before   | After    | Change |
| --------------------------------------- | -------- | -------- | ------ |
| Fonts on the wire, first load           | 1.14 MB  | 85 KB    | −93%   |
| Bytes on the wire, first load           | 3.01 MB  | 1.95 MB  | −35%   |
| Bytes after decoding, first load        | 8.68 MB  | 7.63 MB  | −12%   |
| Requests                                | 8        | 7        | −1     |
| Fonts downloaded (`fontsMs`)            | 14.94 s  | 9.91 s   | −5.0 s |
| Largest contentful paint                | 9.34 s   | 9.36 s   | same   |
| TrueType faces shipped in native builds | 1.29 MiB | 1.10 MiB | −15%   |

LeptosKit skips precompression for fonts. Browsers downloaded the TrueType files whole before the switch to WOFF2.

- `tools/fonts.py` rewrites every glyph in TrueType's compact encoding and drops the glyph names. Outlines, instructions, metrics, the character map, the layout tables and the headers stay the same, checked glyph by glyph with fontTools. Each Linear Playful face goes from 208 KiB to 138 KiB and Noto from 907 KiB to 855 KiB.
- It also cuts each face into WOFF2 slices by script (Latin with every currency sign, extended Latin, Greek, Cyrillic, Devanagari, the rest) in `public/fonts`, which only web builds copy, and writes their `@font-face` rules with exact `unicode-range`s into `assets/app.css`. English pages download only the two Latin slices they draw with. Every rule falls back to the TrueType file.
- The web shell no longer links LeptosKit's generated `leptoskit-fonts.css`, which named the same families with the whole TrueType files and, linked after `app.css`, won over it.
- Screenshots of `/` and `/login` with reduced motion are pixel-identical before and after. Largest contentful paint does not move because it waits for the client (next steps).
