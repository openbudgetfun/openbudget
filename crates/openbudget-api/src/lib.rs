//! Typed HTTP and LeptosKit Wire v1 (`LKW v1`) client for OpenBudget's API.
//!
//! Credentials are owned by the caller: persist them securely, replace them after
//! refresh, and remove them after logout. No credential is stored globally.

pub mod billing;
pub mod document;
pub mod invoice;
pub mod ledger;
pub mod receipt;
pub mod spending_cuts;
pub mod tax;
pub mod verification;

mod account_lifecycle;
mod accounts;
mod agent_access;
mod agent_connections;
mod bank_feed;
mod budget_structure;
mod data_import;
mod goals;
mod guide;
mod household;
mod imagine;
mod kept;
mod members;
mod monzo;
mod notices;
mod notifications;
mod payee;
mod plaid;
mod private_ai;
mod proposals;
mod purchase;
mod recurring;
mod register;
mod reports;
mod simplefin;
mod sorting;
mod tax_countries;
mod url_parse;
mod wallet;
use std::fmt;
use std::sync::Arc;

pub use account_lifecycle::*;
pub use accounts::*;
pub use agent_access::*;
pub use agent_connections::*;
pub use bank_feed::*;
pub use billing::*;
pub use budget_structure::BudgetTemplate;
pub use budget_structure::BudgetTemplateLine;
pub use budget_structure::CreateEnvelope;
pub use budget_structure::UpdateEnvelope;
pub use data_import::*;
pub use goals::*;
pub use guide::*;
pub use household::*;
pub use imagine::*;
pub use kept::Clock;
pub use members::*;
pub use monzo::*;
pub use notices::*;
pub use notifications::*;
pub use plaid::*;
pub use private_ai::*;
pub use tax_countries::*;
pub use proposals::*;
pub use purchase::*;
pub use recurring::*;
pub use register::*;
pub use reports::*;
pub use simplefin::*;
pub use sorting::*;
use serde::Deserialize;
use serde::Serialize;
pub use serde::de::DeserializeOwned;
pub use spending_cuts::*;
pub use wallet::*;

const LKW_ACCEPT_HEADER: &str = "application/vnd.leptoskit.wire.v1, application/json;q=0.9";

/// Default deployment to use when no API URL override is supplied.
#[derive(Clone, Copy, Debug)]
pub enum Environment {
	Dev,
	Prod,
}

/// OpenBudget's web address, and the only one: where the web app, invite links
/// and checkout returns live, and the only site whose links the apps open.
/// `openbudget.` domains under other endings are not ours.
pub const WEB_ORIGIN: &str = "https://openbudget.fun";
/// The production API origin.
pub const PRODUCTION_API_ORIGIN: &str = "https://openbudget-ifiok.leptoskit.dev";
/// The production API base URL.
pub const PRODUCTION_API_URL: &str = "https://openbudget-ifiok.leptoskit.dev/";
/// The API base URL of a server running on this machine.
pub const LOCAL_API_URL: &str = "http://127.0.0.1:3000/";

/// Wire format used by [`Client`] when encoding request payloads.
///
/// Responses are always decoded according to their `Content-Type` header
/// (`application/vnd.leptoskit.wire.v1` via LKW v1, otherwise JSON).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WireFormat {
	/// LeptosKit Wire v1 (`application/vnd.leptoskit.wire.v1`, columnar SoA + LZ4).
	#[default]
	Lkw,
	/// Standard UTF-8 JSON (`application/json`).
	Json,
}

/// Errors intentionally omit response bodies, URLs and underlying HTTP errors,
/// which may contain credentials or personal data.
#[derive(Debug, thiserror::Error)]
pub enum Error {
	#[error("invalid API URL")]
	InvalidUrl,
	#[error("request could not be sent")]
	Transport,
	#[error("server returned HTTP {status}")]
	Server {
		status: u16,
		exception: Option<ServerException>,
	},
	#[error("server returned an invalid payload")]
	InvalidPayload,
}

/// Safe, recognized API exception identifiers; arbitrary server text is
/// never copied into errors or logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerException {
	Books(ledger::BooksIssue),
	RefreshTokenExpired,
	RefreshTokenNotFound,
	RefreshTokenMalformed,
	RefreshTokenInvalidSecret,
	TaxRulesUnavailable,
	TaxWrite(tax::WriteProblem),
	FxRateUnavailable,
	JournalDraftChanged,
	/// More wallet previews than the server allows in an hour.
	WalletPreviewRateLimited,
	/// The feature needs a paid plan the person does not hold.
	EntitlementRequired,
	/// That payment rail is not configured on the server.
	BillingRailUnavailable,
	/// The payment provider did not complete the request.
	BillingProvider,
	/// A USDC payment was sent and waits for confirmation on chain.
	BillingPaymentPending,
	/// Another request is already collecting this subscription's payment.
	BillingPaymentInProgress,
	/// A wallet reader is not set up on this server or could not read the
	/// chain; nothing was changed.
	WalletProvider,
	/// A Money Guide refusal the app explains in its own words.
	Guide(guide::GuideProblem),
	/// The action needs a recent sign-in: sign in again, then retry.
	ReauthenticationRequired,
	/// A payment the person started may still complete; nothing changed.
	PaymentInProgress,
	/// This server does not let people delete their own account.
	SelfServeDeletionUnavailable,
	PasswordReset(PasswordResetReason),
	/// Why a budget keeps its country.
	Country(household::CountryProblem),
	Validation,
	NotFound,
	Forbidden,
	AuthenticationRequired,
	Other,
}

