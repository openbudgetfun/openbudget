//! Native LeptosKit Spending Cuts ("Saved from spending") API endpoints:
//! - `POST /spendingCut/review`
//! - `POST /spendingCut/setTarget`
//! - `POST /spendingCut/clearTarget`
//!
//! Uses `tokio::try_join!` to load all entity datasets concurrently in a single
//! round of indexed queries, then runs `openbudget_core::spending_cuts::analyze_spending_cuts`
//! in microseconds in-process.

use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::HashSet;

use axum::body::Bytes;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::DateTime;
use chrono::Duration;
use chrono::Utc;
use openbudget_core::notices::NoticeKind;
use openbudget_core::notices::NoticeStatus;
use openbudget_core::notices::TrackedNotice;
use openbudget_core::spending_cuts::ActiveSpendingCutTarget;
use openbudget_core::spending_cuts::EnjoyPreference;
use openbudget_core::spending_cuts::ScheduledRecurringCharge;
use openbudget_core::spending_cuts::SpendingCutsReview;
use openbudget_core::spending_cuts::SpendingExpense;
use openbudget_core::spending_cuts::analyze_spending_cuts;
use openbudget_core::spending_cuts::compute_baseline_monthly_spend;
use openbudget_db::Account;
use openbudget_db::Category;
use openbudget_db::DbError;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::LifePreference;
use openbudget_db::NewSpendingCutTarget;
use openbudget_db::Notice;
use openbudget_db::Payee;
use openbudget_db::Read;
use openbudget_db::RecurringTransaction;
use openbudget_db::SpendingCutTarget;
use openbudget_db::Statement;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_db::Value;
use serde::Deserialize;

use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;

