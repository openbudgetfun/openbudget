# Performance, Wire Size & Bundle Size Benchmarks

OpenBudget locks its LeptosKit performance, `leptoskit_wire` (LKW v1 + LZ4)
wire-message savings, WASM bundle size, and stripped server binary size into
automated CI regression gates.

## Running locally

```bash
cargo run --release -p openbudget-bench -- \
  --before benchmarks/before-serverpod.json \
  --compare benchmarks/baseline.json \
  --wasm-path target/wasm32-unknown-unknown/release/openbudget_kit_app.wasm \
  --server-bin-path target/release/openbudget_kit \
  --markdown-out benchmarks/latest-report.md
```

## Reading the emoji report

- 🚀 **Major win** — ≥ 25% faster or smaller
- ⚡ **Faster** — ≥ 5% latency reduction
- 📦 **Smaller** — wire payload or bundle/binary size reduction
- ✅ **Locked / Pass** — within locked baseline budget (zero regression)
- ⚠️ **Near threshold** — slight slowdown or size growth inside warning band
- 🔴 **REGRESSION** — exceeded locked threshold; **fails CI with exit code 1**

## What is measured & locked

1. **Before (Serverpod / Dart / JSON) vs After (LeptosKit / Rust / LKW v1):**
   Recorded against [`benchmarks/before-serverpod.json`](../benchmarks/before-serverpod.json).
2. **Wire message size (`leptoskit_wire` LKW v1 columnar SoA + LZ4 vs JSON):**
   `BudgetMonth` (40 envelopes), 500-transaction register, `SpendingCutsReview`,
   and 80-account `TrialBalance`.
3. **Runtime & database latency:**
   LKW v1 serde roundtrips, pure-Rust envelope month fold, 500-transaction
   spending-cuts analysis, chunked multi-row `insert_many_fast` vs single-row
   inserts, end-to-end in-process Axum `POST /budget/getMonth`, and end-to-end
   in-process MCP `review_spending_cuts` (+ interactive AgentUi render).
   Reads that repeat are answered from memory while the budget has not
   changed, so the `getMonth`, `listSummaries` and `trialBalance` rows measure
   that check. The "after an edit" rows change a transaction before every
   read and measure the work itself, on SQLite. PostgreSQL adds up less after
   an edit: see [performance](performance.md).
4. **Bundle & binary sizes:**
   Release `openbudget_kit_app.wasm` (raw & gzip) and stripped native
   `openbudget_kit` binary.

## Updating the locked baseline intentionally

When a PR makes an intentional architectural improvement (or approved feature
addition), refresh [`benchmarks/baseline.json`](../benchmarks/baseline.json)
using `--write-baseline benchmarks/baseline.json` and commit the updated
baseline alongside the PR.
