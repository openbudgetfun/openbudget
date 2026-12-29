//! Fetch a bounded batch before opening the database transaction. A failed
//! page or database write leaves the cursor and register at the same point.
//! What the batch becomes is `crate::api::bank_feed`'s to decide.
use std::collections::HashMap;

use chrono::NaiveDate;
use leptoskit_auth::Account as AuthAccount;
use leptoskit_db::Tx;
use openbudget_db::Account;
use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Institution;
use openbudget_db::PlaidConnection;
use openbudget_db::Statement;
use openbudget_money::MAX_SAFE_MINOR;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::currency_for_code;
use openbudget_money::parse_minor_units;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;
use serde_json::value::RawValue;

use super::ApiError;
use super::BackendState;
use super::Config;
use super::Provider;
use super::field;
use super::invalid;
use super::post;
use crate::api::bank_feed;
use crate::api::bank_feed::BankAccount;
use crate::api::bank_feed::Intake;
use crate::api::bank_feed::Link;

#[derive(Deserialize)]
struct Accounts {
	accounts: Option<Vec<Box<RawValue>>>,
	item: Option<Value>,
}
#[derive(Deserialize)]
struct RemoteAccount {
	account_id: String,
	name: String,
	#[serde(rename = "type")]
	kind: Option<String>,
	subtype: Option<String>,
	iso_currency_code: Option<String>,
	balances: Option<Balances>,
}
#[derive(Deserialize)]
struct Balances {
	current: Option<Box<RawValue>>,
	iso_currency_code: Option<String>,
}
#[derive(Deserialize)]
struct Page {
	added: Option<Vec<Box<RawValue>>>,
	#[serde(default)]
	modified: Vec<Box<RawValue>>,
	#[serde(default)]
	removed: Vec<Removed>,
	next_cursor: Option<String>,
	has_more: bool,
}
#[derive(Deserialize)]
struct Movement {
	account_id: String,
	transaction_id: String,
	pending: Option<bool>,
	date: NaiveDate,
	iso_currency_code: Option<String>,
	amount: Box<RawValue>,
	merchant_name: Option<String>,
	name: Option<String>,
	personal_finance_category: Option<Category>,
}
#[derive(Deserialize)]
struct Category {
	primary: Option<String>,
}
#[derive(Deserialize)]
struct Removed {
	transaction_id: String,
}

/// Read the JSON number's original lexeme, including for amounts beyond
/// binary floating point's exact decimal range.
fn minor(raw: &RawValue, currency: &str) -> Option<i64> {
	let text = raw.get().trim_matches('"').trim();
	let magnitude = text.strip_prefix(['-', '+']).unwrap_or(text);
	let decimals = currency_decimals_for_code(currency);
	let magnitude = if let Some((whole, frac)) = magnitude.split_once('.')
		&& !frac.is_empty()
		&& frac.bytes().all(|b| b == b'0')
	{
		whole
	} else {
		magnitude
	};
	let value = parse_minor_units(magnitude, decimals)?;
	(value <= MAX_SAFE_MINOR).then_some(if text.starts_with('-') { -value } else { value })
}

/// Match the item against the seeded institution directory inside the import
/// transaction, by Plaid institution id first and then by name or slug.
async fn institution(tx: &Tx, row: &PlaidConnection) -> Result<Option<Id<Institution>>, ApiError> {
	if let Some(id) = &row.plaid_institution_id
		&& let Some(found) = Institution::query()
			.filter(|i| i.plaid_institution_id.eq(Some(id.clone())))
			.first(tx)
			.await?
	{
		return Ok(Some(found.id));
	}
	let Some(name) = &row.institution_name else {
		return Ok(None);
	};
	let slug = name
		.to_lowercase()
		.split(|c: char| !c.is_ascii_alphanumeric())
		.filter(|s| !s.is_empty())
		.collect::<Vec<_>>()
		.join("-");
	Ok(Institution::query()
		.filter(|i| i.name.eq(name.clone()) | i.slug.eq(slug))
		.first(tx)
		.await?
		.map(|i| i.id))
}

/// Another sync of the same connection, or a stored row, got there first:
/// a unique account or movement key was taken, or PostgreSQL gave up on this
/// transaction for the other one. Nothing was written; the person can retry.
fn changed(error: openbudget_db::DbError) -> ApiError {
	if error.is_conflict() || error.is_contended() {
		invalid("The bank connection changed. Try again.")
	} else {
		error.into()
	}
}

/// Who a sync is for, and where what it finds should go.
#[derive(Clone, Copy)]
pub(super) struct Request {
	pub(super) user: Id<AuthAccount>,
	/// The person's own account to update, named while linking. Without it a
	/// newly linked bank account gets a new account.
	pub(super) account: Option<Id<Account>>,
}

