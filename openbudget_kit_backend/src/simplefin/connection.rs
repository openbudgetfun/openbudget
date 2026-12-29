//! A pasted setup token becomes banks that keep themselves up to date.
//!
//! - [`held`] lets one reader at a time have a connection, counts what it
//!   asks the provider, and seals the address the banks are read at.
//! - [`read`] saves what the provider has, on a schedule and when asked.
//! - [`leave`] lets a connection go.
//!
//! What the transactions become is `crate::api::bank_feed`'s to decide, and
//! nothing reaches an account before the person has said where it goes.
//!
//! # Claiming a token
//!
//! A token works once, and the address it is exchanged for cannot be fetched
//! again. So `connect` first writes a row under the token's digest, which a
//! second request with the same token runs into, and claims only then. A
//! claim that fails takes the row with it. One that worked is sealed and
//! saved even if the person has closed the page by then.

mod held;
mod leave;
mod read;
#[cfg(test)]
mod tests;

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::DateTime;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_api::BankLinkHealth;
use openbudget_api::SimplefinConnection as Wire;
use openbudget_api::SimplefinOffer;
use openbudget_api::SimplefinProblem;
use openbudget_api::SimplefinProblemKind as ProblemKind;
use openbudget_api::SimplefinStatus;
use openbudget_db::BankEntry;
use openbudget_db::BankFeed;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::SimplefinConnection;
use openbudget_db::SimplefinTrouble;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

use self::held::Held;
pub(crate) use self::leave::release_person;
use self::read::Read;
pub(crate) use self::read::spawn_background;
use super::SimplefinError;
use super::client::Client;
use super::history::DAILY_REQUESTS;
use crate::BackendState;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;
use crate::secret_box;

type Result<T> = std::result::Result<T, ApiError>;
type Day = DateTime<Utc>;
type User = Id<AuthAccount>;

/// The setting with the key that seals the addresses, and nothing else.
const TOKEN_KEY: &str = "SIMPLEFIN_TOKEN_ENCRYPTION_KEY";

const CLAIMING: &str = "claiming";
const READING: &str = "reading";
const LINKED: &str = "linked";
const LAPSED: &str = "lapsed";
const ENDED: &str = "ended";

/// The most connections one person can have in a budget.
const MOST: u64 = 10;

/// The step waits are made of.
const PAUSE: std::time::Duration =
	std::time::Duration::from_millis(if cfg!(test) { 5 } else { 1000 });

/// The longest "Update now" waits for a read that was already going.
const PATIENCE: u32 = 60;

const BUSY: &str = "This connection is being updated. Try again in a moment.";
const UNSAVED: &str = "The bank connection could not be saved, and this setup token is now used up. Switch it off at \
	the provider, then create a new one.";
const SPENT_TODAY: &str = "OpenBudget has asked this provider as often as it can today. It updates by itself again \
	tomorrow.";

fn invalid(message: impl Into<String>) -> ApiError {
	ApiError::validation(message)
}

impl From<SimplefinError> for ApiError {
	fn from(error: SimplefinError) -> Self {
		invalid(error.to_string())
	}
}

fn id<T>(args: &Value, key: &str) -> Result<Id<T>> {
	parse_id(args[key].as_str().unwrap_or_default(), key)
}

/// The server's settings for setup tokens, and the way to the providers.
#[derive(Clone)]
pub(super) struct Config {
	client: Client,
	key: String,
}

impl Config {
	/// # Errors
	///
	/// `Off` when a setting is missing, and `InvalidSetting` when one is
	/// wrong.
	fn load(state: &BackendState) -> std::result::Result<Self, SimplefinError> {
		let key = state.secret(TOKEN_KEY).ok_or(SimplefinError::Off)?;
		Self::new(Client::load(state)?, key)
	}

	fn new(client: Client, key: String) -> std::result::Result<Self, SimplefinError> {
		// Found out here rather than once a token is spent.
		secret_box::seal("", &key).map_err(|_| SimplefinError::InvalidSetting)?;
		Ok(Self { client, key })
	}
}

