# 📊 OpenBudget Performance & Size Benchmarks (LeptosKit + LKW v1)

**Legend:** 🚀 Major win (≥25%) · ⚡ Faster (≥5%) · 📦 Smaller payload/bundle · ✅ Within locked budget · ⚠️ Near limit · 🔴 Regression (blocks CI)

## 🏁 Before (Serverpod / Dart / JSON) vs After (LeptosKit / Rust / LKW v1)

| Metric | 🐢 Before (Serverpod) | 🦀 After (LeptosKit) | Change | Verdict |
|---|---:|---:|---:|---|
| 📦 BudgetMonth wire size (40 envelopes) | 28.9 KiB (29642 B) | 627 B | **-97.9%** | 🚀📦 Huge wire reduction |
| 📦 500-Transaction register wire size | 278.2 KiB (284849 B) | 1.6 KiB (1641 B) | **-99.4%** | 🚀📦 Columnar SoA + LZ4 win |
| ⚡ BudgetMonth serde roundtrip | 2.00 ms | 55.8 µs | **35.8x faster** | 🚀 Massive speedup |
| ⚡ 500-Transaction serde roundtrip | 22.88 ms | 1.12 ms | **20.5x faster** | 🚀 Massive speedup |
| ⚡ Envelope month fold (40 env, 6 mo) | 99.9 µs | 9.3 µs | **10.8x faster** | 🚀 Native Rust core |
| 🗄️ Batch insert 500 rows (`insert_many_fast` vs single) | 67.83 ms | 5.39 ms | **12.6x faster** | 🚀 Chunked multi-row SQL |
| 🧹 Serverpod / Dart files in repo | 2008 files (281096 LOC) | 0 files (0 LOC) | **-100.0%** | 🚀 Complete LeptosKit port |
| 📐 WASM release bundle (raw) | 15.23 MiB (15965701 B) | 7.11 MiB (7457332 B) | **-53.3%** | 🚀📦 Smaller WASM |
| 📐 WASM release bundle (gzip) | 3.97 MiB (4159044 B) | 2.07 MiB (2169381 B) | **-47.8%** | 🚀📦 Smaller transfer |
| 📐 Unified LeptosKit server binary (stripped) | Dart VM + Kit proxy | 29.13 MiB (30540040 B) | Single binary | 🚀📦 Zero proxy hop |

## 📦 LeptosKit Wire v1 (`leptoskit_wire` SoA + LZ4) vs JSON Message Sizes

| Payload | JSON | LKW v1 + LZ4 | Savings | Verdict |
|---|---:|---:|---:|---|
| BudgetMonth (40 envelopes) | 12.3 KiB (12572 B) | 627 B | **-95.0%** | 🚀📦 >50% smaller |
| Register (500 transactions) | 245.4 KiB (251260 B) | 1.6 KiB (1641 B) | **-99.3%** | 🚀📦 >50% smaller |
| SpendingCutsReview | 7.4 KiB (7606 B) | 2.9 KiB (2995 B) | **-60.6%** | 🚀📦 >50% smaller |
| TrialBalance (80 ledger accounts) | 10.5 KiB (10717 B) | 1.1 KiB (1102 B) | **-89.7%** | 🚀📦 >50% smaller |

## ⚡ Native LeptosKit Runtime Latencies