/// The identity provider's reason for rejecting a password reset step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasswordResetReason {
	Expired,
	Invalid,
	PolicyViolation,
	TooManyAttempts,
	#[serde(other)]
	Unknown,
}

/// A page a goal, purchase plan or imagined future cites or signposts.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceView {
	pub title: String,
	pub url: String,
	/// `primary`, or `secondary` when read through someone's summary.
	#[serde(default)]
	pub grade: String,
}

/// An authentication result. Its debug representation never exposes tokens.
#[derive(Clone, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthSuccess {
	pub auth_strategy: String,
	pub token: String,
	pub token_expires_at: Option<String>,
	pub refresh_token: Option<String>,
	pub auth_user_id: String,
	pub scope_names: Vec<String>,
}

impl fmt::Debug for AuthSuccess {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("AuthSuccess")
			.field("credentials", &"[REDACTED]")
			.finish()
	}
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum EntityKind {
	Individual,
	SoleTrader,
	Company,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entity {
	pub id: Option<String>,
	pub owner_id: String,
	pub name: String,
	pub kind: EntityKind,
	/// Where the budget was set up. Say nothing about tax from this: it may
	/// be a guess. Use `tax_country_code`.
	pub country_code: String,
	/// The main country the budget pays tax in; `None` until someone has
	/// said.
	#[serde(default)]
	pub tax_country_code: Option<String>,
	pub base_currency_code: String,
	pub time_zone: String,
	pub accounting_mode: String,
	pub fiscal_year_end_month: i32,
	pub fiscal_year_end_day: i32,
	pub linked_personal_entity_id: Option<String>,
	pub archived_at: Option<String>,
}

impl Entity {
	/// The main country the budget pays tax in, or `None` until someone has
	/// said.
	#[must_use]
	pub fn tax_country(&self) -> Option<&str> {
		self.tax_country_code.as_deref()
	}
}

/// An entity and the current budget month in its own time zone.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntitySummary {
	pub entity: Entity,
	pub month: i32,
	/// The caller's role. Missing from servers that predate sharing, where
	/// every listed budget is the caller's own.
	#[serde(default)]
	pub role: Option<EntityRole>,
	/// Ready to Assign this month, in base minor units; `None` without an
	/// on-budget account, or from a server that does not send it.
	#[serde(default)]
	pub ready_to_assign_minor: Option<i64>,
	/// Envelopes below zero this month. Like the counts below, `None` from a
	/// server that does not send it.
	#[serde(default)]
	pub overspent_envelope_count: Option<i64>,
	/// This month's uncategorized outflows.
	#[serde(default)]
	pub uncategorized_count: Option<i64>,
	/// The caller's own pending Money guide proposals.
	#[serde(default)]
	pub pending_proposal_count: Option<i64>,
	/// Active recurring schedules due on or before today.
	#[serde(default)]
	pub due_recurring_count: Option<i64>,
	/// Account balances in base minor units at today's rates.
	#[serde(default)]
	pub net_worth_minor: Option<i64>,
	/// False when an account had no rate and was left out of the net worth.
	#[serde(default)]
	pub net_worth_complete: Option<bool>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateEntity<'a> {
	pub name: &'a str,
	pub kind: EntityKind,
	pub country_code: &'a str,
	pub base_currency_code: &'a str,
	pub time_zone: &'a str,
	pub fiscal_year_end_month: Option<i32>,
	pub fiscal_year_end_day: Option<i32>,
	pub linked_personal_entity_id: Option<&'a str>,
	/// Where it pays tax, the main country first and the same as
	/// `country_code`; empty when the person will say later.
	#[serde(skip_serializing_if = "<[_]>::is_empty")]
	pub tax_countries: &'a [TaxCountryAnswer],
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetMonth {
	pub entity_id: String,
	pub month: i32,
	pub currency_code: String,
	pub summary: BudgetSummary,
	pub categories: Vec<Category>,
	pub envelopes: Vec<EnvelopeMonth>,
}

/// What the Plan screen opens with, in one reply.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedPlan {
	pub entity: Entity,
	/// The budget month in progress in the budget's time zone.
	pub current_month: i32,
	pub plan: BudgetMonth,
}

/// An absolute monthly allocation in the entity's base minor units.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AllocationInput {
	pub envelope_id: String,
	/// Zero removes the stored allocation; negative amounts are allowed.
	pub allocated_minor: i64,
}

/// A Plan group, called a category in the API.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
	pub id: Option<String>,
	pub entity_id: String,
	pub name: String,
	pub is_hidden: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeMonth {
	pub envelope: Envelope,
	pub goal: Option<EnvelopeGoal>,
	pub carryover_minor: i64,
	pub allocated_minor: i64,
	pub activity_minor: i64,
	/// Activity from before an account's opening balance. It counts in
	/// averages that look back, and in none of the other figures.
	#[serde(default)]
	pub history_minor: i64,
	pub available_minor: i64,
	pub goal_underfunded_minor: i64,
}