pub(super) async fn refresh(
	state: &BackendState,
	provider: &dyn Provider,
	config: &Config,
	entity: &Entity,
	original: &PlaidConnection,
	token: &str,
	request: Request,
) -> Result<(PlaidConnection, u32), ApiError> {
	if entity.archived_at.is_some() {
		return Err(invalid("An archived entity rejects imports"));
	}
	let accounts: Accounts = post(provider, "/accounts/get", json!({"access_token":token})).await?;
	let remote = accounts
		.accounts
		.ok_or_else(|| invalid("Plaid accounts payload is invalid."))?;
	let institution_id = accounts
		.item
		.as_ref()
		.and_then(|v| field(v, "institution_id"));
	let mut name = None;
	if let Some(id) = institution_id
		&& (original.institution_name.is_none()
			|| original.plaid_institution_id.as_deref() != Some(id))
		&& let Ok(result) = post::<Value>(
			provider,
			"/institutions/get_by_id",
			json!({"institution_id":id,"country_codes":config.countries}),
		)
		.await
	{
		name = field(&result["institution"], "name").map(str::to_owned);
	}
	let mut cursor = original.transactions_cursor.clone();
	let (mut changes, mut removed, mut listed) = (Vec::new(), Vec::new(), false);
	for _ in 0..10 {
		let mut request = json!({"access_token":token,"count":100});
		if let Some(c) = &cursor {
			request["cursor"] = json!(c)
		}
		let page: Page = post(provider, "/transactions/sync", request).await?;
		let added = page
			.added
			.ok_or_else(|| invalid("Plaid transactions payload is invalid."))?;
		changes.extend(added);
		changes.extend(page.modified);
		removed.extend(page.removed.into_iter().map(|r| r.transaction_id));
		if page.has_more && (page.next_cursor.is_none() || page.next_cursor == cursor) {
			return Err(invalid("Plaid did not advance the transaction cursor."));
		}
		cursor = page.next_cursor.or(cursor);
		if !page.has_more {
			listed = true;
			break;
		}
	}
	// Seed the directory before the transaction opens so the lookup below sees it.
	crate::api::institutions::ensure_catalog_seeded(&state.db).await?;
	let mut intake = Intake::begin(state, request.user, entity.id).await?;
	intake.require_active()?;
	// One sync of a connection at a time: a second one waits for the budget
	// and, once the first commits, is answered as changed rather than
	// writing the same accounts and movements again.
	if intake.tx().dialect() == Dialect::Postgres {
		intake
			.tx()
			.execute(Statement {
				sql: "SELECT id FROM plaid_connection WHERE id=$1 FOR UPDATE".into(),
				args: vec![openbudget_db::Value::Uuid(original.id.uuid())],
			})
			.await
			.map_err(changed)?;
	}
	let mut row = PlaidConnection::query()
		.filter(|r| r.id.eq(original.id) & r.entity_id.eq(entity.id))
		.one(intake.tx())
		.await?;
	if row.transactions_cursor != original.transactions_cursor
		|| row.access_token_nonce != original.access_token_nonce
		|| row.updated_at != original.updated_at
	{
		return Err(invalid("The bank connection changed. Try again."));
	}
	if let Some(id) = institution_id {
		if row.plaid_institution_id.as_deref() != Some(id) {
			row.institution_name = None
		}
		row.plaid_institution_id = Some(id.into());
		row.institution_name = name.or(row.institution_name);
	}
	let bank = institution(intake.tx(), &row).await?;
	let link = Link {
		provider: bank_feed::PLAID,
		connection: row.id.uuid(),
		// Plaid's account ids are its item's own.
		lasting: false,
	};
	let mut linked = HashMap::new();
	for account in Account::query()
		.filter(|a| a.entity_id.eq(entity.id) & a.plaid_connection_id.eq(Some(row.id)))
		.all(intake.tx())
		.await?
	{
		if let Some(id) = account.plaid_account_id.clone() {
			linked.insert(id, account);
		}
	}
	let (mut feeds, mut fresh, mut places) = (Vec::new(), Vec::new(), HashMap::new());
	for raw in remote {
		let Ok(account) = serde_json::from_str::<RemoteAccount>(raw.get()) else {
			continue;
		};
		if account.account_id.is_empty()
			|| account.name.trim().is_empty()
			|| places.contains_key(&account.account_id)
		{
			continue;
		}
		let (mut feed, new) = intake
			.bank_account(&link, &bank_account(&account, bank, entity))
			.await?;
		places.insert(
			account.account_id.clone(),
			(feed.id, feed.currency_code.clone()),
		);
		if !new {
			feeds.push(feed);
		} else if let Some(known) = linked.get(&account.account_id) {
			intake.adopt(&mut feed, known).await?;
			feeds.push(feed);
		} else {
			fresh.push(feed);
		}
	}
	let mut movements = HashMap::<_, Vec<_>>::new();
	for raw in changes {
		let Ok(movement) = serde_json::from_str::<Movement>(raw.get()) else {
			intake.skip();
			continue;
		};
		let Some((feed, currency)) = places.get(&movement.account_id) else {
			continue;
		};
		// Its balance leaves pending payments out, so they are too.
		if movement.pending == Some(true) {
			continue;
		}
		match bank_movement(movement, currency) {
			Some(movement) => movements.entry(*feed).or_default().push(movement),
			None => intake.skip(),
		}
	}
	for feed in feeds.iter_mut().chain(&mut fresh) {
		intake
			.record(feed, movements.remove(&feed.id).unwrap_or_default())
			.await?;
		if listed {
			intake.listed(feed).await?;
		}
	}
	let every = feeds
		.iter()
		.chain(&fresh)
		.map(|feed| feed.id)
		.collect::<Vec<_>>();
	intake.withdraw(&every, &removed).await?;
	for feed in &mut feeds {
		intake.settle(feed).await?;
	}
	if let Some(account) = request.account {
		feeds.append(&mut fresh);
		intake.attach_only(&mut feeds, account).await?;
	}
	for feed in &mut fresh {
		intake.open(feed).await?;
	}
	row.transactions_cursor = cursor;
	row.sync_status = "synced".into();
	row.last_synced_at = Some(leptoskit_db::now());
	row.last_sync_error = None;
	row.save(intake.tx()).await.map_err(changed)?;
	let skipped = intake.finish(state).await?;
	if skipped > 0 {
		eprintln!("Plaid import skipped {skipped} rows");
	}
	Ok((row, skipped))
}

