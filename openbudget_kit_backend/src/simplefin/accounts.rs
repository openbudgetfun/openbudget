//! Turns one accounts answer into typed values.
//!
//! Every connection, account and transaction is read on its own, so one that
//! cannot be read is reported and the others are kept.

use chrono::DateTime;
use chrono::Datelike;
use chrono::Utc;
use openbudget_money::currency_for_code;
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::value::RawValue;

use super::SimplefinError;
use super::amount::minor_units;
use super::text;

/// Everything one request returned.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
	pub connections: Vec<Connection>,
	pub accounts: Vec<Account>,
	/// What the provider said went wrong, beside the data it could return.
	pub problems: Vec<Problem>,
}

/// One sign-in at one bank. Two sign-ins at a bank are two connections.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
	pub id: String,
	pub name: String,
	/// The bank's own name, when the provider gives it separately.
	pub institution: Option<String>,
}

/// What identifies an account. The account id alone is not enough: two
/// connections may both have an account `1`.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct AccountKey {
	pub connection_id: String,
	pub account_id: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
	pub key: AccountKey,
	pub name: String,
	pub contents: Contents,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Contents {
	Money(Statement),
	/// Reward points, or a currency OpenBudget does not know. Points name
	/// their currency with a web address, which is never fetched.
	UnsupportedCurrency,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Statement {
	pub currency_code: &'static str,
	pub balance: Result<Balance, Reason>,
	/// Posted payments only, in the order the provider sent them.
	pub transactions: Vec<Transaction>,
	/// Payments left out because a value could not be used as sent.
	pub rejected: Vec<Rejected>,
}

/// A balance and the moment it was true, which can be days before the sync.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Balance {
	pub minor: i64,
	pub at: DateTime<Utc>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Transaction {
	/// Unique only within its account. Other accounts reuse the same ids.
	pub id: String,
	pub posted_at: DateTime<Utc>,
	/// When the payment was made, if the provider knows.
	pub made_at: Option<DateTime<Utc>>,
	/// Positive for money in.
	pub amount_minor: i64,
	pub description: String,
	/// SimpleFIN Bridge sends this; the protocol does not list it.
	pub payee: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rejected {
	pub transaction_id: Option<String>,
	pub reason: Reason,
}

/// Why a value could not be used exactly as the provider sent it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
	Malformed,
	BadId,
	BadDate,
	NotANumber,
	/// More decimals than the currency has. Rounding would invent a value.
	TooManyDecimals,
	OutOfRange,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
	pub kind: ProblemKind,
	pub connection_id: Option<String>,
	pub account_id: Option<String>,
	/// Cleaned provider text. Show it as plain text, never as markdown.
	pub message: String,
}

/// What a problem is about. A code this client does not know becomes the
/// general kind for its prefix.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProblemKind {
	General,
	/// OpenBudget called the provider wrongly. Meant for developers.
	Request,
	/// The provider did not accept OpenBudget's credentials.
	SignIn,
	Connection,
	/// The person has to sign in to this bank again, at the provider.
	ConnectionSignIn,
	Account,
	AccountFailed,
	/// Some of this account's payments are missing from the answer.
	AccountIncomplete,
}

impl ProblemKind {
	fn from_code(code: &str) -> Self {
		match code {
			"gen.api" => return Self::Request,
			"gen.auth" => return Self::SignIn,
			"con.auth" => return Self::ConnectionSignIn,
			"act.failed" => return Self::AccountFailed,
			"act.missingdata" => return Self::AccountIncomplete,
			_ => {}
		}

		match code.split('.').next() {
			Some("con") => Self::Connection,
			Some("act") => Self::Account,
			_ => Self::General,
		}
	}
}

impl Snapshot {
	/// When the oldest payment of the accounts `counts` picks posted.
	#[must_use]
	pub fn oldest_posted(&self, counts: impl Fn(&AccountKey) -> bool) -> Option<DateTime<Utc>> {
		self.accounts
			.iter()
			.filter(|account| counts(&account.key))
			.filter_map(Account::statement)
			.flat_map(|statement| &statement.transactions)
			.map(|transaction| transaction.posted_at)
			.min()
	}

