//! Core budgeting, accounts, envelopes, transactions, recurring schedules,
//! institutions, Plaid connections, FX rates, and audit tables.

use leptoskit_auth::Account as AuthAccount;
use leptoskit_db::Id;
use leptoskit_db::Json;
use leptoskit_db::Timestamp;
use leptoskit_db::table;
use serde::Deserialize;
use serde::Serialize;

/// A personal or business budget / legal entity.
#[table(
	name = "entity",
	index(owner_id, sort_order),
	index(linked_personal_entity_id)
)]
#[derive(Clone)]
pub struct Entity {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub owner_id: Id<AuthAccount>,
	pub name: String,
	pub kind: String,
	/// Where the budget was set up: a suggestion until `tax_country_known`,
	/// then its main tax country.
	pub country_code: String,
	pub base_currency_code: String,
	pub time_zone: String,
	#[db(default = "envelope")]
	pub accounting_mode: String,
	pub fiscal_year_end_month: i32,
	pub fiscal_year_end_day: i32,
	#[db(default = true)]
	pub include_in_net_worth: bool,
	#[db(no_foreign_key)]
	pub linked_personal_entity_id: Option<Id<Entity>>,
	#[db(default = 0)]
	pub sort_order: i32,
	pub archived_at: Option<Timestamp>,
	/// Whether someone has said where this budget pays tax. The countries are
	/// in `tax_country`, and `country_code` is the main one of them.
	#[db(default = false)]
	pub tax_country_known: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

impl Entity {
	/// The main country this budget pays tax in, or `None` until someone has
	/// said. Anything that names a country's tax reads this: `country_code`
	/// alone may be no more than a guess.
	#[must_use]
	pub fn tax_country(&self) -> Option<&str> {
		self.tax_country_known.then_some(self.country_code.as_str())
	}
}

/// Shared membership on a budget entity.
#[table(
	name = "entity_member", on_account_merge = custom,
	unique(entity_id, user_id),
	index(user_id)
)]
#[derive(Clone)]
pub struct EntityMember {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	pub role: String,
	#[db(no_foreign_key)]
	pub invited_by_id: Option<Id<AuthAccount>>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Invitation link or email invite to join a shared entity.
#[table(
	name = "entity_invite",
	index(entity_id, created_at)
)]
#[derive(Clone)]
pub struct EntityInvite {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub email: Option<String>,
	pub role: String,
	#[db(unique)]
	pub token_hash: String,
	#[db(no_foreign_key)]
	pub invited_by_id: Option<Id<AuthAccount>>,
	pub expires_at: Timestamp,
	pub accepted_at: Option<Timestamp>,
	#[db(no_foreign_key)]
	pub accepted_by_id: Option<Id<AuthAccount>>,
	pub revoked_at: Option<Timestamp>,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Per-user display & privacy preferences.
#[table(name = "user_settings", on_account_merge = custom)]
#[derive(Clone)]
pub struct UserSettings {
	pub id: Id<Self>,
	#[db(unique, on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	pub reporting_currency_code: String,
	#[db(default = false)]
	pub private_guide: bool,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// A financial institution directory entry.
#[table(name = "institution", index(name))]
#[derive(Clone)]
pub struct Institution {
	pub id: Id<Self>,
	#[db(unique)]
	pub slug: String,
	pub name: String,
	pub website: Option<String>,
	pub plaid_institution_id: Option<String>,
	#[db(default = false)]
	pub is_digital_bank: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Geographic presence and popularity rank of an institution.
#[table(
	name = "institution_location",
	unique(institution_id, location_code),
	index(institution_id),
	index(location_code, is_popular, popularity_rank)
)]
#[derive(Clone)]
pub struct InstitutionLocation {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub institution_id: Id<Institution>,
	pub location_code: String,
	#[db(default = false)]
	pub is_popular: bool,
	pub popularity_rank: Option<i32>,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Plaid bank feed connection for an entity.
#[table(name = "plaid_connection", index(entity_id))]
#[derive(Clone)]
pub struct PlaidConnection {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(unique)]
	pub plaid_item_id: String,
	pub access_token_ciphertext: Option<String>,
	pub access_token_nonce: Option<String>,
	pub plaid_institution_id: Option<String>,
	pub institution_name: Option<String>,
	pub transactions_cursor: Option<String>,
	#[db(default = "pending")]
	pub sync_status: String,
	pub last_synced_at: Option<Timestamp>,
	pub last_sync_error: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// One person's own Monzo, linked to a budget through a developer client
/// they made for it.
///
/// Monzo lets such a client reach only its maker's own account, so the ID
/// and secret are theirs, not OpenBudget's. Every secret here is sealed with
/// the server's Monzo key. None of it is sent to a client, exported, logged
/// or given to an AI provider.
#[table(
	name = "monzo_connection",
	index(entity_id),
	index(user_id),
	unique(sign_in_hash),
	unique(hook_hash)
)]
#[derive(Clone)]
pub struct MonzoConnection {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	/// Whose Monzo it is. Only they can sign it in.
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	/// The client's ID and secret, sealed together.
	pub client_ciphertext: String,
	pub client_nonce: String,
	/// The access and refresh tokens, sealed together. None before the first
	/// sign-in and once access has ended.
	pub tokens_ciphertext: Option<String>,
	pub tokens_nonce: Option<String>,
	/// When the access token stops working.
	pub access_until: Option<Timestamp>,
	/// `new`, `approving` until the person approves in the Monzo app,
	/// `reading` until everything Monzo has was read once, `linked`, or
	/// `ended`.
	pub status: String,
	/// Whether Monzo stopped giving older transactions before the first read
	/// reached the end. Connecting again fetches the rest.
	#[db(default = false)]
	pub partial: bool,
	/// SHA-256 of the one sign-in that can still finish, and until when.
	pub sign_in_hash: Option<String>,
	pub sign_in_until: Option<Timestamp>,
	/// How long to wait for the approval in the Monzo app.
	pub approve_until: Option<Timestamp>,
	/// The account the person wants it to update, named while linking.
	#[db(on_delete = set_null)]
	pub account_id: Option<Id<Account>>,
	/// SHA-256 of the secret part of the webhook address Monzo was given.
	pub hook_hash: Option<String>,
	/// Whoever is reading it now, and when to presume they stopped.
	pub lease: Option<uuid::Uuid>,
	pub lease_until: Option<Timestamp>,
	/// When Monzo last said there was something new.
	pub asked_at: Option<Timestamp>,
	/// When the last complete read began.
	pub last_synced_at: Option<Timestamp>,
	/// Whether the last read failed. It is tried again by itself.
	#[db(default = false)]
	pub failing: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Banks read through a provider that speaks SimpleFIN. The person signed up
/// with it, and gave OpenBudget one of its one-time tokens.
///
/// One connection can hold several banks. The address they are read at holds
/// the credentials for it, so it is sealed with a key used for nothing else.
/// It is never sent to a client, exported, logged or given to an AI provider.
#[table(
	name = "simplefin_connection",
	index(entity_id),
	index(user_id),
	unique(token_hash)
)]
#[derive(Clone)]
pub struct SimplefinConnection {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	/// Who pasted the token. Only they can connect it again.
	#[db(on_delete = cascade)]
	pub user_id: Id<AuthAccount>,
	/// The provider's host name, which is not secret.
	pub host: String,
	/// The address the banks are read at, sealed. None while the token is
	/// being claimed and once access has ended.
	pub access_ciphertext: Option<String>,
	pub access_nonce: Option<String>,
	/// SHA-256 of the last token claimed for it. A token works once, so one
	/// sent twice is never claimed twice.
	pub token_hash: String,
	/// `claiming`, `reading` until everything the provider has was read once,
	/// `linked`, `lapsed` while the person's subscription with the provider
	/// is unpaid, or `ended`.
	pub status: String,
	/// The read under way, which can take more requests than a day allows:
	/// when it began, the day it has reached going back, and how many
	/// requests in a row found nothing older.
	pub walk_began_at: Option<Timestamp>,
	pub walk_reached_at: Option<Timestamp>,
	#[db(default = 0)]
	pub walk_empty: i32,
	/// The day, in UTC, of the last request, and how many it has had.
	pub requests_on: Option<Timestamp>,
	#[db(default = 0)]
	pub requests_made: i32,
	/// What stood in the way of some of its banks or accounts when it was
	/// last read.
	pub problems: Json<Vec<SimplefinTrouble>>,
	/// Whoever is reading it now, and when to presume they stopped.
	pub lease: Option<uuid::Uuid>,
	pub lease_until: Option<Timestamp>,
	/// When it is next read by itself.
	pub next_at: Option<Timestamp>,
	/// When the last complete read began.
	pub last_synced_at: Option<Timestamp>,
	/// Whether the last read failed. It is tried again by itself.
	#[db(default = false)]
	pub failing: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// What stands in the way of one bank or account, or of the provider itself
/// when it names neither.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SimplefinTrouble {
	/// As the API's `SimplefinProblemKind` is written.
	pub kind: String,
	/// The provider's ids for the bank and for the account.
	pub bank: Option<String>,
	pub account: Option<String>,
	/// What the person calls it.
	pub name: Option<String>,
	pub message: String,
}