#[cfg(test)]
mod tests;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReviewArgs {
	pub entity_id: String,
	#[serde(default)]
	pub lookback_days: Option<i32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SetTargetArgs {
	pub entity_id: String,
	pub monthly_target_minor: i64,
	#[serde(default)]
	pub baseline_window_days: Option<i32>,
	#[serde(default)]
	pub reset_baseline: bool,
	#[serde(default)]
	pub note: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearTargetArgs {
	pub entity_id: String,
}

/// The transactions since `since` that count as spending, by the rule the
/// reports and the planning baseline use: money leaving an on-budget account,
/// except to another on-budget account of the same budget. Paying off a card
/// or moving money to savings is not spending; paying into an account outside
/// the budget is. Opening balances and adjustments moved no money.
async fn outgoing(
	db: &openbudget_db::Db,
	entity_id: Id<Entity>,
	since: DateTime<Utc>,
) -> Result<Vec<Transaction>, DbError> {
	const BETWEEN_OWN_ACCOUNTS: &str = r#"SELECT tf.from_transaction_id
FROM "transaction" t
JOIN transfer tf ON tf.from_transaction_id=t.id
JOIN "transaction" peer ON peer.id=tf.to_transaction_id AND peer.entity_id=t.entity_id
JOIN account pa ON pa.id=peer.account_id AND pa.entity_id=t.entity_id
WHERE t.entity_id=$1 AND t.date >= $2 AND pa.on_budget"#;
	let moved = async {
		let rows = db
			.fetch(Statement {
				sql: match db.dialect() {
					Dialect::Postgres => BETWEEN_OWN_ACCOUNTS.into(),
					Dialect::Sqlite => BETWEEN_OWN_ACCOUNTS.replace('$', "?").into(),
				},
				args: vec![Value::Uuid(entity_id.uuid()), Value::Timestamp(since)],
			})
			.await?;
		Ok(rows
			.iter()
			.filter_map(|row| match row.first() {
				Some(Value::Uuid(id)) => Some(*id),
				Some(Value::Bytes(raw)) => uuid::Uuid::from_slice(raw).ok(),
				_ => None,
			})
			.map(Id::from_uuid)
			.collect::<HashSet<Id<Transaction>>>())
	};
	let (moved, tracked, mut transactions) = tokio::try_join!(
		moved,
		Account::query()
			.filter(|a| a.entity_id.eq(entity_id) & a.on_budget.eq(false))
			.all(db),
		Transaction::query()
			.filter(|t| t.entity_id.eq(entity_id) & t.date.gte(since) & t.base_amount_minor.lt(0))
			.all(db),
	)?;
	let tracked: HashSet<_> = tracked.iter().map(|a| a.id).collect();
	transactions.retain(|t| {
		!matches!(t.kind.as_str(), "openingBalance" | "balanceAdjustment" | "fxRevaluation")
			&& !tracked.contains(&t.account_id)
			&& !moved.contains(&t.id)
	});
	Ok(transactions)
}

/// Core reusable service computing `SpendingCutsReview` for an entity using
/// concurrent indexed queries (`tokio::try_join!`). Shared by both the HTTP/LKW
/// API and the in-process MCP server (`review_spending_cuts`).
pub async fn compute_review_for_entity(
	state: &BackendState,
	entity: &Entity,
	lookback_days: Option<i32>,
) -> Result<SpendingCutsReview, ApiError> {
	let db = &state.db;
	let eid = entity.id;
	let lookback = lookback_days.unwrap_or(90).clamp(30, 365);
	let now = Utc::now();
	let as_of = now.date_naive();
	// Fetch slightly wider window (lookback + 35 days) so prior-vs-recent comparison is exact.
	let fetch_since = now - Duration::days(i64::from(lookback) + 35);

	let (
		target_row,
		accounts,
		categories,
		envelopes,
		payees,
		transactions,
		recurring,
		preferences,
		notices,
	) = tokio::try_join!(
		SpendingCutTarget::query()
			.filter(|t| t.entity_id.eq(eid))
			.first(db),
		Account::query().filter(|a| a.entity_id.eq(eid)).all(db),
		Category::query().filter(|c| c.entity_id.eq(eid)).all(db),
		Envelope::query().filter(|e| e.entity_id.eq(eid)).all(db),
		Payee::query().filter(|p| p.entity_id.eq(eid)).all(db),
		outgoing(db, eid, fetch_since),
		RecurringTransaction::query()
			.filter(|r| r.entity_id.eq(eid) & r.is_active.eq(true))
			.all(db),
		LifePreference::query()
			.filter(|p| p.entity_id.eq(eid))
			.all(db),
		Notice::query().filter(|n| n.entity_id.eq(eid)).all(db),
	)?;

	// Batch-load all transaction lines for fetched transactions in one query.
	let tx_ids: Vec<Id<Transaction>> = transactions.iter().map(|t| t.id).collect();
	let mut lines_by_tx: HashMap<Id<Transaction>, Vec<TransactionLine>> = HashMap::new();
	if !tx_ids.is_empty() {
		// Chunk IN-list safely for SQLite/Postgres
		for chunk in tx_ids.chunks(500) {
			let chunk_vec = chunk.to_vec();
			let rows = TransactionLine::query()
				.filter(|l| l.transaction_id.in_list(chunk_vec))
				.all(db)
				.await?;
			for line in rows {
				lines_by_tx.entry(line.transaction_id).or_default().push(line);
			}
		}
	}

	let account_map: HashMap<Id<Account>, &Account> = accounts.iter().map(|a| (a.id, a)).collect();
	let category_map: HashMap<Id<Category>, &str> =
		categories.iter().map(|c| (c.id, c.name.as_str())).collect();
	let envelope_map: HashMap<Id<Envelope>, (&str, Option<&str>)> = envelopes
		.iter()
		.map(|e| (e.id, (e.name.as_str(), category_map.get(&e.category_id).copied())))
		.collect();
	let payee_map: HashMap<Id<Payee>, &str> =
		payees.iter().map(|p| (p.id, p.name.as_str())).collect();

	// Map user "Do you enjoy this?" preferences keyed by envelope ID or name.
	let mut pref_by_env: BTreeMap<String, EnjoyPreference> = BTreeMap::new();
	for p in &preferences {
		if let Some(qkey) = &p.question_key
			&& let Some(env_id) = qkey.strip_prefix("enjoy_envelope:")
		{
			let level = if p.importance >= 4 {
				EnjoyPreference::Enjoy
			} else if p.importance <= 2 {
				EnjoyPreference::CutFirst
			} else {
				EnjoyPreference::Neutral
			};
			pref_by_env.insert(env_id.to_owned(), level);
		}
	}

	// Build outgoing spending expense records, one for each line.
	let mut expenses = Vec::with_capacity(transactions.len());
	for tx in &transactions {
		let Some(acc) = account_map.get(&tx.account_id) else {
			continue;
		};
		let merchant = tx
			.payee_id
			.and_then(|pid| payee_map.get(&pid).copied())
			.unwrap_or(&tx.description)
			.to_owned();
		let lines = lines_by_tx.get(&tx.id);
		if let Some(lines) = lines
			&& !lines.is_empty()
		{
			for line in lines {
				if line.base_amount_minor >= 0 {
					continue;
				}
				let (env_name, cat_name) = line
					.envelope_id
					.and_then(|eid| envelope_map.get(&eid).copied())
					.map(|(e, c)| (Some(e.to_owned()), c.map(str::to_owned)))
					.unwrap_or((None, None));
				expenses.push(SpendingExpense {
					id: tx.id.to_string(),
					date: tx.date.date_naive(),
					amount_minor: line.base_amount_minor.abs(),
					currency_code: entity.base_currency_code.clone(),
					merchant_name: merchant.clone(),
					description: tx.description.clone(),
					account_id: acc.id.to_string(),
					account_name: acc.name.clone(),
					envelope_id: line.envelope_id.map(|id| id.to_string()),
					envelope_name: env_name,
					category_name: cat_name,
				});
			}
		} else {
			expenses.push(SpendingExpense {
				id: tx.id.to_string(),
				date: tx.date.date_naive(),
				amount_minor: tx.base_amount_minor.abs(),
				currency_code: entity.base_currency_code.clone(),
				merchant_name: merchant,
				description: tx.description.clone(),
				account_id: acc.id.to_string(),
				account_name: acc.name.clone(),
				envelope_id: None,
				envelope_name: None,
				category_name: None,
			});
		}
	}

	let scheduled: Vec<ScheduledRecurringCharge> = recurring
		.iter()
		.filter(|r| r.amount_minor < 0)
		.map(|r| {
			let merchant = r
				.payee_id
				.and_then(|pid| payee_map.get(&pid).copied())
				.unwrap_or(&r.description)
				.to_owned();
			let acc_name = account_map
				.get(&r.account_id)
				.map(|a| a.name.clone())
				.unwrap_or_else(|| "Account".into());
			let env_name = r
				.envelope_id
				.and_then(|id| envelope_map.get(&id).map(|(n, _)| (*n).to_owned()));
			ScheduledRecurringCharge {
				id: r.id.to_string(),
				merchant_name: merchant,
				description: r.description.clone(),
				amount_minor: r.amount_minor,
				frequency: r.frequency.clone(),
				next_date: r.next_date.date_naive(),
				account_id: r.account_id.to_string(),
				account_name: acc_name,
				envelope_id: r.envelope_id.map(|id| id.to_string()),
				envelope_name: env_name,
			}
		})
		.collect();

	let tracked_notices: Vec<TrackedNotice> = notices
		.iter()
		.map(|n| TrackedNotice {
			kind: NoticeKind::parse(&n.kind),
			status: NoticeStatus::parse(&n.status),
			currency_code: n.currency_code.clone(),
			full_amount_minor: n.full_amount_minor,
			paid_minor: n.paid_minor,
			issued_on: n.issued_on.date_naive(),
			paid_on: n.paid_on.map(|d| d.date_naive()),
		})
		.collect();

	let active_target = target_row.map(|t| ActiveSpendingCutTarget {
		monthly_target_minor: t.monthly_target_minor,
		currency_code: t.currency_code,
		baseline_monthly_spend_minor: t.baseline_monthly_spend_minor,
		baseline_window_days: t.baseline_window_days,
		baseline_set_at: t.baseline_set_at.to_rfc3339(),
		note: t.note,
	});

	Ok(analyze_spending_cuts(
		&entity.id.to_string(),
		&entity.name,
		&entity.base_currency_code,
		as_of,
		lookback,
		active_target,
		&expenses,
		&scheduled,
		&pref_by_env,
		&tracked_notices,
	))
}

/// Upserts the entity's monthly spending-cut target and returns the updated review.
pub async fn set_target_for_entity(
	state: &BackendState,
	entity: &Entity,
	monthly_target_minor: i64,
	baseline_window_days: Option<i32>,
	reset_baseline: bool,
	note: Option<String>,
) -> Result<SpendingCutsReview, ApiError> {
	if monthly_target_minor <= 0 {
		return Err(ApiError::validation(
			"Monthly spending cut target must be greater than zero.",
		));
	}
	let window_days = baseline_window_days.unwrap_or(90).clamp(30, 365);
	let existing = SpendingCutTarget::query()
		.filter(|t| t.entity_id.eq(entity.id))
		.first(&state.db)
		.await?;

	let now = leptoskit_db::now();
	let computed_baseline = if existing.is_none() || reset_baseline {
		let current_review = compute_review_for_entity(state, entity, Some(window_days)).await?;
		let baseline_from_tx = {
			// Compute clean baseline average over `window_days`.
			let fetch_since = Utc::now() - Duration::days(i64::from(window_days));
			let exps: Vec<SpendingExpense> = outgoing(&state.db, entity.id, fetch_since)
				.await?
				.iter()
				.map(|t| SpendingExpense {
					id: t.id.to_string(),
					date: t.date.date_naive(),
					amount_minor: t.base_amount_minor.abs(),
					currency_code: entity.base_currency_code.clone(),
					merchant_name: t.description.clone(),
					description: t.description.clone(),
					account_id: t.account_id.to_string(),
					account_name: String::new(),
					envelope_id: None,
					envelope_name: None,
					category_name: None,
				})
				.collect();
			let computed = compute_baseline_monthly_spend(&exps, Utc::now().date_naive(), window_days);
			if computed > 0 {
				computed
			} else {
				current_review.progress.baseline_monthly_spend_minor
			}
		};
		baseline_from_tx
	} else {
		existing
			.as_ref()
			.map(|t| t.baseline_monthly_spend_minor)
			.unwrap_or(0)
	};

	if let Some(mut row) = existing {
		row.monthly_target_minor = monthly_target_minor;
		row.currency_code = entity.base_currency_code.clone();
		row.baseline_window_days = window_days;
		if reset_baseline {
			row.baseline_monthly_spend_minor = computed_baseline;
			row.baseline_set_at = now;
		}
		row.note = note.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());
		row.save(&state.db).await?;
	} else {
		NewSpendingCutTarget {
			entity_id: entity.id,
			monthly_target_minor,
			currency_code: entity.base_currency_code.clone(),
			baseline_monthly_spend_minor: computed_baseline,
			baseline_window_days: window_days,
			baseline_set_at: now,
			note: note.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty()),
		}
		.insert(&state.db)
		.await?;
	}

