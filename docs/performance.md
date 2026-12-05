# Performance

The numbers OpenBudget is held to, how to measure them again, and what each change did to them. Every performance pull request adds a row to the history below with its before and after, measured the way this page describes. Lower is better everywhere.

## Current numbers

The Rust app's numbers were measured on 2026-12-05, the rest on 2026-11-25, in a cloud session (4 vCPU, headless Chromium, PostgreSQL 16).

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

### Archived Flutter web app (`openbudget_app`, release build)

First load of `/` with an empty cache, until Flutter's `flutter-first-frame` event. "Slow 4G" is Lighthouse's mobile preset: 150 ms round trip, 1.6 Mbps down.

| Metric                         | Value                          |
| ------------------------------ | ------------------------------ |
| Bytes on the wire (brotli)     | 4.75 MB                        |
| Bytes after decoding           | 14.0 MB                        |
| Requests                       | 25                             |
| JavaScript on the wire         | 1.38 MB                        |
| Fonts downloaded               | 17 faces, 1.51 MB on the wire  |
| `main.dart.js`                 | 4.33 MB, 1.25 MB gzipped       |
| Deferred parts (after sign-in) | 69 files, 2.01 MB, 645 KB gzip |
| CanvasKit (`chromium` variant) | 5.43 MB, 1.85 MB on the wire   |
| First frame, unthrottled       | 702 ms (median of 3)           |
| First frame, slow 4G           | 22.5 s (median of 3)           |
| Splash painted, slow 4G        | 352 ms                         |
| Font assets in the bundle      | 17 files, 3.16 MB (all builds) |

### Website (`openbudget_site`, `build/jaspr`)

| Metric                       | Value   |
| ---------------------------- | ------- |
| Home page bytes on the wire  | 92.5 KB |
| Home page requests           | 11      |
| First contentful paint, 4G   | 644 ms  |
| Largest contentful paint, 4G | 884 ms  |
| Whole build, uncompressed    | 481 KB  |

### API reads (`openbudget_server`)

The reads the app makes when it opens a book, against a household book of 4 accounts, 40 envelopes and 3,600 transactions over 24 months. Time is the endpoint method (database and logic, not the network), median and 95th percentile of 25 calls after 3 warm-ups. Statements are the SQL statements one call sends. Wire bytes are the JSON body gzipped, which is what `CompressionMiddleware` now sends.

| Call                            | p50     | p95      | Statements | JSON    | On the wire |
| ------------------------------- | ------- | -------- | ---------- | ------- | ----------- |
| `entity.listSummaries`          | 31.5 ms | 35.1 ms  | 10         | 658 B   | 658 B       |
| `entity.list`                   | 1.4 ms  | 1.6 ms   | 1          | 426 B   | 426 B       |
| `budget.getMonth`               | 29.9 ms | 136.1 ms | 9          | 21.5 KB | 2.2 KB      |
| `transaction.list` (first page) | 13.5 ms | 15.3 ms  | 6          | 42.5 KB | 4.1 KB      |
| `account.list`                  | 2.5 ms  | 3.5 ms   | 2          | 1.4 KB  | 374 B       |
| `category.list`                 | 2.5 ms  | 2.8 ms   | 2          | 2.1 KB  | 425 B       |
| `envelope.list`                 | 4.5 ms  | 6.3 ms   | 3          | 12.5 KB | 1.4 KB      |
| `report.ageOfMoney`             | 15.3 ms | 17.8 ms  | 4          | 2 B     | 2 B         |

Bodies under 1 KB are sent as they are, since the gzip framing would eat most of the gain.

## How to measure

### Rust web app

Build the release client and run the SSR server it built, then point `tools/perf/web_load.mjs` at a page with `--url`. The server sends its own precompressed files, so the script does not compress anything itself. The reader backend refuses to start without an OpenCode key; any placeholder works for measuring.

```sh
cd openbudget_kit
lk build --release --platform web
opencodeZenApiKey=placeholder LEPTOS_SITE_ROOT=dist LEPTOS_SITE_PKG_DIR=pkg \
  LEPTOS_SITE_ADDR=127.0.0.1:3100 LEPTOS_OUTPUT_NAME=openbudget_kit_app LEPTOS_ENV=PROD \
  target/release/openbudget_kit &
cd ..
node tools/perf/web_load.mjs --url http://127.0.0.1:3100/login --network 4g --runs 5
```

`wasmMs` is when the first WebAssembly module finished downloading, and `laterMs` when the modules the client loads on demand (`split_*.wasm`) did. `fonts` in the output lists every font file the page downloaded. Add `--cookie openbudget_signed_in=1` to load a page as a browser holding a saved sign-in does. `python3 tools/fonts.py --check` (from `openbudget_kit/`) verifies the faces are compact and the WOFF2 slices and their `@font-face` rules match the TrueType files.

