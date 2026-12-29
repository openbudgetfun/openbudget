//! Authenticated bank linking and on-demand synchronization.
mod client;
mod import;
mod revoke;
#[cfg(test)]
mod tests;

use axum::Router;
use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use leptoskit_auth::Account as AuthAccount;
use openbudget_api::HostedLink;
use openbudget_api::PlaidConnection as Wire;
use openbudget_db::Account;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::NewPlaidConnection;
use openbudget_db::PlaidConnection;
use serde_json::Value;
use serde_json::json;

use self::client::Config;
use self::client::Provider;
use self::client::post;
use self::import::Request;
use crate::BackendState;
use crate::api::bank_feed::Intake;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;
use crate::secret_box;

fn invalid(message: impl Into<String>) -> ApiError {
	ApiError::validation(message)
}

const SYNC_FAILED: &str = "Plaid sync failed. Check the connection and try again.";

fn wire(row: PlaidConnection) -> Wire {
	Wire {
		id: row.id.to_string(),
		entity_id: row.entity_id.to_string(),
		plaid_item_id: row.plaid_item_id,
		plaid_institution_id: row.plaid_institution_id,
		institution_name: row.institution_name,
		sync_status: row.sync_status,
		skipped_rows: None,
		last_synced_at: row.last_synced_at.map(|d| d.to_rfc3339()),
		// Older rows can contain entire provider responses.
		last_sync_error: row.last_sync_error.map(|_| SYNC_FAILED.to_owned()),
		created_at: row.created_at.to_rfc3339(),
		updated_at: row.updated_at.to_rfc3339(),
	}
}

fn field<'a>(v: &'a Value, name: &str) -> Option<&'a str> {
	v.get(name)?
		.as_str()
		.map(str::trim)
		.filter(|s| !s.is_empty())
}

fn open(row: &PlaidConnection, key: &str) -> Result<String, ApiError> {
	let (Some(cipher), Some(nonce)) = (&row.access_token_ciphertext, &row.access_token_nonce)
	else {
		return Err(invalid(
			"The Plaid access token is missing from this connection.",
		));
	};
	secret_box::open(cipher, nonce, key)
		.map_err(|_| invalid("The stored secret could not be decrypted."))
}

/// Where Hosted Link sends the person when they finish or leave. The server
/// builds the address from its own origin; a client only names one of these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LinkReturn {
	/// The budget's Accounts page, which finishes on its bank sheet.
	Accounts,
	/// The money step of budget setup, before the budget's other parts exist.
	Setup,
}

impl LinkReturn {
	/// `returnTo` as sent; absent or null is the Accounts page, as before.
	fn from_args(args: &Value) -> Result<Self, ApiError> {
		match args.get("returnTo") {
			None | Some(Value::Null) => Ok(Self::Accounts),
			Some(Value::String(word)) if word == "accounts" => Ok(Self::Accounts),
			Some(Value::String(word)) if word == "setup" => Ok(Self::Setup),
			Some(_) => Err(invalid("returnTo must be accounts or setup.")),
		}
	}

	fn redirect(self, origin: &str, budget: Id<Entity>) -> String {
		match self {
			Self::Accounts => format!("{origin}/budgets/{budget}/accounts?sheet=bank-return"),
			Self::Setup => format!("{origin}/entities/create?step=money&bank=return"),
		}
	}
}

/// Whether bank linking can be offered. Budget setup asks before its budget
/// exists, so the budget is optional; when one is named, the caller must be
/// able to see it. With `countryCode`, linking must also cover that country.
async fn configured(
	state: &BackendState,
	user: Id<AuthAccount>,
	args: &Value,
) -> Result<bool, ApiError> {
	let country = match args.get("countryCode") {
		None | Some(Value::Null) => None,
		Some(Value::String(code))
			if code.len() == 2 && code.bytes().all(|b| b.is_ascii_alphabetic()) =>
		{
			Some(code.to_ascii_uppercase())
		}
		Some(_) => return Err(invalid("countryCode must be a two-letter country code.")),
	};
	if !args.get("entityId").is_none_or(Value::is_null) {
		let id = parse_id::<Entity>(field(args, "entityId").unwrap_or_default(), "entityId")?;
		state.require_entity(user, id, RoleLevel::Viewer).await?;
	}
	Ok(Config::load(state).is_ok_and(|config| {
		country.is_none_or(|code| {
			config
				.countries
				.iter()
				.any(|listed| listed.eq_ignore_ascii_case(&code))
		})
	}))
}

