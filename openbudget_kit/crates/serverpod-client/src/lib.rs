//! Typed HTTP client for OpenBudget's Serverpod 4 endpoints.
//!
//! Credentials are owned by the caller: persist them securely, replace them after
//! refresh, and remove them after logout. No credential is stored globally.

pub mod document;
pub mod invoice;
pub mod ledger;
pub mod receipt;

mod accounts;
mod agent_connections;
mod budget_structure;
mod data_import;
mod goals;
mod imagine;
mod members;
mod notices;
mod payee;
mod private_ai;
mod proposals;
mod purchase;
mod recurring;
mod register;
mod wallet;
use std::fmt;

pub use accounts::*;
pub use agent_connections::*;
pub use budget_structure::CreateEnvelope;
pub use budget_structure::UpdateEnvelope;
pub use data_import::*;
pub use goals::*;
pub use imagine::*;
pub use members::*;
pub use notices::*;
pub use payee::Payee;
pub use private_ai::*;
pub use proposals::*;
pub use purchase::*;
pub use recurring::*;
pub use register::*;
use serde::Deserialize;
use serde::Serialize;
use serde::de::DeserializeOwned;
use url::Url;
pub use wallet::*;

/// Default deployment to use when no API URL override is supplied.
#[derive(Clone, Copy, Debug)]
pub enum Environment {
	Dev,
	Prod,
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

/// Safe, recognized Serverpod exception identifiers; arbitrary server text is
/// never copied into errors or logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ServerException {
	RefreshTokenExpired,
	RefreshTokenNotFound,
	RefreshTokenMalformed,
	RefreshTokenInvalidSecret,
	FxRateUnavailable,
	JournalDraftChanged,
	/// More wallet previews than the server allows in an hour.
	WalletPreviewRateLimited,
	PasswordReset(PasswordResetReason),
	Validation,
	NotFound,
	Forbidden,
	AuthenticationRequired,
	Other,
}

/// The identity provider's reason for rejecting a password reset step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PasswordResetReason {
	Expired,
	Invalid,
	PolicyViolation,
	TooManyAttempts,
	#[serde(other)]
	Unknown,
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
	pub country_code: String,
	pub base_currency_code: String,
	pub time_zone: String,
	pub accounting_mode: String,
	pub fiscal_year_end_month: i32,
	pub fiscal_year_end_day: i32,
	pub include_in_net_worth: bool,
	pub linked_personal_entity_id: Option<String>,
	pub sort_order: i32,
	pub archived_at: Option<String>,
	pub created_at: String,
	pub updated_at: String,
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

/// An absolute monthly allocation in the entity's base minor units.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", tag = "__className__")]
pub struct AllocationInput {
	pub envelope_id: String,
	/// Zero removes the stored allocation; negative amounts are allowed.
	pub allocated_minor: i64,
}

/// A Plan group, called a category by Serverpod.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Category {
	pub id: Option<String>,
	pub entity_id: String,
	pub name: String,
	pub sort_order: i32,
	pub is_hidden: bool,
	pub created_at: String,
	pub updated_at: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvelopeMonth {
	pub envelope: Envelope,
	pub goal: Option<EnvelopeGoal>,
	pub carryover_minor: i64,
	pub allocated_minor: i64,
	pub activity_minor: i64,
	pub available_minor: i64,
	pub goal_underfunded_minor: i64,
}

/// A Plan category, called an envelope by Serverpod.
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
	pub default_ledger_account_id: Option<String>,
	pub is_hidden: bool,
	pub created_at: String,
	pub updated_at: String,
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
	pub created_at: String,
	pub updated_at: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EnvelopeGoalKind {
	TargetBalance,
	MonthlyFunding,
	TargetByDate,
}

/// One month's budget figures in the entity's base currency, also used by Reflect.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetSummary {
	pub month: i32,
	pub income_minor: i64,
	pub uncategorized_minor: i64,
	pub fx_difference_minor: i64,
	pub allocated_minor: i64,
	pub activity_minor: i64,
	pub overspent_last_month_minor: i64,
	pub assigned_in_future_minor: i64,
	pub ready_to_assign_minor: i64,
	pub available_minor: i64,
}

/// The grouping names accepted by the Serverpod spending report.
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
	pub inflow_minor: i64,
	pub transaction_count: i64,
}