| Operation | Median Latency | Notes |
|---|---:|---|
| Spending cuts analysis (500 tx) | 202.6 µs | Pure Rust integer engine |
| Envelope month range fold (40 env, 24 mo) | 22.1 µs | Dense O(M) single-pass carryover |
| MCP knowledge search (62 cards) | 26.5 µs | Pre-indexed zero-alloc scan |
| Money format `budget_amount` (1,000 cells) | 283.1 µs | O(1) build-time symbol ambiguity + single-alloc format |
| API codec BudgetMonth LKW roundtrip | 55.9 µs | Direct `api/codec.rs` zero-DOM encode + decode |
| API codec 500-Tx LKW roundtrip | 1.12 ms | Direct `api/codec.rs` zero-DOM encode + decode |
| End-to-end API `POST /budget/getMonth` (LKW v1) | 734.1 µs | In-process Axum + SQLite, zero proxy hop |
| End-to-end API `POST /budget/getMonth` (2k tx, LKW v1) | 5.04 ms | SQL pushdown GROUP BY + cached auth |
| End-to-end API `POST /ledger/trialBalance` (2k lines, LKW v1) | 2.73 ms | SQL JOIN + GROUP BY + composite index |
| End-to-end API `POST /ledger/listBankTransactions` (200/2k, LKW v1) | 1.77 ms | SQL ORDER BY date DESC LIMIT 200 |
| End-to-end MCP `review_spending_cuts` (+ interactive view) | 5.12 ms | `tokio::try_join!` + AgentUi render + DB save |

## 🔒 CI Regression Gate (Current PR vs Locked Baseline)

| Metric | Locked Baseline | Current | Delta | Status |
|---|---:|---:|---:|---|
| BudgetMonth LKW bytes | 627 B | 627 B | +0.0% | ✅ Locked / Pass |
| 500-Tx Register LKW bytes | 1.6 KiB (1641 B) | 1.6 KiB (1641 B) | +0.0% | ✅ Locked / Pass |
| SpendingCutsReview LKW bytes | 2.9 KiB (2995 B) | 2.9 KiB (2995 B) | +0.0% | ✅ Locked / Pass |
| TrialBalance-80 LKW bytes | 1.1 KiB (1102 B) | 1.1 KiB (1102 B) | +0.0% | ✅ Locked / Pass |
| WASM release bundle (raw) | 7.10 MiB (7447382 B) | 7.11 MiB (7457332 B) | +0.1% | ✅ Locked / Pass |
| WASM release bundle (gzip) | 2.07 MiB (2167610 B) | 2.07 MiB (2169381 B) | +0.1% | ✅ Locked / Pass |
| Server binary (stripped) | 28.84 MiB (30239752 B) | 29.13 MiB (30540040 B) | +1.0% | ✅ Locked / Pass |
| BudgetMonth LKW roundtrip | 50.7 µs | 55.8 µs | +10.0% | ✅ Locked / Pass |
| 500-Tx LKW roundtrip | 1.02 ms | 1.12 ms | +9.9% | ✅ Locked / Pass |
| Budget fold (40 env, 6 mo) | 9.5 µs | 9.3 µs | -2.2% | ✅ Locked / Pass |
| Spending cuts (500 tx) | 197.9 µs | 202.6 µs | +2.4% | ✅ Locked / Pass |
| DB batch insert (500 rows) | 5.45 ms | 5.39 ms | -1.1% | ✅ Locked / Pass |
| API /budget/getMonth e2e | 950.0 µs | 734.1 µs | -22.7% | ⚡ Faster |
| MCP review_spending_cuts e2e | 5.45 ms | 5.12 ms | -5.9% | ⚡ Faster |
| Budget fold (40 env, 24 mo) | 24.1 µs | 22.1 µs | -8.4% | ⚡ Faster |
| MCP knowledge search (62 cards) | 26.0 µs | 26.5 µs | +1.9% | ✅ Locked / Pass |
| API codec BudgetMonth LKW | 56.8 µs | 55.9 µs | -1.6% | ✅ Locked / Pass |
| API codec 500-Tx LKW | 1.13 ms | 1.12 ms | -1.1% | ✅ Locked / Pass |
| API /budget/getMonth (2k tx) e2e | 6.00 ms | 5.04 ms | -16.0% | ⚡ Faster |
| API /ledger/trialBalance (2k) e2e | 3.60 ms | 2.73 ms | -24.2% | ⚡ Faster |
| API /ledger/listBankTx (200/2k) e2e | 2.30 ms | 1.77 ms | -23.0% | ⚡ Faster |
| Money format budget_amount (1k) | 320.0 µs | 283.1 µs | -11.5% | ⚡ Faster |

> ✅ **All performance, wire-size, and bundle-size gates PASSED with zero regressions!**