	/// Whether nothing was reported missing or left out. An empty answer with
	/// a failed bank in it does not mean the bank has no more history.
	#[must_use]
	pub fn is_complete(&self) -> bool {
		self.problems.is_empty()
			&& self
				.accounts
				.iter()
				.filter_map(Account::statement)
				.all(|statement| statement.rejected.is_empty())
	}
}

impl Account {
	fn statement(&self) -> Option<&Statement> {
		match &self.contents {
			Contents::Money(statement) => Some(statement),
			Contents::UnsupportedCurrency => None,
		}
	}
}

#[derive(Deserialize)]
struct RawSet {
	errlist: Option<Vec<Box<RawValue>>>,
	/// Version 1's plain strings. SimpleFIN Bridge still documents this list
	/// as where its rate limit warnings appear.
	errors: Option<Vec<Box<RawValue>>>,
	connections: Option<Vec<Box<RawValue>>>,
	accounts: Option<Vec<Box<RawValue>>>,
}

#[derive(Deserialize)]
struct RawError {
	code: Option<String>,
	msg: Option<String>,
	conn_id: Option<String>,
	account_id: Option<String>,
}

#[derive(Deserialize)]
struct RawConnection {
	conn_id: String,
	name: Option<String>,
	org_name: Option<String>,
}

/// Version 1's description of a bank, in place of a connection.
#[derive(Deserialize)]
struct RawOrganization {
	id: Option<String>,
	domain: Option<String>,
	#[serde(rename = "sfin-url")]
	sfin_url: Option<String>,
	name: Option<String>,
}

#[derive(Deserialize)]
struct RawAccount {
	id: String,
	name: Option<String>,
	conn_id: Option<String>,
	org: Option<RawOrganization>,
	currency: Option<String>,
	balance: Option<Box<RawValue>>,
	#[serde(rename = "balance-date")]
	balance_date: Option<Box<RawValue>>,
	transactions: Option<Vec<Box<RawValue>>>,
}

#[derive(Deserialize)]
struct RawTransaction {
	id: String,
	posted: Option<Box<RawValue>>,
	transacted_at: Option<Box<RawValue>>,
	amount: Option<Box<RawValue>>,
	description: Option<String>,
	payee: Option<String>,
	pending: Option<bool>,
}

/// Reads an accounts answer. `secrets` are the credentials that fetched it,
/// cut from any message that quotes them.
///
/// # Errors
///
/// `Unreadable` when the answer is not an account set at all.
pub(super) fn read(body: &[u8], secrets: [&str; 2]) -> Result<Snapshot, SimplefinError> {
	let raw: RawSet = serde_json::from_slice(body).map_err(|_| SimplefinError::Unreadable)?;
	let has_accounts = raw.accounts.is_some();
	let mut snapshot = Snapshot {
		connections: items(raw.connections)
			.filter_map(|item| connection(&item))
			.collect(),
		accounts: Vec::new(),
		problems: problems(raw.errlist, raw.errors, secrets),
	};

	if !has_accounts && snapshot.problems.is_empty() {
		return Err(SimplefinError::Unreadable);
	}

	for item in items(raw.accounts) {
		let Some((account, bank)) = account(&item) else {
			snapshot.problems.push(Problem {
				kind: ProblemKind::Account,
				connection_id: None,
				account_id: None,
				message: "OpenBudget could not read one of the accounts.".to_owned(),
			});
			continue;
		};

		if let Some(bank) = bank
			&& snapshot.connections.iter().all(|known| known.id != bank.id)
		{
			snapshot.connections.push(bank);
		}

		snapshot.accounts.push(account);
	}

	Ok(snapshot)
}

fn items(list: Option<Vec<Box<RawValue>>>) -> impl Iterator<Item = Box<RawValue>> {
	list.into_iter().flatten()
}

fn parsed<T: DeserializeOwned>(item: &RawValue) -> Option<T> {
	serde_json::from_str(item.get()).ok()
}