fn bank_account(
	raw: &RemoteAccount,
	institution: Option<Id<Institution>>,
	entity: &Entity,
) -> BankAccount {
	let kind = match raw
		.kind
		.as_deref()
		.unwrap_or_default()
		.to_ascii_lowercase()
		.as_str()
	{
		"depository"
			if raw
				.subtype
				.as_deref()
				.is_some_and(|s| s.eq_ignore_ascii_case("savings")) =>
		{
			"savings"
		}
		"depository" => "checking",
		"credit" => "creditCard",
		"investment" => "investment",
		"loan" => "loan",
		"mortgage" => "mortgage",
		_ => "otherAsset",
	};
	let balances = raw.balances.as_ref();
	let code = balances
		.and_then(|b| b.iso_currency_code.as_deref())
		.or(raw.iso_currency_code.as_deref())
		.and_then(currency_for_code)
		.map_or(entity.base_currency_code.as_str(), |c| c.code);
	let current = balances
		.and_then(|b| b.current.as_deref())
		.and_then(|v| minor(v, code))
		.map(|v| {
			if matches!(kind, "creditCard" | "loan" | "mortgage") {
				-v
			} else {
				v
			}
		});
	BankAccount {
		external_id: raw.account_id.clone(),
		name: raw.name.trim().into(),
		kind,
		currency_code: code.into(),
		institution,
		balance: current.map(|n| (n, leptoskit_db::now())),
		aside_minor: None,
	}
}

/// None for one whose amount or currency cannot be this account's.
fn bank_movement(m: Movement, currency: &str) -> Option<bank_feed::Movement> {
	if m.iso_currency_code
		.as_deref()
		.is_some_and(|c| !c.eq_ignore_ascii_case(currency))
	{
		return None;
	}
	let text = |s: Option<String>| s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty());
	let merchant = text(m.merchant_name);
	Some(bank_feed::Movement {
		// Plaid writes money out as positive.
		amount_minor: -minor(&m.amount, currency)?,
		external_id: m.transaction_id,
		date: m.date,
		description: text(m.name)
			.or_else(|| merchant.clone())
			.unwrap_or_default(),
		merchant,
		category: m.personal_finance_category.and_then(|c| text(c.primary)),
		pending: false,
		original: None,
	})
}

#[test]
fn amounts_keep_original_decimal_digits_and_currency_precision() {
	for (raw, code, want) in [
		("90071992547409.91", "GBP", Some(9007199254740991)),
		("-51.34", "USD", Some(-5134)),
		("8.00", "JPY", Some(8)),
		("1.234", "KWD", Some(1234)),
		("1.234", "GBP", None),
		("null", "GBP", None),
	] {
		let value = serde_json::from_str::<Box<RawValue>>(raw).unwrap();
		assert_eq!(minor(&value, code), want, "{raw} {code}");
	}
}