/// A Plan category, called an envelope in the API.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Envelope {
	pub id: Option<String>,
	pub entity_id: String,
	pub category_id: String,
	pub name: String,
	pub sort_order: i32,
	pub note: Option<String>,
	pub tax_category_code: Option<String>,
	pub is_hidden: bool,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeGoal {
	pub id: Option<String>,
	pub entity_id: String,
	pub envelope_id: String,
	pub kind: EnvelopeGoalKind,
	pub amount_minor: i64,
	pub target_date: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnvelopeGoalKind {
	TargetBalance,
	MonthlyFunding,
	TargetByDate,
}

/// One month's budget figures in the entity's base currency, also used by Reflect.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetSummary {
	pub month: i32,
	pub income_minor: i64,
	pub uncategorized_minor: i64,
	pub allocated_minor: i64,
	pub activity_minor: i64,
	pub ready_to_assign_minor: i64,
	pub available_minor: i64,
	#[serde(default)]
	pub fx_difference_minor: i64,
	#[serde(default)]
	pub assigned_in_future_minor: i64,
	#[serde(default)]
	pub overspent_last_month_minor: i64,
	/// The part of `income_minor` that was already in an account when it was
	/// added.
	#[serde(default)]
	pub starting_minor: i64,
	/// What came in before an account's opening balance. A record only: not
	/// in `income_minor`, nor in any figure made from it.
	#[serde(default)]
	pub history_income_minor: i64,
}

impl BudgetSummary {
	/// What came in during the month, without the balances that accounts
	/// already had when they were added.
	pub fn earned_minor(&self) -> i64 {
		self.income_minor.saturating_sub(self.starting_minor)
	}

	/// What came in during the month as a report looks back on it: with the
	/// history from before an account's opening balance, which the plan
	/// leaves out.
	pub fn received_minor(&self) -> i64 {
		self.earned_minor()
			.saturating_add(self.history_income_minor)
	}
}

/// The grouping names accepted by the spending report API.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReportGrouping {
	Envelope,
	Category,
	Payee,
}

/// Net worth on one date, in the reporting currency.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetWorthPoint {
	/// The last day of the period, or today for the last point.
	pub date: String,
	pub assets_minor: i64,
	pub liabilities_minor: i64,
	pub net_worth_minor: i64,
	/// False when a balance had no rate to convert it, so it was left out.
	pub is_complete: bool,
}

/// Net worth at the end of each period in a range.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetWorthHistory {
	pub granularity: NetWorthGranularity,
	pub currency_code: String,
	pub points: Vec<NetWorthPoint>,
}

/// One group of spending and inflows in the entity's base minor units.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpendingRow {
	pub group_id: Option<String>,
	pub name: String,
	pub month: Option<i32>,
	pub outflow_minor: i64,
	pub transaction_count: i64,
	#[serde(default)]
	pub inflow_minor: i64,
}

/// Conversation metadata returned by the agent endpoint.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentConversation {
	pub id: Option<String>,
	pub entity_id: String,
	pub title: String,
	/// When the conversation was last used, as RFC 3339.
	#[serde(default)]
	pub updated_at: Option<String>,
}

/// A retained visible conversation message.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentMessage {
	pub id: Option<String>,
	pub conversation_id: String,
	pub role: String,
	pub content: String,
	pub views_json: Option<String>,
	pub citations_json: Option<String>,
	#[serde(default)]
	pub touches_tax_or_investment: bool,
	/// When the message was stored, as RFC 3339.
	#[serde(default)]
	pub created_at: Option<String>,
}

/// An independent client. Requests accept credentials explicitly to prevent
/// accidental sharing of one user's session with another server-side request.
#[derive(Clone)]
pub struct Client {
	base_url: url_parse::BaseUrl,
	wire_format: WireFormat,
	kept: Option<kept::KeptReads>,
	#[cfg(not(target_arch = "wasm32"))]
	http: reqwest::Client,
	#[cfg(all(target_arch = "wasm32", feature = "browser"))]
	http: Option<leptoskit_plugin_http::Client>,
	#[cfg(all(target_arch = "wasm32", feature = "leptoskit-guest"))]
	guest: Option<leptoskit_plugin_http::guest::HttpClient>,
}

impl Client {
	/// List conversations for the current entity.
	pub async fn agent_conversations(
		&self,
		token: &str,
		entity_id: &str,
	) -> Result<Vec<AgentConversation>, Error> {
		self.call(
			"agent",
			"listConversations",
			&serde_json::json!({"entityId": entity_id}),
			Some(token),
		)
		.await
	}

	/// Load the retained visible messages for one conversation.
	pub async fn agent_messages(
		&self,
		token: &str,
		conversation_id: &str,
	) -> Result<Vec<AgentMessage>, Error> {
		self.call(
			"agent",
			"getMessages",
			&serde_json::json!({"conversationId": conversation_id}),
			Some(token),
		)
		.await
	}

	/// Run one turn through the server's existing agent and return its conversation ID.
	pub async fn agent_chat(
		&self,
		token: &str,
		entity_id: &str,
		conversation_id: Option<&str>,
		message: &str,
	) -> Result<String, Error> {
		self.call("agent", "chatComplete", &serde_json::json!({"entityId": entity_id, "conversationId": conversation_id, "message": message}), Some(token)).await
	}

	/// Creates a client using staging/production defaults and URL override rules,
	/// sending LeptosKit Wire v1 (`LKW v1` + LZ4) by default and accepting either
	/// LKW v1 or JSON responses.
	pub fn new(environment: Environment, override_url: Option<&str>) -> Result<Self, Error> {
		Self::with_format(environment, override_url, WireFormat::Lkw)
	}

	/// Creates a client that sends standard JSON requests (useful for JSON-only
	/// mock servers and interoperability tests). Responses are still decoded
	/// according to their `Content-Type`.
	pub fn new_json(environment: Environment, override_url: Option<&str>) -> Result<Self, Error> {
		Self::with_format(environment, override_url, WireFormat::Json)
	}

	/// Returns a copy of this client configured with a different request wire format.
	#[must_use]
	pub fn with_wire_format(mut self, wire_format: WireFormat) -> Self {
		self.wire_format = wire_format;
		self
	}

