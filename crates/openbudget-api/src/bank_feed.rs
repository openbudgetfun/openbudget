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
