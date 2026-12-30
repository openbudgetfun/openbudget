//! A person's own Monzo, through a developer client they make for it.
//!
//! Monzo's API is free and is not for public apps: a client reaches only its
//! maker's account. So each person brings their own client ID and secret,
//! and nobody can link Monzo unless the server's `MONZO_ALLOWED_EMAILS`
//! names them.
//!
//! - [`client`] speaks to Monzo.
//! - [`held`] lets one reader at a time have a connection and its tokens.
//! - [`read`] waits for the approval and saves what Monzo has.
//! - [`leave`] logs out.
//!
//! What the transactions become is `crate::api::bank_feed`'s to decide.
//!
//! # Signing in
//!
//! 1. `start` seals the client's ID and secret, and answers the address at
//!    Monzo where the person signs in.
//! 2. Monzo sends their browser to [`RETURN_PATH`] on this server's origin,
//!    a page of the app, with a code and the `state` it was given.
//! 3. The app calls `complete` with both, as the person who is signed in to
//!    it. The `state` is random, is kept only as a digest, works once and
//!    for [`SIGN_IN`], and is good only for the person and the budget it was
//!    made for. So a link someone else made cannot put this person's bank in
//!    their budget.
//! 4. The person approves in the Monzo app, which [`read::watch`] waits for.
//!
//! A webhook only says that there is something to look at: its body is not
//! even read.

mod client;
mod held;
mod leave;
mod read;
#[cfg(test)]
mod tests;

use axum::Router;
use axum::body::Bytes;
use axum::extract::Path;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::response::Response;
use axum::routing::post;
use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use chrono::DateTime;
use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_api::BankLinkHealth;
use openbudget_api::MonzoConnection as Wire;
use openbudget_api::MonzoOffer;
use openbudget_api::MonzoSignIn;
use openbudget_api::MonzoStatus;
use openbudget_db::Account;
use openbudget_db::BankEntry;
use openbudget_db::BankFeed;
use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::MonzoConnection;
use openbudget_db::NewMonzoConnection;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

use self::client::Config;
use self::client::Fault;
use self::held::Held;
use self::held::Stop;
use self::read::Read;
use crate::BackendState;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;
use crate::background::Job;
use crate::background::Now;
use crate::background::Outcome;
use crate::background::Report;
use crate::secret_box;

pub(crate) use self::leave::after_commit;
pub(crate) use self::leave::enqueue_budget;
pub(crate) use self::leave::enqueue_person;
pub(crate) use self::read::day_in_london;

type Result<T> = std::result::Result<T, ApiError>;
type Day = DateTime<Utc>;
type User = Id<AuthAccount>;

/// The page of the app Monzo sends the person back to. Each developer client
/// is set up with it, so it cannot change.
pub(crate) const RETURN_PATH: &str = "/banks/monzo";

/// Where Monzo says there is something new, followed by a key of its own for
/// each connection.
const HOOK_PATH: &str = "/hooks/monzo";

const NEW: &str = "new";
const APPROVING: &str = "approving";
const READING: &str = "reading";
const LINKED: &str = "linked";
const ENDED: &str = "ended";

/// How long the person has to sign in at Monzo, which sends them an email.
const SIGN_IN: chrono::Duration = chrono::Duration::minutes(30);

/// How long a connection nobody finished keeps the client's secret.
const UNFINISHED: chrono::Duration = chrono::Duration::days(1);

/// How often each connection is read without being asked.
const EVERY: chrono::Duration = chrono::Duration::minutes(55);

/// How long one that could not be read is left before the next try.
const REST: chrono::Duration = chrono::Duration::minutes(5);

/// How long calls from Monzo are gathered before it is asked once.
const GATHER: chrono::Duration = chrono::Duration::seconds(5);

/// The step waits are made of.
const PAUSE: std::time::Duration =
	std::time::Duration::from_millis(if cfg!(test) { 5 } else { 1000 });

/// The longest "Update now" waits for a read that was already going.
const PATIENCE: u32 = 60;

const LONGEST: usize = 2048;

const UNAVAILABLE: &str = "Monzo is not available for this account.";
const NOT_CONFIDENTIAL: &str = "Monzo gave access that ends in a few hours. Set the client's confidentiality to \
	Confidential at developers.monzo.com, then connect again.";