	/// Returns a copy of this client that keeps the answers to a budget's
	/// reads while [`Client::budget_changes`] shows it has not changed, and
	/// shares them with its clones. `clock` tells how old they are.
	#[must_use]
	pub fn keeping_reads(mut self, clock: Clock) -> Self {
		self.kept = Some(kept::KeptReads::new(clock));
		self
	}

	/// Forgets every kept answer, for when the account changes.
	pub fn forget_reads(&self) {
		if let Some(kept) = &self.kept {
			kept.forget();
		}
	}

	/// Returns the wire format used for outgoing requests.
	#[must_use]
	pub fn wire_format(&self) -> WireFormat {
		self.wire_format
	}

	fn with_format(
		environment: Environment,
		override_url: Option<&str>,
		wire_format: WireFormat,
	) -> Result<Self, Error> {
		let base_url = parse_base_url(environment, override_url)?;
		#[cfg(not(target_arch = "wasm32"))]
		{
			let http = reqwest::Client::builder()
				.redirect(reqwest::redirect::Policy::none())
				.timeout(std::time::Duration::from_secs(180))
				.build()
				.map_err(|_| Error::Transport)?;
			Ok(Self {
				base_url,
				wire_format,
				kept: None,
				http,
			})
		}
		#[cfg(all(target_arch = "wasm32", feature = "browser"))]
		{
			let mut config = leptoskit_plugin_http::Config::new([base_url.origin()])
				.map_err(|_| Error::InvalidUrl)?;
			config.timeout = std::time::Duration::from_secs(180);
			// A browser sends a receipt upload straight from memory. The
			// server accepts up to 12 MB, so the old plugin default of 8 MB
			// must not decide this before the server does.
			config.max_body_bytes = receipt::MAX_RECEIPT_BYTES;
			let http = leptoskit_plugin_http::Client::new(config).map_err(|_| Error::Transport)?;
			Ok(Self {
				base_url,
				wire_format,
				kept: None,
				http: Some(http),
				#[cfg(feature = "leptoskit-guest")]
				guest: None,
			})
		}
		#[cfg(all(target_arch = "wasm32", not(feature = "browser")))]
		{
			let _ = (base_url, wire_format);
			Err(Error::Transport)
		}
	}

	/// Connects the LeptosKit native guest HTTP bridge. The host must install
	/// the HTTP plugin and allow the selected API origin.
	#[cfg(all(target_arch = "wasm32", feature = "leptoskit-guest"))]
	pub fn new_guest(environment: Environment, override_url: Option<&str>) -> Result<Self, Error> {
		let base_url = parse_base_url(environment, override_url)?;
		let guest =
			leptoskit_plugin_http::guest::HttpClient::connect().map_err(|_| Error::Transport)?;
		Ok(Self {
			base_url,
			wire_format: WireFormat::Lkw,
			kept: None,
			#[cfg(feature = "browser")]
			http: None,
			guest: Some(guest),
		})
	}

	/// Calls an API endpoint with typed arguments and decodes the response from
	/// LeptosKit Wire v1 (`application/vnd.leptoskit.wire.v1`) or JSON.
	/// Pass `None` for unauthenticated calls, including refresh.
	pub async fn call<A: Serialize + ?Sized, T: DeserializeOwned>(
		&self,
		endpoint: &str,
		method: &str,
		args: &A,
		token: Option<&str>,
	) -> Result<T, Error> {
		let normalized = serde_json::to_value(args).map_err(|_| Error::InvalidPayload)?;
		let value = self
			.call_value(endpoint, method, &normalized, token)
			.await?;
		T::deserialize(&*value).map_err(|_| Error::InvalidPayload)
	}

	async fn call_value(
		&self,
		endpoint: &str,
		method: &str,
		args: &serde_json::Value,
		token: Option<&str>,
	) -> Result<Arc<serde_json::Value>, Error> {
		let asked = match &self.kept {
			Some(kept) => match kept.ask(endpoint, method, args, token) {
				Some(Ok(value)) => return Ok(value),
				Some(Err(asked)) => Some((kept, asked)),
				None => None,
			},
			None => None,
		};
		let (content_type, bytes) = self
			.request_value(endpoint, method, args, token)
			.await?;
		let value = Arc::new(decode_payload_value(content_type.as_deref(), &bytes)?);
		if let Some((kept, asked)) = asked {
			kept.keep(asked, value.clone());
		}
		Ok(value)
	}

	async fn request<A: Serialize + ?Sized>(
		&self,
		endpoint: &str,
		method: &str,
		args: &A,
		token: Option<&str>,
	) -> Result<Vec<u8>, Error> {
		let normalized = serde_json::to_value(args).map_err(|_| Error::InvalidPayload)?;
		let (_, bytes) = self
			.request_value(endpoint, method, &normalized, token)
			.await?;
		Ok(bytes)
	}

	async fn request_value(
		&self,
		endpoint: &str,
		method: &str,
		normalized: &serde_json::Value,
		token: Option<&str>,
	) -> Result<(Option<String>, Vec<u8>), Error> {
		let answer = self
			.request_answer(endpoint, method, normalized, token)
			.await?;
		if answer.status != 200 {
			return Err(answer.refusal(endpoint));
		}
		Ok((answer.content_type, answer.body))
	}