/// Bank, card, cash, loan, investment, or asset account belonging to an entity.
#[table(
	name = "account",
	index(entity_id, sort_order),
	index(entity_id, on_budget),
	unique(plaid_connection_id, plaid_account_id),
	unique(ledger_account_id)
)]
#[derive(Clone)]
pub struct Account {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub name: String,
	pub kind: String,
	pub currency_code: String,
	pub balance_source: String,
	#[db(default = 0)]
	pub balance_minor: i64,
	#[db(default = false)]
	pub on_budget: bool,
	#[db(no_foreign_key)]
	pub institution_id: Option<Id<Institution>>,
	#[db(no_foreign_key)]
	pub plaid_connection_id: Option<Id<PlaidConnection>>,
	pub plaid_account_id: Option<String>,
	pub reported_balance_minor: Option<i64>,
	pub reported_balance_at: Option<Timestamp>,
	#[db(no_foreign_key)]
	pub ledger_account_id: Option<uuid::Uuid>,
	pub reconciled_through_date: Option<Timestamp>,
	pub note: Option<String>,
	#[db(default = 0)]
	pub sort_order: i32,
	pub closed_at: Option<Timestamp>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// One bank account seen through a connection, and the account it feeds.
///
/// Not tied to one bank or provider: a connection can hold several banks,
/// accounts and currencies, and the provider's id for an account is unique
/// only within its connection.
#[table(
	name = "bank_feed",
	index(entity_id),
	unique(connection_id, external_id),
	unique(account_id)
)]
#[derive(Clone)]
pub struct BankFeed {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	/// Whose connection table `connection_id` is in, such as `plaid`.
	pub provider: String,
	/// The connection, or none once it is disconnected.
	#[db(no_foreign_key)]
	pub connection_id: Option<uuid::Uuid>,
	pub external_id: String,
	#[db(on_delete = set_null)]
	pub account_id: Option<Id<Account>>,
	/// The bank it is at, when the directory has it.
	#[db(on_delete = set_null)]
	pub institution_id: Option<Id<Institution>>,
	pub name: String,
	pub kind: String,
	pub currency_code: String,
	/// The bank's own figure, and when it was true.
	pub balance_minor: Option<i64>,
	pub balance_at: Option<Timestamp>,
	/// How much of the balance the bank keeps apart, such as in Monzo's
	/// pots.
	pub aside_minor: Option<i64>,
	/// The first day that counts when the account has no opening balance
	/// entry of its own. Bank entries before it are history.
	pub opens_on: Option<Timestamp>,
	/// `choose` until the person says where it goes, `opening` while its new
	/// account waits for an opening balance, `linked`, or `ignored`.
	pub state: String,
	/// Whether the bank's first list of transactions was read to its end.
	/// An opening balance worked out before then could miss some.
	#[db(default = false)]
	pub listed: bool,
	/// Everything the bank had up to then is kept, for a provider that lists
	/// by date.
	pub read_to: Option<Timestamp>,
	/// When its account first had everything the bank had listed. What is
	/// listed after that is new, so it is added even to days the person has
	/// reconciled since.
	pub caught_up_at: Option<Timestamp>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// One transaction as the bank last reported it, and the register row it is.
///
/// The bank's id is unique only within its bank account. The `seen_` columns
/// are the bank's figures the register row last took, so a later change by
/// the bank can be told apart from one the person made.
#[table(
	name = "bank_entry",
	index(entity_id),
	index(transaction_id),
	index(feed_id, state),
	unique(feed_id, external_id)
)]
#[derive(Clone)]
pub struct BankEntry {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(on_delete = cascade)]
	pub feed_id: Id<BankFeed>,
	pub external_id: String,
	/// The register row. None on a `done` entry of a linked account means the
	/// person deleted it, and it is not brought back.
	#[db(on_delete = set_null)]
	pub transaction_id: Option<Id<Transaction>>,
	/// `new`, `waiting`, `done`, `changed` when the bank changed one that was
	/// done and the register has not taken it, or `ignored`.
	#[db(default = "new")]
	pub state: String,
	/// What a waiting entry waits for: `match`, `reconciled`, `locked`,
	/// `rate` or `date`.
	pub reason: Option<String>,
	/// Whether the register row is one the person had already entered.
	#[db(default = false)]
	pub joined: bool,
	pub date: Timestamp,
	pub amount_minor: i64,
	pub description: String,
	pub merchant: Option<String>,
	/// The bank's own category, as information. Never an envelope.
	pub category: Option<String>,
	/// What was charged where it was spent, when that is another currency.
	pub original_amount_minor: Option<i64>,
	pub original_currency_code: Option<String>,
	#[db(default = false)]
	pub pending: bool,
	/// Whether the bank has taken it back.
	#[db(default = false)]
	pub removed: bool,
	pub seen_date: Option<Timestamp>,
	pub seen_amount_minor: Option<i64>,
	pub seen_description: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Point-in-time valuation snapshot for a tracking / asset account.