/// Dispatches the authenticated `simplefin` methods.
///
/// # Errors
///
/// `AuthenticationRequiredException` without a session, `NotFoundException`
/// for a connection the person cannot see, and `ValidationException` for
/// one that cannot be made or read.
pub(crate) async fn dispatch(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response> {
	let user = state.authenticate(headers).await?;
	let args: Value = decode_body(headers, body)?;
	let config = Config::load(state).ok();
	let answer = handle(state, config.as_ref(), user, method, &args).await?;
	if method == "connect"
		&& let Some(config) = config
	{
		// Two years can take minutes, so the person is not kept waiting.
		let (state, id) = (state.clone(), id::<SimplefinConnection>(&answer, "id")?);
		tokio::spawn(async move { read::read(&state, &config, id).await.map(drop) });
	}
	Ok(encode_response(WireFormat::negotiate(headers), &answer))
}

async fn handle(
	state: &BackendState,
	config: Option<&Config>,
	user: User,
	method: &str,
	args: &Value,
) -> Result<Value> {
	match method {
		"offer" => offer(state, config, user, args).await,
		"connect" => {
			connect(
				state,
				config.ok_or(SimplefinError::Off)?,
				user,
				id::<Entity>(args, "entityId")?,
				args,
			)
			.await
		}
		"connections" => connections(state, user, args).await,
		"sync" => {
			let row = connection(state, user, args).await?;
			sync(state, config.ok_or(SimplefinError::Off)?, user, row).await
		}
		"disconnect" => {
			let row = connection(state, user, args).await?;
			let (entity, _) = state
				.require_entity(user, row.entity_id, RoleLevel::Editor)
				.await?;
			if row.user_id != user && entity.owner_id != user {
				return Err(ApiError::forbidden(
					"Only the person who connected this bank can disconnect it.",
				));
			}
			leave::disconnect(state, user, &row).await?;
			Ok(Value::Null)
		}
		_ => {
			Err(ApiError::not_found(format!(
				"Unknown endpoint: /simplefin/{method}"
			)))
		}
	}
}

/// Whether the person can paste a token for the budget, and whose.
async fn offer(
	state: &BackendState,
	config: Option<&Config>,
	user: User,
	args: &Value,
) -> Result<Value> {
	let entity = id::<Entity>(args, "entityId")?;
	state
		.require_entity(user, entity, RoleLevel::Viewer)
		.await?;
	let editor = state
		.require_entity(user, entity, RoleLevel::Editor)
		.await
		.is_ok();
	Ok(json!(SimplefinOffer {
		available: editor && config.is_some(),
		hosts: config.map_or_else(Vec::new, |config| config.client.hosts().to_vec()),
	}))
}

/// Spends the pasted token on a new connection, or on the person's own
/// `connectionId`, which keeps its accounts and goes on from what it has.
async fn connect(
	state: &BackendState,
	config: &Config,
	user: User,
	entity: Id<Entity>,
	args: &Value,
) -> Result<Value> {
	let (entity, _) = state
		.require_entity(user, entity, RoleLevel::Editor)
		.await?;
	if entity.archived_at.is_some() {
		return Err(invalid("An archived entity rejects imports"));
	}
	let token = args["token"].as_str().unwrap_or_default().to_owned();
	let hash = config.client.token_hash(&token)?;
	if let Some(row) = claimed(state, &hash).await? {
		return again(state, user, entity.id, row).await;
	}
	let mine =
		SimplefinConnection::query().filter(|c| c.user_id.eq(user) & c.entity_id.eq(entity.id));
	let held = if args["connectionId"].is_null() {
		if mine.count(&state.db).await? >= MOST {
			return Err(invalid(format!(
				"A budget can have {MOST} connections like this one. Disconnect one first."
			)));
		}
		match Held::reserve(&state.db, entity.id, user, hash.clone()).await {
			Ok(held) => held,
			// Sent twice at once: the other request has it.
			Err(error) => {
				return match claimed(state, &hash).await? {
					Some(row) => again(state, user, entity.id, row).await,
					None => Err(error.into()),
				};
			}
		}
	} else {
		let asked = id::<SimplefinConnection>(args, "connectionId")?;
		let known = mine.filter(|c| c.id.eq(asked) & c.status.ne(CLAIMING.to_owned()));
		if !known.exists(&state.db).await? {
			return Err(ApiError::not_found("Bank connection not found."));
		}
		Held::take(&state.db, asked)
			.await
			.ok()
			.flatten()
			.ok_or_else(|| invalid(BUSY))?
	};
	let id = held.row.id;
	// On a task of its own, which goes on when the person closes the page.
	let (db, config) = (state.db.clone(), config.clone());
	let claim = tokio::spawn(async move {
		match config.client.claim(&token).await {
			Ok(access) => {
				held.keep(&db, &config, &access, hash)
					.await
					.map_err(|_| invalid(UNSAVED))
			}
			Err(error) => {
				held.give_up(&db).await;
				Err(error.into())
			}
		}
	});
	claim
		.await
		.map_err(|_| ApiError::from(SimplefinError::ClaimInterrupted))??;
	shown(state, user, id).await
}

/// The connection that was made or renewed with the token `hash` is of.
async fn claimed(state: &BackendState, hash: &str) -> Result<Option<SimplefinConnection>> {
	Ok(SimplefinConnection::query()
		.filter(|c| c.token_hash.eq(hash.to_owned()))
		.first(&state.db)
		.await?)
}

/// Answers a token that was sent before without claiming it again: with the
/// connection it made, when that is this person's.
async fn again(
	state: &BackendState,
	user: User,
	entity: Id<Entity>,
	row: SimplefinConnection,
) -> Result<Value> {
	if row.user_id != user || row.entity_id != entity {
		return Err(SimplefinError::TokenUsed.into());
	}
	match row.status.as_str() {
		CLAIMING if row.lease_until > Some(leptoskit_db::now()) => Err(invalid(BUSY)),
		CLAIMING => Err(SimplefinError::ClaimInterrupted.into()),
		ENDED => Err(SimplefinError::TokenUsed.into()),
		_ => Ok(json!(wire(state, user, row).await?)),
	}
}

/// The connection `args` name, when `user` may edit its budget.
async fn connection(state: &BackendState, user: User, args: &Value) -> Result<SimplefinConnection> {
	let row = find(state, id::<SimplefinConnection>(args, "connectionId")?).await?;
	state
		.require_entity(user, row.entity_id, RoleLevel::Editor)
		.await?;
	Ok(row)
}

async fn find(state: &BackendState, id: Id<SimplefinConnection>) -> Result<SimplefinConnection> {
	SimplefinConnection::query()
		.filter(|c| c.id.eq(id) & c.status.ne(CLAIMING.to_owned()))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Bank connection not found."))
}

async fn connections(state: &BackendState, user: User, args: &Value) -> Result<Value> {
	let entity = id::<Entity>(args, "entityId")?;
	state
		.require_entity(user, entity, RoleLevel::Viewer)
		.await?;
	let mut shown = Vec::new();
	for row in SimplefinConnection::query()
		.filter(|c| c.entity_id.eq(entity) & c.status.ne(CLAIMING.to_owned()))
		.order_by(|c| c.created_at.asc())
		.all(&state.db)
		.await?
	{
		shown.push(wire(state, user, row).await?);
	}
	Ok(json!(shown))
}

/// Reads the provider now, or waits for the read that is already going, so
/// that what the person sees next is up to date.
async fn sync(
	state: &BackendState,
	config: &Config,
	user: User,
	row: SimplefinConnection,
) -> Result<Value> {
	if row.status == ENDED {
		return Err(SimplefinError::Reconnect.into());
	}
	let asked = leptoskit_db::now();
	if held::made(&row, asked) >= DAILY_REQUESTS {
		return Err(invalid(SPENT_TODAY));
	}
	for _ in 0..PATIENCE {
		match read::read(state, config, row.id).await? {
			Read::Busy => tokio::time::sleep(PAUSE).await,
			Read::Failed => return Err(SimplefinError::Unreachable.into()),
			Read::Lapsed => return Err(SimplefinError::SubscriptionLapsed.into()),
			Read::Waiting | Read::Ended => break,
			// It may have finished a read that began before, and then what is
			// new is still to come.
			Read::Done => {}
		}
		if find(state, row.id).await?.last_synced_at >= Some(asked) {
			break;
		}
	}
	shown(state, user, row.id).await
}

/// How a connection is doing, as every bank account's own is described. What
/// stands in the way of one of its banks is in its `problems`.
pub(crate) fn health(row: &SimplefinConnection) -> BankLinkHealth {
	match row.status.as_str() {
		CLAIMING | READING => BankLinkHealth::Waiting,
		LINKED if row.failing => BankLinkHealth::Failing,
		LINKED => BankLinkHealth::Working,
		// It goes on by itself once the person has paid the provider.
		LAPSED => BankLinkHealth::Failing,
		_ => BankLinkHealth::Ended,
	}
}

/// `sync`, for a connection known by its id alone.
///
/// # Errors
///
/// As `sync`: `ValidationException` when access has ended, today's requests
/// are spent, or the provider could not be reached.
pub(crate) async fn read_again(state: &BackendState, user: User, id: Uuid) -> Result<()> {
	let config = Config::load(state).ok();
	let args = json!({"connectionId": id});
	handle(state, config.as_ref(), user, "sync", &args)
		.await
		.map(drop)
}

async fn shown(state: &BackendState, user: User, id: Id<SimplefinConnection>) -> Result<Value> {
	Ok(json!(wire(state, user, find(state, id).await?).await?))
}

fn iso(at: Day) -> String {
	at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// The bank accounts seen through the connection `id`.
async fn feeds(
	db: &openbudget_db::Db,
	id: Id<SimplefinConnection>,
) -> std::result::Result<Vec<BankFeed>, openbudget_db::DbError> {
	BankFeed::query()
		.filter(|f| f.connection_id.eq(Some(id.uuid())))
		.order_by(|f| f.created_at.asc())
		.all(db)
		.await
}

async fn wire(state: &BackendState, user: User, row: SimplefinConnection) -> Result<Wire> {
	let feeds = feeds(&state.db, row.id).await?;
	let transactions = if feeds.is_empty() {
		0
	} else {
		BankEntry::query()
			.filter(|b| {
				b.feed_id
					.in_list(feeds.iter().map(|f| f.id).collect::<Vec<_>>())
			})
			.count(&state.db)
			.await?
	};
	// An account the person wants nothing from may go missing unmentioned.
	let unwanted = |trouble: &SimplefinTrouble| {
		json!(ProblemKind::Missing) == json!(trouble.kind)
			&& feeds
				.iter()
				.any(|f| f.state == "ignored" && read::is_about(trouble, f))
	};
	let left = DAILY_REQUESTS.saturating_sub(held::made(&row, leptoskit_db::now()));
	Ok(Wire {
		id: row.id.to_string(),
		entity_id: row.entity_id.to_string(),
		status: match row.status.as_str() {
			READING => SimplefinStatus::Reading,
			LINKED => SimplefinStatus::Linked,
			LAPSED => SimplefinStatus::Lapsed,
			_ => SimplefinStatus::Ended,
		},
		mine: row.user_id == user,
		transactions: transactions as i64,
		problems: row
			.problems
			.0
			.into_iter()
			.filter(|trouble| !unwanted(trouble))
			.map(problem)
			.collect(),
		host: row.host,
		failing: row.failing,
		requests_left: left.into(),
		last_synced_at: row.last_synced_at.map(iso),
		next_sync_at: row.next_at.map(iso),
		created_at: iso(row.created_at),
	})
}

fn problem(trouble: SimplefinTrouble) -> SimplefinProblem {
	SimplefinProblem {
		kind: serde_json::from_value(json!(trouble.kind)).unwrap_or(ProblemKind::Other),
		name: trouble.name,
		message: trouble.message,
	}
}