	async fn request_answer(
		&self,
		endpoint: &str,
		method: &str,
		normalized: &serde_json::Value,
		token: Option<&str>,
	) -> Result<Answer, Error> {
		let _writing = self
			.kept
			.as_ref()
			.and_then(|kept| kept.writing(endpoint, method));
		let url = self.base_url.join_rpc(endpoint, method)?;
		let (req_content_type, accept, payload) = match self.wire_format {
			WireFormat::Lkw => {
				let bytes = leptoskit_wire::from_json_value(
					normalized,
					leptoskit_wire::Options::lz4().human_readable(true),
				)
				.map_err(|_| Error::InvalidPayload)?;
				(leptoskit_wire::CONTENT_TYPE, Some(LKW_ACCEPT_HEADER), bytes)
			}
			WireFormat::Json => {
				let bytes = serde_json::to_vec(normalized).map_err(|_| Error::InvalidPayload)?;
				("application/json", Some("application/json"), bytes)
			}
		};
		let (status, content_type, body) = self
			.send_post_raw(url, req_content_type, accept, payload, token, 8 * 1024 * 1024)
			.await?;
		Ok(Answer {
			status,
			content_type,
			body,
		})
	}

	/// Calls a method whose refusals are written for the person who asked,
	/// and hands back that sentence as `Ok(Err(sentence))`.
	///
	/// [`call`](Self::call) never passes on the server's words, because most
	/// are written for a developer. Use this only for the methods of
	/// `widget`, `dashboard` and `gallery`, which answer a request nobody
	/// could check before it was sent, such as moving more than an envelope
	/// holds. The sentence is data: show it, never act on it.
	///
	/// # Errors
	///
	/// Every other failure, as [`call`](Self::call) gives it.
	pub async fn call_or_reason<A: Serialize + ?Sized, T: DeserializeOwned>(
		&self,
		endpoint: &str,
		method: &str,
		args: &A,
		token: &str,
	) -> Result<Result<T, String>, Error> {
		let normalized = serde_json::to_value(args).map_err(|_| Error::InvalidPayload)?;
		let answer = self
			.request_answer(endpoint, method, &normalized, Some(token))
			.await?;
		if answer.status == 200 {
			let value = decode_payload_value(answer.content_type.as_deref(), &answer.body)?;
			return T::deserialize(value)
				.map(Ok)
				.map_err(|_| Error::InvalidPayload);
		}
		let refusal = answer.refusal(endpoint);
		if matches!(
			refusal,
			Error::Server {
				exception: Some(ServerException::Validation | ServerException::NotFound),
				..
			}
		) {
			if let Some(reason) = answer.reason() {
				return Ok(Err(reason));
			}
		}
		Err(refusal)
	}

	pub(crate) async fn send_post(
		&self,
		url: String,
		content_type: &'static str,
		body: Vec<u8>,
		token: Option<&str>,
		max_response_bytes: usize,
	) -> Result<(u16, Vec<u8>), Error> {
		let (status, _, bytes) = self
			.send_post_raw(url, content_type, None, body, token, max_response_bytes)
			.await?;
		Ok((status, bytes))
	}

	async fn send_post_raw(
		&self,
		url: String,
		content_type: &'static str,
		accept: Option<&'static str>,
		body: Vec<u8>,
		token: Option<&str>,
		max_response_bytes: usize,
	) -> Result<(u16, Option<String>, Vec<u8>), Error> {
		#[cfg(target_arch = "wasm32")]
		{
			use leptoskit_plugin_http::Header;
			use leptoskit_plugin_http::Method;
			use leptoskit_plugin_http::Request;

			let mut headers = vec![Header {
				name: "content-type".into(),
				value: content_type.as_bytes().to_vec(),
			}];
			if let Some(accept) = accept {
				headers.push(Header {
					name: "accept".into(),
					value: accept.as_bytes().to_vec(),
				});
			}
			if let Some(token) = token {
				headers.push(Header {
					name: "authorization".into(),
					value: format!("Bearer {token}").into_bytes(),
				});
			}
			let request = Request {
				method: Method::Post,
				url,
				headers,
				body,
			};
			let response = self.execute_wasm(request).await?;
			let _ = max_response_bytes;
			let resp_ct = response
				.headers
				.iter()
				.find(|h| h.name.eq_ignore_ascii_case("content-type"))
				.and_then(|h| std::str::from_utf8(&h.value).ok())
				.map(str::to_owned);
			Ok((response.status, resp_ct, response.body))
		}
		#[cfg(not(target_arch = "wasm32"))]
		{
			let mut request = self
				.http
				.post(url)
				.header("content-type", content_type)
				.body(body);
			if let Some(accept) = accept {
				request = request.header("accept", accept);
			}
			if let Some(token) = token {
				request = request.bearer_auth(token);
			}
			let mut response = request.send().await.map_err(|_| Error::Transport)?;
			let status = response.status().as_u16();
			let resp_ct = response
				.headers()
				.get("content-type")
				.and_then(|v| v.to_str().ok())
				.map(str::to_owned);
			let mut response_body = Vec::new();
			if max_response_bytes > 0 {
				while let Some(chunk) = response.chunk().await.map_err(|_| Error::Transport)? {
					if chunk.len() > max_response_bytes - response_body.len() {
						return Err(Error::InvalidPayload);
					}
					response_body.extend_from_slice(&chunk);
				}
			}
			Ok((status, resp_ct, response_body))
		}
	}

	#[cfg(target_arch = "wasm32")]
	async fn execute_wasm(
		&self,
		request: leptoskit_plugin_http::Request,
	) -> Result<leptoskit_plugin_http::Response, Error> {
		#[cfg(feature = "leptoskit-guest")]
		if let Some(guest) = self.guest {
			return guest.execute(request).await.map_err(|_| Error::Transport);
		}
		#[cfg(feature = "browser")]
		if let Some(http) = &self.http {
			return http.execute(request).await.map_err(|_| Error::Transport);
		}
		#[cfg(not(any(feature = "leptoskit-guest", feature = "browser")))]
		let _ = request;
		Err(Error::Transport)
	}