#[table(
	name = "account_valuation",
	unique(account_id, valuation_date)
)]
#[derive(Clone)]
pub struct AccountValuation {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub account_id: Id<Account>,
	pub valuation_date: Timestamp,
	pub value_minor: i64,
	pub source: String,
	pub note: Option<String>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Top-level plan category grouping envelopes.
#[table(name = "category", index(entity_id, sort_order))]
#[derive(Clone)]
pub struct Category {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub name: String,
	#[db(default = 0)]
	pub sort_order: i32,
	#[db(default = false)]
	pub is_hidden: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Budget envelope inside a category.
#[table(
	name = "envelope",
	index(entity_id),
	index(category_id, sort_order)
)]
#[derive(Clone)]
pub struct Envelope {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(on_delete = cascade)]
	pub category_id: Id<Category>,
	pub name: String,
	#[db(default = 0)]
	pub sort_order: i32,
	pub note: Option<String>,
	pub tax_category_code: Option<String>,
	#[db(no_foreign_key)]
	pub default_ledger_account_id: Option<uuid::Uuid>,
	#[db(default = false)]
	pub is_hidden: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Funding target attached to an envelope.
#[table(name = "envelope_goal", index(entity_id))]
#[derive(Clone)]
pub struct EnvelopeGoal {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(unique, on_delete = cascade)]
	pub envelope_id: Id<Envelope>,
	pub kind: String,
	pub amount_minor: i64,
	pub target_date: Option<Timestamp>,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Monthly budget allocation for an envelope (`month` = `YYYYMM`).
