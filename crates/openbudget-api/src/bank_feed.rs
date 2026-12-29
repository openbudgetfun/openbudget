//! Bank accounts seen through a connection, and the accounts they update.
//! Not tied to one provider.
use serde::Deserialize;
use serde::Serialize;
use serde_json::json;

use crate::Client;
use crate::Error;
use crate::TransactionView;

/// Where a bank account stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BankFeedState {
	/// The person has not said which account it updates.
	Choose,
	/// Its account waits for an opening balance from the bank.
	Opening,
	Linked,
	/// The person does not want it.
	Ignored,
	/// A state this version does not know.
	#[serde(other)]
	Other,
}

/// One bank account, and the account it updates.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BankFeed {
	pub id: String,
	pub entity_id: String,
	/// Which kind of connection it comes through, such as `plaid`.
	pub provider: String,
	/// The connection, or none once it is disconnected.
	pub connection_id: Option<String>,
	pub account_id: Option<String>,
	pub institution_id: Option<String>,
	pub name: String,
	/// The account kind it would be, as in an account's own `kind`. Empty
	/// when its provider does not say, until the person does.
	pub kind: String,
	pub currency_code: String,
	/// The bank's own figure, negative when owed, and when it was true.
	pub balance_minor: Option<i64>,
	pub balance_at: Option<String>,
	/// How much of the balance the bank keeps apart, such as in Monzo's pots.
	#[serde(default)]
	pub aside_minor: Option<i64>,
	pub state: BankFeedState,
	/// Bank transactions that may be ones the person already entered, which
	/// only they can say.
	pub to_review: i64,
	/// Bank transactions held back for another reason: a closed or
	/// reconciled period, or an exchange rate not known yet.
	pub held: i64,
	/// How its connection is doing, or none once it is disconnected.
	#[serde(default)]
	pub link: Option<BankLinkHealth>,
	/// Whether this person can sign the connection in again.
	#[serde(default)]
	pub mine: bool,
	/// When the bank was last read.
	#[serde(default)]
	pub last_read_at: Option<String>,
	/// The account this same bank account already updates, seen through
	/// someone else's connection. It cannot be added again: its money would
	/// count twice.
	#[serde(default)]
	pub already_updates: Option<String>,
}

/// How the connection behind a bank account is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BankLinkHealth {
	Working,
	/// It has not read the bank for the first time yet.
	Waiting,
	/// Its last read did not finish. It is tried again.
	Failing,
	/// The bank has ended access, until the person connects it again.
	Ended,
	#[serde(other)]
	Other,
}

/// A way to get a bank's transactions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BankWay {
	/// By itself, with the person's own Monzo developer client.
	Monzo,
	/// By itself, through Plaid.
	Plaid,
	/// From a file the bank's app or site makes.
	File,
	#[serde(other)]
	Other,
}

/// A bank, and the ways it can be connected for the person who asked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BankChoice {
	pub id: String,
	pub name: String,
	pub website: Option<String>,
	pub ways: Vec<BankWay>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BankChoices {
	pub banks: Vec<BankChoice>,
	/// Whether Plaid can be asked for a bank that is not listed.
	pub plaid: bool,
}

/// Why an account and its bank disagree.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BankGapKind {
	/// The bank has it, and it waits to be added or matched.
	Waiting,
	/// The person entered it, and the bank does not have it.
	OnlyHere,
	/// Both have it, for different amounts.
	Amount,
	/// The bank has it, and the person deleted it or left it out.
	LeftOut,
	#[serde(other)]
	Other,
}

/// One thing between an account and its bank.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BankGap {
	pub kind: BankGapKind,
	/// The entry's id, or the bank transaction's when there is no entry.
	pub id: String,
	pub date: String,
	pub description: String,
	/// What it adds to the bank's side of the difference.
	pub effect_minor: i64,
}

/// An account beside its bank's own balance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BankCheck {
	/// Whether they agree, in which case the account is now reconciled.
	pub agrees: bool,
	/// The entry the person asked for to make them agree, or zero.
	pub adjustment_minor: i64,
	pub bank_minor: i64,
	pub account_minor: i64,
	/// The bank's figure less the account's.
	pub difference_minor: i64,
	/// How much of both is still pending, and so stays unlocked.
	pub pending_minor: i64,
	/// How much of the bank's figure it keeps apart, such as in pots.
	pub aside_minor: Option<i64>,
	pub balance_at: String,
	pub reconciled_count: i64,
	/// How many entries stay unlocked because a payment that waits for the
	/// person might be one of them.
	#[serde(default)]
	pub left_open_count: i64,
	/// What is likely behind the difference, likeliest first.
	pub gaps: Vec<BankGap>,
	/// How many more there are than `gaps` lists.
	pub more: i64,
	/// How much of the difference none of them accounts for.
	pub unexplained_minor: i64,
}