/// Conversation metadata returned by the agent endpoint.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentConversation {
	pub id: Option<String>,
	pub entity_id: String,
	pub title: String,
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
}

/// An independent client. Requests accept credentials explicitly to prevent
/// accidental sharing of one user's session with another server-side request.
#[derive(Clone)]
pub struct Client {
	base_url: Url,
	#[cfg(not(target_arch = "wasm32"))]
	http: reqwest::Client,
	#[cfg(target_arch = "wasm32")]
	http: leptoskit_plugin_http::Client,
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

	/// Uses the Flutter app's staging/production defaults and URL override rules.
	pub fn new(environment: Environment, override_url: Option<&str>) -> Result<Self, Error> {
		let fallback = match environment {
			Environment::Dev => "https://api-staging.openbudget.app/",
			Environment::Prod => "https://api.openbudget.app/",
		};
		let value = override_url
			.filter(|v| !v.is_empty())
			.unwrap_or(fallback)
			.trim();
		let mut base_url = Url::parse(value).map_err(|_| Error::InvalidUrl)?;
		if !matches!(base_url.scheme(), "http" | "https")
			|| base_url.host_str().is_none()
			|| !base_url.username().is_empty()
			|| base_url.password().is_some()
			|| base_url.query().is_some()
			|| base_url.fragment().is_some()
		{
			return Err(Error::InvalidUrl);
		}
		if !base_url.path().ends_with('/') {
			base_url.set_path(&format!("{}/", base_url.path()));
		}
		#[cfg(not(target_arch = "wasm32"))]
		let http = reqwest::Client::builder()
			.redirect(reqwest::redirect::Policy::none())
			.timeout(std::time::Duration::from_secs(180))
			.build()
			.map_err(|_| Error::Transport)?;
		#[cfg(target_arch = "wasm32")]
		let http = {
			let mut config =
				leptoskit_plugin_http::Config::new([base_url.origin().ascii_serialization()])
					.map_err(|_| Error::InvalidUrl)?;
			config.timeout = std::time::Duration::from_secs(180);
			// A browser sends a receipt upload straight from memory. The
			// server accepts up to 12 MB, so the old plugin default of 8 MB
			// must not decide this before the server does.
			config.max_body_bytes = receipt::MAX_RECEIPT_BYTES;
			leptoskit_plugin_http::Client::new(config).map_err(|_| Error::Transport)?
		};
		Ok(Self {
			base_url,
			http,
			#[cfg(all(target_arch = "wasm32", feature = "leptoskit-guest"))]
			guest: None,
		})
	}

	/// Connects the LeptosKit native guest HTTP bridge. The host must install
	/// the HTTP plugin and allow the selected API origin.
	#[cfg(all(target_arch = "wasm32", feature = "leptoskit-guest"))]
	pub fn new_guest(environment: Environment, override_url: Option<&str>) -> Result<Self, Error> {
		let mut client = Self::new(environment, override_url)?;
		client.guest = Some(
			leptoskit_plugin_http::guest::HttpClient::connect().map_err(|_| Error::Transport)?,
		);
		Ok(client)
	}

	/// Calls a Serverpod endpoint with JSON arguments and a typed response.
	/// Pass `None` for unauthenticated calls, including refresh.
	pub async fn call<A: Serialize + ?Sized, T: DeserializeOwned>(
		&self,
		endpoint: &str,
		method: &str,
		args: &A,
		token: Option<&str>,
	) -> Result<T, Error> {
		let bytes = self.request(endpoint, method, args, token).await?;
		serde_json::from_slice(&bytes).map_err(|_| Error::InvalidPayload)
	}

	async fn request<A: Serialize + ?Sized>(
		&self,
		endpoint: &str,
		method: &str,
		args: &A,
		token: Option<&str>,
	) -> Result<Vec<u8>, Error> {
		if endpoint.is_empty()
			|| method.is_empty()
			|| !endpoint
				.bytes()
				.all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'.')
			|| !method
				.bytes()
				.all(|c| c.is_ascii_alphanumeric() || c == b'_')
		{
			return Err(Error::InvalidUrl);
		}
		let url = self
			.base_url
			.join(&format!("{endpoint}/{method}"))
			.map_err(|_| Error::InvalidUrl)?;

