//! Fetch a bounded batch before opening the database transaction. A failed
//! page or database write leaves the cursor and register at the same point.
use std::collections::HashMap;

use chrono::DateTime;
use chrono::Datelike;
use chrono::Duration;
use chrono::NaiveDate;
use chrono::Utc;
use leptoskit_db::Tx;
use openbudget_db::Account;
use openbudget_db::AccountValuation;
use openbudget_db::Connection;
use openbudget_db::Dialect;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::Institution;
use openbudget_db::LedgerPeriodLock;
use openbudget_db::NewAccount;
use openbudget_db::NewAccountValuation;
use openbudget_db::NewPayee;
use openbudget_db::NewTransaction;
use openbudget_db::NewTransactionLine;
use openbudget_db::Payee;
use openbudget_db::PlaidConnection;
use openbudget_db::Statement;
use openbudget_db::Transaction;
use openbudget_db::TransactionRule;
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
use super::fx;
use super::invalid;
use super::post;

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
	// PARITY-SEAM: Apply modified rows only through the register writer with
	// journal, lock, reconciliation and audit checks and preservation of user edits.
	// Removed rows also leave local history intact.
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

fn today(entity: &Entity) -> Result<DateTime<Utc>, ApiError> {
	let day = jiff::Timestamp::from_millisecond(leptoskit_db::now().timestamp_millis())
		.and_then(|t| t.in_tz(&entity.time_zone))
		.map_err(|_| invalid("Invalid budget time zone."))?
		.date();
	let date = NaiveDate::from_ymd_opt(day.year().into(), day.month() as u32, day.day() as u32)
		.ok_or_else(|| invalid("Invalid budget date."))?;
	Ok(date.and_hms_opt(0, 0, 0).unwrap().and_utc())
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

pub(super) async fn refresh(
	state: &BackendState,
	provider: &dyn Provider,
	config: &Config,
	entity: &Entity,
	original: &PlaidConnection,
	token: &str,
	linked: bool,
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
	let mut changes = Vec::new();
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
		if page.has_more && (page.next_cursor.is_none() || page.next_cursor == cursor) {
			return Err(invalid("Plaid did not advance the transaction cursor."));
		}
		cursor = page.next_cursor.or(cursor);
		if !page.has_more {
			break;
		}
	}
	// Seed the directory before the transaction opens so the lookup below sees it.
	crate::api::institutions::ensure_catalog_seeded(&state.db).await?;
	let tx = state.db.begin_serializable().await?;
	// One sync of a connection at a time: a second one waits here and, once
	// the first commits, is answered as changed rather than writing the same
	// accounts and movements again.
	if tx.dialect() == Dialect::Postgres {
		tx.execute(Statement {
			sql: "SELECT id FROM plaid_connection WHERE id=$1 FOR UPDATE".into(),
			args: vec![openbudget_db::Value::Uuid(original.id.uuid())],
		})
		.await
		.map_err(changed)?;
	}
	let mut row = PlaidConnection::query()
		.filter(|r| r.id.eq(original.id) & r.entity_id.eq(entity.id))
		.one(&tx)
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
	let bank = institution(&tx, &row).await?;
	let day = today(entity)?;
	let lock = LedgerPeriodLock::query()
		.filter(|l| l.entity_id.eq(entity.id))
		.first(&tx)
		.await?
		.map(|l| l.lock_date);
	let mut batch = Batch {
		skipped: 0,
		tx: &tx,
		entity,
		day,
		lock,
	};
	let mut local = HashMap::new();
	for account in Account::query()
		.filter(|a| a.entity_id.eq(entity.id) & a.plaid_connection_id.eq(Some(row.id)))
		.all(&tx)
		.await?
	{
		if let Some(id) = account.plaid_account_id.clone() {
			local.insert(id, account);
		}
	}
	for raw in remote {
		let Ok(account) = serde_json::from_str::<RemoteAccount>(raw.get()) else {
			continue;
		};
		if account.account_id.is_empty() || account.name.trim().is_empty() {
			continue;
		}
		let id = account.account_id.clone();
		let existing = local.remove(&id);
		let updated = batch
			.account(
				account,
				existing,
				row.id,
				bank,
				linked || original.last_synced_at.is_none(),
			)
			.await?;
		local.insert(id, updated);
	}
	for raw in changes {
		let Ok(movement) = serde_json::from_str::<Movement>(raw.get()) else {
			batch.skipped += 1;
			continue;
		};
		if let Some(account) = local.get_mut(&movement.account_id) {
			batch.movement(account, movement).await?;
		}
	}
	row.transactions_cursor = cursor;
	row.sync_status = "synced".into();
	row.last_synced_at = Some(leptoskit_db::now());
	row.last_sync_error = None;
	row.save(&tx).await.map_err(changed)?;
	let skipped = batch.skipped;
	tx.commit().await.map_err(changed)?;
	// PARITY-SEAM: Publish committed account changes and imported transaction months.
	if skipped > 0 {
		eprintln!("Plaid import skipped {skipped} rows");
	}
	Ok((row, skipped))
}