/// Collect only the owner's items before deleting budgets. Membership in a
/// shared budget does not give deletion authority over its bank feeds.
///
/// # Errors
/// Returns the database error if the ownership snapshot cannot be read.
pub async fn items_for_deletion(
	tx: &leptoskit_db::Tx,
	user: Id<AuthAccount>,
) -> Result<Vec<PlaidConnection>, openbudget_db::DbError> {
	let ids: Vec<_> = Entity::query()
		.filter(|e| e.owner_id.eq(user))
		.all(tx)
		.await?
		.into_iter()
		.map(|e| e.id)
		.collect();
	if ids.is_empty() {
		return Ok(Vec::new());
	}
	let rows = PlaidConnection::query()
		.filter(|p| p.entity_id.in_list(ids))
		.all(tx)
		.await?;
	for row in &rows {
		revoke::enqueue(tx, row).await?;
	}
	Ok(rows)
}

/// Queue a revocation for every bank item of `budgets` before they are
/// deleted in the same transaction; the caller already decided who may.
///
/// # Errors
/// Returns the database error if the items cannot be read or queued.
pub(crate) async fn items_for_budgets(
	tx: &leptoskit_db::Tx,
	budgets: &[Id<Entity>],
) -> Result<Vec<PlaidConnection>, openbudget_db::DbError> {
	if budgets.is_empty() {
		return Ok(Vec::new());
	}
	let rows = PlaidConnection::query()
		.filter(|p| p.entity_id.in_list(budgets.to_vec()))
		.all(tx)
		.await?;
	for row in &rows {
		revoke::enqueue(tx, row).await?;
	}
	Ok(rows)
}

/// Attempt the queued revocations only after the deletion commits.
pub async fn revoke_items(state: &BackendState, connections: &[PlaidConnection]) {
	if let Ok(config) = Config::load(state) {
		revoke::after_commit(&state.db, &config.http, &config.key, connections).await;
	} else if !connections.is_empty() {
		eprintln!("Plaid revocations deferred: configuration unavailable");
	}
}

/// Whether Plaid is set up here for banks in `country`.
pub(crate) fn covers(state: &BackendState, country: &str) -> bool {
	Config::load(state).is_ok_and(|config| {
		config
			.countries
			.iter()
			.any(|c| c.eq_ignore_ascii_case(country))
	})
}

/// Asks Plaid for anything new on the connection `id`.
///
/// # Errors
///
/// As the `syncConnection` route.
pub(crate) async fn read_again(
	state: &BackendState,
	user: Id<AuthAccount>,
	id: uuid::Uuid,
) -> Result<(), ApiError> {
	let args = json!({"connectionId": id});
	handle(state, user, "syncConnection", WireFormat::Json, args, None)
		.await
		.map(drop)
}