	pub async fn sign_in(&self, email: &str, password: &str) -> Result<AuthSuccess, Error> {
		self.call(
			"emailIdp",
			"login",
			&serde_json::json!({"email": email, "password": password}),
			None,
		)
		.await
	}

	pub async fn start_registration(&self, email: &str) -> Result<String, Error> {
		self.call(
			"emailIdp",
			"startRegistration",
			&serde_json::json!({"email": email}),
			None,
		)
		.await
	}

	pub async fn verify_registration_code(
		&self,
		request_id: &str,
		code: &str,
	) -> Result<String, Error> {
		self.call(
			"emailIdp",
			"verifyRegistrationCode",
			&serde_json::json!({"accountRequestId": request_id, "verificationCode": code}),
			None,
		)
		.await
	}

	pub async fn finish_registration(
		&self,
		registration_token: &str,
		password: &str,
	) -> Result<AuthSuccess, Error> {
		self.call(
			"emailIdp",
			"finishRegistration",
			&serde_json::json!({"registrationToken": registration_token, "password": password}),
			None,
		)
		.await
	}

	/// Starts an email code reset and returns the request UUID. The provider
	/// may return a request UUID even when the address has no account.
	pub async fn start_password_reset(&self, email: &str) -> Result<String, Error> {
		self.call(
			"emailIdp",
			"startPasswordReset",
			&serde_json::json!({"email": email}),
			None,
		)
		.await
	}

	/// Exchanges the reset request UUID and emailed code for a finish token.
	/// Keep the returned token private.
	pub async fn verify_password_reset_code(
		&self,
		request_id: &str,
		code: &str,
	) -> Result<String, Error> {
		self.call(
			"emailIdp",
			"verifyPasswordResetCode",
			&serde_json::json!({"passwordResetRequestId": request_id, "verificationCode": code}),
			None,
		)
		.await
	}

	/// Sets the new password using the token from code verification.
	pub async fn finish_password_reset(
		&self,
		finish_password_reset_token: &str,
		new_password: &str,
	) -> Result<(), Error> {
		let acknowledgement = self
			.call_value(
				"emailIdp",
				"finishPasswordReset",
				&serde_json::json!({
					"finishPasswordResetToken": finish_password_reset_token, "newPassword": new_password,
				}),
				None,
			)
			.await?;
		match acknowledgement.get("ok") {
			Some(serde_json::Value::Bool(true)) => Ok(()),
			_ => Err(Error::InvalidPayload),
		}
	}

	pub async fn refresh(&self, refresh_token: &str) -> Result<AuthSuccess, Error> {
		self.call(
			"jwtRefresh",
			"refreshAccessToken",
			&serde_json::json!({"refreshToken": refresh_token}),
			None,
		)
		.await
	}

	/// Request manual review without deleting any account or budget data.
	pub async fn request_account_deletion(&self, token: &str) -> Result<(), Error> {
		#[derive(Deserialize)]
		struct Receipt {
			submitted: bool,
		}
		let receipt: Receipt = self
			.call(
				"auth",
				"requestAccountDeletion",
				&serde_json::json!({"confirm": true}),
				Some(token),
			)
			.await?;
		if !receipt.submitted {
			return Err(Error::InvalidPayload);
		}
		Ok(())
	}

	pub async fn logout(&self, token: &str) -> Result<(), Error> {
		self.request("auth", "signOut", &serde_json::json!({}), Some(token))
			.await?;
		Ok(())
	}

	pub async fn list_entities(
		&self,
		token: &str,
		include_archived: Option<bool>,
	) -> Result<Vec<Entity>, Error> {
		self.call(
			"entity",
			"list",
			&serde_json::json!({"includeArchived": include_archived}),
			Some(token),
		)
		.await
	}

	pub async fn list_entity_summaries(&self, token: &str) -> Result<Vec<EntitySummary>, Error> {
		self.call(
			"entity",
			"listSummaries",
			&serde_json::json!({}),
			Some(token),
		)
		.await
	}

	pub async fn create_entity(
		&self,
		token: &str,
		entity: &CreateEntity<'_>,
	) -> Result<Entity, Error> {
		self.call("entity", "create", entity, Some(token)).await
	}

	pub async fn entity(&self, token: &str, entity_id: &str) -> Result<Entity, Error> {
		let entity: Entity = self
			.call(
				"entity",
				"get",
				&serde_json::json!({"entityId": entity_id}),
				Some(token),
			)
			.await?;
		if entity.id.as_deref() != Some(entity_id) {
			return Err(Error::InvalidPayload);
		}
		Ok(entity)
	}

	/// Reads a budget with its plan for `month`, or for the month in progress
	/// by the server's clock without one.
	pub async fn open_plan(
		&self,
		token: &str,
		entity_id: &str,
		month: Option<i32>,
	) -> Result<OpenedPlan, Error> {
		self.call(
			"budget",
			"open",
			&serde_json::json!({"entityId": entity_id, "month": month}),
			Some(token),
		)
		.await
	}

	pub async fn budget_month(
		&self,
		token: &str,
		entity_id: &str,
		month: i32,
	) -> Result<BudgetMonth, Error> {
		self.call(
			"budget",
			"getMonth",
			&serde_json::json!({"entityId": entity_id, "month": month}),
			Some(token),
		)
		.await
	}