### Archived Flutter web app and website

`tools/perf/web_load.mjs` serves a build directory the way a CDN does (brotli or gzip when the browser accepts it), loads it in headless Chromium with an emulated network and prints one JSON object: timings, requests, wire and decoded bytes, split by kind. Requests to other hosts (Apple and Google sign-in scripts) are blocked and listed, because a sandbox cannot reach them and they are outside what the build controls.

```sh
# Web app: build with CanvasKit served from the build, not gstatic.com.
cd archived_flutter/openbudget_app
flutter build web --release -t lib/main_prod.dart --no-web-resources-cdn
cd ..
node tools/perf/web_load.mjs archived_flutter/openbudget_app/build/web --flutter --network none --runs 3
node tools/perf/web_load.mjs archived_flutter/openbudget_app/build/web --flutter --network 4g --runs 3

# Website
(cd openbudget_site && dart run tool/build.dart)
node tools/perf/web_load.mjs openbudget_site/build/jaspr --network 4g --runs 3
```

To see what fills `main.dart.js`, build with `--source-maps` and attribute its bytes to packages (add `--files` for single files, or `--bundle main.dart.js_1.part.js` for a deferred part):

```sh
flutter build web --release -t lib/main_prod.dart --no-web-resources-cdn --source-maps
node tools/perf/js_size_by_package.mjs archived_flutter/openbudget_app/build/web --top 30
```

Playwright and Chromium come preinstalled in cloud sessions; elsewhere install Playwright first (`npm i -g playwright && npx playwright install chromium`).

### API reads

```sh
cd openbudget_server
dart test --run-skipped -t benchmark test/benchmark/
```

The benchmark starts its own PostgreSQL cluster with `pg_stat_statements` loaded (set `OPENBUDGET_TEST_POSTGRES_BIN` when `initdb` is not on the `PATH`), seeds the household book and prints the table above as JSON. Set `OPENBUDGET_BENCH_OUT=results.json` to also write it to a file. It is tagged `benchmark` and skipped in normal runs.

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

The font re-encoding measured on the Flutter app on 2026-11-25 never reached `main`, and the Rust app took the same upstream files. LeptosKit's precompression skips fonts, on the grounds that they are already compressed, which holds for WOFF2 but not for TrueType, so browsers downloaded the TrueType files whole.

- `openbudget_kit/tools/fonts.py` rewrites every glyph in TrueType's compact encoding and drops the glyph names. Outlines, instructions, metrics, the character map, the layout tables and the headers stay the same, checked glyph by glyph with fontTools. Each Linear Playful face goes from 208 KiB to 138 KiB and Noto from 907 KiB to 855 KiB.
- It also cuts each face into WOFF2 slices by script (Latin with every currency sign, extended Latin, Greek, Cyrillic, Devanagari, the rest) in `openbudget_kit/public/fonts`, which only web builds copy, and writes their `@font-face` rules with exact `unicode-range`s into `assets/app.css`. English pages download only the two Latin slices they draw with. Every rule falls back to the TrueType file.
- The web shell no longer links LeptosKit's generated `leptoskit-fonts.css`, which named the same families with the whole TrueType files and, linked after `app.css`, won over it.
- Screenshots of `/` and `/login` with reduced motion are pixel-identical before and after. Largest contentful paint does not move because it waits for the client (next steps).

### 2026-11-25: load screens after sign-in on demand, English-only built-in localizations

| Metric                                | Before  | After   | Change |
| ------------------------------------- | ------- | ------- | ------ |
| `main.dart.js`                        | 6.81 MB | 4.33 MB | −36%   |
| `main.dart.js` gzipped                | 1.94 MB | 1.25 MB | −36%   |
| JavaScript on the wire, first load    | 2.02 MB | 1.38 MB | −31%   |
| Web app bytes on the wire, first load | 5.38 MB | 4.75 MB | −12%   |
| Web app bytes after decoding          | 16.5 MB | 14.0 MB | −15%   |
| Web app first frame, slow 4G          | 25.5 s  | 22.5 s  | −12%   |
| Web app first frame, unthrottled      | 852 ms  | 702 ms  | −18%   |

What changed:

- **Deferred screens.** 42 screens reached after sign-in (accounts, reports, settings and the rest of More, tax, books, the assistant, Plus, entry forms and the plan editors) now sit behind nine deferred libraries in `lib/src/routing/deferred/`. The router builds them through `DeferredScreen`, which shows a loading panel on a first visit and a problem panel with Retry if the download fails. dart2js puts each library in its own `main.dart.js_N.part.js`, so the login screen no longer waits for Solana, PointyCastle, the charts or the tax engine. Once the budget shell has drawn its first frame it preloads all nine in the background, so screens open at once in practice. Native builds load deferred libraries straight away and behave as before.
- **Localizations.** The app shipped `GlobalMaterialLocalizations` and friends, which carry strings and date formats for every language Flutter supports, while the app is English-only. It now uses Flutter's built-in English delegates. Adding a language means adding its ARB file and switching back to the global delegates.
- **Tooling.** `tools/perf/js_size_by_package.mjs` attributes a dart2js bundle to packages from its source map, which is how the split was chosen.

### 2026-11-25: ship only the fonts in use, gzip responses, defer the Apple script

| Metric                                   | Before   | After   | Change |
| ---------------------------------------- | -------- | ------- | ------ |
| Web app bytes on the wire, first load    | 29.25 MB | 5.38 MB | −82%   |
| Web app bytes after decoding             | 73.2 MB  | 16.5 MB | −77%   |
| Web app requests                         | 140      | 25      | −82%   |
| Web app first frame, slow 4G             | 140.4 s  | 25.5 s  | −82%   |
| Web app first frame, unthrottled         | 1,611 ms | 852 ms  | −47%   |
| Font assets in every build (web, mobile) | 59.6 MB  | 3.16 MB | −95%   |
| `budget.getMonth` body on the wire       | 21.5 KB  | 2.2 KB  | −90%   |
| `transaction.list` body on the wire      | 42.5 KB  | 4.1 KB  | −90%   |
| `envelope.list` body on the wire         | 12.5 KB  | 1.4 KB  | −89%   |

What changed:

- **Fonts.** `openbudget_ui` depended on `skribble_font_recursive`, whose pubspec registers all 129 Skribble faces. Flutter bundles every face a dependency registers into every build, and Flutter web fetches every one of them before it draws a frame: 132 font requests and 25 MB on the wire before the login screen appeared. `openbudget_ui` now ships the 14 faces the theme letters with (Skribble 700 to 900, Skribble Linear Playful 400 to 900 plus two italics, Skribble Mono Playful 700 to 900). `tool/subset_fonts.sh` copies them from the upstream release and drops the stylistic alternates the app never asks for, keeping every character, which halves each face (379 KB to 213 KB). A test keeps the registered families equal to the theme's and the total under 4 MB.
- **Compression.** Serverpod sends endpoint results and files uncompressed. `CompressionMiddleware` gzips bodies over 1 KB for clients that accept it, on the API server and the web server; streamed files are compressed once per ETag and cached. Both the browser and `dart:io`'s client (the native apps) ask for gzip and unpack it themselves.
- **Startup.** `appleid.auth.js` loaded as a render-blocking script from a third-party host in `web/index.html`; it is now deferred. The app starts Apple sign-in preparation and PostHog setup together before `runApp` rather than one after the other.

## Where the time goes next

The biggest remaining costs, largest first, are the candidates for the next pull requests:

Rust app:

1. **The page is interactive only once the 547 KiB brotli first module has downloaded** (3.5 s on slow 4G). It still holds the session, the reader client and the file door's overlay, which the entry pages barely use. `bundle.optimize = "smallest"` is a cheap try, and the server could preload the later module for a browser holding a saved sign-in, which waits for it.
2. **LeptosKit does not precompress TrueType fonts** (`is_compressible` in `leptoskit_cli/src/compress.rs`), which costs any app that declares `[theme.fonts]` its fonts' full size on the web. Worth fixing upstream; this app no longer serves TrueType to browsers.

Archived Flutter app:

1. **CanvasKit is 1.85 MB on the wire.** A WebAssembly build (`--wasm`, skwasm) renders faster in browsers that support it. `FlutterRoute` already sends the cross-origin isolation headers it needs, but they also block the Apple and Google sign-in scripts, so that needs care.
2. **17 font faces still load before the first frame (1.51 MB).** Dropping weights the screens barely use, or a Latin-only subset, would save up to another megabyte.
3. **`main.dart.js` is still 4.33 MB.** Flutter itself and the web engine are 1.46 MB of it; the login flow's SVG stack (`flutter_svg`, `vector_graphics_compiler`, `xml`) is about 80 KB.
4. **`entity.listSummaries` takes 31 ms and 10 statements** for one book. **`budget.getMonth` has a slow tail** (p95 136 ms).
5. **The website** spends two round trips before first paint on `styles.css` and the font preloads; inlining the critical CSS would bring first paint forward.