fn problems(
	errlist: Option<Vec<Box<RawValue>>>,
	errors: Option<Vec<Box<RawValue>>>,
	secrets: [&str; 2],
) -> Vec<Problem> {
	let mut problems: Vec<_> = items(errlist)
		.map(|item| {
			// An error this client cannot read is still an error.
			let raw = parsed::<RawError>(&item);
			let raw = raw.as_ref();

			Problem {
				kind: ProblemKind::from_code(
					raw.and_then(|e| e.code.as_deref()).unwrap_or_default(),
				),
				connection_id: raw
					.and_then(|e| e.conn_id.clone())
					.filter(|id| usable_id(id)),
				account_id: raw
					.and_then(|e| e.account_id.clone())
					.filter(|id| usable_id(id)),
				message: text::message(
					raw.and_then(|e| e.msg.as_deref()).unwrap_or_default(),
					secrets,
				),
			}
		})
		.collect();

	for item in items(errors) {
		let message = text::message(&parsed::<String>(&item).unwrap_or_default(), secrets);

		// A server moving between versions sends the same error in both lists.
		if problems.iter().any(|known| known.message == message) {
			continue;
		}

		problems.push(Problem {
			kind: ProblemKind::General,
			connection_id: None,
			account_id: None,
			message,
		});
	}

	problems
}

fn connection(item: &RawValue) -> Option<Connection> {
	let raw: RawConnection = parsed(item)?;

	usable_id(&raw.conn_id).then(|| {
		Connection {
			name: text::plain(raw.name.as_deref().unwrap_or_default()),
			institution: shown(raw.org_name.as_deref()),
			id: raw.conn_id,
		}
	})
}

/// Version 1 has no connections: an account id is unique within its
/// organization, so the organization takes the connection's place.
fn organization(raw: RawOrganization) -> Option<Connection> {
	let name = shown(raw.name.as_deref()).or_else(|| shown(raw.domain.as_deref()));
	let id = [raw.id, raw.domain, raw.sfin_url]
		.into_iter()
		.flatten()
		.find(|id| usable_id(id))?;

	Some(Connection {
		id,
		name: name.clone().unwrap_or_default(),
		institution: name,
	})
}

/// Reads one account, and its bank when a version 1 server describes it here.
fn account(item: &RawValue) -> Option<(Account, Option<Connection>)> {
	let raw: RawAccount = parsed(item)?;
	let (connection_id, bank) = match raw.conn_id {
		Some(id) => (id, None),
		None => {
			let bank = organization(raw.org?)?;
			(bank.id.clone(), Some(bank))
		}
	};

	if !usable_id(&raw.id) || !usable_id(&connection_id) {
		return None;
	}

	let contents = match currency_for_code(raw.currency.as_deref().unwrap_or_default()) {
		None => Contents::UnsupportedCurrency,
		Some(currency) => {
			let mut statement = Statement {
				currency_code: currency.code,
				balance: balance(
					raw.balance.as_deref(),
					raw.balance_date.as_deref(),
					currency.decimals,
				),
				transactions: Vec::new(),
				rejected: Vec::new(),
			};

			for item in items(raw.transactions) {
				match transaction(&item, currency.decimals) {
					Ok(Some(transaction)) => statement.transactions.push(transaction),
					Ok(None) => {}
					Err(rejected) => statement.rejected.push(rejected),
				}
			}

			Contents::Money(statement)
		}
	};
	let account = Account {
		key: AccountKey {
			connection_id,
			account_id: raw.id,
		},
		name: text::plain(raw.name.as_deref().unwrap_or_default()),
		contents,
	};

	Some((account, bank))
}

fn balance(
	amount: Option<&RawValue>,
	date: Option<&RawValue>,
	decimals: u8,
) -> Result<Balance, Reason> {
	let minor = minor_units(lexeme(amount), decimals)?;
	let at = moment(date)?;

	Ok(Balance { minor, at })
}

