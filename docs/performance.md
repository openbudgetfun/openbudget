# Performance

The numbers OpenBudget is held to, how to measure them again, and what each change did to them. Every performance pull request adds a row to the history below with its before and after, measured the way this page describes. Lower is better everywhere.

## Current numbers

Measured on 2026-12-22 in a cloud session with four virtual CPUs, headless Chromium and PostgreSQL 16 on the same machine.

### API

One budget with 18,000 transactions, 60 envelopes, 12 accounts and 6,000 journals, beside 200 smaller households (`tools/perf/large_budget.sql`). Medians of 30 calls in milliseconds. "Unchanged" repeats a read of a budget nobody has edited since, and "after an edit" changes one transaction before every read.

| Read                                         | Unchanged | After an edit |
| -------------------------------------------- | --------- | ------------- |
| Home screen (`entity/listSummaries`)         | 2.2       | 8.6           |
| Plan screen (`budget/open`)                  | 3.5       | 9.9           |
| One month (`budget/getMonth`)                | 3.0       | 9.2           |
| Register (`transaction/list`)                | 3.0       | 11.1          |
| Month summaries (`report/monthSummaries`)    | 2.3       | 10.2          |
| Spending (`report/spending`)                 | 2.4       | 43.4          |
| Age of money (`report/ageOfMoney`)           | 1.6       | 31.8          |
| Net worth history (`report/netWorthHistory`) | 2.4       | 22.7          |
| Trial balance (`ledger/trialBalance`)        | 2.1       | 26.9          |
| Journals (`ledger/listJournals`)             | 3.0       | 9.0           |

| Write                                    | Time |
| ---------------------------------------- | ---- |
| Assign money (`budget/setAllocations`)   | 9.3  |
| Move money (`budget/moveMoney`)          | 10.7 |
| Add a transaction (`transaction/create`) | 5.4  |

### Rust web app (`lk build --release --platform web`)

`/login` from the app's own SSR server by a browser holding no saved sign-in, on slow 4G (Lighthouse's mobile preset: 150 ms round trip, 1.6 Mbps down). Medians of 3 runs. "Reopened" is the same browser coming back 310 seconds later.

| Metric                                               | First load | Reopened |
| ---------------------------------------------------- | ---------- | -------- |
| Bytes on the wire                                    | 527 KB     | 15 KB    |
| Requests that reach the server                       | 10         | 1        |
| First contentful paint                               | 492 ms     | 220 ms   |
| Largest contentful paint                             | 492 ms     | 264 ms   |
| Page loaded (`loadMs`)                               | 1.03 s     | 244 ms   |
| Client downloaded (`wasmMs`), page interactive after | 2.79 s     | 233 ms   |

| Download                           | Size                     |
| ---------------------------------- | ------------------------ |
| WebAssembly client, first download | 1.16 MiB, 404 KiB brotli |
| Home, Plan and register screens    | 1.67 MiB, 525 KiB brotli |
| Largest other group of screens     | 1.36 MiB, 397 KiB brotli |
| Fonts on an English page           | 2 WOFF2 slices, 85 KB    |

The screens behind sign-in download in groups once someone has signed in. A browser holding a saved sign-in gets the "Opening OpenBudget…" status until the client has restored it, because the sign-in lives in browser storage the server cannot read.

## How to measure

### API

Fill an empty, disposable PostgreSQL database that has every migration with a large budget, start a release server on it, and time the calls the screens make. `token` becomes the bearer token of the budget's owner.

```sh
psql "$DATABASE_URL" -v token=anything -f tools/perf/large_budget.sql
PERF_TOKEN=anything node tools/perf/api_latency.mjs --url http://127.0.0.1:3100 \
  --database "$DATABASE_URL" --budget d2625aed-d059-6b47-eacc-3fba8562caf7 --runs 30
```

The script edits the budget it measures, so it refuses any server that is not on this computer. With the `pg_stat_statements` extension it also counts the statements each call runs. A database on the same machine hides what a round trip costs, so that count matters as much as the time.

### Rust web app

Build the release client and run the SSR server it built, then point `tools/perf/web_load.mjs` at a page with `--url`. The server sends its own precompressed files, so the script does not compress anything itself. The reader backend refuses to start without an OpenCode key; any placeholder works for measuring.

```sh
lk build --release --platform web
opencodeZenApiKey=placeholder LEPTOS_SITE_ROOT=dist LEPTOS_SITE_PKG_DIR=pkg \
  LEPTOS_SITE_ADDR=127.0.0.1:3100 LEPTOS_OUTPUT_NAME=openbudget_kit_app LEPTOS_ENV=PROD \
  target/release/openbudget_kit &
node tools/perf/web_load.mjs --url http://127.0.0.1:3100/login --network 4g --runs 5
```

`wasmMs` is when the first WebAssembly module finished downloading, and `laterMs` when the modules the client loads on demand (`split_*.wasm`) did. `fonts` in the output lists every font file the page downloaded. Add `--cookie openbudget_signed_in=1` to load a page as a browser holding a saved sign-in does, and `--revisit 310` to time the same browser opening the page again 310 seconds later, once anything kept for five minutes has expired. `python3 tools/fonts.py --check` verifies the faces are compact and the WOFF2 slices and their `@font-face` rules match the TrueType files.

