# 📊 OpenBudget Performance & Size Benchmarks (LeptosKit + LKW v1)

**Legend:** 🚀 Major win (≥25%) · ⚡ Faster (≥5%) · 📦 Smaller payload/bundle · ✅ Within locked budget · ⚠️ Near limit · 🔴 Regression (blocks CI)

## 🏁 Before (Serverpod / Dart / JSON) vs After (LeptosKit / Rust / LKW v1)

| Metric | 🐢 Before (Serverpod) | 🦀 After (LeptosKit) | Change | Verdict |
|---|---:|---:|---:|---|
| 📦 BudgetMonth wire size (40 envelopes) | 28.9 KiB (29642 B) | 627 B | **-97.9%** | 🚀📦 Huge wire reduction |
| 📦 500-Transaction register wire size | 278.2 KiB (284849 B) | 1.6 KiB (1641 B) | **-99.4%** | 🚀📦 Columnar SoA + LZ4 win |
| ⚡ BudgetMonth serde roundtrip | 2.00 ms | 51.5 µs | **38.8x faster** | 🚀 Massive speedup |
| ⚡ 500-Transaction serde roundtrip | 22.88 ms | 1.12 ms | **20.4x faster** | 🚀 Massive speedup |
| ⚡ Envelope month fold (40 env, 6 mo) | 99.9 µs | 9.6 µs | **10.4x faster** | 🚀 Native Rust core |
| 🗄️ Batch insert 500 rows (`insert_many_fast` vs single) | 133.92 ms | 6.61 ms | **20.2x faster** | 🚀 Chunked multi-row SQL |
| 🧹 Serverpod / Dart files in repo | 2008 files (281096 LOC) | 0 files (0 LOC) | **-100.0%** | 🚀 Complete LeptosKit port |
| 📐 Unified LeptosKit server binary (stripped) | Dart VM + Kit proxy | 29.23 MiB (30651016 B) | Single binary | 🚀📦 Zero proxy hop |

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
| Spending cuts analysis (500 tx) | 196.5 µs | Pure Rust integer engine |
| Envelope month range fold (40 env, 24 mo) | 24.1 µs | Dense O(M) single-pass carryover |
| MCP knowledge search (62 cards) | 26.4 µs | Pre-indexed zero-alloc scan |
| API codec BudgetMonth LKW roundtrip | 55.7 µs | Direct `api/codec.rs` zero-DOM encode + decode |
| API codec 500-Tx LKW roundtrip | 1.08 ms | Direct `api/codec.rs` zero-DOM encode + decode |
| End-to-end API `POST /budget/getMonth` (LKW v1) | 836.2 µs | In-process Axum + SQLite, zero proxy hop |
| End-to-end API `POST /budget/getMonth` (2k tx, LKW v1) | 5.26 ms | SQL pushdown GROUP BY + cached auth |
| End-to-end API `POST /ledger/trialBalance` (2k lines, LKW v1) | 2.76 ms | SQL JOIN + GROUP BY + composite index |
| End-to-end API `POST /ledger/listBankTransactions` (200/2k, LKW v1) | 1.76 ms | SQL ORDER BY date DESC LIMIT 200 |
| End-to-end MCP `review_spending_cuts` (+ interactive view) | 5.75 ms | `tokio::try_join!` + AgentUi render + DB save |

## 🔒 CI Regression Gate (Current PR vs Locked Baseline)

| Metric | Locked Baseline | Current | Delta | Status |
|---|---:|---:|---:|---|
| BudgetMonth LKW bytes | 627 B | 627 B | +0.0% | ✅ Locked / Pass |
| 500-Tx Register LKW bytes | 1.6 KiB (1641 B) | 1.6 KiB (1641 B) | +0.0% | ✅ Locked / Pass |
| SpendingCutsReview LKW bytes | 2.9 KiB (2995 B) | 2.9 KiB (2995 B) | +0.0% | ✅ Locked / Pass |
| TrialBalance-80 LKW bytes | 1.1 KiB (1102 B) | 1.1 KiB (1102 B) | +0.0% | ✅ Locked / Pass |
| Server binary (stripped) | 28.84 MiB (30239752 B) | 29.23 MiB (30651016 B) | +1.4% | ✅ Locked / Pass |
| BudgetMonth LKW roundtrip | 50.7 µs | 51.5 µs | +1.5% | ✅ Locked / Pass |
| 500-Tx LKW roundtrip | 1.02 ms | 1.12 ms | +10.5% | ✅ Locked / Pass |
| Budget fold (40 env, 6 mo) | 9.5 µs | 9.6 µs | +1.3% | ✅ Locked / Pass |
| Spending cuts (500 tx) | 197.9 µs | 196.5 µs | -0.7% | ✅ Locked / Pass |
| DB batch insert (500 rows) | 5.45 ms | 6.61 ms | +21.3% | ⚠️ Near threshold |
| API /budget/getMonth e2e | 950.0 µs | 836.2 µs | -12.0% | ⚡ Faster |
| MCP review_spending_cuts e2e | 5.45 ms | 5.75 ms | +5.5% | ✅ Locked / Pass |
| Budget fold (40 env, 24 mo) | 24.1 µs | 24.1 µs | -0.1% | ✅ Locked / Pass |
| MCP knowledge search (62 cards) | 26.0 µs | 26.4 µs | +1.7% | ✅ Locked / Pass |
| API codec BudgetMonth LKW | 56.8 µs | 55.7 µs | -2.0% | ✅ Locked / Pass |
| API codec 500-Tx LKW | 1.13 ms | 1.08 ms | -4.0% | ✅ Locked / Pass |
| API /budget/getMonth (2k tx) e2e | 6.00 ms | 5.26 ms | -12.3% | ⚡ Faster |
| API /ledger/trialBalance (2k) e2e | 3.60 ms | 2.76 ms | -23.5% | ⚡ Faster |
| API /ledger/listBankTx (200/2k) e2e | 2.30 ms | 1.76 ms | -23.7% | ⚡ Faster |

> ✅ **All performance, wire-size, and bundle-size gates PASSED with zero regressions!**