	/// Reads spending for the inclusive yyyymm range, optionally split by month.
	pub async fn report_spending(
		&self,
		token: &str,
		entity_id: &str,
		from_month: i32,
		to_month: i32,
		grouping: ReportGrouping,
		by_month: bool,
	) -> Result<Vec<SpendingRow>, Error> {
		self.call(
			"report",
			"spending",
			&serde_json::json!({
				"entityId": entity_id, "fromMonth": from_month, "toMonth": to_month,
				"grouping": grouping, "byMonth": by_month
			}),
			Some(token),
		)
		.await
	}

	/// Reads one budget's net worth at the end of each month from `from` to
	/// `to` (both `yyyy-mm-dd`), with `to` itself as the last point when it
	/// falls inside a month.
	pub async fn report_net_worth_history(
		&self,
		token: &str,
		entity_id: &str,
		from: &str,
		to: &str,
	) -> Result<NetWorthHistory, Error> {
		self.call(
			"report",
			"netWorthHistory",
			&serde_json::json!({
				"fromDate": format!("{from}T00:00:00.000Z"),
				"toDate": format!("{to}T00:00:00.000Z"),
				"granularity": "month",
				"entityIds": [entity_id]
			}),
			Some(token),
		)
		.await
	}

	/// Reads the budget summary for each month in the inclusive yyyymm range.
	pub async fn report_month_summaries(
		&self,
		token: &str,
		entity_id: &str,
		from_month: i32,
		to_month: i32,
	) -> Result<Vec<BudgetSummary>, Error> {
		self.call(
			"report",
			"monthSummaries",
			&serde_json::json!({
				"entityId": entity_id, "fromMonth": from_month, "toMonth": to_month
			}),
			Some(token),
		)
		.await
	}

	/// Move funds within one entity and month. The returned snapshot is authoritative.
	pub async fn move_money(
		&self,
		token: &str,
		entity_id: &str,
		month: i32,
		from_envelope_id: Option<&str>,
		to_envelope_id: Option<&str>,
		amount_minor: i64,
	) -> Result<BudgetMonth, Error> {
		self.call(
			"budget",
			"moveMoney",
			&serde_json::json!({"entityId": entity_id, "month": month,
				"fromEnvelopeId": from_envelope_id, "toEnvelopeId": to_envelope_id,
				"amountMinor": amount_minor}),
			Some(token),
		)
		.await
	}

	/// Atomically replaces the named envelopes' absolute allocations and
	/// returns the updated month. Omitted envelopes keep their allocations,
	/// zero removes an allocation, and duplicate envelope IDs are rejected.
	pub async fn set_allocations(
		&self,
		token: &str,
		entity_id: &str,
		month: i32,
		allocations: &[AllocationInput],
	) -> Result<BudgetMonth, Error> {
		self.call(
			"budget",
			"setAllocations",
			&serde_json::json!({"entityId": entity_id, "month": month, "allocations": allocations}),
			Some(token),
		)
		.await
	}
}

/// What came back from the server, whatever its status.
struct Answer {
	status: u16,
	content_type: Option<String>,
	body: Vec<u8>,
}

impl Answer {
	/// The longest sentence passed on, in characters.
	const LONGEST_REASON: usize = 400;

	fn message(&self) -> Option<String> {
		decode_payload_value(self.content_type.as_deref(), &self.body)
			.ok()?
			.get("message")?
			.as_str()
			.map(str::to_owned)
	}

	/// The refusal as an error, without the server's words.
	fn refusal(&self, endpoint: &str) -> Error {
		let mut exception =
			parse_server_exception(endpoint, self.content_type.as_deref(), &self.body);
		if matches!(endpoint, "ledger" | "invoice")
			&& exception == Some(ServerException::Validation)
		{
			if let Some(issue) = self
				.message()
				.and_then(|message| ledger::BooksIssue::recognize(&message))
			{
				exception = Some(ServerException::Books(issue));
			}
		}
		Error::Server {
			status: self.status,
			exception,
		}
	}

	/// The server's sentence, on one line and no longer than a paragraph.
	fn reason(&self) -> Option<String> {
		let message = self.message()?;
		let line: String = message
			.split_whitespace()
			.collect::<Vec<_>>()
			.join(" ")
			.chars()
			.filter(|character| !character.is_control())
			.take(Self::LONGEST_REASON)
			.collect();
		(!line.is_empty()).then_some(line)
	}
}

fn parse_base_url(
	environment: Environment,
	override_url: Option<&str>,
) -> Result<url_parse::BaseUrl, Error> {
	let fallback = match environment {
		Environment::Dev => LOCAL_API_URL,
		Environment::Prod => PRODUCTION_API_URL,
	};
	let value = override_url
		.filter(|v| !v.is_empty())
		.unwrap_or(fallback)
		.trim();
	url_parse::BaseUrl::parse(value)
}

fn decode_payload_value(
	content_type: Option<&str>,
	bytes: &[u8],
) -> Result<serde_json::Value, Error> {
	if content_type.is_some_and(|ct| ct.starts_with(leptoskit_wire::CONTENT_TYPE)) {
		leptoskit_wire::to_json_value(bytes).map_err(|_| Error::InvalidPayload)
	} else {
		serde_json::from_slice(bytes).map_err(|_| Error::InvalidPayload)
	}
}