#[table(
	name = "monthly_allocation",
	unique(envelope_id, month),
	index(entity_id, month)
)]
#[derive(Clone)]
pub struct MonthlyAllocation {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(on_delete = cascade)]
	pub envelope_id: Id<Envelope>,
	pub month: i32,
	pub allocated_minor: i64,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Reusable monthly allocation template.
#[table(name = "budget_template", index(entity_id))]
#[derive(Clone)]
pub struct BudgetTemplate {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub name: String,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Single envelope line inside a budget template.
#[table(
	name = "budget_template_line",
	unique(template_id, envelope_id)
)]
#[derive(Clone)]
pub struct BudgetTemplateLine {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub template_id: Id<BudgetTemplate>,
	#[db(on_delete = cascade)]
	pub envelope_id: Id<Envelope>,
	pub allocated_minor: i64,
}

/// Merchant / payee directory per entity.
#[table(name = "payee", unique(entity_id, name))]
#[derive(Clone)]
pub struct Payee {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	pub name: String,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Auto-categorization rule mapping a payee to a default envelope.
#[table(name = "transaction_rule", index(entity_id))]
#[derive(Clone)]
pub struct TransactionRule {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(unique, on_delete = cascade)]
	pub payee_id: Id<Payee>,
	#[db(on_delete = cascade)]
	pub envelope_id: Id<Envelope>,
	#[db(default = true)]
	pub enabled: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Scheduled recurring bill, subscription, or paycheck.
#[table(
	name = "recurring_transaction",
	index(entity_id, is_active),
	index(is_active, next_date)
)]
#[derive(Clone)]
pub struct RecurringTransaction {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(on_delete = cascade)]
	pub account_id: Id<Account>,
	#[db(no_foreign_key)]
	pub payee_id: Option<Id<Payee>>,
	#[db(no_foreign_key)]
	pub envelope_id: Option<Id<Envelope>>,
	pub description: String,
	pub memo: Option<String>,
	pub amount_minor: i64,
	pub frequency: String,
	pub next_date: Timestamp,
	pub end_date: Option<Timestamp>,
	#[db(default = true)]
	pub is_active: bool,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// The `kind` of a transaction from before its account's opening balance. It
/// is a record, not a plan: it shows in the register, search and spending
/// reports, and never moves a balance, Ready to assign or a month's plan.
pub const HISTORY: &str = "history";

