---
openbudget_app: perf
openbudget_server: chore
---

# Reduce OpenBudget Kit bundle size, migrate to LeptosKit v0.5, and optimize runtime rendering

Cuts initial web wire transfer on `/login` by 74% (2.01 MB to 508 KiB), first WebAssembly download by 40.6% raw / 27.8% brotli (1.83 MiB to 1.09 MiB; 547 KiB to 395 KiB brotli), and total WebAssembly size by 31%, while removing over 4,200 net lines of code:

- Migrates `openbudget_kit` onto unified `leptoskit` `v0.5.0` (dropping 29 external Leptos/Tachys/`reactive_graph` crates and 20 duplicate workspace crate compilations), adds per-request CSP nonces, `Cache-Control` headers, and Latin WOFF2 font preloads, and refreshes the pinned AgentUI reference in `openbudget_server`.
- Switches web release bundling to `optimize = "smallest"`, drops `jiff`/`tzdb`, `roxmltree`, `num-bigint`, `url`/ICU, and `schemars` from client Wasm, prunes 1,952 unused ARB keys (−76.7%), removes 28 dead `serverpod-client` endpoints and 125 unread fields, enables `reqwest` gzip/brotli, and moves `tinfoil-bridge-1.4.0.js` (234 KiB) to `public/private-ai/`.
- Decouples `Session` via a type-erased `SessionVault`, splits authenticated routes into 6 on-demand `#[leptoskit::lazy]` feature chunks (0 B downloaded on signed-out entry pages), outlines high-fanout generic helpers (`Session::request`, `Client::request`, `sheet`, `radio_group`, `check`, `navigation_row`, `picker`, `AmountPad`, `mutate`, `edit_cell`), and deduplicates the auth and planning wizards.
- Fixes `O(N^2)` rendering and data-flow hot paths across `BudgetShell`, `Plan`, `Account Register`, `Books`, `Reflect`, `Recurring`, `Assistant`, `Goals`, `Imagine`, `What-If`, and `import_csv`.
