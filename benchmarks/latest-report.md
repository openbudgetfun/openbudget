# 📊 OpenBudget Performance & Size Benchmarks (LeptosKit + LKW v1)

**Legend:** 🚀 Major win (≥25%) · ⚡ Faster (≥5%) · 📦 Smaller payload/bundle · ✅ Within locked budget · ⚠️ Near limit · 🔴 Regression (blocks CI)

## 🏁 Before (Serverpod / Dart / JSON) vs After (LeptosKit / Rust / LKW v1)

| Metric | 🐢 Before (Serverpod) | 🦀 After (LeptosKit) | Change | Verdict |
|---|---:|---:|---:|---|
| 📦 BudgetMonth wire size (40 envelopes) | 28.9 KiB (29642 B) | 627 B | **-97.9%** | 🚀📦 Huge wire reduction |
| 📦 500-Transaction register wire size | 278.2 KiB (284849 B) | 1.6 KiB (1641 B) | **-99.4%** | 🚀📦 Columnar SoA + LZ4 win |
| ⚡ BudgetMonth serde roundtrip | 2.00 ms | 60.4 µs | **33.1x faster** | 🚀 Massive speedup |
| ⚡ 500-Transaction serde roundtrip | 22.88 ms | 1.01 ms | **22.6x faster** | 🚀 Massive speedup |
| ⚡ Envelope month fold (40 env, 6 mo) | 99.9 µs | 16.7 µs | **6.0x faster** | 🚀 Native Rust core |
| 🗄️ Batch insert 500 rows (`insert_many_fast` vs single) | 70.06 ms | 5.45 ms | **12.9x faster** | 🚀 Chunked multi-row SQL |
| 🧹 Serverpod / Dart files in repo | 2008 files (281096 LOC) | 0 files (0 LOC) | **-100.0%** | 🚀 Complete LeptosKit port |
| 📐 WASM release bundle (raw) | 15.23 MiB (15965701 B) | 9.17 MiB (9617483 B) | **-39.8%** | 🚀📦 Smaller WASM |
| 📐 WASM release bundle (gzip) | 3.97 MiB (4159044 B) | 2.62 MiB (2744468 B) | **-34.0%** | 🚀📦 Smaller transfer |
| 📐 Unified LeptosKit server binary (stripped) | Dart VM + Kit proxy | 42.19 MiB (44240008 B) | Single binary | 🚀📦 Zero proxy hop |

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
| Spending cuts analysis (500 tx) | 1.72 ms | Pure Rust integer engine |
| End-to-end API `POST /budget/getMonth` (LKW v1) | 1.86 ms | In-process Axum + SQLite, zero proxy hop |
| End-to-end MCP `review_spending_cuts` (+ interactive view) | 5.77 ms | `tokio::try_join!` + AgentUi render + DB save |

## 🔒 CI Regression Gate (Current PR vs Locked Baseline)

| Metric | Locked Baseline | Current | Delta | Status |
|---|---:|---:|---:|---|
| BudgetMonth LKW bytes | 627 B | 627 B | +0.0% | ✅ Locked / Pass |
| 500-Tx Register LKW bytes | 1.6 KiB (1641 B) | 1.6 KiB (1641 B) | +0.0% | ✅ Locked / Pass |
| SpendingCutsReview LKW bytes | 2.9 KiB (2995 B) | 2.9 KiB (2995 B) | +0.0% | ✅ Locked / Pass |
| TrialBalance-80 LKW bytes | 1.1 KiB (1102 B) | 1.1 KiB (1102 B) | +0.0% | ✅ Locked / Pass |
| WASM release bundle (raw) | 9.17 MiB (9617483 B) | 9.17 MiB (9617483 B) | +0.0% | ✅ Locked / Pass |
| WASM release bundle (gzip) | 2.62 MiB (2744468 B) | 2.62 MiB (2744468 B) | +0.0% | ✅ Locked / Pass |
| Server binary (stripped) | 42.19 MiB (44240008 B) | 42.19 MiB (44240008 B) | +0.0% | ✅ Locked / Pass |
| BudgetMonth LKW roundtrip | 62.6 µs | 60.4 µs | -3.5% | ✅ Locked / Pass |
| 500-Tx LKW roundtrip | 1.02 ms | 1.01 ms | -0.3% | ✅ Locked / Pass |
| Budget fold (40 env, 6 mo) | 16.3 µs | 16.7 µs | +2.6% | ✅ Locked / Pass |
| Spending cuts (500 tx) | 1.72 ms | 1.72 ms | +0.3% | ✅ Locked / Pass |
| DB batch insert (500 rows) | 5.45 ms | 5.45 ms | -0.0% | ✅ Locked / Pass |
| API /budget/getMonth e2e | 1.95 ms | 1.86 ms | -4.5% | ✅ Locked / Pass |
| MCP review_spending_cuts e2e | 5.45 ms | 5.77 ms | +6.0% | ✅ Locked / Pass |

> ✅ **All performance, wire-size, and bundle-size gates PASSED with zero regressions!**