const SPENT: &str = "This Monzo sign-in is no longer valid. Start again from OpenBudget.";
const RECONNECT: &str = "Reconnect Monzo to update this account.";
const ANOTHER: &str = "This Monzo is still connected through the client it has. Disconnect it, then connect with the \
	other one. Everything it brought stays.";
const FINISHING: &str = "A sign-in to Monzo is being finished. Try again in a moment.";

fn invalid(message: impl Into<String>) -> ApiError {
	ApiError::validation(message)
}

fn unavailable() -> ApiError {
	invalid(UNAVAILABLE)
}

fn id<T>(args: &Value, key: &str) -> Result<Id<T>> {
	parse_id(args[key].as_str().unwrap_or_default(), key)
}

/// A secret the person or Monzo gave, which is one word.
fn word<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
	args[key].as_str().map(str::trim).filter(|word| {
		!word.is_empty() && word.len() <= LONGEST && word.bytes().all(|b| b.is_ascii_graphic())
	})
}

/// More than 256 random bits, as they go in an address.
fn random() -> String {
	URL_SAFE_NO_PAD.encode(
		[
			Uuid::new_v4().into_bytes(),
			Uuid::new_v4().into_bytes(),
			Uuid::new_v4().into_bytes(),
		]
		.concat(),
	)
}

fn digest(secret: &str) -> String {
	BackendState::sha256_hex(secret.as_bytes())
}