struct Batch<'a> {
	skipped: u32,
	tx: &'a Tx,
	entity: &'a Entity,
	day: DateTime<Utc>,
	lock: Option<DateTime<Utc>>,
}

impl Batch<'_> {
	async fn account(
		&mut self,
		raw: RemoteAccount,
		existing: Option<Account>,
		connection: Id<PlaidConnection>,
		institution: Option<Id<Institution>>,
		opening: bool,
	) -> Result<Account, ApiError> {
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
		let valuation = matches!(kind, "investment" | "otherAsset");
		let balances = raw.balances.as_ref();
		let code = balances
			.and_then(|b| b.iso_currency_code.as_deref())
			.or(raw.iso_currency_code.as_deref())
			.and_then(currency_for_code)
			.map(|c| c.code)
			.unwrap_or(&self.entity.base_currency_code);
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
		let new = existing.is_none();
		let mut account = match existing {
			Some(a) => a,
			None => {
				NewAccount {
					entity_id: self.entity.id,
					name: raw.name.trim().into(),
					kind: kind.into(),
					currency_code: code.into(),
					balance_source: if valuation {
						"valuations"
					} else {
						"transactions"
					}
					.into(),
					balance_minor: 0,
					on_budget: matches!(kind, "checking" | "savings" | "creditCard"),
					institution_id: institution,
					plaid_connection_id: Some(connection),
					plaid_account_id: Some(raw.account_id),
					reported_balance_minor: None,
					reported_balance_at: None,
					ledger_account_id: None,
					reconciled_through_date: None,
					note: Some("Imported from Plaid".into()),
					sort_order: 0,
					closed_at: None,
				}
				.insert(self.tx)
				.await
				.map_err(changed)?
			}
		};
		if account.currency_code != code {
			return Err(invalid("Plaid account currency changed."));
		}
		let Some(value) = current else {
			return Ok(account);
		};
		if account.balance_source == "valuations" {
			if let Some(mut old) = AccountValuation::query()
				.filter(|v| v.account_id.eq(account.id) & v.valuation_date.eq(self.day))
				.first(self.tx)
				.await?
			{
				old.value_minor = value;
				old.source = "plaid".into();
				old.save(self.tx).await?;
			} else {
				NewAccountValuation {
					account_id: account.id,
					valuation_date: self.day,
					value_minor: value,
					source: "plaid".into(),
					note: None,
				}
				.insert(self.tx)
				.await?;
			}
			account.balance_minor = AccountValuation::query()
				.filter(|v| v.account_id.eq(account.id))
				.order_by(|v| v.valuation_date.desc())
				.one(self.tx)
				.await?
				.value_minor;
		} else if new && opening && value != 0 {
			if self.lock.is_some_and(|d| self.day <= d) {
				self.skipped += 1;
				return Ok(account);
			}
			self.write(
				&mut account,
				self.day,
				value,
				None,
				"Opening balance".into(),
				None,
			)
			.await?;
		} else if !opening {
			account.reported_balance_minor = Some(value);
			account.reported_balance_at = Some(leptoskit_db::now());
		}
		account.save(self.tx).await?;
		Ok(account)
	}

	async fn movement(&mut self, account: &mut Account, m: Movement) -> Result<(), ApiError> {
		let id = m.transaction_id.trim();
		if m.pending == Some(true) || account.balance_source != "transactions" {
			return Ok(());
		}
		if account.closed_at.is_some() {
			return Err(invalid("A closed account rejects imported transactions"));
		}
		if id.is_empty() || id.chars().count() > 255 || id.chars().any(char::is_control) {
			self.skipped += 1;
			return Ok(());
		}
		let date = m.date.and_hms_opt(0, 0, 0).unwrap().and_utc();
		if date.year() < 1900
			|| date > self.day + Duration::days(1)
			|| self.lock.is_some_and(|d| date <= d)
			|| account.reconciled_through_date.is_some_and(|d| date <= d)
		{
			self.skipped += 1;
			return Ok(());
		}
		if m.iso_currency_code
			.as_deref()
			.is_some_and(|c| !c.eq_ignore_ascii_case(&account.currency_code))
		{
			self.skipped += 1;
			return Ok(());
		}
		let Some(amount) = minor(&m.amount, &account.currency_code)
			.filter(|a| *a != 0)
			.map(|a| -a)
		else {
			self.skipped += 1;
			return Ok(());
		};
		let existing = Transaction::query()
			.filter(|t| {
				t.entity_id.eq(self.entity.id)
					& t.account_id.eq(account.id)
					& t.external_id.eq(Some(id.to_owned()))
			})
			.first(self.tx)
			.await?;
		if existing.is_some() {
			return Ok(());
		}
		let merchant = m
			.merchant_name
			.as_deref()
			.map(str::trim)
			.filter(|s| !s.is_empty());
		let description = m
			.name
			.as_deref()
			.map(str::trim)
			.filter(|s| !s.is_empty())
			.or(merchant)
			.unwrap_or("Plaid transaction")
			.into();
		self.write(
			account,
			date,
			amount,
			Some(id.into()),
			description,
			merchant,
		)
		.await?;
		account.save(self.tx).await?;
		Ok(())
	}

	// PARITY-SEAM: share the register writer's FX, rule and lock checks when exposed.
	async fn write(
		&mut self,
		account: &mut Account,
		date: DateTime<Utc>,
		amount: i64,
		external: Option<String>,
		description: String,
		merchant: Option<&str>,
	) -> Result<(), ApiError> {
		let tx = self.tx;
		let entity_id = self.entity.id;
		let (base, rate, rate_date, source) = match fx::quote(
			tx,
			&account.currency_code,
			&self.entity.base_currency_code,
			date,
			amount,
		)
		.await
		{
			Ok(quote) => quote,
			Err(e) if e.code == "FxRateUnavailableException" => {
				self.skipped += 1;
				return Ok(());
			}
			Err(e) => return Err(e),
		};
		let payee = if let Some(name) = merchant {
			Some(
				match Payee::query()
					.filter(|p| p.entity_id.eq(entity_id) & p.name.eq(name.to_owned()))
					.first(tx)
					.await?
				{
					Some(p) => p.id,
					None => {
						NewPayee {
							entity_id,
							name: name.into(),
						}
						.insert(tx)
						.await?
						.id
					}
				},
			)
		} else {
			None
		};
		let balance = account
			.balance_minor
			.checked_add(amount)
			.filter(|n| (-MAX_SAFE_MINOR..=MAX_SAFE_MINOR).contains(n))
			.ok_or_else(|| invalid("Account balance exceeds the ledger range."))?;
		let kind = if external.is_some() {
			"standard"
		} else {
			"openingBalance"
		};
		let t = NewTransaction {
			entity_id,
			account_id: account.id,
			date,
			amount_minor: amount,
			base_amount_minor: base,
			fx_rate: rate,
			fx_rate_date: rate_date,
			fx_rate_source: source,
			kind: kind.into(),
			status: "uncleared".into(),
			flag: None,
			payee_id: payee,
			description,
			memo: None,
			external_id: external,
			recurring_transaction_id: None,
			revision: 0,
		}
		.insert(tx)
		.await
		.map_err(changed)?;
		let envelope_id = if account.on_budget
			&& amount < 0
			&& let Some(p) = payee
		{
			TransactionRule::query()
				.filter(|r| r.entity_id.eq(entity_id) & r.payee_id.eq(p) & r.enabled.eq(true))
				.first(tx)
				.await?
				.map(|r| r.envelope_id)
		} else {
			None
		};
		NewTransactionLine {
			transaction_id: t.id,
			amount_minor: amount,
			base_amount_minor: base,
			envelope_id,
			ledger_account_id: None,
			tax_category_code: None,
			business_use_percent: None,
			sales_tax_minor: None,
			memo: None,
			sort_order: 0,
		}
		.insert(tx)
		.await?;
		account.balance_minor = balance;
		Ok(())
	}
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