/// Single-entry register transaction (also projected from posted ledger bank lines).
#[table(
	name = "transaction",
	index(entity_id, date),
	index(entity_id, account_id, date),
	index(account_id, date),
	index(payee_id),
	index(recurring_transaction_id),
	unique(account_id, external_id)
)]
#[derive(Clone)]
pub struct Transaction {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(on_delete = cascade)]
	pub account_id: Id<Account>,
	pub date: Timestamp,
	pub amount_minor: i64,
	pub base_amount_minor: i64,
	#[db(default = "1")]
	pub fx_rate: String,
	pub fx_rate_date: Timestamp,
	#[db(default = "identity")]
	pub fx_rate_source: String,
	#[db(default = "standard")]
	pub kind: String,
	#[db(default = "uncleared")]
	pub status: String,
	pub flag: Option<String>,
	#[db(no_foreign_key)]
	pub payee_id: Option<Id<Payee>>,
	#[db(default = "")]
	pub description: String,
	pub memo: Option<String>,
	pub external_id: Option<String>,
	#[db(no_foreign_key)]
	pub recurring_transaction_id: Option<Id<RecurringTransaction>>,
	#[db(default = 0)]
	pub revision: i64,
	#[db(created_at)]
	pub created_at: Timestamp,
	#[db(updated_at)]
	pub updated_at: Timestamp,
}

/// Envelope / ledger split line belonging to a transaction.
#[table(
	name = "transaction_line",
	index(transaction_id),
	index(envelope_id),
	index(ledger_account_id)
)]
#[derive(Clone)]
pub struct TransactionLine {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub transaction_id: Id<Transaction>,
	pub amount_minor: i64,
	pub base_amount_minor: i64,
	#[db(no_foreign_key)]
	pub envelope_id: Option<Id<Envelope>>,
	#[db(no_foreign_key)]
	pub ledger_account_id: Option<uuid::Uuid>,
	pub tax_category_code: Option<String>,
	pub business_use_percent: Option<i32>,
	pub sales_tax_minor: Option<i64>,
	pub memo: Option<String>,
	#[db(default = 0)]
	pub sort_order: i32,
	/// Who chose the envelope when the person did not: `rule` or `history` for
	/// OpenBudget, `app` for a connected AI app, or `undone` once the person
	/// took that back. Empty when the person chose it themselves.
	pub filing: Option<String>,
}

/// `filing`: the payee's rule named the envelope.
pub const BY_RULE: &str = "rule";
/// `filing`: the person always filed this payee there.
pub const BY_HISTORY: &str = "history";
/// `filing`: a connected AI app filed it.
pub const BY_APP: &str = "app";
/// Every `filing` of a payment that has an envelope the person did not choose.
/// None of them says where the person puts a payee.
pub const NOT_THEIR_CHOICE: [&str; 3] = [BY_RULE, BY_HISTORY, BY_APP];
/// `filing`: it was filed for the person and they took it out again,
/// so it waits for them and is never filed automatically a second time.
pub const TAKEN_BACK: &str = "undone";

/// Pair linking the outgoing and incoming legs of an account-to-account transfer.
#[table(name = "transfer")]
#[derive(Clone)]
pub struct Transfer {
	pub id: Id<Self>,
	#[db(unique, on_delete = cascade)]
	pub from_transaction_id: Id<Transaction>,
	#[db(unique, on_delete = cascade)]
	pub to_transaction_id: Id<Transaction>,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Cached daily FX exchange rate (exact decimal string).
#[table(
	name = "fx_rate",
	unique(currency_code, rate_date),
	index(rate_date)
)]
#[derive(Clone)]
pub struct FxRate {
	pub id: Id<Self>,
	pub rate_date: Timestamp,
	pub currency_code: String,
	pub rate: String,
	pub provider: String,
	pub fetched_at: Timestamp,
}

/// Immutable audit event log for entity actions.
#[table(name = "audit_event", index(entity_id, created_at))]
#[derive(Clone)]
pub struct AuditEvent {
	pub id: Id<Self>,
	#[db(on_delete = cascade)]
	pub entity_id: Id<Entity>,
	#[db(no_foreign_key)]
	pub actor_id: Id<AuthAccount>,
	pub action: String,
	pub subject_type: Option<String>,
	pub subject_id: Option<uuid::Uuid>,
	#[db(default = "{}")]
	pub payload_json: String,
	#[db(created_at)]
	pub created_at: Timestamp,
}

/// Type alias helper for JSON string arrays stored in DB columns.
pub type StringListJson = Json<Vec<String>>;
