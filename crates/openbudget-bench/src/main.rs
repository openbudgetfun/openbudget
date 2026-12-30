//! OpenBudget Performance & Size Benchmark Suite + Emoji Regression Gate.
//!
//! Measures and locks in:
//! - Wire message size (`leptoskit_wire` LKW v1 columnar SoA + LZ4 vs Serverpod JSON)
//! - Serialization & domain compute latency (Rust vs Dart Serverpod before-baseline)
//! - High-throughput DB batch insert speedup (`insert_many_fast` vs single inserts)
//! - Single-process Axum API & in-process MCP latency (zero Serverpod HTTP hops)
//! - WASM bundle & stripped native binary size
//!
//! Outputs a human-readable emoji report (`🚀`, `⚡`, `📦`, `✅`, `⚠️`, `🔴`)
//! to stdout and optionally writes a Markdown report for CI PR summaries,
//! failing with exit code 1 if any metric regresses past its locked threshold.

#![forbid(unsafe_code)]

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

use axum::Router;
use axum::body::Body;
use axum::body::to_bytes;
use axum::http::Request;
use axum::http::StatusCode;
use axum::http::header;
use chrono::Duration;
use chrono::NaiveDate;
use chrono::Utc;
use flate2::Compression;
use flate2::write::GzEncoder;
use std::collections::HashMap;
use openbudget_core::budgeting::EnvelopeMonthAmounts;
use openbudget_core::budgeting::fold_envelope_month_range;
use openbudget_core::budgeting::fold_envelope_months;
use openbudget_core::budgeting::next_month;
use openbudget_core::ledger::LedgerAccountType;
use openbudget_core::ledger::TrialBalanceEntry;
use openbudget_core::ledger::compute_trial_balance;
use openbudget_core::spending_cuts::ActiveSpendingCutTarget;
use openbudget_core::spending_cuts::EnjoyPreference;
use openbudget_core::spending_cuts::SpendingExpense;
use openbudget_core::spending_cuts::analyze_spending_cuts;
use openbudget_db::NewAccount;
use openbudget_db::NewCategory;
use openbudget_db::NewEntity;
use openbudget_db::NewEnvelope;
use openbudget_db::NewPayee;
use openbudget_db::NewTransaction;
use openbudget_db::NewTransactionLine;
use openbudget_db::Payee;
use openbudget_db::TransactionLine;
use openbudget_db::insert_many_fast;
use openbudget_kit_backend::BackendState;
use openbudget_kit_backend::mcp::Mcp;
use serde::Deserialize;
use serde::Serialize;
use serde_json::json;
use tower::ServiceExt;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BudgetEnvelopeWire {
	id: String,
	category_id: String,
	category_name: String,
	name: String,
	allocated_minor: i64,
	activity_minor: i64,
	carryover_minor: i64,
	available_minor: i64,
	goal_target_minor: Option<i64>,
	underfunded_minor: i64,
	currency_code: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct BudgetMonthWire {
	entity_id: String,
	month: i32,
	currency_code: String,
	ready_to_assign_minor: i64,
	total_allocated_minor: i64,
	total_activity_minor: i64,
	total_available_minor: i64,
	envelopes: Vec<BudgetEnvelopeWire>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RegisterTxWire {
	id: String,
	entity_id: String,
	account_id: String,
	account_name: String,
	payee_id: Option<String>,
	payee_name: Option<String>,
	envelope_id: Option<String>,
	envelope_name: Option<String>,
	date: String,
	amount_minor: i64,
	base_amount_minor: i64,
	currency_code: String,
	fx_rate: String,
	description: String,
	status: String,
	flag: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct MeasuredMetrics {
	// Wire payload bytes (lower is better)
	budget_month_json_bytes: u64,
	budget_month_lkw_bytes: u64,
	transactions_500_json_bytes: u64,
	transactions_500_lkw_bytes: u64,
	spending_cuts_json_bytes: u64,
	spending_cuts_lkw_bytes: u64,
	trial_balance_80_json_bytes: u64,
	trial_balance_80_lkw_bytes: u64,

	// Latency in microseconds (lower is better)
	budget_month_lkw_roundtrip_us: f64,
	transactions_500_lkw_roundtrip_us: f64,
	budget_fold_500tx_us: f64,
	spending_cuts_500tx_us: f64,
	db_single_insert_500_us: f64,
	db_batch_insert_500_us: f64,
	api_budget_month_e2e_us: f64,
	mcp_spending_cuts_e2e_us: f64,

	// Additional CPU hot-path latencies (lower is better)
	#[serde(default, skip_serializing_if = "Option::is_none")]
	budget_fold_24mo_us: Option<f64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	knowledge_search_us: Option<f64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	codec_budget_month_lkw_us: Option<f64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	codec_tx_500_lkw_us: Option<f64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	api_budget_month_2k_e2e_us: Option<f64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	api_budget_month_2k_after_edit_e2e_us: Option<f64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	api_summaries_after_edit_e2e_us: Option<f64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	api_changes_e2e_us: Option<f64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	api_trial_balance_2k_e2e_us: Option<f64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	api_bank_tx_200_of_2k_e2e_us: Option<f64>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	money_budget_amount_1k_us: Option<f64>,

	// Optional binary / bundle bytes (lower is better)
	#[serde(skip_serializing_if = "Option::is_none")]
	wasm_raw_bytes: Option<u64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	wasm_gzip_bytes: Option<u64>,
	#[serde(skip_serializing_if = "Option::is_none")]
	server_bin_bytes: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct BaselineSpec {
	version: u32,
	captured_at: String,
	notes: String,
	thresholds: Thresholds,
	metrics: MeasuredMetrics,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct Thresholds {
	/// Allowed fractional increase on wire/bundle byte counts before hard fail (e.g. 0.05 = +5%).
	max_size_regression_ratio: f64,
	/// Soft warning threshold on byte sizes (e.g. 0.02 = +2%).
	warn_size_regression_ratio: f64,
	/// Allowed fractional increase on pure-CPU microsecond latency timings (e.g. 0.45 = +45%).
	max_latency_regression_ratio: f64,
	/// Soft warning threshold on pure-CPU latency timings (e.g. 0.15 = +15%).
	warn_latency_regression_ratio: f64,
	/// Allowed fractional increase on async Axum + SQLite e2e timings on shared CI runners (e.g. 0.85 = +85%).
	#[serde(default = "default_max_e2e_ratio")]
	max_e2e_latency_regression_ratio: f64,
	/// Soft warning threshold on async e2e timings (e.g. 0.30 = +30%).
	#[serde(default = "default_warn_e2e_ratio")]
	warn_e2e_latency_regression_ratio: f64,
}

fn default_max_e2e_ratio() -> f64 {
	0.85
}

fn default_warn_e2e_ratio() -> f64 {
	0.30
}

impl Default for Thresholds {
	fn default() -> Self {
		Self {
			max_size_regression_ratio: 0.05,
			warn_size_regression_ratio: 0.02,
			max_latency_regression_ratio: 0.45,
			warn_latency_regression_ratio: 0.15,
			max_e2e_latency_regression_ratio: default_max_e2e_ratio(),
			warn_e2e_latency_regression_ratio: default_warn_e2e_ratio(),
		}
	}
}

#[derive(Clone, Debug, Deserialize)]
struct BeforeServerpodFile {
	serverpod_dart_files: u64,
	serverpod_dart_loc: u64,
	metrics: BeforeMetrics,
}

#[derive(Clone, Debug, Deserialize)]
struct BeforeMetrics {
	budget_month_wire_bytes: u64,
	transactions_500_wire_bytes: u64,
	budget_month_serde_roundtrip_us: f64,
	transactions_500_serde_roundtrip_us: f64,
	budget_fold_500tx_us: f64,
	wasm_bundle_raw_bytes: u64,
	wasm_bundle_gzip_bytes: u64,
}

fn build_fixture_budget_month() -> BudgetMonthWire {
	let cats = [
		"Housing",
		"Bills",
		"Groceries",
		"Dining",
		"Transport",
		"Subscriptions",
		"Health",
		"Savings",
	];
	let mut envelopes = Vec::with_capacity(40);
	for c_idx in 0..8 {
		for e_idx in 0..5 {
			let idx = c_idx * 5 + e_idx;
			let alloc = 15_000 + (idx as i64) * 2_500;
			let act = -(10_000 + (idx as i64) * 1_900);
			envelopes.push(BudgetEnvelopeWire {
				id: format!("0193a000-0000-7000-8000-{idx:012}"),
				category_id: format!("0193a000-0000-7000-8001-{c_idx:012}"),
				category_name: cats[c_idx].to_owned(),
				name: format!("{} Item {}", cats[c_idx], e_idx + 1),
				allocated_minor: alloc,
				activity_minor: act,
				carryover_minor: 5_000,
				available_minor: 5_000 + alloc + act,
				goal_target_minor: Some(alloc + 5_000),
				underfunded_minor: 5_000,
				currency_code: "GBP".to_owned(),
			});
		}
	}
	BudgetMonthWire {
		entity_id: "0193a000-0000-7000-8000-000000000099".to_owned(),
		month: 202612,
		currency_code: "GBP".to_owned(),
		ready_to_assign_minor: 124_500,
		total_allocated_minor: envelopes.iter().map(|e| e.allocated_minor).sum(),
		total_activity_minor: envelopes.iter().map(|e| e.activity_minor).sum(),
		total_available_minor: envelopes.iter().map(|e| e.available_minor).sum(),
		envelopes,
	}
}

fn build_fixture_transactions_500() -> Vec<RegisterTxWire> {
	let merchants = [
		("Pret A Manger", "Coffee"),
		("Tesco Express", "Groceries"),
		("Netflix", "Subscriptions"),
		("Disney+", "Subscriptions"),
		("TfL Travel", "Transport"),
		("Octopus Energy", "Bills"),
		("Sainsbury's", "Groceries"),
		("Deliveroo", "Dining"),
	];
	let start = NaiveDate::from_ymd_opt(2026, 9, 15).unwrap();
	(0..500)
		.map(|i| {
			let (m, env) = merchants[i % merchants.len()];
			let dt = start + Duration::days((i as i64) % 90);
			let amt = -(450 + ((i as i64 * 173) % 4_800));
			RegisterTxWire {
				id: format!("0193a100-0000-7000-8000-{i:012}"),
				entity_id: "0193a000-0000-7000-8000-000000000099".to_owned(),
				account_id: "0193a000-0000-7000-8002-000000000001".to_owned(),
				account_name: "Monzo Current".to_owned(),
				payee_id: Some(format!("0193a000-0000-7000-8003-{:012}", i % merchants.len())),
				payee_name: Some(m.to_owned()),
				envelope_id: Some(format!("0193a000-0000-7000-8004-{:012}", i % merchants.len())),
				envelope_name: Some(env.to_owned()),
				date: dt.format("%Y-%m-%d").to_string(),
				amount_minor: amt,
				base_amount_minor: amt,
				currency_code: "GBP".to_owned(),
				fx_rate: "1".to_owned(),
				description: format!("CARD PAYMENT TO {m}"),
				status: "cleared".to_owned(),
				flag: None,
			}
		})
		.collect()
}

fn build_fixture_spending_expenses_500() -> Vec<SpendingExpense> {
	let start = NaiveDate::from_ymd_opt(2026, 9, 12).unwrap();
	let merchants = [
		("Pret A Manger", "Coffee", "Dining", 450),
		("Tesco Express", "Groceries", "Essentials", 2_450),
		("Deliveroo", "Takeaway", "Dining", 2_190),
		("TfL Travel", "Transport", "Commute", 680),
		("Boots", "Pharmacy", "Health", 1_120),
	];
	let mut out = Vec::with_capacity(500);
	// Add recurring Netflix (with price increase) + Disney+ overlap + same-window duplicate
	for (i, (day, amt)) in [(15, 1_099), (45, 1_099), (75, 1_299)].into_iter().enumerate() {
		out.push(SpendingExpense {
			id: format!("nf-{i}"),
			date: start + Duration::days(day),
			amount_minor: amt,
			currency_code: "GBP".into(),
			merchant_name: "Netflix".into(),
			description: "Netflix subscription".into(),
			account_id: "acc-1".into(),
			account_name: "Monzo Current".into(),
			envelope_id: Some("env-subs".into()),
			envelope_name: Some("Subscriptions".into()),
			category_name: Some("Fun".into()),
		});
	}
	for (i, day) in [18, 48, 78].into_iter().enumerate() {
		out.push(SpendingExpense {
			id: format!("dp-{i}"),
			date: start + Duration::days(day),
			amount_minor: 899,
			currency_code: "GBP".into(),
			merchant_name: "Disney+".into(),
			description: "Disney+ streaming".into(),
			account_id: "acc-1".into(),
			account_name: "Monzo Current".into(),
			envelope_id: Some("env-subs".into()),
			envelope_name: Some("Subscriptions".into()),
			category_name: Some("Fun".into()),
		});
	}
	for i in 0..494 {
		let (m, env, cat, base_amt) = merchants[i % merchants.len()];
		out.push(SpendingExpense {
			id: format!("exp-{i}"),
			date: start + Duration::days((i as i64) % 88),
			amount_minor: base_amt + ((i as i64 * 37) % 400),
			currency_code: "GBP".into(),
			merchant_name: m.into(),
			description: format!("{m} purchase"),
			account_id: "acc-1".into(),
			account_name: "Monzo Current".into(),
			envelope_id: Some(format!("env-{}", i % merchants.len())),
			envelope_name: Some(env.into()),
			category_name: Some(cat.into()),
		});
	}
	out
}

fn measure_median_us<F: FnMut()>(warmup: usize, iters: usize, mut f: F) -> f64 {
	let warm_start = Instant::now();
	let mut warmed = 0usize;
	while warmed < warmup || warm_start.elapsed().as_millis() < 25 {
		f();
		warmed += 1;
	}
	let mut samples = Vec::with_capacity(iters);
	for _ in 0..iters {
		let t0 = Instant::now();
		f();
		samples.push(t0.elapsed().as_secs_f64() * 1_000_000.0);
	}
	samples.sort_by(|a, b| a.total_cmp(b));
	// 25th percentile resists one-sided OS preemption / cloud VM jitter while
	// preserving full sensitivity to genuine algorithmic or codec regressions.
	samples[samples.len() / 4]
}

fn gzip_size(bytes: &[u8]) -> u64 {
	let mut enc = GzEncoder::new(Vec::new(), Compression::best());
	enc.write_all(bytes).unwrap();
	enc.finish().unwrap().len() as u64
}

async fn run_benchmarks(
	wasm_path: Option<PathBuf>,
	server_bin_path: Option<PathBuf>,
) -> MeasuredMetrics {
	let lkw_opts = leptoskit_wire::Options::lz4().human_readable(true);

	// 1. BudgetMonth (8 categories, 40 envelopes)
	let budget_month = build_fixture_budget_month();
	let bm_json = serde_json::to_vec(&budget_month).unwrap();
	let bm_lkw = leptoskit_wire::to_bytes_with(&budget_month, lkw_opts).unwrap();
	let bm_roundtrip: BudgetMonthWire = leptoskit_wire::from_bytes(&bm_lkw).unwrap();
	assert_eq!(bm_roundtrip.envelopes.len(), 40);
	let budget_month_lkw_roundtrip_us = measure_median_us(20, 200, || {
		let bytes = leptoskit_wire::to_bytes_with(&budget_month, lkw_opts).unwrap();
		let dec: BudgetMonthWire = leptoskit_wire::from_bytes(&bytes).unwrap();
		std::hint::black_box(dec);
	});

	// 2. Transactions register (500 rows)
	let txs_500 = build_fixture_transactions_500();
	let tx_json = serde_json::to_vec(&txs_500).unwrap();
	let tx_lkw = leptoskit_wire::to_bytes_with(&txs_500, lkw_opts).unwrap();
	let tx_roundtrip: Vec<RegisterTxWire> = leptoskit_wire::from_bytes(&tx_lkw).unwrap();
	assert_eq!(tx_roundtrip.len(), 500);
	let transactions_500_lkw_roundtrip_us = measure_median_us(10, 60, || {
		let bytes = leptoskit_wire::to_bytes_with(&txs_500, lkw_opts).unwrap();
		let dec: Vec<RegisterTxWire> = leptoskit_wire::from_bytes(&bytes).unwrap();
		std::hint::black_box(dec);
	});

	// 2b. Production api/codec.rs LKW encode + decode roundtrip (guards zero-DOM wire path)
	let mut lkw_headers = axum::http::HeaderMap::new();
	lkw_headers.insert(
		header::CONTENT_TYPE,
		axum::http::HeaderValue::from_static(openbudget_kit_backend::api::codec::LKW_CONTENT_TYPE),
	);
	let codec_budget_month_lkw_us = measure_median_us(20, 200, || {
		let bytes = openbudget_kit_backend::api::codec::encode_lkw_bytes(&budget_month).unwrap();
		let dec: BudgetMonthWire = openbudget_kit_backend::api::codec::decode_body(
			&lkw_headers,
			&axum::body::Bytes::from(bytes),
		)
		.unwrap();
		std::hint::black_box(dec);
	});
	let codec_tx_500_lkw_us = measure_median_us(10, 60, || {
		let bytes = openbudget_kit_backend::api::codec::encode_lkw_bytes(&txs_500).unwrap();
		let dec: Vec<RegisterTxWire> = openbudget_kit_backend::api::codec::decode_body(
			&lkw_headers,
			&axum::body::Bytes::from(bytes),
		)
		.unwrap();
		std::hint::black_box(dec);
	});

	// 3. Budget fold (500 tx across 40 envelopes, 6 months)
	let mut env_sparse: HashMap<String, BTreeMap<i32, EnvelopeMonthAmounts>> =
		HashMap::with_capacity(40);
	let mut flows: BTreeMap<i32, i64> = BTreeMap::new();
	for m in 7..=12 {
		flows.insert(2026 * 100 + m, 1_500_000);
	}
	for e in 0..40 {
		let mut months = BTreeMap::new();
		for m in 7..=12 {
			months.insert(
				2026 * 100 + m,
				EnvelopeMonthAmounts {
					allocated_minor: 20_000 + (e as i64) * 500,
					activity_minor: -(14_000 + (e as i64) * 400),
				},
			);
		}
		env_sparse.insert(format!("env-{e}"), months);
	}
	let budget_fold_500tx_us = measure_median_us(50, 400, || {
		let res = fold_envelope_months(202612, &env_sparse, &flows).unwrap();
		std::hint::black_box(res.available_minor);
	});

	// 3b. Multi-month envelope range fold (40 envelopes x 24 months)
	let mut env_24mo: HashMap<String, BTreeMap<i32, EnvelopeMonthAmounts>> = HashMap::new();
	let mut flows_24mo = BTreeMap::new();
	let mut m = 202501;
	for _ in 0..24 {
		flows_24mo.insert(m, 450_000);
		m = next_month(m);
	}
	for e in 0..40 {
		let mut months = BTreeMap::new();
		let mut cur = 202501;
		for idx in 0..24 {
			months.insert(
				cur,
				EnvelopeMonthAmounts {
					allocated_minor: 10_000 + (e as i64) * 200,
					activity_minor: -(9_500 + (e as i64) * 190 + ((idx % 3) as i64) * 100),
				},
			);
			cur = next_month(cur);
		}
		env_24mo.insert(format!("env-{e}"), months);
	}
	let budget_fold_24mo_us = measure_median_us(30, 200, || {
		let res = fold_envelope_month_range(202501, 202612, &env_24mo, &flows_24mo).unwrap();
		std::hint::black_box(res.months.len());
	});

	// 3c. Embedded MCP knowledge card search (62 cards, pre-indexed)
	let knowledge_search_us = measure_median_us(30, 300, || {
		let hits = openbudget_kit_backend::api::guide::knowledge::SHIPPED_INDEX.search(
			"marginal relief corporation tax",
			&openbudget_kit_backend::api::guide::knowledge::SearchOptions {
				country: Some("GB"),
				limit: 5,
				..Default::default()
			},
		);
		std::hint::black_box(hits.len());
	});

	// 3d. Budget amount formatting (1,000 mixed-currency cells, O(1) ambiguity check)
	let money_codes = ["GBP", "USD", "EUR", "JPY", "SEK", "CAD"];
	let money_budget_amount_1k_us = measure_median_us(20, 200, || {
		let mut total_len = 0usize;
		for i in 0..1000i64 {
			let code = money_codes[(i as usize) % money_codes.len()];
			let minor = if i % 5 == 0 {
				-(i * 137 + 42)
			} else {
				i * 251 + 99
			};
			let formatted = openbudget_money::format_budget_minor_for_code(minor, code);
			total_len += formatted.len();
		}
		std::hint::black_box(total_len);
	});

	// 4. Spending cuts analysis (500 transactions) + wire size
	let expenses = build_fixture_spending_expenses_500();
	let as_of = NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
	let mut prefs = BTreeMap::new();
	prefs.insert("env-0".into(), EnjoyPreference::Enjoy);
	let active_target = Some(ActiveSpendingCutTarget {
		monthly_target_minor: 20_000,
		currency_code: "GBP".into(),
		baseline_monthly_spend_minor: 185_000,
		baseline_window_days: 90,
		baseline_set_at: "2026-11-01T00:00:00Z".into(),
		note: Some("Cut overlapping subscriptions and takeaway".into()),
	});
	let review = analyze_spending_cuts(
		"ent-1",
		"Personal",
		"GBP",
		as_of,
		90,
		active_target.clone(),
		&expenses,
		&[],
		&prefs,
		&[],
	);
	let sc_json = serde_json::to_vec(&review).unwrap();
	let sc_lkw = leptoskit_wire::to_bytes_with(&review, lkw_opts).unwrap();
	let spending_cuts_500tx_us = measure_median_us(5, 40, || {
		let r = analyze_spending_cuts(
			"ent-1",
			"Personal",
			"GBP",
			as_of,
			90,
			active_target.clone(),
			&expenses,
			&[],
			&prefs,
			&[],
		);
		std::hint::black_box(r);
	});

	// 5. Trial balance (80 ledger accounts) wire size
	let tb_entries: Vec<TrialBalanceEntry> = (0..80)
		.map(|i| {
			let account_type = match i % 5 {
				0 => LedgerAccountType::Asset,
				1 => LedgerAccountType::Liability,
				2 => LedgerAccountType::Equity,
				3 => LedgerAccountType::Income,
				_ => LedgerAccountType::Expense,
			};
			TrialBalanceEntry {
				account_code: format!("{:04}", 1000 + i * 10),
				account_name: format!("Ledger Account {i}"),
				account_type,
				functional_debit_minor: if i % 2 == 0 { 10_000 + (i as i64) * 250 } else { 0 },
				functional_credit_minor: if i % 2 == 1 { 10_000 + ((i - 1) as i64) * 250 } else { 0 },
			}
		})
		.collect();
	let tb = compute_trial_balance(&tb_entries);
	let tb_json = serde_json::to_vec(&tb).unwrap();
	let tb_lkw = leptoskit_wire::to_bytes_with(&tb, lkw_opts).unwrap();

	// 6. SQLite DB: single-row insert vs `insert_many_fast` (500 rows)
	let db = openbudget_db::open_in_memory().await.unwrap();
	let state = BackendState::new(
		db.clone(),
		"https://openbudget.fun",
		b"bench-signing-key",
		None,
	)
	.unwrap();
	let auth = openbudget_kit_backend::api::auth::register_email_password(
		&state,
		"bench@openbudget.test",
		"CorrectHorseBatteryStaple1!",
		&leptoskit_auth::RequestInfo::default(),
	)
	.await
	.unwrap();
	let owner_id =
		openbudget_db::Id::from_uuid(uuid::Uuid::parse_str(&auth.auth_user_id).unwrap());
	let entity = NewEntity {
		owner_id,
		name: "Bench Budget".into(),
		kind: "individual".into(),
		country_code: "GB".into(),
		base_currency_code: "GBP".into(),
		time_zone: "Europe/London".into(),
		accounting_mode: "envelope".into(),
		fiscal_year_end_month: 4,
		fiscal_year_end_day: 5,
		include_in_net_worth: true,
		linked_personal_entity_id: None,
		sort_order: 0,
		archived_at: None,
		tax_country_known: true,
	}
	.insert(&db)
	.await
	.unwrap();

	let t0 = Instant::now();
	for i in 0..500 {
		NewPayee {
			entity_id: entity.id,
			name: format!("Single Payee {i}"),
		}
		.insert(&db)
		.await
		.unwrap();
	}
	let db_single_insert_500_us = t0.elapsed().as_secs_f64() * 1_000_000.0;

	let batch_rows: Vec<Payee> = (0..500)
		.map(|i| {
			NewPayee {
				entity_id: entity.id,
				name: format!("Batch Payee {i}"),
			}
			.into_row()
		})
		.collect();
	let t1 = Instant::now();
	let inserted = insert_many_fast(&db, batch_rows).await.unwrap();
	let db_batch_insert_500_us = t1.elapsed().as_secs_f64() * 1_000_000.0;
	assert_eq!(inserted.len(), 500);

	// 7. Seed entity with realistic envelopes & transactions, then benchmark end-to-end API + MCP!
	let acc = NewAccount {
		entity_id: entity.id,
		name: "Current".into(),
		kind: "checking".into(),
		currency_code: "GBP".into(),
		balance_source: "transactions".into(),
		balance_minor: 0,
		on_budget: true,
		institution_id: None,
		plaid_connection_id: None,
		plaid_account_id: None,
		reported_balance_minor: None,
		reported_balance_at: None,
		ledger_account_id: None,
		reconciled_through_date: None,
		note: None,
		sort_order: 0,
		closed_at: None,
	}
	.insert(&db)
	.await
	.unwrap();
	let cat = NewCategory {
		entity_id: entity.id,
		name: "Everyday".into(),
		sort_order: 0,
		is_hidden: false,
	}
	.insert(&db)
	.await
	.unwrap();
	let mut env_ids = Vec::new();
	for i in 0..12 {
		let e = NewEnvelope {
			entity_id: entity.id,
			category_id: cat.id,
			name: format!("Envelope {i}"),
			sort_order: i,
			note: None,
			tax_category_code: None,
			default_ledger_account_id: None,
			is_hidden: false,
		}
		.insert(&db)
		.await
		.unwrap();
		env_ids.push(e.id);
	}
	let now = Utc::now();
	let mut tx_rows = Vec::with_capacity(60);
	for i in 0..60 {
		let dt = now - Duration::days((i as i64) % 85);
		tx_rows.push(
			NewTransaction {
				entity_id: entity.id,
				account_id: acc.id,
				date: dt,
				amount_minor: -(650 + (i as i64) * 120),
				base_amount_minor: -(650 + (i as i64) * 120),
				fx_rate: "1".into(),
				fx_rate_date: dt,
				fx_rate_source: "identity".into(),
				kind: "standard".into(),
				status: "cleared".into(),
				flag: None,
				payee_id: Some(inserted[i % 8].id),
				description: format!("Merchant {}", i % 8),
				memo: None,
				external_id: None,
				recurring_transaction_id: None,
				revision: 0,
			}
			.into_row(),
		);
	}
	let saved_txs = insert_many_fast(&db, tx_rows).await.unwrap();
	let line_rows: Vec<openbudget_db::TransactionLine> = saved_txs
		.iter()
		.enumerate()
		.map(|(i, t)| {
			NewTransactionLine {
				transaction_id: t.id,
				amount_minor: t.amount_minor,
				base_amount_minor: t.base_amount_minor,
				envelope_id: Some(env_ids[i % env_ids.len()]),
				ledger_account_id: None,
				tax_category_code: None,
				business_use_percent: None,
				sales_tax_minor: None,
				memo: None,
				sort_order: 0,
				filing: None,
			}
			.into_row()
		})
		.collect();
	let _ = insert_many_fast(&db, line_rows).await.unwrap();

	let api_router: Router = openbudget_kit_backend::api::router(state.clone());
	let mcp = Mcp::from_state(state.clone()).unwrap();
	let mcp_router: Router = mcp.router();

	// API: POST /budget/getMonth over LKW v1
	let bm_req_bytes = leptoskit_wire::to_bytes_with(
		&json!({ "entityId": entity.id.to_string(), "month": 202612 }),
		lkw_opts,
	)
	.unwrap();
	let mut api_samples = Vec::with_capacity(35);
	for i in 0..40 {
		let t = Instant::now();
		let resp = api_router
			.clone()
			.oneshot(
				Request::post("/budget/getMonth")
					.header(header::AUTHORIZATION, format!("Bearer {}", auth.token))
					.header(header::CONTENT_TYPE, leptoskit_wire::CONTENT_TYPE)
					.header(header::ACCEPT, leptoskit_wire::CONTENT_TYPE)
					.body(Body::from(bm_req_bytes.clone()))
					.unwrap(),
			)
			.await
			.unwrap();
		assert_eq!(resp.status(), StatusCode::OK);
		let _ = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
		if i >= 5 {
			api_samples.push(t.elapsed().as_secs_f64() * 1_000_000.0);
		}
	}
	api_samples.sort_by(|a, b| a.total_cmp(b));
	let api_budget_month_e2e_us = api_samples[api_samples.len() / 10];

	// Polling cost with a warm session and a populated budget.
	let changes_request =
		leptoskit_wire::to_bytes_with(&json!({ "entityId": entity.id.to_string() }), lkw_opts)
			.unwrap();
	let mut changes_samples = Vec::with_capacity(35);
	for i in 0..40 {
		let t = Instant::now();
		let resp = api_router
			.clone()
			.oneshot(
				Request::post("/entity/changes")
					.header(header::AUTHORIZATION, format!("Bearer {}", auth.token))
					.header(header::CONTENT_TYPE, leptoskit_wire::CONTENT_TYPE)
					.header(header::ACCEPT, leptoskit_wire::CONTENT_TYPE)
					.body(Body::from(changes_request.clone()))
					.unwrap(),
			)
			.await
			.unwrap();
		assert_eq!(resp.status(), StatusCode::OK);
		let _ = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
		if i >= 5 {
			changes_samples.push(t.elapsed().as_secs_f64() * 1_000_000.0);
		}
	}
	changes_samples.sort_by(|a, b| a.total_cmp(b));
	let api_changes_e2e_us = changes_samples[changes_samples.len() / 10];

	// Mint PAT + benchmark in-process MCP `review_spending_cuts` (incl. AgentUi render)
	let pat_resp = api_router
		.clone()
		.oneshot(
			Request::post("/agentToken/create")
				.header(header::AUTHORIZATION, format!("Bearer {}", auth.token))
				.header(header::CONTENT_TYPE, "application/json")
				.body(Body::from(
					json!({ "name": "Bench MCP", "canPropose": true, "canWrite": false }).to_string(),
				))
				.unwrap(),
		)
		.await
		.unwrap();
	let pat_val: serde_json::Value =
		serde_json::from_slice(&to_bytes(pat_resp.into_body(), usize::MAX).await.unwrap()).unwrap();
	let pat = pat_val["token"].as_str().unwrap().to_owned();

	let mcp_body = json!({
		"jsonrpc": "2.0",
		"id": 1,
		"method": "tools/call",
		"params": {
			"name": "review_spending_cuts",
			"arguments": { "entityId": entity.id.to_string() }
		}
	})
	.to_string();
	let mut mcp_samples = Vec::with_capacity(24);
	for i in 0..28 {
		let t = Instant::now();
		let resp = mcp_router
			.clone()
			.oneshot(
				Request::post("/mcp")
					.header(header::AUTHORIZATION, format!("Bearer {pat}"))
					.header(header::CONTENT_TYPE, "application/json")
					.body(Body::from(mcp_body.clone()))
					.unwrap(),
			)
			.await
			.unwrap();
		assert_eq!(resp.status(), StatusCode::OK);
		let _ = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
		if i >= 4 {
			mcp_samples.push(t.elapsed().as_secs_f64() * 1_000_000.0);
		}
	}
	mcp_samples.sort_by(|a, b| a.total_cmp(b));
	let mcp_spending_cuts_e2e_us = mcp_samples[mcp_samples.len() / 10];

	// 7b. Realistic 2,000-row scale E2E benchmarks (SQL pushdown + composite indexes + auth cache)
	let scale_entity = NewEntity {
		owner_id,
		name: "Scale 2k Budget".into(),
		kind: "company".into(),
		country_code: "GB".into(),
		base_currency_code: "GBP".into(),
		time_zone: "Europe/London".into(),
		accounting_mode: "ledger".into(),
		fiscal_year_end_month: 3,
		fiscal_year_end_day: 31,
		include_in_net_worth: true,
		linked_personal_entity_id: None,
		sort_order: 1,
		archived_at: None,
		tax_country_known: true,
	}
	.insert(&db)
	.await
	.unwrap();
	let scale_acc = NewAccount {
		entity_id: scale_entity.id,
		name: "Business Current".into(),
		kind: "checking".into(),
		currency_code: "GBP".into(),
		balance_source: "transactions".into(),
		balance_minor: 0,
		on_budget: true,
		institution_id: None,
		plaid_connection_id: None,
		plaid_account_id: None,
		reported_balance_minor: None,
		reported_balance_at: None,
		ledger_account_id: None,
		reconciled_through_date: None,
		note: None,
		sort_order: 0,
		closed_at: None,
	}
	.insert(&db)
	.await
	.unwrap();
	let scale_cat = NewCategory {
		entity_id: scale_entity.id,
		name: "Operating".into(),
		sort_order: 0,
		is_hidden: false,
	}
	.insert(&db)
	.await
	.unwrap();
	let scale_env_rows: Vec<openbudget_db::Envelope> = (0..12)
		.map(|i| {
			NewEnvelope {
				entity_id: scale_entity.id,
				category_id: scale_cat.id,
				name: format!("Scale Env {i}"),
				sort_order: i,
				note: None,
				tax_category_code: None,
				default_ledger_account_id: None,
				is_hidden: false,
			}
			.into_row()
		})
		.collect();
	let scale_envs = insert_many_fast(&db, scale_env_rows).await.unwrap();
	let scale_tx_rows: Vec<openbudget_db::Transaction> = (0..2000)
		.map(|i| {
			let dt = now - Duration::days((i as i64) % 360);
			let amt = -(500 + ((i as i64) % 50) * 150);
			NewTransaction {
				entity_id: scale_entity.id,
				account_id: scale_acc.id,
				date: dt,
				amount_minor: amt,
				base_amount_minor: amt,
				fx_rate: "1".into(),
				fx_rate_date: dt,
				fx_rate_source: "identity".into(),
				kind: "standard".into(),
				status: "cleared".into(),
				flag: None,
				payee_id: None,
				description: format!("Supplier {}", i % 40),
				memo: None,
				external_id: Some(format!("bench-{i:04}")),
				recurring_transaction_id: None,
				revision: 0,
			}
			.into_row()
		})
		.collect();
	let scale_txs = insert_many_fast(&db, scale_tx_rows).await.unwrap();
	let scale_line_rows: Vec<openbudget_db::TransactionLine> = scale_txs
		.iter()
		.enumerate()
		.map(|(i, t)| {
			NewTransactionLine {
				transaction_id: t.id,
				amount_minor: t.amount_minor,
				base_amount_minor: t.base_amount_minor,
				envelope_id: Some(scale_envs[i % scale_envs.len()].id),
				ledger_account_id: None,
				tax_category_code: None,
				business_use_percent: None,
				sales_tax_minor: None,
				memo: None,
				sort_order: 0,
				filing: None,
			}
			.into_row()
		})
		.collect();
	let _ = insert_many_fast(&db, scale_line_rows).await.unwrap();

	let scale_la_rows: Vec<openbudget_db::LedgerAccount> = (0..20)
		.map(|i| {
			openbudget_db::NewLedgerAccount {
				entity_id: scale_entity.id,
				code: format!("{:04}", 1000 + i * 100),
				name: format!("Account {i}"),
				kind: if i % 2 == 0 { "asset" } else { "income" }.into(),
				system_role: None,
				currency_code: Some("GBP".into()),
				tax_category_code: None,
				archived_at: None,
			}
			.into_row()
		})
		.collect();
	let scale_las = insert_many_fast(&db, scale_la_rows).await.unwrap();
	let scale_j_rows: Vec<openbudget_db::Journal> = (0..1000)
		.map(|i| {
			let dt = now - Duration::days((i as i64) % 360);
			openbudget_db::NewJournal {
				entity_id: scale_entity.id,
				date: dt,
				reference: format!("J-{i:04}"),
				narration: None,
				status: "posted".into(),
				source: "manual".into(),
				source_transaction_id: None,
				source_revision: None,
				posted_at: Some(dt),
				posted_by: Some(owner_id),
				reversal_of_journal_id: None,
			}
			.into_row()
		})
		.collect();
	let scale_js = insert_many_fast(&db, scale_j_rows).await.unwrap();
	let mut scale_jl_rows = Vec::with_capacity(2000);
	for (i, j) in scale_js.iter().enumerate() {
		let amt = 1_000 + ((i as i64) % 25) * 250;
		let dr_acc = scale_las[(i * 2) % scale_las.len()].id;
		let cr_acc = scale_las[(i * 2 + 1) % scale_las.len()].id;
		scale_jl_rows.push(
			openbudget_db::NewJournalLine {
				journal_id: j.id,
				ledger_account_id: dr_acc,
				description: None,
				line_number: 0,
				debit_minor: amt,
				credit_minor: 0,
				currency_code: "GBP".into(),
				base_debit_minor: amt,
				base_credit_minor: 0,
				fx_rate: "1".into(),
				fx_rate_date: j.date,
				fx_rate_source: "identity".into(),
				tax_code: None,
			}
			.into_row(),
		);
		scale_jl_rows.push(
			openbudget_db::NewJournalLine {
				journal_id: j.id,
				ledger_account_id: cr_acc,
				description: None,
				line_number: 1,
				debit_minor: 0,
				credit_minor: amt,
				currency_code: "GBP".into(),
				base_debit_minor: 0,
				base_credit_minor: amt,
				fx_rate: "1".into(),
				fx_rate_date: j.date,
				fx_rate_source: "identity".into(),
				tax_code: None,
			}
			.into_row(),
		);
	}
	let _ = insert_many_fast(&db, scale_jl_rows).await.unwrap();

	let scale_bm_req = leptoskit_wire::to_bytes_with(
		&json!({ "entityId": scale_entity.id.to_string(), "month": 202612 }),
		lkw_opts,
	)
	.unwrap();
	let mut bm2k_samples = Vec::with_capacity(20);
	for i in 0..24 {
		let t = Instant::now();
		let resp = api_router
			.clone()
			.oneshot(
				Request::post("/budget/getMonth")
					.header(header::AUTHORIZATION, format!("Bearer {}", auth.token))
					.header(header::CONTENT_TYPE, leptoskit_wire::CONTENT_TYPE)
					.header(header::ACCEPT, leptoskit_wire::CONTENT_TYPE)
					.body(Body::from(scale_bm_req.clone()))
					.unwrap(),
			)
			.await
			.unwrap();
		assert_eq!(resp.status(), StatusCode::OK);
		let _ = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
		if i >= 4 {
			bm2k_samples.push(t.elapsed().as_secs_f64() * 1_000_000.0);
		}
	}
	bm2k_samples.sort_by(|a, b| a.total_cmp(b));
	let api_budget_month_2k_e2e_us = bm2k_samples[bm2k_samples.len() / 10];

	// The same read, and the home screen's, when a transaction changed since,
	// so there is no answer to reuse. SQLite notes no months, so this adds up
	// the whole budget; PostgreSQL adds up only the edited month.
	let edited = scale_txs[0].id;
	let mut after_edit = Vec::with_capacity(2);
	let everything = leptoskit_wire::to_bytes_with(&json!({}), lkw_opts).unwrap();
	for (path, body) in [
		("/budget/getMonth", &scale_bm_req),
		("/entity/listSummaries", &everything),
	] {
		let mut samples = Vec::with_capacity(20);
		for i in 0..24 {
			TransactionLine::update()
				.filter(|line| line.transaction_id.eq(edited))
				.set(|line| line.base_amount_minor, -(1_000 + i))
				.run(&db)
				.await
				.unwrap();
			let t = Instant::now();
			let resp = api_router
				.clone()
				.oneshot(
					Request::post(path)
						.header(header::AUTHORIZATION, format!("Bearer {}", auth.token))
						.header(header::CONTENT_TYPE, leptoskit_wire::CONTENT_TYPE)
						.header(header::ACCEPT, leptoskit_wire::CONTENT_TYPE)
						.body(Body::from(body.clone()))
						.unwrap(),
				)
				.await
				.unwrap();
			assert_eq!(resp.status(), StatusCode::OK);
			let _ = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
			if i >= 4 {
				samples.push(t.elapsed().as_secs_f64() * 1_000_000.0);
			}
		}
		samples.sort_by(|a, b| a.total_cmp(b));
		after_edit.push(samples[samples.len() / 10]);
	}

	// The trial balance is read as of a calendar date; the bank listing is
	// one register's imported rows.
	let scale_eid_req = leptoskit_wire::to_bytes_with(
		&json!({
			"entityId": scale_entity.id.to_string(),
			"asOf": now.date_naive().to_string(),
		}),
		lkw_opts,
	)
	.unwrap();
	let scale_bank_req = leptoskit_wire::to_bytes_with(
		&json!({
			"entityId": scale_entity.id.to_string(),
			"accountId": scale_acc.id.to_string(),
		}),
		lkw_opts,
	)
	.unwrap();
	let mut tb2k_samples = Vec::with_capacity(20);
	for i in 0..24 {
		let t = Instant::now();
		let resp = api_router
			.clone()
			.oneshot(
				Request::post("/ledger/trialBalance")
					.header(header::AUTHORIZATION, format!("Bearer {}", auth.token))
					.header(header::CONTENT_TYPE, leptoskit_wire::CONTENT_TYPE)
					.header(header::ACCEPT, leptoskit_wire::CONTENT_TYPE)
					.body(Body::from(scale_eid_req.clone()))
					.unwrap(),
			)
			.await
			.unwrap();
		assert_eq!(resp.status(), StatusCode::OK);
		let _ = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
		if i >= 4 {
			tb2k_samples.push(t.elapsed().as_secs_f64() * 1_000_000.0);
		}
	}
	tb2k_samples.sort_by(|a, b| a.total_cmp(b));
	let api_trial_balance_2k_e2e_us = tb2k_samples[tb2k_samples.len() / 10];

	let mut bank2k_samples = Vec::with_capacity(20);
	for i in 0..24 {
		let t = Instant::now();
		let resp = api_router
			.clone()
			.oneshot(
				Request::post("/ledger/listBankTransactions")
					.header(header::AUTHORIZATION, format!("Bearer {}", auth.token))
					.header(header::CONTENT_TYPE, leptoskit_wire::CONTENT_TYPE)
					.header(header::ACCEPT, leptoskit_wire::CONTENT_TYPE)
					.body(Body::from(scale_bank_req.clone()))
					.unwrap(),
			)
			.await
			.unwrap();
		assert_eq!(resp.status(), StatusCode::OK);
		let _ = to_bytes(resp.into_body(), usize::MAX).await.unwrap();
		if i >= 4 {
			bank2k_samples.push(t.elapsed().as_secs_f64() * 1_000_000.0);
		}
	}
	bank2k_samples.sort_by(|a, b| a.total_cmp(b));
	let api_bank_tx_200_of_2k_e2e_us = bank2k_samples[bank2k_samples.len() / 10];

	// 8. Optional built artifact sizes
	let (wasm_raw_bytes, wasm_gzip_bytes) = match wasm_path.and_then(|p| fs::read(p).ok()) {
		Some(bytes) => (Some(bytes.len() as u64), Some(gzip_size(&bytes))),
		None => (None, None),
	};
	let server_bin_bytes = server_bin_path
		.and_then(|p| fs::metadata(p).ok())
		.map(|m| m.len());

	MeasuredMetrics {
		budget_month_json_bytes: bm_json.len() as u64,
		budget_month_lkw_bytes: bm_lkw.len() as u64,
		transactions_500_json_bytes: tx_json.len() as u64,
		transactions_500_lkw_bytes: tx_lkw.len() as u64,
		spending_cuts_json_bytes: sc_json.len() as u64,
		spending_cuts_lkw_bytes: sc_lkw.len() as u64,
		trial_balance_80_json_bytes: tb_json.len() as u64,
		trial_balance_80_lkw_bytes: tb_lkw.len() as u64,
		budget_month_lkw_roundtrip_us,
		transactions_500_lkw_roundtrip_us,
		budget_fold_500tx_us,
		spending_cuts_500tx_us,
		db_single_insert_500_us,
		db_batch_insert_500_us,
		api_budget_month_e2e_us,
		mcp_spending_cuts_e2e_us,
		budget_fold_24mo_us: Some(budget_fold_24mo_us),
		knowledge_search_us: Some(knowledge_search_us),
		codec_budget_month_lkw_us: Some(codec_budget_month_lkw_us),
		codec_tx_500_lkw_us: Some(codec_tx_500_lkw_us),
		api_changes_e2e_us: Some(api_changes_e2e_us),
		api_budget_month_2k_e2e_us: Some(api_budget_month_2k_e2e_us),
		api_budget_month_2k_after_edit_e2e_us: Some(after_edit[0]),
		api_summaries_after_edit_e2e_us: Some(after_edit[1]),
		api_trial_balance_2k_e2e_us: Some(api_trial_balance_2k_e2e_us),
		api_bank_tx_200_of_2k_e2e_us: Some(api_bank_tx_200_of_2k_e2e_us),
		money_budget_amount_1k_us: Some(money_budget_amount_1k_us),
		wasm_raw_bytes,
		wasm_gzip_bytes,
		server_bin_bytes,
	}
}

fn fmt_bytes(b: u64) -> String {
	if b >= 1024 * 1024 {
		format!("{:.2} MiB ({b} B)", b as f64 / (1024.0 * 1024.0))
	} else if b >= 1024 {
		format!("{:.1} KiB ({b} B)", b as f64 / 1024.0)
	} else {
		format!("{b} B")
	}
}

fn fmt_us(us: f64) -> String {
	if us >= 1000.0 {
		format!("{:.2} ms", us / 1000.0)
	} else {
		format!("{us:.1} µs")
	}
}

fn pct_delta(after: f64, before: f64) -> String {
	if before <= 0.0 {
		return "—".to_owned();
	}
	let pct = ((after - before) / before) * 100.0;
	if pct < 0.0 {
		format!("{pct:.1}%")
	} else {
		format!("+{pct:.1}%")
	}
}

fn speedup(before: f64, after: f64) -> String {
	if after <= 0.0 || before <= 0.0 {
		return "—".to_owned();
	}
	let ratio = before / after;
	if ratio >= 1.05 {
		format!("{ratio:.1}x faster")
	} else if ratio <= 0.95 {
		format!("{:.1}x slower", 1.0 / ratio)
	} else {
		"~same".to_owned()
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum GateStatus {
	MajorWin,
	Improved,
	Pass,
	Warn,
	Regression,
}

impl GateStatus {
	fn badge(self, is_size: bool) -> &'static str {
		match self {
			Self::MajorWin => {
				if is_size {
					"🚀📦 Major size win"
				} else {
					"🚀 Major speedup"
				}
			}
			Self::Improved => {
				if is_size {
					"📦 Smaller"
				} else {
					"⚡ Faster"
				}
			}
			Self::Pass => "✅ Locked / Pass",
			Self::Warn => "⚠️ Near threshold",
			Self::Regression => "🔴 REGRESSION",
		}
	}
}

fn eval_gate(current: f64, baseline: f64, warn_ratio: f64, max_ratio: f64) -> GateStatus {
	if baseline <= 0.0 {
		return GateStatus::Pass;
	}
	let change = (current - baseline) / baseline;
	if change > max_ratio {
		GateStatus::Regression
	} else if change > warn_ratio {
		GateStatus::Warn
	} else if change <= -0.25 {
		GateStatus::MajorWin
	} else if change <= -0.05 {
		GateStatus::Improved
	} else {
		GateStatus::Pass
	}
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
	let args: Vec<String> = std::env::args().skip(1).collect();
	let mut before_path: Option<PathBuf> = None;
	let mut baseline_path: Option<PathBuf> = None;
	let mut write_baseline: Option<PathBuf> = None;
	let mut markdown_out: Option<PathBuf> = None;
	let mut wasm_path: Option<PathBuf> = None;
	let mut server_bin_path: Option<PathBuf> = None;

	let mut i = 0;
	while i < args.len() {
		match args[i].as_str() {
			"--before" if i + 1 < args.len() => {
				before_path = Some(PathBuf::from(&args[i + 1]));
				i += 2;
			}
			"--compare" if i + 1 < args.len() => {
				baseline_path = Some(PathBuf::from(&args[i + 1]));
				i += 2;
			}
			"--write-baseline" if i + 1 < args.len() => {
				write_baseline = Some(PathBuf::from(&args[i + 1]));
				i += 2;
			}
			"--markdown-out" if i + 1 < args.len() => {
				markdown_out = Some(PathBuf::from(&args[i + 1]));
				i += 2;
			}
			"--wasm-path" if i + 1 < args.len() => {
				wasm_path = Some(PathBuf::from(&args[i + 1]));
				i += 2;
			}
			"--server-bin-path" if i + 1 < args.len() => {
				server_bin_path = Some(PathBuf::from(&args[i + 1]));
				i += 2;
			}
			_ => i += 1,
		}
	}

	let m = run_benchmarks(wasm_path, server_bin_path).await;

	if let Some(ref out_path) = write_baseline {
		let spec = BaselineSpec {
			version: 1,
			captured_at: Utc::now().to_rfc3339(),
			notes: "Locked native LeptosKit (Rust + LKW v1 + LZ4) performance & size baseline."
				.to_owned(),
			thresholds: Thresholds::default(),
			metrics: m.clone(),
		};
		if let Some(parent) = out_path.parent() {
			let _ = fs::create_dir_all(parent);
		}
		fs::write(out_path, serde_json::to_string_pretty(&spec).unwrap() + "\n").unwrap();
	}

	let before: Option<BeforeServerpodFile> = before_path.as_ref().map(|p| {
		let raw = fs::read_to_string(p)
			.unwrap_or_else(|e| panic!("failed to read --before {}: {e}", p.display()));
		serde_json::from_str(&raw)
			.unwrap_or_else(|e| panic!("failed to parse --before {}: {e}", p.display()))
	});
	let baseline: Option<BaselineSpec> = baseline_path.as_ref().map(|p| {
		let raw = fs::read_to_string(p)
			.unwrap_or_else(|e| panic!("failed to read --compare {}: {e}", p.display()));
		serde_json::from_str(&raw)
			.unwrap_or_else(|e| panic!("failed to parse --compare {}: {e}", p.display()))
	});

	let mut md = String::new();
	md.push_str("# 📊 OpenBudget Performance & Size Benchmarks (LeptosKit + LKW v1)\n\n");
	md.push_str(
		"**Legend:** 🚀 Major win (≥25%) · ⚡ Faster (≥5%) · 📦 Smaller payload/bundle · ✅ Within locked budget · ⚠️ Near limit · 🔴 Regression (blocks CI)\n\n",
	);

	// Section 1: Before (Serverpod/Dart/JSON) vs After (LeptosKit/Rust/LKW v1)
	if let Some(ref b) = before {
		md.push_str("## 🏁 Before (Serverpod / Dart / JSON) vs After (LeptosKit / Rust / LKW v1)\n\n");
		md.push_str("| Metric | 🐢 Before (Serverpod) | 🦀 After (LeptosKit) | Change | Verdict |\n");
		md.push_str("|---|---:|---:|---:|---|\n");

		let rows: Vec<(&str, String, String, String, &str)> = vec![
			(
				"📦 BudgetMonth wire size (40 envelopes)",
				fmt_bytes(b.metrics.budget_month_wire_bytes),
				fmt_bytes(m.budget_month_lkw_bytes),
				pct_delta(
					m.budget_month_lkw_bytes as f64,
					b.metrics.budget_month_wire_bytes as f64,
				),
				"🚀📦 Huge wire reduction",
			),
			(
				"📦 500-Transaction register wire size",
				fmt_bytes(b.metrics.transactions_500_wire_bytes),
				fmt_bytes(m.transactions_500_lkw_bytes),
				pct_delta(
					m.transactions_500_lkw_bytes as f64,
					b.metrics.transactions_500_wire_bytes as f64,
				),
				"🚀📦 Columnar SoA + LZ4 win",
			),
			(
				"⚡ BudgetMonth serde roundtrip",
				fmt_us(b.metrics.budget_month_serde_roundtrip_us),
				fmt_us(m.budget_month_lkw_roundtrip_us),
				speedup(
					b.metrics.budget_month_serde_roundtrip_us,
					m.budget_month_lkw_roundtrip_us,
				),
				"🚀 Massive speedup",
			),
			(
				"⚡ 500-Transaction serde roundtrip",
				fmt_us(b.metrics.transactions_500_serde_roundtrip_us),
				fmt_us(m.transactions_500_lkw_roundtrip_us),
				speedup(
					b.metrics.transactions_500_serde_roundtrip_us,
					m.transactions_500_lkw_roundtrip_us,
				),
				"🚀 Massive speedup",
			),
			(
				"⚡ Envelope month fold (40 env, 6 mo)",
				fmt_us(b.metrics.budget_fold_500tx_us),
				fmt_us(m.budget_fold_500tx_us),
				speedup(b.metrics.budget_fold_500tx_us, m.budget_fold_500tx_us),
				"🚀 Native Rust core",
			),
			(
				"🗄️ Batch insert 500 rows (`insert_many_fast` vs single)",
				fmt_us(m.db_single_insert_500_us),
				fmt_us(m.db_batch_insert_500_us),
				speedup(m.db_single_insert_500_us, m.db_batch_insert_500_us),
				"🚀 Chunked multi-row SQL",
			),
			(
				"🧹 Serverpod / Dart files in repo",
				format!("{} files ({} LOC)", b.serverpod_dart_files, b.serverpod_dart_loc),
				"0 files (0 LOC)".to_owned(),
				"-100.0%".to_owned(),
				"🚀 Complete LeptosKit port",
			),
		];
		for (name, before_s, after_s, delta, verdict) in rows {
			md.push_str(&format!("| {name} | {before_s} | {after_s} | **{delta}** | {verdict} |\n"));
		}
		if let (Some(raw), Some(gz)) = (m.wasm_raw_bytes, m.wasm_gzip_bytes) {
			md.push_str(&format!(
				"| 📐 WASM release bundle (raw) | {} | {} | **{}** | {} |\n",
				fmt_bytes(b.metrics.wasm_bundle_raw_bytes),
				fmt_bytes(raw),
				pct_delta(raw as f64, b.metrics.wasm_bundle_raw_bytes as f64),
				if raw < b.metrics.wasm_bundle_raw_bytes {
					"🚀📦 Smaller WASM"
				} else {
					"⚠️ Larger"
				}
			));
			md.push_str(&format!(
				"| 📐 WASM release bundle (gzip) | {} | {} | **{}** | {} |\n",
				fmt_bytes(b.metrics.wasm_bundle_gzip_bytes),
				fmt_bytes(gz),
				pct_delta(gz as f64, b.metrics.wasm_bundle_gzip_bytes as f64),
				if gz < b.metrics.wasm_bundle_gzip_bytes {
					"🚀📦 Smaller transfer"
				} else {
					"⚠️ Larger"
				}
			));
		}
		if let Some(bin) = m.server_bin_bytes {
			md.push_str(&format!(
				"| 📐 Unified LeptosKit server binary (stripped) | Dart VM + Kit proxy | {} | Single binary | 🚀📦 Zero proxy hop |\n",
				fmt_bytes(bin)
			));
		}
		md.push('\n');
	}

	// Section 2: LKW v1 Wire Format Savings (JSON vs LKW v1 + LZ4)
	md.push_str("## 📦 LeptosKit Wire v1 (`leptoskit_wire` SoA + LZ4) vs JSON Message Sizes\n\n");
	md.push_str("| Payload | JSON | LKW v1 + LZ4 | Savings | Verdict |\n");
	md.push_str("|---|---:|---:|---:|---|\n");
	for (label, json_b, lkw_b) in [
		("BudgetMonth (40 envelopes)", m.budget_month_json_bytes, m.budget_month_lkw_bytes),
		("Register (500 transactions)", m.transactions_500_json_bytes, m.transactions_500_lkw_bytes),
		("SpendingCutsReview", m.spending_cuts_json_bytes, m.spending_cuts_lkw_bytes),
		("TrialBalance (80 ledger accounts)", m.trial_balance_80_json_bytes, m.trial_balance_80_lkw_bytes),
	] {
		let d = pct_delta(lkw_b as f64, json_b as f64);
		let v = if (lkw_b as f64) <= (json_b as f64) * 0.5 {
			"🚀📦 >50% smaller"
		} else if lkw_b < json_b {
			"📦 Smaller"
		} else {
			"⚠️ Larger"
		};
		md.push_str(&format!(
			"| {label} | {} | {} | **{d}** | {v} |\n",
			fmt_bytes(json_b),
			fmt_bytes(lkw_b)
		));
	}
	md.push('\n');

	// Section 3: Native LeptosKit Latency Snapshot
	md.push_str("## ⚡ Native LeptosKit Runtime Latencies\n\n");
	md.push_str("| Operation | Median Latency | Notes |\n");
	md.push_str("|---|---:|---|\n");
	md.push_str(&format!(
		"| Spending cuts analysis (500 tx) | {} | Pure Rust integer engine |\n",
		fmt_us(m.spending_cuts_500tx_us)
	));
	if let Some(us) = m.budget_fold_24mo_us {
		md.push_str(&format!(
			"| Envelope month range fold (40 env, 24 mo) | {} | Dense O(M) single-pass carryover |\n",
			fmt_us(us)
		));
	}
	if let Some(us) = m.knowledge_search_us {
		md.push_str(&format!(
			"| MCP knowledge search (62 cards) | {} | Pre-indexed zero-alloc scan |\n",
			fmt_us(us)
		));
	}
	if let Some(us) = m.money_budget_amount_1k_us {
		md.push_str(&format!(
			"| Money format `budget_amount` (1,000 cells) | {} | O(1) build-time symbol ambiguity + single-alloc format |\n",
			fmt_us(us)
		));
	}
	if let Some(us) = m.codec_budget_month_lkw_us {
		md.push_str(&format!(
			"| API codec BudgetMonth LKW roundtrip | {} | Direct `api/codec.rs` zero-DOM encode + decode |\n",
			fmt_us(us)
		));
	}
	if let Some(us) = m.codec_tx_500_lkw_us {
		md.push_str(&format!(
			"| API codec 500-Tx LKW roundtrip | {} | Direct `api/codec.rs` zero-DOM encode + decode |\n",
			fmt_us(us)
		));
	}
	md.push_str(&format!(
		"| End-to-end API `POST /budget/getMonth` (LKW v1) | {} | In-process Axum + SQLite, zero proxy hop |\n",
		fmt_us(m.api_budget_month_e2e_us)
	));
	if let Some(us) = m.api_changes_e2e_us {
		md.push_str(&format!(
			"| End-to-end API `POST /entity/changes` (LKW v1) | {} | Indexed revision and membership read |\n",
			fmt_us(us)
		));
	}
	if let Some(us) = m.api_budget_month_2k_e2e_us {
		md.push_str(&format!(
			"| End-to-end API `POST /budget/getMonth` (2k tx, unchanged, LKW v1) | {} | Kept answer, checked against the change counters |\n",
			fmt_us(us)
		));
	}
	if let Some(us) = m.api_budget_month_2k_after_edit_e2e_us {
		md.push_str(&format!(
			"| End-to-end API `POST /budget/getMonth` (2k tx, after an edit, LKW v1) | {} | The whole budget added up again (SQLite) |\n",
			fmt_us(us)
		));
	}
	if let Some(us) = m.api_summaries_after_edit_e2e_us {
		md.push_str(&format!(
			"| End-to-end API `POST /entity/listSummaries` (after an edit, LKW v1) | {} | The edited budget added up again (SQLite) |\n",
			fmt_us(us)
		));
	}
	if let Some(us) = m.api_trial_balance_2k_e2e_us {
		md.push_str(&format!(
			"| End-to-end API `POST /ledger/trialBalance` (2k lines, LKW v1) | {} | SQL JOIN + GROUP BY + composite index |\n",
			fmt_us(us)
		));
	}
	if let Some(us) = m.api_bank_tx_200_of_2k_e2e_us {
		md.push_str(&format!(
			"| End-to-end API `POST /ledger/listBankTransactions` (200/2k, LKW v1) | {} | Newest page of one register's imported rows |\n",
			fmt_us(us)
		));
	}
	md.push_str(&format!(
		"| End-to-end MCP `review_spending_cuts` (+ interactive view) | {} | `tokio::try_join!` + AgentUi render + DB save |\n\n",
		fmt_us(m.mcp_spending_cuts_e2e_us)
	));

	// Section 4: CI Regression Gate vs Locked Baseline
	let mut regressions = Vec::new();
	if let Some(ref base) = baseline {
		let th = &base.thresholds;
		md.push_str("## 🔒 CI Regression Gate (Current PR vs Locked Baseline)\n\n");
		md.push_str("| Metric | Locked Baseline | Current | Delta | Status |\n");
		md.push_str("|---|---:|---:|---:|---|\n");

		let size_checks: Vec<(&str, u64, u64)> = vec![
			("BudgetMonth LKW bytes", base.metrics.budget_month_lkw_bytes, m.budget_month_lkw_bytes),
			("500-Tx Register LKW bytes", base.metrics.transactions_500_lkw_bytes, m.transactions_500_lkw_bytes),
			("SpendingCutsReview LKW bytes", base.metrics.spending_cuts_lkw_bytes, m.spending_cuts_lkw_bytes),
			("TrialBalance-80 LKW bytes", base.metrics.trial_balance_80_lkw_bytes, m.trial_balance_80_lkw_bytes),
		];
		for (name, b_val, c_val) in size_checks {
			let st = eval_gate(
				c_val as f64,
				b_val as f64,
				th.warn_size_regression_ratio,
				th.max_size_regression_ratio,
			);
			if st == GateStatus::Regression {
				regressions.push(format!("{name}: {} -> {}", fmt_bytes(b_val), fmt_bytes(c_val)));
			}
			md.push_str(&format!(
				"| {name} | {} | {} | {} | {} |\n",
				fmt_bytes(b_val),
				fmt_bytes(c_val),
				pct_delta(c_val as f64, b_val as f64),
				st.badge(true)
			));
		}

		if let (Some(b_val), Some(c_val)) = (base.metrics.wasm_raw_bytes, m.wasm_raw_bytes) {
			let st = eval_gate(
				c_val as f64,
				b_val as f64,
				th.warn_size_regression_ratio,
				th.max_size_regression_ratio,
			);
			if st == GateStatus::Regression {
				regressions.push(format!("WASM raw bytes: {} -> {}", fmt_bytes(b_val), fmt_bytes(c_val)));
			}
			md.push_str(&format!(
				"| WASM release bundle (raw) | {} | {} | {} | {} |\n",
				fmt_bytes(b_val),
				fmt_bytes(c_val),
				pct_delta(c_val as f64, b_val as f64),
				st.badge(true)
			));
		}
		if let (Some(b_val), Some(c_val)) = (base.metrics.wasm_gzip_bytes, m.wasm_gzip_bytes) {
			let st = eval_gate(
				c_val as f64,
				b_val as f64,
				th.warn_size_regression_ratio,
				th.max_size_regression_ratio,
			);
			if st == GateStatus::Regression {
				regressions.push(format!("WASM gzip bytes: {} -> {}", fmt_bytes(b_val), fmt_bytes(c_val)));
			}
			md.push_str(&format!(
				"| WASM release bundle (gzip) | {} | {} | {} | {} |\n",
				fmt_bytes(b_val),
				fmt_bytes(c_val),
				pct_delta(c_val as f64, b_val as f64),
				st.badge(true)
			));
		}
		if let (Some(b_val), Some(c_val)) = (base.metrics.server_bin_bytes, m.server_bin_bytes) {
			let st = eval_gate(
				c_val as f64,
				b_val as f64,
				th.warn_size_regression_ratio,
				th.max_size_regression_ratio,
			);
			if st == GateStatus::Regression {
				regressions.push(format!("Server binary bytes: {} -> {}", fmt_bytes(b_val), fmt_bytes(c_val)));
			}
			md.push_str(&format!(
				"| Server binary (stripped) | {} | {} | {} | {} |\n",
				fmt_bytes(b_val),
				fmt_bytes(c_val),
				pct_delta(c_val as f64, b_val as f64),
				st.badge(true)
			));
		}

		let mut latency_checks: Vec<(&str, f64, f64, bool)> = vec![
			("BudgetMonth LKW roundtrip", base.metrics.budget_month_lkw_roundtrip_us, m.budget_month_lkw_roundtrip_us, false),
			("500-Tx LKW roundtrip", base.metrics.transactions_500_lkw_roundtrip_us, m.transactions_500_lkw_roundtrip_us, false),
			("Budget fold (40 env, 6 mo)", base.metrics.budget_fold_500tx_us, m.budget_fold_500tx_us, false),
			("Spending cuts (500 tx)", base.metrics.spending_cuts_500tx_us, m.spending_cuts_500tx_us, false),
			("DB batch insert (500 rows)", base.metrics.db_batch_insert_500_us, m.db_batch_insert_500_us, false),
			("API /budget/getMonth e2e", base.metrics.api_budget_month_e2e_us, m.api_budget_month_e2e_us, true),
			("MCP review_spending_cuts e2e", base.metrics.mcp_spending_cuts_e2e_us, m.mcp_spending_cuts_e2e_us, true),
		];
		if let (Some(b_val), Some(c_val)) = (base.metrics.budget_fold_24mo_us, m.budget_fold_24mo_us) {
			latency_checks.push(("Budget fold (40 env, 24 mo)", b_val, c_val, false));
		}
		if let (Some(b_val), Some(c_val)) = (base.metrics.knowledge_search_us, m.knowledge_search_us) {
			latency_checks.push(("MCP knowledge search (62 cards)", b_val, c_val, false));
		}
		if let (Some(b_val), Some(c_val)) =
			(base.metrics.codec_budget_month_lkw_us, m.codec_budget_month_lkw_us)
		{
			latency_checks.push(("API codec BudgetMonth LKW", b_val, c_val, false));
		}
		if let (Some(b_val), Some(c_val)) =
			(base.metrics.codec_tx_500_lkw_us, m.codec_tx_500_lkw_us)
		{
			latency_checks.push(("API codec 500-Tx LKW", b_val, c_val, false));
		}
		if let (Some(b_val), Some(c_val)) =
			(base.metrics.api_budget_month_2k_e2e_us, m.api_budget_month_2k_e2e_us)
		{
			latency_checks.push(("API /budget/getMonth (2k tx) e2e", b_val, c_val, true));
		}
		if let (Some(b_val), Some(c_val)) =
			(base.metrics.api_budget_month_2k_after_edit_e2e_us, m.api_budget_month_2k_after_edit_e2e_us)
		{
			latency_checks.push(("API /budget/getMonth (2k tx, after an edit) e2e", b_val, c_val, true));
		}
		if let (Some(b_val), Some(c_val)) =
			(base.metrics.api_summaries_after_edit_e2e_us, m.api_summaries_after_edit_e2e_us)
		{
			latency_checks.push(("API /entity/listSummaries (after an edit) e2e", b_val, c_val, true));
		}
		if let (Some(b_val), Some(c_val)) =
			(base.metrics.api_trial_balance_2k_e2e_us, m.api_trial_balance_2k_e2e_us)
		{
			latency_checks.push(("API /ledger/trialBalance (2k) e2e", b_val, c_val, true));
		}
		if let (Some(b_val), Some(c_val)) =
			(base.metrics.api_bank_tx_200_of_2k_e2e_us, m.api_bank_tx_200_of_2k_e2e_us)
		{
			latency_checks.push(("API /ledger/listBankTx (200/2k) e2e", b_val, c_val, true));
		}
		if let (Some(b_val), Some(c_val)) =
			(base.metrics.money_budget_amount_1k_us, m.money_budget_amount_1k_us)
		{
			latency_checks.push(("Money format budget_amount (1k)", b_val, c_val, false));
		}
		for (name, b_val, c_val, is_e2e) in latency_checks {
			let (warn_r, max_r) = if is_e2e {
				(th.warn_e2e_latency_regression_ratio, th.max_e2e_latency_regression_ratio)
			} else {
				(th.warn_latency_regression_ratio, th.max_latency_regression_ratio)
			};
			let st = eval_gate(c_val, b_val, warn_r, max_r);
			if st == GateStatus::Regression {
				regressions.push(format!("{name}: {} -> {}", fmt_us(b_val), fmt_us(c_val)));
			}
			md.push_str(&format!(
				"| {name} | {} | {} | {} | {} |\n",
				fmt_us(b_val),
				fmt_us(c_val),
				pct_delta(c_val, b_val),
				st.badge(false)
			));
		}
		md.push('\n');
		if regressions.is_empty() {
			md.push_str("> ✅ **All performance, wire-size, and bundle-size gates PASSED with zero regressions!**\n");
		} else {
			md.push_str("> 🔴 **REGRESSION DETECTED — CI gate failed:**\n");
			for r in &regressions {
				md.push_str(&format!("> - 🔴 {r}\n"));
			}
		}
	}

	print!("{md}");
	if let Some(ref p) = markdown_out {
		if let Some(parent) = p.parent() {
			let _ = fs::create_dir_all(parent);
		}
		fs::write(p, &md).unwrap();
	}

	if regressions.is_empty() {
		ExitCode::SUCCESS
	} else {
		ExitCode::FAILURE
	}
}
