use chrono::Datelike;
use chrono::NaiveDate;
use openbudget_money::CURRENCIES;
use openbudget_money::MAX_SAFE_MINOR;
use schemars::JsonSchema;
use serde::Deserialize;
use serde::Deserializer;
use serde::Serialize;
use serde::de;

use crate::account::AccountProduct;
use crate::account::ChargeKind;
use crate::account::Terms;

/// The schema sent to the extractor is derived from the same types used to read its output.
pub fn output_schema() -> schemars::Schema {
	schemars::schema_for!(Intake)
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Intake {
	pub kind: Kind,
	pub confidence: Confidence,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub parties: Vec<Party>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub date: Option<Date>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub due_date: Option<Date>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub total: Option<Money>,
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub receipt: Option<Receipt>,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub balances: Vec<Balance>,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub rows: Vec<Row>,
	pub actions: Vec<Action>,
	/// An optional destination name for a single transaction.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub category_hint: Option<String>,
	/// A single question when a missing or ambiguous fact prevents a safe proposal.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub question: Option<String>,
}

#[derive(
	Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
	BankStatement,
	CardStatement,
	Receipt,
	Invoice,
	Bill,
	Payslip,
	PaymentConfirmation,
	WalletOrExchangeExport,
	TaxNotice,
	/// A description of an account, card, loan or finance agreement, a
	/// change to its terms, or a fee or charge on it.
	AccountDetails,
	NotFinancial,
	Unsure,
}