/// Reads one payment. `Ok(None)` is a pending one, which is left out: its id
/// and amount can both change before it posts.
fn transaction(item: &RawValue, decimals: u8) -> Result<Option<Transaction>, Rejected> {
	let raw: RawTransaction = parsed(item).ok_or(Rejected {
		transaction_id: None,
		reason: Reason::Malformed,
	})?;

	if raw.pending == Some(true) || lexeme(raw.posted.as_deref()) == "0" {
		return Ok(None);
	}

	if !usable_id(&raw.id) {
		return Err(Rejected {
			transaction_id: None,
			reason: Reason::BadId,
		});
	}

	let reject = |reason| {
		Rejected {
			transaction_id: Some(raw.id.clone()),
			reason,
		}
	};
	let posted_at = moment(raw.posted.as_deref()).map_err(reject)?;
	let amount_minor = minor_units(lexeme(raw.amount.as_deref()), decimals).map_err(reject)?;

	Ok(Some(Transaction {
		posted_at,
		made_at: moment(raw.transacted_at.as_deref()).ok(),
		amount_minor,
		description: text::plain(raw.description.as_deref().unwrap_or_default()),
		payee: shown(raw.payee.as_deref()),
		id: raw.id,
	}))
}

/// The digits as sent, whether the server quoted them or not. A JSON number
/// read any other way could pass through floating point.
fn lexeme(value: Option<&RawValue>) -> &str {
	value.map_or("", |value| value.get().trim_matches('"'))
}

fn moment(seconds: Option<&RawValue>) -> Result<DateTime<Utc>, Reason> {
	lexeme(seconds)
		.parse::<i64>()
		.ok()
		.filter(|seconds| *seconds != 0)
		.and_then(|seconds| DateTime::from_timestamp(seconds, 0))
		.filter(|date| (1900..=9999).contains(&date.year()))
		.ok_or(Reason::BadDate)
}

fn shown(text: Option<&str>) -> Option<String> {
	text.map(text::plain).filter(|text| !text.is_empty())
}