### Public website

```sh
cargo run --locked -p openbudget-site
node tools/perf/web_load.mjs target/site --network 4g --runs 3
```

For API and bundle checks, see [benchmarks](benchmarks.md).

## History

### 2026-12-22: add up only what changed, and keep what has not

"Before" is `main` at `183bbf3`. Both servers ran against copies of the same seeded database. Medians of 30 calls in milliseconds, with the 95th percentile in brackets.

| Call                     | Before        | After, unchanged | After, right after an edit |
| ------------------------ | ------------- | ---------------- | -------------------------- |
| `entity/listSummaries`   | 238.5 (300.7) | 2.2 (4.2)        | 8.6 (11.2)                 |
| `budget/getMonth`        | 189.4 (239.8) | 3.0 (4.5)        | 9.2 (11.0)                 |
| `report/monthSummaries`  | 162.9 (182.1) | 2.3 (2.9)        | 10.2 (11.2)                |
| `transaction/list`       | 13.0 (15.3)   | 3.0 (6.2)        | 11.1 (13.9)                |
| `report/spending`        | 35.8 (38.2)   | 2.4 (3.8)        | 43.4 (59.3)                |
| `report/ageOfMoney`      | 34.4 (41.9)   | 1.6 (2.1)        | 31.8 (40.5)                |
| `report/netWorthHistory` | 20.0 (26.6)   | 2.4 (4.1)        | 22.7 (26.7)                |
| `ledger/trialBalance`    | 23.6 (29.5)   | 2.1 (2.6)        | 26.9 (34.3)                |
| `ledger/listJournals`    | 6.6 (8.2)     | 3.0 (4.2)        | 9.0 (10.7)                 |
| `report/netWorth`        | 3.0 (4.4)     | 2.4 (3.4)        | 5.8 (7.1)                  |
| `account/list`           | 2.1 (4.1)     | 1.9 (2.8)        | 3.9 (6.1)                  |

| Write                   | Before        | After       |
| ----------------------- | ------------- | ----------- |
| `budget/setAllocations` | 160.7 (177.6) | 9.3 (13.6)  |
| `budget/moveMoney`      | 163.2 (177.1) | 10.7 (14.2) |
| `transaction/create`    | 4.7 (7.2)     | 5.4 (7.7)   |
| `transaction/delete`    | 4.3 (6.1)     | 4.5 (7.1)   |

The Plan screen asked for `entity/listSummaries` and `budget/getMonth` before it could draw. It now asks once, for `budget/open`: 3.5 ms, or 9.9 ms after an edit.

With a database 1 ms away in each direction, `entity/listSummaries` went from 306 ms to 5.0 ms (21 ms after an edit), `budget/getMonth` from 190 ms to 6.0 ms (19 ms), and `budget/setAllocations` from 243 ms to 46 ms. Medians of 15.

| `/login` reopened after 310 seconds, slow 4G | Before | After  |
| -------------------------------------------- | ------ | ------ |
| Page loaded                                  | 556 ms | 244 ms |
| First contentful paint                       | 356 ms | 220 ms |
| Client ready to start (`wasmMs`)             | 383 ms | 233 ms |
| Requests that reach the server               | 8      | 1      |

Every read of a month added up the budget's whole history, so the cost grew with the budget's age, and an unchanged budget paid it on every visit.

- Triggers note which months each write touches in `budget_month_change`. The server keeps each budget's monthly facts at a known PostgreSQL snapshot and adds up only the months noted since. SQLite notes no months, so an edit there still adds up the whole budget: on two CI runs a month of the benchmark's 2,000 transactions took 2.9 and 4.8 ms right after an edit, about what `main` took every time (3.4 ms), and 0.08 and 0.15 ms otherwise.
- The answers of the main reads are kept in memory while the budget's change counters, the caller's role and the reporting currency stand still, for at most a quarter of an hour. Each use still checks those in the database, which is the one statement left. AI apps and access tokens never get a kept answer.
- Statements that do not depend on each other are sent together, so a screen waits for far fewer round trips.
- The client keeps the reads of a budget it is watching for changes, shows them at once when a screen is reopened, and forgets them on any write, sign-in or sign-out.
- The server sends the built client under `/pkg/<version>/`, where the version names the contents, so a browser keeps it for good instead of checking every file after five minutes. A first load is the same as before: 2.79 s until interactive, 527 KB.
- Reads that scan the register or the books, `report/spending`, `report/ageOfMoney`, `report/netWorthHistory`, `ledger/trialBalance` and `ledger/listJournals`, are no faster right after an edit and up to 8 ms slower, and adding a transaction takes 0.7 ms longer to write the notes.
- The locked WebAssembly size rises from 8.94 to 9.25 MB because `main` had already grown to 9.30 MB. This change is 0.5% smaller than `main` uncompressed and 0.3% larger with gzip.

Next steps, largest first:

- Keep monthly spending, net worth and account totals the way the Plan's facts are kept, so those reports stop scanning after an edit.
- Give SQLite the same month notes.
- `prune_agent_views` reads all of a person's saved views on every save.
- The first download is still 1.15 MiB of WebAssembly: the session, the reader client and the intake sheet are in it.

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