		let payload = serde_json::to_vec(args).map_err(|_| Error::InvalidPayload)?;

		#[cfg(target_arch = "wasm32")]
		let (status, body) = {
			use leptoskit_plugin_http::Header;
			use leptoskit_plugin_http::Method;
			use leptoskit_plugin_http::Request;
			let mut headers = vec![Header {
				name: "content-type".into(),
				value: b"application/json".to_vec(),
			}];
			if let Some(token) = token {
				headers.push(Header {
					name: "authorization".into(),
					value: format!("Bearer {token}").into_bytes(),
				});
			}
			let request = Request {
				method: Method::Post,
				url: url.to_string(),
				headers,
				body: payload,
			};
			#[cfg(feature = "leptoskit-guest")]
			let response = if let Some(guest) = self.guest {
				guest.execute(request).await.map_err(|_| Error::Transport)?
			} else {
				self.http
					.execute(request)
					.await
					.map_err(|_| Error::Transport)?
			};
			#[cfg(not(feature = "leptoskit-guest"))]
			let response = self
				.http
				.execute(request)
				.await
				.map_err(|_| Error::Transport)?;
			(response.status, response.body)
		};
		#[cfg(not(target_arch = "wasm32"))]
		let (status, body) = {
			let mut request = self
				.http
				.post(url)
				.header("content-type", "application/json")
				.body(payload);
			if let Some(token) = token {
				request = request.bearer_auth(token);
			}
			let mut response = request.send().await.map_err(|_| Error::Transport)?;
			let status = response.status().as_u16();
			let mut body = Vec::new();
			while let Some(chunk) = response.chunk().await.map_err(|_| Error::Transport)? {
				if chunk.len() > 8 * 1024 * 1024 - body.len() {
					return Err(Error::InvalidPayload);
				}
				body.extend_from_slice(&chunk);
			}
			(status, body)
		};
		if status != 200 {
			let exception = serde_json::from_slice::<serde_json::Value>(&body)
				.ok()
				.and_then(|v| {
					let name = v
						.get("className")
						.or_else(|| v.get("__className__"))?
						.as_str()?;
					Some(match name {
						"serverpod_auth_core.RefreshTokenExpiredException" => {
							ServerException::RefreshTokenExpired
						}
						"serverpod_auth_core.RefreshTokenNotFoundException" => {
							ServerException::RefreshTokenNotFound
						}
						"serverpod_auth_core.RefreshTokenMalformedException" => {
							ServerException::RefreshTokenMalformed
						}
						"serverpod_auth_core.RefreshTokenInvalidSecretException" => {
							ServerException::RefreshTokenInvalidSecret
						}
						"FxRateUnavailableException" => ServerException::FxRateUnavailable,
						"JournalDraftChangedException" => ServerException::JournalDraftChanged,
						"WalletPreviewRateLimitedException" => {
							ServerException::WalletPreviewRateLimited
						}
						"serverpod_auth_idp.EmailAccountPasswordResetException" => {
							let reason = v.get("data").unwrap_or(&v).get("reason");
							let reason = reason
								.and_then(|reason| PasswordResetReason::deserialize(reason).ok())
								.unwrap_or(PasswordResetReason::Unknown);
							ServerException::PasswordReset(reason)
						}
						"ValidationException" => ServerException::Validation,
						"NotFoundException" => ServerException::NotFound,
						"ForbiddenException" => ServerException::Forbidden,
						"AuthenticationRequiredException" => {
							ServerException::AuthenticationRequired
						}
						_ => ServerException::Other,
					})
				});
			return Err(Error::Server { status, exception });
		}
		Ok(body)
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
		self.call(
			"emailIdp",
			"finishPasswordReset",
			&serde_json::json!({
				"finishPasswordResetToken": finish_password_reset_token, "newPassword": new_password,
			}),
			None,
		)
		.await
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