/// Ids are opaque, so they are kept exactly or refused, never tidied.
fn usable_id(id: &str) -> bool {
	!id.trim().is_empty() && id.chars().count() <= 255 && !id.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
	use serde_json::Value;
	use serde_json::json;

	use super::*;

	fn snapshot(answer: &Value) -> Snapshot {
		read(answer.to_string().as_bytes(), ["user-1", "pass-1"]).unwrap()
	}

	fn at(seconds: i64) -> DateTime<Utc> {
		DateTime::from_timestamp(seconds, 0).unwrap()
	}

	/// One account holding `transactions`, in `currency`.
	fn holding(currency: &str, transactions: &Value) -> Snapshot {
		snapshot(&json!({"errlist": [], "connections": [], "accounts": [{
			"id": "1", "name": "Everyday", "conn_id": "CON-1", "currency": currency,
			"balance": "10", "balance-date": 1_798_535_152, "transactions": transactions,
		}]}))
	}

	fn statement(snapshot: &Snapshot, index: usize) -> &Statement {
		match &snapshot.accounts[index].contents {
			Contents::Money(statement) => statement,
			Contents::UnsupportedCurrency => panic!("account {index} has no money"),
		}
	}

	/// The shape SimpleFIN Bridge's demo returned on 2026-12-29, with other
	/// values: unlisted fields, a null, leading zeros and repeated ids.
	#[test]
	fn an_answer_shaped_like_the_live_bridge_is_read_whole() {
		let payment = json!({
			"id": "1796144752", "posted": 1_796_144_752, "transacted_at": 1_796_140_000,
			"amount": "-05.50", "description": "Fishing bait", "payee": "Bait Shack",
			"memo": "BAIT SHACK 12", "mcc": null,
		});
		let account = |id: &str| {
			json!({
				"id": id, "name": format!("{id} account"), "conn_id": "CON-1", "currency": "USD",
				"balance": "23752.27", "available-balance": "100.00", "balance-date": 1_798_535_152,
				"holdings": [{"symbol": "AAPL", "shares": "550.0"}], "transactions": [payment],
			})
		};
		let read = snapshot(&json!({
			"errlist": [],
			"connections": [{
				"conn_id": "CON-1", "name": "Demo - Ada", "org_id": "demo", "org_name": "Demo Bank",
				"org_url": "https://bank.example", "sfin_url": "https://bridge.example.org/simplefin",
			}],
			"accounts": [account("Savings"), account("Checking")],
		}));

		assert_eq!(
			read.connections,
			[Connection {
				id: "CON-1".into(),
				name: "Demo - Ada".into(),
				institution: Some("Demo Bank".into()),
			}]
		);
		assert_eq!(read.accounts.len(), 2);

		// Both accounts hold a payment with the same id, and both keep it.
		for index in 0..2 {
			assert_eq!(
				statement(&read, index),
				&Statement {
					currency_code: "USD",
					balance: Ok(Balance {
						minor: 2_375_227,
						at: at(1_798_535_152),
					}),
					transactions: vec![Transaction {
						id: "1796144752".into(),
						posted_at: at(1_796_144_752),
						made_at: Some(at(1_796_140_000)),
						amount_minor: -550,
						description: "Fishing bait".into(),
						payee: Some("Bait Shack".into()),
					}],
					rejected: vec![],
				}
			);
		}

		assert_eq!(read.oldest_posted(|_| true), Some(at(1_796_144_752)));
		assert_eq!(read.oldest_posted(|key| key.account_id == "Other"), None);
		assert!(read.is_complete());
	}

	#[test]
	fn the_same_account_id_under_two_connections_is_two_accounts() {
		let account = |connection: &str, balance: &str| {
			json!({"id": "1", "name": "Current", "conn_id": connection, "currency": "GBP",
				"balance": balance, "balance-date": 1_798_535_152})
		};
		let read = snapshot(&json!({
			"errlist": [], "connections": [],
			"accounts": [account("CON-1", "1.00"), account("CON-2", "2.00")],
		}));

		assert_ne!(read.accounts[0].key, read.accounts[1].key);
		assert_eq!(statement(&read, 0).balance.unwrap().minor, 100);
		assert_eq!(statement(&read, 1).balance.unwrap().minor, 200);
	}

	#[test]
	fn one_failed_bank_or_unreadable_account_does_not_lose_the_others() {
		let good = json!({"id": "9", "name": "Good", "conn_id": "CON-2", "currency": "EUR",
			"balance": "3.10", "balance-date": 1_798_535_152});
		let read = snapshot(&json!({
			"errlist": [{"code": "con.auth", "msg": "Sign in to My Bank again", "conn_id": "CON-1"}],
			"connections": [{"conn_id": 7}, {"conn_id": "CON-2", "name": "Other Bank"}],
			"accounts": ["nonsense", {"id": 5}, {"id": "", "conn_id": "CON-1"}, {"id": "8"}, good],
		}));

		assert_eq!(read.connections.len(), 1);
		assert_eq!(read.accounts.len(), 1);
		assert_eq!(read.accounts[0].key.account_id, "9");
		assert_eq!(
			read.problems[0],
			Problem {
				kind: ProblemKind::ConnectionSignIn,
				connection_id: Some("CON-1".into()),
				account_id: None,
				message: "Sign in to My Bank again".into(),
			}
		);
		assert_eq!(read.problems.len(), 5, "one for each account left out");
		assert!(!read.is_complete());
	}

	#[test]
	fn unknown_error_codes_fall_back_to_their_general_kind() {
		for (code, kind) in [
			("gen.", ProblemKind::General),
			("gen.api", ProblemKind::Request),
			("gen.auth", ProblemKind::SignIn),
			("gen.new", ProblemKind::General),
			("con.", ProblemKind::Connection),
			("con.auth", ProblemKind::ConnectionSignIn),
			("con.auth.new", ProblemKind::Connection),
			("con.new", ProblemKind::Connection),
			("act.", ProblemKind::Account),
			("act.failed", ProblemKind::AccountFailed),
			("act.missingdata", ProblemKind::AccountIncomplete),
			("act.new", ProblemKind::Account),
			("other.new", ProblemKind::General),
			("", ProblemKind::General),
		] {
			assert_eq!(ProblemKind::from_code(code), kind, "{code}");
		}
	}

	#[test]
	fn every_error_is_kept_and_cleaned_whichever_list_it_is_in() {
		let read = snapshot(&json!({
			"errlist": [
				{"code": "act.failed", "msg": "Try\nlater\u{202e}", "account_id": "1"},
				{"code": 5},
				"plain text",
			],
			"errors": ["Try later", "Slow down: https://user-1:pass-1@bridge.example.org", {"odd": 1}],
			"accounts": [],
		}));
		let messages: Vec<_> = read.problems.iter().map(|p| p.message.as_str()).collect();

		assert_eq!(
			messages,
			[
				"Try later",
				"The provider reported a problem.",
				"The provider reported a problem.",
				"Slow down: [link removed]",
			]
		);
		assert_eq!(read.problems[0].account_id.as_deref(), Some("1"));
	}

	#[test]
	fn an_answer_with_only_errors_is_read_and_one_with_nothing_is_not() {
		let read_text = |text: &str| read(text.as_bytes(), ["u", "p"]);

		assert_eq!(
			read_text(r#"{"errlist":[{"code":"gen.auth","msg":"No"}]}"#)
				.unwrap()
				.problems
				.len(),
			1
		);

		for text in [
			"",
			"{}",
			"[]",
			"null",
			"<html>",
			r#"{"errlist":[]}"#,
			r#"{"accounts":3}"#,
		] {
			assert_eq!(read_text(text), Err(SimplefinError::Unreadable), "{text}");
		}
	}

	#[test]
	fn points_and_unknown_currencies_are_marked_unsupported() {
		for currency in [
			"https://www.example.com/flight-miles",
			"http://169.254.169.254/latest",
			"XXQ",
			"",
		] {
			let read = holding(currency, &json!([]));
			assert_eq!(
				read.accounts[0].contents,
				Contents::UnsupportedCurrency,
				"{currency}"
			);
			assert_eq!(read.accounts[0].name, "Everyday");
		}
	}

	#[test]
	fn amounts_follow_the_accounts_currency_and_are_never_rounded() {
		let payment = |id: &str, amount: Value| json!({"id": id, "posted": 1_796_144_752, "amount": amount, "description": "x"});
		let payments = json!([
			payment("whole", json!("12")),
			payment("fine", json!("1.234")),
			// A server that sends a bare number is still read digit by digit.
			payment("bare", serde_json::from_str("-8.15").unwrap()),
			payment("words", json!("lots")),
			payment("absent", json!(null)),
		]);

		for (currency, kept, rejected) in [
			(
				"USD",
				vec![("whole", 1_200), ("bare", -815)],
				vec![("fine", Reason::TooManyDecimals)],
			),
			(
				"KWD",
				vec![("whole", 12_000), ("fine", 1_234), ("bare", -8_150)],
				vec![],
			),
			(
				"JPY",
				vec![("whole", 12)],
				vec![
					("fine", Reason::TooManyDecimals),
					("bare", Reason::TooManyDecimals),
				],
			),
		] {
			let read = holding(currency, &payments);
			let statement = statement(&read, 0);
			let amounts: Vec<_> = statement
				.transactions
				.iter()
				.map(|t| (t.id.as_str(), t.amount_minor))
				.collect();
			let reasons: Vec<_> = statement
				.rejected
				.iter()
				.map(|r| (r.transaction_id.as_deref().unwrap(), r.reason))
				.collect();
			let unreadable = [
				("words", Reason::NotANumber),
				("absent", Reason::NotANumber),
			];

			assert_eq!(amounts, kept, "{currency}");
			assert_eq!(
				reasons,
				[rejected, unreadable.to_vec()].concat(),
				"{currency}"
			);
			assert!(!read.is_complete());
		}
	}

	#[test]
	fn pending_payments_are_left_out_and_bad_rows_are_reported() {
		let read = holding(
			"USD",
			&json!([
				{"id": "zero", "posted": 0, "amount": "1", "description": "x"},
				{"id": "flag", "posted": 1_796_144_752, "pending": true, "amount": "1", "description": "x"},
				{"id": "both", "posted": 0, "pending": true, "amount": "odd", "description": "x"},
				{"id": "posted", "posted": 1_796_144_752, "pending": false, "amount": "1"},
				{"id": "undated", "amount": "1", "description": "x"},
				{"id": "far", "posted": 1_798_506_352_000_i64, "amount": "1", "description": "x"},
				{"id": " ", "posted": 1_796_144_752, "amount": "1", "description": "x"},
				{"id": "a\u{7}", "posted": 1_796_144_752, "amount": "1", "description": "x"},
				{"posted": 1_796_144_752, "amount": "1", "description": "x"},
			]),
		);
		let statement = statement(&read, 0);
		let kept: Vec<_> = statement
			.transactions
			.iter()
			.map(|t| t.id.as_str())
			.collect();
		let rejected: Vec<_> = statement
			.rejected
			.iter()
			.map(|r| (r.transaction_id.as_deref(), r.reason))
			.collect();

		assert_eq!(kept, ["posted"]);
		assert_eq!(
			rejected,
			[
				(Some("undated"), Reason::BadDate),
				(Some("far"), Reason::BadDate),
				(None, Reason::BadId),
				(None, Reason::BadId),
				(None, Reason::Malformed),
			]
		);
	}

	#[test]
	fn a_balance_needs_its_date_and_a_bad_one_keeps_the_payments() {
		let payments = json!([{"id": "p", "posted": 1_796_144_752, "amount": "1"}]);

		for (balance, date, want) in [
			(json!("-7.05"), json!(978_366_153), Ok((-705, 978_366_153))),
			(
				json!("-7.055"),
				json!(978_366_153),
				Err(Reason::TooManyDecimals),
			),
			(json!("-7.05"), json!(0), Err(Reason::BadDate)),
			(json!("-7.05"), json!(null), Err(Reason::BadDate)),
			(json!(null), json!(978_366_153), Err(Reason::NotANumber)),
		] {
			let read = snapshot(&json!({"errlist": [], "accounts": [{
				"id": "1", "conn_id": "CON-1", "currency": "GBP",
				"balance": balance, "balance-date": date, "transactions": payments,
			}]}));
			let statement = statement(&read, 0);

			assert_eq!(
				statement.balance,
				want.map(|(minor, date)| {
					Balance {
						minor,
						at: at(date),
					}
				}),
				"{balance} {date}"
			);
			assert_eq!(statement.transactions.len(), 1);
		}
	}

	/// Lunch Flow does not say which version it answers with.
	#[test]
	fn a_version_one_answer_uses_the_organization_as_the_connection() {
		let account = |org: Value| {
			json!({"id": "1", "name": "Current", "org": org, "currency": "GBP",
				"balance": "1.00", "balance-date": 1_798_535_152})
		};
		let read = snapshot(&json!({"errors": [], "accounts": [
			account(json!({"id": "ORG-1", "name": "Bank One", "sfin-url": "https://a.example"})),
			account(json!({"id": "ORG-1", "name": "Bank One", "sfin-url": "https://a.example"})),
			account(json!({"domain": "two.example", "sfin-url": "https://a.example"})),
			account(json!({"name": "No id"})),
		]}));
		let banks: Vec<_> = read
			.connections
			.iter()
			.map(|c| (c.id.as_str(), c.name.as_str()))
			.collect();
		let keys: Vec<_> = read
			.accounts
			.iter()
			.map(|a| a.key.connection_id.as_str())
			.collect();

		assert_eq!(
			banks,
			[("ORG-1", "Bank One"), ("two.example", "two.example")]
		);
		assert_eq!(keys, ["ORG-1", "ORG-1", "two.example"]);
		assert_eq!(read.problems.len(), 1);
	}
}