/// Dispatches the authenticated `monzo` methods.
///
/// # Errors
///
/// `AuthenticationRequiredException` without a session, `NotFoundException`
/// for a connection the person cannot see, and `ValidationException` for
/// one that cannot be made, finished or read.
pub(crate) async fn dispatch(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response> {
	let user = state.authenticate(headers).await?;
	let args: Value = decode_body(headers, body)?;
	let answer = handle(state, user, method, &args).await?;
	if method == "complete" {
		// The approval can come while the app is in the background, so the
		// server waits for it itself.
		let (state, id) = (state.clone(), id::<MonzoConnection>(&answer, "id")?);
		tokio::spawn(async move {
			if let Ok(config) = Config::load(&state) {
				read::watch(&state, &config, id).await;
			}
		});
	}
	Ok(encode_response(WireFormat::negotiate(headers), &answer))
}

async fn handle(state: &BackendState, user: User, method: &str, args: &Value) -> Result<Value> {
	match method {
		"offer" => offer(state, user, args).await,
		"start" => start(state, user, args).await,
		"complete" => complete(state, user, args).await,
		"connections" => connections(state, user, args).await,
		"sync" => sync(state, user, args).await,
		"disconnect" => {
			let row = connection(state, user, args, RoleLevel::Editor).await?;
			let (entity, _) = state
				.require_entity(user, row.entity_id, RoleLevel::Editor)
				.await?;
			if row.user_id != user && entity.owner_id != user {
				return Err(ApiError::forbidden(
					"Only the person who connected Monzo can disconnect it.",
				));
			}
			leave::disconnect(state, user, &row).await?;
			Ok(Value::Null)
		}
		_ => Err(ApiError::not_found(format!(
			"Unknown endpoint: /monzo/{method}"
		))),
	}
}

/// Whether the person can link Monzo to the budget, and the address their
/// client must be made with.
async fn offer(state: &BackendState, user: User, args: &Value) -> Result<Value> {
	let entity = id::<Entity>(args, "entityId")?;
	state
		.require_entity(user, entity, RoleLevel::Viewer)
		.await?;
	Ok(json!(MonzoOffer {
		available: available(state, user, entity).await,
		redirect_url: back(state),
	}))
}

fn back(state: &BackendState) -> String {
	format!("{}{RETURN_PATH}", state.public_origin)
}

/// Keeps the person's client and answers where they sign in. With a
/// `connectionId` it is for connecting that one again, with the client it
/// has unless another is given. While it still has tokens it takes no other:
/// they only work with the client they were given to, so a mistyped one, or a
/// sign-in nobody finishes, would end a link that works.
async fn start(state: &BackendState, user: User, args: &Value) -> Result<Value> {
	let entity = id::<Entity>(args, "entityId")?;
	let (entity, _) = state
		.require_entity(user, entity, RoleLevel::Editor)
		.await?;
	if entity.archived_at.is_some() {
		return Err(invalid("An archived entity rejects imports"));
	}
	let config = Config::load(state)?;
	if !config.allows(state, user).await {
		return Err(unavailable());
	}
	let account = match args["accountId"].as_str() {
		Some(_) => {
			let account = id::<Account>(args, "accountId")?;
			let known = Account::query()
				.filter(|a| a.id.eq(account) & a.entity_id.eq(entity.id))
				.exists(&state.db)
				.await?;
			if !known {
				return Err(ApiError::not_found("Account not found"));
			}
			Some(account)
		}
		None => None,
	};
	let mine = MonzoConnection::query()
		.filter(|c| c.user_id.eq(user))
		.all(&state.db)
		.await?;
	let here = mine.iter().find(|c| c.entity_id == entity.id);
	let current = match args["connectionId"].as_str() {
		Some(_) => {
			let asked = id::<MonzoConnection>(args, "connectionId")?;
			Some(
				here.filter(|c| c.id == asked)
					.ok_or_else(|| ApiError::not_found("Monzo connection not found."))?,
			)
		}
		// One that was never finished starts over.
		None if here.is_some_and(|c| c.status != NEW) => {
			return Err(invalid(
				"Monzo is already connected to this budget. Reconnect it instead.",
			));
		}
		None => here,
	};
	let given = word(args, "clientId").zip(word(args, "clientSecret"));
	let kept = |row: &MonzoConnection| secret_box::Sealed {
		ciphertext: row.client_ciphertext.clone(),
		nonce: row.client_nonce.clone(),
	};
	let (sealed, replaces) = match (given, current) {
		(Some((client, secret)), Some(row)) if row.tokens_ciphertext.is_some() => {
			let same = held::unseal(&row.client_ciphertext, &row.client_nonce, &config.key)
				.is_ok_and(|has| has == (client.to_owned(), secret.to_owned()));
			if !same {
				return Err(invalid(ANOTHER));
			}
			(kept(row), false)
		}
		(Some((client, secret)), _) => {
			for other in mine
				.iter()
				.filter(|c| c.entity_id != entity.id && c.status != NEW)
			{
				// Monzo keeps one sign-in for each client, so the second
				// budget would end the first one's.
				if held::unseal(&other.client_ciphertext, &other.client_nonce, &config.key)
					.is_ok_and(|(id, _)| id == client)
				{
					return Err(invalid(
						"This Monzo client already updates another of your budgets. Make one more client for this budget.",
					));
				}
			}
			let sealed = held::seal(&(client.to_owned(), secret.to_owned()), &config.key)?;
			(sealed, true)
		}
		(None, Some(row)) if args["clientId"].is_null() && args["clientSecret"].is_null() => {
			(kept(row), false)
		}
		_ => {
			return Err(invalid(
				"Enter the client ID and client secret from developers.monzo.com.",
			));
		}
	};
	let (client, _) = held::unseal(&sealed.ciphertext, &sealed.nonce, &config.key)?;
	let (secret, until) = (random(), leptoskit_db::now() + SIGN_IN);
	let address = config.sign_in(&client, &back(state), &secret)?;
	let connection = if let Some(row) = current {
		// Only these: a read may be going on with the tokens it has.
		let mut to = MonzoConnection::update()
			.filter(|c| c.id.eq(row.id))
			.set(|c| c.sign_in_hash, Some(digest(&secret)))
			.set(|c| c.sign_in_until, Some(until))
			.set(|c| c.account_id, account);
		if replaces {
			// Not one a sign-in is being finished with, or just was.
			let now = leptoskit_db::now();
			to = to
				.filter(|c| {
					c.tokens_ciphertext.is_null()
						& (c.lease_until.is_null() | c.lease_until.lt(Some(now)))
				})
				.set(|c| c.client_ciphertext, sealed.ciphertext)
				.set(|c| c.client_nonce, sealed.nonce);
		}
		if to.run(&state.db).await? == 0 {
			return Err(invalid(FINISHING));
		}
		row.id
	} else {
		NewMonzoConnection {
			entity_id: entity.id,
			user_id: user,
			client_ciphertext: sealed.ciphertext,
			client_nonce: sealed.nonce,
			tokens_ciphertext: None,
			tokens_nonce: None,
			access_until: None,
			status: NEW.into(),
			partial: false,
			sign_in_hash: Some(digest(&secret)),
			sign_in_until: Some(until),
			approve_until: None,
			account_id: account,
			hook_hash: None,
			lease: None,
			lease_until: None,
			asked_at: None,
			last_synced_at: None,
			failing: false,
		}
		.insert(&state.db)
		.await?
		.id
	};
	Ok(json!(MonzoSignIn {
		connection_id: connection.to_string(),
		url: address,
		expires_at: iso(until),
	}))
}

/// Finishes a sign-in with what Monzo sent the person back with.
async fn complete(state: &BackendState, user: User, args: &Value) -> Result<Value> {
	let spent = || invalid(SPENT);
	let (Some(secret), Some(code)) = (word(args, "state"), word(args, "code")) else {
		return Err(spent());
	};
	let config = Config::load(state)?;
	if !config.allows(state, user).await {
		return Err(unavailable());
	}
	let taken = Held::sign_in(&state.db, user, &digest(secret))
		.await
		.map_err(|_| busy())?;
	let mut held = taken.ok_or_else(spent)?;
	let (id, entity) = (held.row.id, held.row.entity_id);
	let kept = async {
		state.require_entity(user, entity, RoleLevel::Editor).await?;
		let (client, client_secret) = held.client(&config)?;
		let back = back(state);
		let granted = config
			.grant(&[
				("grant_type", "authorization_code"),
				("client_id", &client),
				("client_secret", &client_secret),
				("redirect_uri", &back),
				("code", code),
			])
			.await
			.map_err(|fault| match fault {
				Fault::Unauthorized | Fault::Refused | Fault::Forbidden => Stop::Refused(invalid(
					"Monzo did not accept this sign-in. Check the client ID, client secret and redirect URL, then try again.",
				)),
				Fault::Down => Stop::Refused(busy()),
			})?;
		held.keep(state, &config, granted, true).await
	}
	.await;
	let _ = held.release(&state.db, |row| row).await;
	match kept {
		Ok(_) => shown(state, user, id).await,
		Err(Stop::Refused(error)) => Err(error),
		Err(Stop::Lost) => Err(spent()),
		Err(Stop::Left) => Err(ApiError::forbidden("Access denied.")),
		Err(_) => Err(busy()),
	}
}

fn busy() -> ApiError {
	invalid("Monzo could not be reached. Try again in a moment.")
}

/// The connection `args` name, when `user` has `role` in its budget.
async fn connection(
	state: &BackendState,
	user: User,
	args: &Value,
	role: RoleLevel,
) -> Result<MonzoConnection> {
	let id = id::<MonzoConnection>(args, "connectionId")?;
	let row = MonzoConnection::query()
		.filter(|c| c.id.eq(id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Monzo connection not found."))?;
	state.require_entity(user, row.entity_id, role).await?;
	Ok(row)
}

async fn connections(state: &BackendState, user: User, args: &Value) -> Result<Value> {
	let entity = id::<Entity>(args, "entityId")?;
	state
		.require_entity(user, entity, RoleLevel::Viewer)
		.await?;
	let mut shown = Vec::new();
	for row in MonzoConnection::query()
		.filter(|c| c.entity_id.eq(entity))
		.order_by(|c| c.created_at.asc())
		.all(&state.db)
		.await?
	{
		shown.push(wire(state, user, row).await?);
	}
	Ok(json!(shown))
}

/// Reads Monzo now, or waits for the read that is already going, so that
/// what the person sees next is up to date.
async fn sync(state: &BackendState, user: User, args: &Value) -> Result<Value> {
	let row = connection(state, user, args, RoleLevel::Editor).await?;
	let config = Config::load(state)?;
	if !config.allows(state, row.user_id).await {
		return Err(unavailable());
	}
	if matches!(row.status.as_str(), NEW | ENDED) {
		return Err(invalid(RECONNECT));
	}
	let asked = leptoskit_db::now();
	for _ in 0..PATIENCE {
		match read::read(state, &config, row.id).await? {
			Read::Busy => tokio::time::sleep(PAUSE).await,
			Read::Failed => return Err(busy()),
			Read::Done | Read::Waiting | Read::Ended => break,
		}
		let since = MonzoConnection::query()
			.filter(|c| c.id.eq(row.id) & c.last_synced_at.gte(Some(asked)))
			.exists(&state.db)
			.await?;
		if since {
			break;
		}
	}
	shown(state, user, row.id).await
}

/// How a connection is doing, as every bank account's own is described.
pub(crate) fn health(row: &MonzoConnection) -> BankLinkHealth {
	match row.status.as_str() {
		NEW | APPROVING | READING => BankLinkHealth::Waiting,
		LINKED if row.failing => BankLinkHealth::Failing,
		LINKED => BankLinkHealth::Working,
		_ => BankLinkHealth::Ended,
	}
}

/// Whether `user` can link Monzo to a budget here.
pub(crate) async fn available(state: &BackendState, user: User, entity: Id<Entity>) -> bool {
	let Ok(config) = Config::load(state) else {
		return false;
	};
	state
		.require_entity(user, entity, RoleLevel::Editor)
		.await
		.is_ok()
		&& config.allows(state, user).await
}

/// `sync`, for a connection known by its id alone.
///
/// # Errors
///
/// As `sync`: `ValidationException` when access has ended or Monzo could
/// not be reached.
pub(crate) async fn read_again(state: &BackendState, user: User, id: Uuid) -> Result<()> {
	sync(state, user, &json!({"connectionId": id}))
		.await
		.map(drop)
}

async fn shown(state: &BackendState, user: User, id: Id<MonzoConnection>) -> Result<Value> {
	let row = MonzoConnection::query()
		.filter(|c| c.id.eq(id))
		.first(&state.db)
		.await?
		.ok_or_else(|| ApiError::not_found("Monzo connection not found."))?;
	Ok(json!(wire(state, user, row).await?))
}

fn iso(at: Day) -> String {
	at.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

async fn wire(state: &BackendState, user: User, row: MonzoConnection) -> Result<Wire> {
	let feeds = BankFeed::query()
		.filter(|f| f.connection_id.eq(Some(row.id.uuid())))
		.all(&state.db)
		.await?
		.into_iter()
		.map(|f| f.id)
		.collect::<Vec<_>>();
	let transactions = if feeds.is_empty() {
		0
	} else {
		BankEntry::query()
			.filter(|b| b.feed_id.in_list(feeds))
			.count(&state.db)
			.await?
	};
	Ok(Wire {
		id: row.id.to_string(),
		entity_id: row.entity_id.to_string(),
		status: match row.status.as_str() {
			NEW => MonzoStatus::New,
			APPROVING => MonzoStatus::Approving,
			READING => MonzoStatus::Reading,
			LINKED => MonzoStatus::Linked,
			_ => MonzoStatus::Ended,
		},
		mine: row.user_id == user,
		transactions: transactions as i64,
		partial: row.partial,
		failing: row.failing,
		last_synced_at: row.last_synced_at.map(iso),
		created_at: iso(row.created_at),
	})
}

/// Where Monzo calls. Not under the app's own request checks: Monzo signs
/// nothing, so the key in the address is all there is to go by.
pub fn router<S: Clone + Send + Sync + 'static>(state: BackendState) -> Router<S> {
	Router::new()
		.route(&format!("{HOOK_PATH}/{{key}}"), post(called))
		.with_state(state)
}

/// Monzo, or anyone who has the address, says there is something new.
async fn called(State(state): State<BackendState>, Path(key): Path<String>) -> StatusCode {
	let (answer, look) = noted(&state, &key).await;
	if let Some(id) = look {
		tokio::spawn(async move {
			// Whatever else is said by then is covered by the same look.
			tokio::time::sleep(PAUSE * 6).await;
			if let Ok(config) = Config::load(&state) {
				look_again(&state, &config, id).await;
			}
		});
	}
	answer
}

/// Notes that the connection whose address has `key` should be looked at,
/// and answers it when nothing is about to.
async fn noted(state: &BackendState, key: &str) -> (StatusCode, Option<Id<MonzoConnection>>) {
	let hash = digest(key);
	let found = MonzoConnection::query()
		.filter(|c| c.hook_hash.eq(Some(hash)))
		.first(&state.db)
		.await;
	let row = match found {
		Ok(Some(row)) => row,
		Ok(None) => return (StatusCode::NOT_FOUND, None),
		Err(_) => return (StatusCode::SERVICE_UNAVAILABLE, None),
	};
	let now = leptoskit_db::now();
	let noted = MonzoConnection::update()
		.filter(|c| c.id.eq(row.id) & (c.asked_at.is_null() | c.asked_at.lt(Some(now - GATHER))))
		.set(|c| c.asked_at, Some(now))
		.run(&state.db)
		.await;
	match noted {
		Ok(0) => (StatusCode::OK, None),
		Ok(_) => (StatusCode::OK, Some(row.id)),
		Err(_) => (StatusCode::SERVICE_UNAVAILABLE, None),
	}
}

/// Reads a linked connection, unless its person may no longer use Monzo
/// here.
async fn look_again(
	state: &BackendState,
	config: &Config,
	id: Id<MonzoConnection>,
) -> Option<Read> {
	let row = MonzoConnection::query()
		.filter(|c| c.id.eq(id))
		.first(&state.db)
		.await
		.ok()??;
	if matches!(row.status.as_str(), NEW | ENDED) || !config.allows(state, row.user_id).await {
		return None;
	}
	Some(read::read(state, config, id).await.unwrap_or(Read::Failed))
}

/// Reads every connection hourly, sooner for one still waiting for its
/// approval or its first read, and tries logouts again.
pub(crate) fn spawn_background(state: &BackendState) {
	crate::background::start(
		state,
		Job::new(
			"monzo-read",
			std::time::Duration::from_secs(60),
			std::time::Duration::from_secs(30 * 60),
			|state, now| async move { upkeep(&state, now).await },
		),
	);
}

async fn upkeep(state: &BackendState, now: Now) -> Outcome {
	const DOWN: &str = "database unavailable";
	let mut report = Report::default();
	leave::give_up(state, now).await.map_err(|_| DOWN)?;
	leave::sweep(state).await.map_err(|_| DOWN)?;
	MonzoConnection::query()
		.filter(|c| c.status.eq(NEW.to_owned()) & c.updated_at.lt(now - UNFINISHED))
		.delete(&state.db)
		.await
		.map_err(|_| DOWN)?;
	// Without Monzo settings there is nothing to read.
	let Ok(config) = Config::load(state) else {
		return Ok(report);
	};
	leave::retry(state, &config).await.map_err(|_| DOWN)?;
	let due = MonzoConnection::query()
		.filter(|c| {
			c.status.in_list(vec![
				APPROVING.to_owned(),
				READING.to_owned(),
				LINKED.to_owned(),
			])
		})
		.order_by(|c| c.last_synced_at.asc())
		.all(&state.db)
		.await
		.map_err(|_| DOWN)?;
	for row in due {
		let asked = row.asked_at > row.last_synced_at;
		let late = row.last_synced_at.is_none_or(|at| at < now - EVERY);
		// One that just failed is given a while.
		let resting = row.failing && row.updated_at > now - REST;
		if row.status == LINKED && (resting || !asked && !late) {
			continue;
		}
		let archived =
			Entity::query().filter(|e| e.id.eq(row.entity_id) & e.archived_at.is_not_null());
		if archived.exists(&state.db).await.map_err(|_| DOWN)? {
			report.skipped += 1;
			continue;
		}
		match look_again(state, &config, row.id).await {
			Some(Read::Done) => report.done += 1,
			Some(Read::Failed) => {
				// The connection's own id, and nothing about the person.
				eprintln!(
					"Monzo connection {} could not be read; it is tried again",
					row.id
				);
				report.failed += 1;
			}
			_ => report.skipped += 1,
		}
	}
	Ok(report)
}