	pub async fn logout(&self, token: &str) -> Result<(), Error> {
		self.request(
			"serverpod_auth_core.status",
			"signOutDevice",
			&serde_json::json!({}),
			Some(token),
		)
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

#[cfg(test)]
mod tests {
	use super::Client;
	use super::Environment;

	#[test]
	fn deployment_urls_match_app_defaults_and_normalize_overrides() {
		assert_eq!(
			Client::new(Environment::Dev, None)
				.unwrap()
				.base_url
				.as_str(),
			"https://api-staging.openbudget.app/"
		);
		assert_eq!(
			Client::new(Environment::Prod, Some(""))
				.unwrap()
				.base_url
				.as_str(),
			"https://api.openbudget.app/"
		);
		assert_eq!(
			Client::new(Environment::Dev, Some(" https://example.test/api "))
				.unwrap()
				.base_url
				.as_str(),
			"https://example.test/api/"
		);
		assert!(Client::new(Environment::Prod, Some("https://user:secret@example.test")).is_err());
	}
}

/// Tax endpoint data is retained as Serverpod JSON so that jurisdiction-specific
/// fields and integer minor units survive unchanged.
pub mod tax {
	use serde::Deserialize;
	use serde_json::json;

	use super::Client;
	use super::Error;

	#[derive(Clone, Debug, Deserialize)]
	#[serde(rename_all = "camelCase")]
	pub struct Profile {
		pub entity_id: String,
		pub profile_json: String,
	}

	#[derive(Clone, Debug, Deserialize)]
	#[serde(rename_all = "camelCase")]
	pub struct Report {
		pub jurisdiction: String,
		pub start_year: i32,
		pub year_label: String,
		pub year_start: String,
		pub year_end: String,
		pub currency_code: String,
		pub total_liability_minor: i64,
		pub already_paid_minor: i64,
		pub balance_due_minor: i64,
		pub maturity: String,
		pub lines: Vec<ReportLine>,
		pub liabilities: Vec<Liability>,
		pub caveats: Vec<Caveat>,
		pub uncategorized_count: i64,
	}
	#[derive(Clone, Debug, Deserialize)]
	#[serde(rename_all = "camelCase")]
	pub struct ReportLine {
		pub label: String,
		pub amount_minor: i64,
		pub report_reference: Option<String>,
	}
	#[derive(Clone, Debug, Deserialize)]
	#[serde(rename_all = "camelCase")]
	pub struct Liability {
		pub label: String,
		pub amount_minor: i64,
	}
	#[derive(Clone, Debug, Deserialize)]
	pub struct Caveat {
		pub text: String,
		pub announced: bool,
	}

	impl Client {
		pub async fn tax_profile(
			&self,
			token: &str,
			entity_id: &str,
		) -> Result<Option<Profile>, Error> {
			let profile: Option<Profile> = self
				.call(
					"tax",
					"getProfile",
					&json!({"entityId": entity_id}),
					Some(token),
				)
				.await?;
			if profile
				.as_ref()
				.is_some_and(|profile| profile.entity_id != entity_id)
			{
				return Err(Error::InvalidPayload);
			}
			Ok(profile)
		}

		pub async fn save_tax_profile(
			&self,
			token: &str,
			entity_id: &str,
			jurisdiction: &str,
			entity_kind: &str,
			profile_json: &str,
		) -> Result<Profile, Error> {
			let profile: Profile = self.call("tax", "saveProfile", &json!({"entityId": entity_id, "jurisdiction": jurisdiction, "entityKind": entity_kind, "profileJson": profile_json}), Some(token)).await?;
			if profile.entity_id != entity_id {
				return Err(Error::InvalidPayload);
			}
			Ok(profile)
		}

		pub async fn tax_report(
			&self,
			token: &str,
			entity_id: &str,
			start_year: Option<i32>,
		) -> Result<Report, Error> {
			self.call(
				"tax",
				"getReport",
				&json!({"entityId": entity_id, "startYear": start_year}),
				Some(token),
			)
			.await
		}
	}
}

#[cfg(test)]
mod tax_wire_tests {
	#[test]
	fn profile_uses_serverpod_camel_case_and_preserves_json() {
		let profile: super::tax::Profile = serde_json::from_str(r#"{"__className__":"TaxProfileRecord","entityId":"entity-1","profileJson":"{\"jurisdiction\":\"GB\",\"entityKind\":\"company\",\"amount\":9007199254740993}"}"#).unwrap();
		assert_eq!(profile.entity_id, "entity-1");
		let answers: serde_json::Value = serde_json::from_str(&profile.profile_json).unwrap();
		assert_eq!(answers["amount"].as_i64(), Some(9_007_199_254_740_993));
	}
}