/// A bank transaction that waits, with the entries it might be.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WaitingEntry {
	pub id: String,
	pub date: String,
	pub amount_minor: i64,
	pub description: String,
	pub merchant: Option<String>,
	/// The bank's own category, as information.
	pub category: Option<String>,
	/// What was charged where it was spent, when that is another currency.
	#[serde(default)]
	pub original_amount_minor: Option<i64>,
	#[serde(default)]
	pub original_currency_code: Option<String>,
	/// `match`, `reconciled`, `locked`, `rate` or `date`.
	pub reason: String,
	#[serde(default)]
	pub candidates: Vec<TransactionView>,
}

/// What the person says a waiting bank transaction is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitingAnswer<'a> {
	/// It is this entry of theirs.
	Entry(&'a str),
	/// It is none of them, so add it.
	Add,
	/// Leave it out.
	Ignore,
}

impl Client {
	pub async fn bank_feeds(&self, token: &str, entity_id: &str) -> Result<Vec<BankFeed>, Error> {
		self.call(
			"bankFeed",
			"list",
			&json!({"entityId":entity_id}),
			Some(token),
		)
		.await
	}
	/// Points a bank account at an account the person already has.
	pub async fn bank_feed_attach(
		&self,
		token: &str,
		feed_id: &str,
		account_id: &str,
	) -> Result<BankFeed, Error> {
		self.call(
			"bankFeed",
			"attach",
			&json!({"feedId":feed_id,"accountId":account_id}),
			Some(token),
		)
		.await
	}
	/// Makes a new account for a bank account.
	pub async fn bank_feed_open(&self, token: &str, feed_id: &str) -> Result<BankFeed, Error> {
		self.call("bankFeed", "open", &json!({"feedId":feed_id}), Some(token))
			.await
	}
	/// Makes a new account of type `kind` for a bank account whose provider
	/// does not say what it is.
	pub async fn bank_feed_open_as(
		&self,
		token: &str,
		feed_id: &str,
		kind: &str,
	) -> Result<BankFeed, Error> {
		self.call(
			"bankFeed",
			"open",
			&json!({"feedId":feed_id,"kind":kind}),
			Some(token),
		)
		.await
	}
	/// Points a bank account at an account the person already has, once they
	/// have confirmed that it may be updated. Its type is then that
	/// account's. Without the confirmation [`Self::bank_feed_attach`] is
	/// refused, with the reason `confirm`, for a provider that does not say
	/// what each bank account is.
	pub async fn bank_feed_attach_confirmed(
		&self,
		token: &str,
		feed_id: &str,
		account_id: &str,
	) -> Result<BankFeed, Error> {
		self.call(
			"bankFeed",
			"attach",
			&json!({"feedId":feed_id,"accountId":account_id,"confirmed":true}),
			Some(token),
		)
		.await
	}
	/// Stops a bank account from updating its account. What it added stays.
	pub async fn bank_feed_unlink(&self, token: &str, feed_id: &str) -> Result<BankFeed, Error> {
		self.call(
			"bankFeed",
			"unlink",
			&json!({"feedId":feed_id}),
			Some(token),
		)
		.await
	}
	/// The banks that match `query`, or the budget's own country's without
	/// one, most popular first.
	pub async fn banks(
		&self,
		token: &str,
		entity_id: &str,
		query: &str,
	) -> Result<BankChoices, Error> {
		self.call(
			"bankFeed",
			"banks",
			&json!({"entityId":entity_id,"query":query.trim()}),
			Some(token),
		)
		.await
	}
	/// Asks the bank for anything new, and waits for it.
	pub async fn bank_feed_update(&self, token: &str, feed_id: &str) -> Result<BankFeed, Error> {
		self.call(
			"bankFeed",
			"update",
			&json!({"feedId":feed_id}),
			Some(token),
		)
		.await
	}
	/// Compares the account with the bank's own balance, and reconciles it
	/// when they agree. `adjust_minor` is a difference the person has seen
	/// and wants made up by an entry.
	pub async fn bank_feed_reconcile(
		&self,
		token: &str,
		feed_id: &str,
		adjust_minor: Option<i64>,
	) -> Result<BankCheck, Error> {
		self.call(
			"bankFeed",
			"reconcile",
			&json!({"feedId":feed_id,"adjustMinor":adjust_minor}),
			Some(token),
		)
		.await
	}
	pub async fn bank_feed_waiting(
		&self,
		token: &str,
		feed_id: &str,
	) -> Result<Vec<WaitingEntry>, Error> {
		self.call(
			"bankFeed",
			"waiting",
			&json!({"feedId":feed_id}),
			Some(token),
		)
		.await
	}
	pub async fn bank_feed_resolve(
		&self,
		token: &str,
		entry_id: &str,
		answer: WaitingAnswer<'_>,
	) -> Result<BankFeed, Error> {
		let args = match answer {
			WaitingAnswer::Entry(id) => {
				json!({"entryId":entry_id,"action":"join","transactionId":id})
			}
			WaitingAnswer::Add => json!({"entryId":entry_id,"action":"add"}),
			WaitingAnswer::Ignore => json!({"entryId":entry_id,"action":"ignore"}),
		};
		self.call("bankFeed", "resolve", &args, Some(token)).await
	}
}