/// Dispatches authenticated POST requests. Unknown connection ids and access
/// refusals are resolved before any provider configuration or token lookup.
pub async fn dispatch(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response, ApiError> {
	let user = state.authenticate(headers).await?;
	let args: Value = decode_body(headers, body)?;
	handle(
		state,
		user,
		method,
		WireFormat::negotiate(headers),
		args,
		None,
	)
	.await
	.map_err(|error| {
		if error.status.is_server_error() {
			ApiError::internal("Bank connection request failed.")
		} else {
			error
		}
	})
}

async fn handle(
	state: &BackendState,
	user: Id<AuthAccount>,
	method: &str,
	fmt: WireFormat,
	args: Value,
	fake: Option<&dyn Provider>,
) -> Result<Response, ApiError> {
	let db = &state.db;
	if matches!(method, "syncConnection" | "removeConnection") {
		let id = parse_id::<PlaidConnection>(
			field(&args, "connectionId").unwrap_or_default(),
			"connectionId",
		)?;
		let row = PlaidConnection::query()
			.filter(|r| r.id.eq(id))
			.first(db)
			.await?
			.ok_or_else(|| ApiError::not_found("Plaid connection not found."))?;
		let (entity, _) = state
			.require_entity(user, row.entity_id, RoleLevel::Editor)
			.await?;
		let config = Config::load(state)?;
		let provider = fake.unwrap_or(&config.http);
		if method == "removeConnection" {
			let mut intake = Intake::begin(state, user, entity.id).await?;
			let row = PlaidConnection::query()
				.filter(|r| r.id.eq(id) & r.entity_id.eq(entity.id))
				.one(intake.tx())
				.await?;
			Account::update()
				.filter(|a| a.entity_id.eq(entity.id) & a.plaid_connection_id.eq(Some(id)))
				.set(|a| a.plaid_connection_id, None::<Id<PlaidConnection>>)
				.run(intake.tx())
				.await?;
			intake.disconnect(id.uuid()).await?;
			revoke::enqueue(intake.tx(), &row).await?;
			PlaidConnection::query()
				.filter(|r| r.id.eq(id) & r.entity_id.eq(entity.id))
				.delete(intake.tx())
				.await?;
			intake.finish(state).await?;
			revoke::after_commit(db, provider, &config.key, &[row]).await;
			return Ok(encode_response(fmt, &()));
		}
		let request = Request {
			user,
			account: None,
		};
		let updated = sync(state, provider, &config, &entity, row, request).await?;
		return Ok(encode_response(fmt, &updated));
	}
	if method == "configured" {
		return Ok(encode_response(fmt, &configured(state, user, &args).await?));
	}
	if !matches!(
		method,
		"listConnections"
			| "createLinkToken"
			| "completeLink"
			| "exchangePublicToken"
			| "importSandboxAccounts"
	) {
		return Err(ApiError::not_found(format!(
			"Unknown endpoint: /plaid/{method}"
		)));
	}
	let id = parse_id::<Entity>(field(&args, "entityId").unwrap_or_default(), "entityId")?;
	let role = if method == "listConnections" {
		RoleLevel::Viewer
	} else {
		RoleLevel::Editor
	};
	let (entity, _) = state.require_entity(user, id, role).await?;
	if method == "listConnections" {
		let rows = PlaidConnection::query()
			.filter(|r| r.entity_id.eq(id))
			.order_by(|r| r.created_at.asc())
			.all(db)
			.await?;
		return Ok(encode_response(
			fmt,
			&rows.into_iter().map(wire).collect::<Vec<_>>(),
		));
	}
	if method == "exchangePublicToken" && field(&args, "publicToken").is_none() {
		return Err(invalid("Plaid public token is required."));
	}
	if entity.archived_at.is_some() {
		return Err(invalid("An archived entity rejects imports"));
	}
	// The account to update, when linking for one the person already has.
	// Checked before Plaid is asked for anything, so a wrong one costs no
	// link.
	let account = match field(&args, "accountId") {
		Some(raw) => {
			let account = parse_id::<Account>(raw, "accountId")?;
			if !Account::query()
				.filter(|a| a.id.eq(account) & a.entity_id.eq(id))
				.exists(db)
				.await?
			{
				return Err(ApiError::not_found("Account not found"));
			}
			Some(account)
		}
		None => None,
	};
	let config = Config::load(state)?;
	let provider = fake.unwrap_or(&config.http);
	let public = match method {
		"createLinkToken" => {
			let redirect = LinkReturn::from_args(&args)?.redirect(&state.public_origin, id);
			let request = json!({
				"client_name": "OpenBudget",
				"language": "en",
				"country_codes": config.countries,
				"products": config.products,
				"user": {"client_user_id": user.to_string()},
				"hosted_link": {"completion_redirect_uri": redirect, "url_lifetime_seconds": 1800}
			});
			let response: Value = post(provider, "/link/token/create", request).await?;
			let token = field(&response, "link_token")
				.ok_or_else(|| invalid("Plaid did not return a valid link token."))?;
			let url = field(&response, "hosted_link_url")
				.and_then(|s| url::Url::parse(s).ok())
				.filter(|u| {
					u.scheme() == "https"
						&& u.host_str()
							.is_some_and(|h| h.ends_with(".plaid.com") || h == "plaid.com")
				})
				.ok_or_else(|| invalid("Plaid did not return a valid Hosted Link URL."))?;
			let payload = json!([
				user.to_string(),
				id.to_string(),
				leptoskit_db::now().timestamp() + 1800,
				token
			]);
			let sealed = secret_box::seal(&payload.to_string(), &config.key)
				.map_err(|_| invalid("Unable to start Plaid Link."))?;
			return Ok(encode_response(
				fmt,
				&HostedLink {
					hosted_link_url: url.into(),
					continuation: format!("{}.{}", sealed.nonce, sealed.ciphertext),
				},
			));
		}
		"completeLink" => {
			let expired = || invalid("This Plaid Link session is invalid or expired.");
			let (nonce, cipher) = field(&args, "continuation")
				.and_then(|s| s.split_once('.'))
				.ok_or_else(expired)?;
			let payload = secret_box::open(cipher, nonce, &config.key).map_err(|_| expired())?;
			let (owner, budget, expiry, token): (String, String, i64, String) =
				serde_json::from_str(&payload).map_err(|_| expired())?;
			if owner != user.to_string()
				|| budget != id.to_string()
				|| expiry <= leptoskit_db::now().timestamp()
			{
				return Err(expired());
			}
			let result: Value =
				post(provider, "/link/token/get", json!({"link_token":token})).await?;
			result["link_sessions"]
				.as_array()
				.into_iter()
				.flatten()
				.rev()
				.find_map(|s| {
					s.pointer("/results/item_add_results/0/public_token")
						.or_else(|| s.pointer("/on_success/public_token"))
						.and_then(Value::as_str)
						.filter(|s| !s.is_empty())
				})
				.ok_or_else(|| invalid("Plaid Link has not completed."))?
				.to_owned()
		}
		"importSandboxAccounts" => {
			if !config.sandbox {
				return Err(invalid(
					"Plaid sandbox imports require the sandbox environment.",
				));
			}
			let request = json!({
				"initial_products": config.products,
				"institution_id": field(&args, "plaidInstitutionId").unwrap_or("ins_109508")
			});
			let result: Value = post(provider, "/sandbox/public_token/create", request).await?;
			field(&result, "public_token")
				.ok_or_else(|| invalid("Plaid sandbox did not return a public token."))?
				.to_owned()
		}
		_ => field(&args, "publicToken").unwrap_or_default().to_owned(),
	};
	let request = Request { user, account };
	let connection = exchange(state, provider, &config, &entity, &public, request).await?;
	Ok(encode_response(fmt, &connection))
}

async fn exchange(
	state: &BackendState,
	provider: &dyn Provider,
	config: &Config,
	entity: &Entity,
	public: &str,
	request: Request,
) -> Result<Wire, ApiError> {
	let result: Value = post(
		provider,
		"/item/public_token/exchange",
		json!({"public_token":public}),
	)
	.await?;
	let (Some(token), Some(item)) = (field(&result, "access_token"), field(&result, "item_id"))
	else {
		return Err(invalid(
			"Plaid exchange response was missing item credentials.",
		));
	};
	let sealed = secret_box::seal(token, &config.key)
		.map_err(|_| invalid("Unable to seal Plaid credentials."))?;
	let db = &state.db;
	let row = if let Some(mut existing) = PlaidConnection::query()
		.filter(|c| c.plaid_item_id.eq(item.to_owned()))
		.first(db)
		.await?
	{
		if existing.entity_id != entity.id {
			return Err(ApiError::forbidden(
				"This Plaid item belongs to another budget.",
			));
		}
		existing.access_token_ciphertext = Some(sealed.ciphertext);
		existing.access_token_nonce = Some(sealed.nonce);
		existing.sync_status = "pending".into();
		existing.last_sync_error = None;
		existing.save(db).await?;
		existing
	} else {
		NewPlaidConnection {
			entity_id: entity.id,
			plaid_item_id: item.into(),
			access_token_ciphertext: Some(sealed.ciphertext),
			access_token_nonce: Some(sealed.nonce),
			plaid_institution_id: None,
			institution_name: None,
			transactions_cursor: None,
			sync_status: "pending".into(),
			last_synced_at: None,
			last_sync_error: None,
		}
		.insert(db)
		.await?
	};
	sync(state, provider, config, entity, row, request).await
}

async fn sync(
	state: &BackendState,
	provider: &dyn Provider,
	config: &Config,
	entity: &Entity,
	row: PlaidConnection,
	request: Request,
) -> Result<Wire, ApiError> {
	let result = async {
		let token = open(&row, &config.key)?;
		let (saved, skipped) =
			import::refresh(state, provider, config, entity, &row, &token, request).await?;
		let mut response = wire(saved);
		response.skipped_rows = Some(skipped);
		Ok(response)
	}
	.await;
	if result.is_err() {
		// Never persist a provider body, SQL diagnostic, token or cursor.
		if let Ok(tx) = state.db.begin_serializable().await
			&& let Ok(Some(mut current)) = PlaidConnection::query()
				.filter(|r| r.id.eq(row.id))
				.first(&tx)
				.await && current.updated_at == row.updated_at
			&& current.access_token_nonce == row.access_token_nonce
		{
			current.sync_status = "failed".into();
			current.last_sync_error = Some(SYNC_FAILED.into());
			if current.save(&tx).await.is_ok() {
				let _ = tx.commit().await;
			}
		}
	}
	result
}

/// Hosted Link returns directly to the accounts screen.
pub fn router<S: Clone + Send + Sync + 'static>(_state: BackendState) -> Router<S> {
	Router::new()
}

/// Retry pending removals hourly. Account imports remain on demand.
pub fn spawn_background(state: &BackendState) {
	crate::background::start(
		state,
		crate::background::Job::new(
			"plaid-revoke-retry",
			std::time::Duration::from_secs(3600),
			std::time::Duration::from_secs(10 * 60),
			|state, _now| async move {
				// Without Plaid settings there is nothing to revoke.
				let Ok(config) = Config::load(&state) else {
					return Ok(crate::background::Report::default());
				};
				revoke::retry(&state.db, &config.http, &config.key)
					.await
					.map_err(|_| "database unavailable")?;
				Ok(crate::background::Report::default())
			},
		),
	);
}