fn parse_server_exception(endpoint: &str, content_type: Option<&str>, body: &[u8]) -> Option<ServerException> {
	let v = decode_payload_value(content_type, body).ok()?;
	let name = v
		.get("code")
		.or_else(|| v.get("className"))?
		.as_str()?;
	Some(match name {
		"RefreshTokenExpiredException" => ServerException::RefreshTokenExpired,
		"RefreshTokenNotFoundException" => ServerException::RefreshTokenNotFound,
		"RefreshTokenMalformedException" => ServerException::RefreshTokenMalformed,
		"RefreshTokenInvalidSecretException" => ServerException::RefreshTokenInvalidSecret,
		"TaxRulesUnavailableException" => ServerException::TaxRulesUnavailable,
		"FxRateUnavailableException" => ServerException::FxRateUnavailable,
		"JournalDraftChangedException" => ServerException::JournalDraftChanged,
		"WalletPreviewRateLimitedException" => ServerException::WalletPreviewRateLimited,
		"EntitlementRequiredException" => ServerException::EntitlementRequired,
		"BillingRailUnavailableException" => ServerException::BillingRailUnavailable,
		"BillingProviderException" => ServerException::BillingProvider,
		"BillingPaymentPendingException" => ServerException::BillingPaymentPending,
		"BillingPaymentInProgressException" => ServerException::BillingPaymentInProgress,
		"WalletProviderException" => ServerException::WalletProvider,
		"AgentAllowanceExhaustedException" | "AgentProviderUnavailableException" | "AgentProviderException" => {
			ServerException::Guide(guide::problem(name, v.get("message").and_then(serde_json::Value::as_str)))
		}
		"StateError" if endpoint == "agent" => ServerException::Guide(guide::GuideProblem::TurnIncomplete),
		"ReauthenticationRequiredException" => ServerException::ReauthenticationRequired,
		"PaymentInProgressException" => ServerException::PaymentInProgress,
		"SelfServeDeletionUnavailableException" => ServerException::SelfServeDeletionUnavailable,
		"PasswordResetException" => {
			let reason = v.get("data").unwrap_or(&v).get("reason");
			let reason = reason
				.and_then(|reason| PasswordResetReason::deserialize(reason).ok())
				.unwrap_or(PasswordResetReason::Unknown);
			ServerException::PasswordReset(reason)
		}
		"ValidationException" if endpoint == "tax" => v.get("message").and_then(serde_json::Value::as_str)
			.and_then(tax::write_problem)
			.map(ServerException::TaxWrite)
			.unwrap_or(ServerException::Validation),
		"ValidationException" if endpoint == "agent" => v.get("message").and_then(serde_json::Value::as_str)
			.and_then(guide::validation_problem)
			.map(ServerException::Guide)
			.unwrap_or(ServerException::Validation),
		"ValidationException" if endpoint == "entity" => v.get("reason").and_then(serde_json::Value::as_str)
			.and_then(household::CountryProblem::recognize)
			.map(ServerException::Country)
			.unwrap_or(ServerException::Validation),
		"ValidationException" => ServerException::Validation,
		"NotFoundException" => ServerException::NotFound,
		"ForbiddenException" => ServerException::Forbidden,
		"AuthenticationRequiredException" => ServerException::AuthenticationRequired,
		_ => ServerException::Other,
	})
}

#[cfg(test)]
mod tests {
	use super::Client;
	use super::Environment;
	use super::LOCAL_API_URL;
	use super::PRODUCTION_API_ORIGIN;
	use super::PRODUCTION_API_URL;
	use super::WireFormat;

	fn manifest_array(manifest: &str, section_header: &str, key: &str) -> Vec<String> {
		let mut section = "";
		for line in manifest.lines() {
			let line = line.trim();
			if line.starts_with('[') && line.ends_with(']') {
				section = line;
				continue;
			}
			if section == section_header {
				if let Some(value) = line
					.strip_prefix(key)
					.and_then(|rest| rest.trim_start().strip_prefix('='))
				{
					let entries = value
						.trim()
						.strip_prefix('[')
						.and_then(|rest| rest.strip_suffix(']'))
						.expect("manifest array");
					return entries
						.split(',')
						.map(|entry| entry.trim().trim_matches('"').to_owned())
						.collect();
				}
			}
		}
		panic!("missing {key} in {section_header}");
	}

	#[test]
	fn deployment_urls_match_app_defaults_and_normalize_overrides() {
		let dev = Client::new(Environment::Dev, None).unwrap();
		assert_eq!(dev.base_url.as_str(), LOCAL_API_URL);
		assert_eq!(dev.wire_format(), WireFormat::Lkw);

		let prod = Client::new_json(Environment::Prod, Some("")).unwrap();
		assert_eq!(prod.base_url.as_str(), PRODUCTION_API_URL);
		assert_eq!(prod.base_url.origin(), PRODUCTION_API_ORIGIN);
		assert_eq!(prod.wire_format(), WireFormat::Json);

		assert_eq!(
			Client::new(Environment::Dev, Some(" https://example.test/api "))
				.unwrap()
				.base_url
				.as_str(),
			"https://example.test/api/"
		);
		assert!(Client::new(Environment::Prod, Some("https://user:secret@example.test")).is_err());
	}

	#[test]
	fn manifest_http_origins_track_the_client_deployment_defaults() {
		let manifest = include_str!("../../../leptoskit.toml");
		let prod = Client::new(Environment::Prod, None).unwrap();
		let production = prod.base_url.origin();

		assert_eq!(production, PRODUCTION_API_ORIGIN);
		assert_eq!(
			manifest_array(manifest, "[native.plugin-options.http]", "origins"),
			vec![production.to_owned()]
		);
		assert_eq!(
			manifest_array(manifest, "[extension]", "host_permissions"),
			vec![format!("{production}/*")]
		);
	}
}