	compute_review_for_entity(state, entity, Some(window_days)).await
}

/// Clears the active spending-cut target for an entity.
pub async fn clear_target_for_entity(
	state: &BackendState,
	entity: &Entity,
) -> Result<SpendingCutsReview, ApiError> {
	if let Some(row) = SpendingCutTarget::query()
		.filter(|t| t.entity_id.eq(entity.id))
		.first(&state.db)
		.await?
	{
		row.destroy(&state.db).await?;
	}
	compute_review_for_entity(state, entity, None).await
}

pub async fn handle_review(
	State(state): State<BackendState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let user_id = state.authenticate(&headers).await?;
	let args: ReviewArgs = decode_body(&headers, &body)?;
	let entity_id = parse_id::<Entity>(&args.entity_id, "entityId")?;
	let (entity, _) = state
		.require_entity(user_id, entity_id, RoleLevel::Viewer)
		.await?;
	let review = compute_review_for_entity(&state, &entity, args.lookback_days).await?;
	Ok(encode_response(fmt, &review))
}

pub async fn handle_set_target(
	State(state): State<BackendState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let user_id = state.authenticate(&headers).await?;
	let args: SetTargetArgs = decode_body(&headers, &body)?;
	let entity_id = parse_id::<Entity>(&args.entity_id, "entityId")?;
	let (entity, _) = state
		.require_entity(user_id, entity_id, RoleLevel::Editor)
		.await?;
	let review = set_target_for_entity(
		&state,
		&entity,
		args.monthly_target_minor,
		args.baseline_window_days,
		args.reset_baseline,
		args.note,
	)
	.await?;
	Ok(encode_response(fmt, &review))
}

pub async fn handle_clear_target(
	State(state): State<BackendState>,
	headers: HeaderMap,
	body: Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(&headers);
	let user_id = state.authenticate(&headers).await?;
	let args: ClearTargetArgs = decode_body(&headers, &body)?;
	let entity_id = parse_id::<Entity>(&args.entity_id, "entityId")?;
	let (entity, _) = state
		.require_entity(user_id, entity_id, RoleLevel::Editor)
		.await?;
	let review = clear_target_for_entity(&state, &entity).await?;
	Ok(encode_response(fmt, &review))
}