impl Kind {
	pub const fn has_statement_rows(self) -> bool {
		matches!(
			self,
			Self::BankStatement | Self::CardStatement | Self::WalletOrExchangeExport
		)
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
	High,
	Medium,
	Low,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Party {
	pub role: PartyRole,
	pub name: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum PartyRole {
	Issuer,
	AccountHolder,
	Merchant,
	Payer,
	Payee,
	Employer,
	Employee,
	Taxpayer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(transparent)]
pub struct Date(NaiveDate);

impl Date {
	/// A calendar date in the schema's range: year 1 or later.
	pub fn new(date: NaiveDate) -> Option<Self> {
		(date.year() > 0).then_some(Self(date))
	}

	pub const fn naive(self) -> NaiveDate {
		self.0
	}

	pub fn previous_day(self) -> Option<Self> {
		let date = self.0.pred_opt()?;
		(date.year() > 0).then_some(Self(date))
	}
}

impl<'de> Deserialize<'de> for Date {
	fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		let text = String::deserialize(deserializer)?;
		let date = text.parse::<NaiveDate>().map_err(de::Error::custom)?;

		if text.len() != 10 || text.starts_with("0000") || date.to_string() != text {
			return Err(de::Error::custom(
				"expected a calendar date in YYYY-MM-DD form",
			));
		}

		Ok(Self(date))
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, JsonSchema)]
#[serde(transparent)]
pub struct CurrencyCode(#[schemars(with = "String", regex(pattern = "^[A-Z]{3}$"))] &'static str);

impl CurrencyCode {
	pub const fn as_str(self) -> &'static str {
		self.0
	}
}

impl<'de> Deserialize<'de> for CurrencyCode {
	fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
		let text = String::deserialize(deserializer)?;

		CURRENCIES
			.iter()
			.find(|currency| currency.code == text && currency.code != "BTC")
			.map(|currency| Self(currency.code))
			.ok_or_else(|| de::Error::custom("expected a supported ISO 4217 currency"))
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Money {
	/// Signed where meaningful. Transaction rows store a nonnegative magnitude.
	#[schemars(range(min = -9007199254740991_i64, max = 9007199254740991_i64))]
	#[serde(deserialize_with = "ledger_minor")]
	pub minor: i64,
	pub currency: CurrencyCode,
}

fn ledger_minor<'de, D: Deserializer<'de>>(deserializer: D) -> Result<i64, D::Error> {
	let value = i64::deserialize(deserializer)?;

	if !(-MAX_SAFE_MINOR..=MAX_SAFE_MINOR).contains(&value) {
		return Err(de::Error::custom(
			"minor amount is outside the ledger range",
		));
	}

	Ok(value)
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
	pub merchant: String,
	pub tax: Option<Money>,
	pub tip: Option<Money>,
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub line_items: Vec<LineItem>,
	/// The explicitly masked payment method suffix, never a complete number.
	#[schemars(regex(pattern = "^[0-9]{4}$"))]
	pub payment_tail: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct LineItem {
	pub description: String,
	pub amount: Option<Money>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Balance {
	pub basis: BalanceBasis,
	pub opening: Option<Money>,
	pub closing: Option<Money>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BalanceBasis {
	Funds,
	Debt,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Row {
	pub date: Option<Date>,
	pub description: String,
	pub amount: Option<Money>,
	pub direction: Direction,
	pub status: RowStatus,
	pub running_balance: Option<Money>,
	/// The amount shown in a second currency for the same movement.
	pub original_amount: Option<Money>,
	#[serde(default, skip_serializing_if = "std::ops::Not::not")]
	pub own_transfer: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
	Inflow,
	Outflow,
	Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RowStatus {
	Posted,
	Pending,
	Unknown,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Action {
	pub summary: String,
	pub change: Change,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Change {
	AddTransactions {
		source: TransactionSource,
		account_hint: Option<String>,
	},
	CreateRecurringBill {
		payee: String,
		amount: Money,
		cadence: Cadence,
		next_due: Option<Date>,
	},
	AddTaxDeadlineReminder {
		deadline: Date,
	},
	AddAccountOrWallet {
		label: String,
		account_kind: AccountKind,
	},
	/// A new account, card, loan or agreement the budget does not have yet.
	SetUpAccount {
		label: String,
		product: AccountProduct,
		terms: Terms,
	},
	/// New or changed terms for an account the budget has.
	UpdateAccount {
		account_hint: Option<String>,
		product: Option<AccountProduct>,
		terms: Terms,
	},
	/// A fee or charge added to what an account owes.
	AddCharge {
		account_hint: Option<String>,
		charge: ChargeKind,
		amount: Money,
		date: Option<Date>,
	},
	// An empty struct makes Serde enforce deny_unknown_fields on this variant.
	Nothing {},
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TransactionSource {
	PostedRows,
	DocumentTotal,
	RefundTotal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Cadence {
	Weekly,
	Monthly,
	Quarterly,
	Yearly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AccountKind {
	Bank,
	Card,
	Wallet,
}

const MAX_ACTIONS: usize = 16;
const MAX_ROWS: usize = 1000;
const MAX_PARTIES: usize = 32;
const MAX_BALANCES: usize = 32;
const MAX_LINE_ITEMS: usize = 200;
const MAX_LABEL_BYTES: usize = 256;
const MAX_HINT_BYTES: usize = 120;
const MAX_PROSE_BYTES: usize = 512;

fn review_text(text: &str, max_bytes: usize) -> bool {
	!text.trim().is_empty() && text.len() <= max_bytes && !text.chars().any(|c| {
		c.is_control() || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
	})
}

fn valid_money(money: impl IntoIterator<Item = Money>) -> bool {
	money
		.into_iter()
		.all(|value| (-MAX_SAFE_MINOR..=MAX_SAFE_MINOR).contains(&value.minor))
}

impl Intake {
	/// Validate size, review text and transaction invariants after deserialization.
	pub fn validate(&self) -> Result<(), &'static str> {
		if self.actions.len() > MAX_ACTIONS
			|| self.rows.len() > MAX_ROWS
			|| self.parties.len() > MAX_PARTIES
			|| self.balances.len() > MAX_BALANCES
		{
			return Err("too many fields in the intake result");
		}
		if self.actions.is_empty() {
			return Err("every result needs a review action, including nothing");
		}
		if self.actions.len() != 1
			&& self
				.actions
				.iter()
				.any(|action| matches!(action.change, Change::Nothing {}))
		{
			return Err("nothing must be the only action");
		}
		if self
			.parties
			.iter()
			.any(|party| !review_text(&party.name, MAX_LABEL_BYTES))
		{
			return Err("invalid party name");
		}
		if let Some(question) = &self.question
			&& (!review_text(question, MAX_PROSE_BYTES)
				|| !question.trim_end().ends_with('?')
				|| question.matches('?').count() != 1)
		{
			return Err("ask one short clarifying question");
		}
		if !valid_money(self.total) || self.total.is_some_and(|total| total.minor < 0) {
			return Err("document total must be a nonnegative magnitude");
		}
		if let Some(receipt) = &self.receipt {
			receipt.validate()?;
		}
		for balance in &self.balances {
			if !valid_money(balance.opening.into_iter().chain(balance.closing))
				|| matches!((balance.opening, balance.closing),
					(Some(opening), Some(closing)) if opening.currency != closing.currency)
			{
				return Err("opening and closing balances must be valid and use the same currency");
			}
		}
		for row in &self.rows {
			if !review_text(&row.description, MAX_PROSE_BYTES) {
				return Err("invalid transaction description");
			}
			if !valid_money(
				row.amount
					.into_iter()
					.chain(row.original_amount)
					.chain(row.running_balance),
			) || [row.amount, row.original_amount]
				.into_iter()
				.flatten()
				.any(|money| money.minor < 0)
			{
				return Err("row amounts must be valid magnitudes and balances");
			}
		}
		if let Some(category) = &self.category_hint
			&& (!review_text(category, MAX_HINT_BYTES)
				|| !self.actions.iter().any(|action| {
					matches!(
						action.change,
						Change::AddTransactions {
							source: TransactionSource::DocumentTotal
								| TransactionSource::RefundTotal,
							..
						}
					)
				})) {
			return Err("a category hint requires a valid name and a single-transaction proposal");
		}
		for action in &self.actions {
			self.validate_action(action)?;
		}
		Ok(())
	}

	fn validate_action(&self, action: &Action) -> Result<(), &'static str> {
		if !review_text(&action.summary, MAX_PROSE_BYTES) {
			return Err("invalid proposal summary");
		}
		match &action.change {
			Change::AddTransactions {
				source,
				account_hint,
			} => {
				if account_hint
					.as_deref()
					.is_some_and(|hint| !review_text(hint, MAX_HINT_BYTES))
				{
					return Err("invalid account hint");
				}
				match source {
					TransactionSource::PostedRows
						if !self.rows.iter().any(|row| {
							row.status == RowStatus::Posted
								&& row.direction != Direction::Unknown
								&& row.amount.is_some_and(|amount| amount.minor > 0)
						}) =>
					{
						return Err("posted-row proposal needs a posted movement");
					}
					TransactionSource::DocumentTotal | TransactionSource::RefundTotal
						if self.total.is_none_or(|total| total.minor <= 0) =>
					{
						return Err("transaction proposal needs a positive document total");
					}
					_ => {}
				}
			}
			Change::CreateRecurringBill { payee, amount, .. }
				if !review_text(payee, MAX_LABEL_BYTES)
					|| !(1..=MAX_SAFE_MINOR).contains(&amount.minor) =>
			{
				return Err("recurring proposal needs a valid payee and positive amount");
			}
			Change::AddAccountOrWallet { label, .. } if !review_text(label, MAX_LABEL_BYTES) => {
				return Err("invalid account or wallet label");
			}
			Change::SetUpAccount { label, terms, .. } => {
				if !review_text(label, MAX_LABEL_BYTES) {
					return Err("invalid account label");
				}
				terms.validate(|text| review_text(text, MAX_LABEL_BYTES))?;
			}
			Change::UpdateAccount {
				account_hint,
				product,
				terms,
			} => {
				if account_hint
					.as_deref()
					.is_some_and(|hint| !review_text(hint, MAX_HINT_BYTES))
				{
					return Err("invalid account hint");
				}
				if product.is_none() && terms.is_empty() {
					return Err("an account update needs a product or a term");
				}
				terms.validate(|text| review_text(text, MAX_LABEL_BYTES))?;
			}
			Change::AddCharge {
				account_hint,
				amount,
				..
			} => {
				if account_hint
					.as_deref()
					.is_some_and(|hint| !review_text(hint, MAX_HINT_BYTES))
				{
					return Err("invalid account hint");
				}
				if !(1..=MAX_SAFE_MINOR).contains(&amount.minor) {
					return Err("a charge needs a positive amount");
				}
			}
			_ => {}
		}
		Ok(())
	}
}

impl Receipt {
	fn validate(&self) -> Result<(), &'static str> {
		if !review_text(&self.merchant, MAX_LABEL_BYTES) {
			return Err("invalid receipt merchant");
		}
		if self.line_items.len() > MAX_LINE_ITEMS {
			return Err("too many receipt line items");
		}
		if self
			.payment_tail
			.as_ref()
			.is_some_and(|tail| tail.len() != 4 || !tail.bytes().all(|byte| byte.is_ascii_digit()))
		{
			return Err("payment tail must be four digits");
		}
		if !valid_money(self.tax.into_iter().chain(self.tip))
			|| self.line_items.iter().any(|line| {
				!review_text(&line.description, MAX_PROSE_BYTES) || !valid_money(line.amount)
			}) {
			return Err("invalid receipt line or amount");
		}
		Ok(())
	}
}
