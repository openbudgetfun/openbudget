//! Shared native LeptosKit backend state: database pool, LeptosKit Auth,
//! LeptosKit IDP (OAuth 2.1), in-process email sender, in-memory caches, and
//! fast entity authorization helpers.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::RwLock;
use std::time::Duration;
use std::time::Instant;

use axum::http::HeaderMap;
use axum::http::header;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::Hmac;
use hmac::Mac;
use leptoskit_auth::Account as AuthAccount;
use leptoskit_auth::Auth;
use leptoskit_auth::Keys;
use leptoskit_auth::MailError;
use leptoskit_auth::MailFuture;
use leptoskit_auth::Mailbox;
use leptoskit_auth::Mailer;
use leptoskit_auth::SessionToken;
use leptoskit_config::NativeConfig;
use leptoskit_idp::Idp;
use openbudget_db::Account;
use openbudget_db::Category;
use openbudget_db::Contact;
use openbudget_db::DataImport;
use openbudget_db::Db;
use openbudget_db::Entity;
use openbudget_db::EntityMember;
use openbudget_db::Envelope;
use openbudget_db::Id;
use openbudget_db::Journal;
use openbudget_db::Payee;
use openbudget_db::ReceiptAttachment;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use sha2::Digest;
use sha2::Sha256;
use tokio::time::Instant as TokioInstant;
use uuid::Uuid;

use crate::InvoiceMail;
use crate::api::codec::ApiError;
use crate::mail::Mail;
use crate::mail::Sender;
use crate::mail::valid_recipient;

type HmacSha256 = Hmac<Sha256>;

/// Short TTL for positive session, entity-membership, and PAT lookups.
/// Mutations (sign-out, password reset, entity update, role/member changes,
/// PAT revocation) invalidate matching entries immediately.
const AUTH_CACHE_TTL: Duration = Duration::from_secs(10);
const AUTH_CACHE_MAX: usize = 4096;

const AUTH_SEND_WINDOW: Duration = Duration::from_secs(60);
const AUTH_SEND_LIMIT: usize = 60;

/// Bounded per-state throttle for registration and password-reset code sends.
/// Reservations are atomic and the lock is never held across an await.
#[derive(Clone, Default)]
pub(crate) struct AuthSendThrottle {
	recipients: Arc<Mutex<HashMap<String, TokioInstant>>>,
}

impl AuthSendThrottle {
	pub(crate) fn try_acquire(&self, recipient: &str) -> bool {
		self.try_acquire_at(recipient, TokioInstant::now())
	}

	fn try_acquire_at(&self, recipient: &str, now: TokioInstant) -> bool {
		let mut recipients = self
			.recipients
			.lock()
			.unwrap_or_else(std::sync::PoisonError::into_inner);
		recipients.retain(|_, expires_at| *expires_at > now);
		if recipients.contains_key(recipient) || recipients.len() >= AUTH_SEND_LIMIT {
			return false;
		}
		recipients.insert(recipient.to_owned(), now + AUTH_SEND_WINDOW);
		true
	}
}

tokio::task_local! {
	/// Set while serving an RPC that only reads. Inside it a read-level
	/// membership check may use the short-lived cache; everywhere else, and
	/// for every check above reading, membership is read from the database.
	static CACHED_READ: ();
}

/// Runs `work` as a read-only request, whose read-level membership checks
/// may be answered from the short-lived cache.
pub async fn as_cached_read<F: std::future::Future>(work: F) -> F::Output {
	CACHED_READ.scope((), work).await
}

/// The budgets an outside caller, an AI app or a personal access token, may
/// reach on top of the person's own roles.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reach {
	/// Every budget the person can reach.
	Every,
	/// Only these budgets.
	Only(Arc<Vec<Id<Entity>>>),
}

impl Reach {
	#[must_use]
	pub fn allows(&self, entity_id: Id<Entity>) -> bool {
		match self {
			Self::Every => true,
			Self::Only(budgets) => budgets.contains(&entity_id),
		}
	}
}

tokio::task_local! {
	/// Set while an outside caller is served: every budget check inside it,
	/// in any handler it reaches in process, refuses budgets outside it.
	static CONNECTION_REACH: Reach;
}

/// Runs `work` for an outside caller that may reach `reach`.
pub async fn as_connection<F: std::future::Future>(reach: Reach, work: F) -> F::Output {
	CONNECTION_REACH.scope(reach, work).await
}

/// Whether the outside caller being served, if any, may reach `entity_id`.
/// The person's own requests are limited only by their roles.
#[must_use]
pub fn budget_granted(entity_id: Id<Entity>) -> bool {
	CONNECTION_REACH
		.try_with(|reach| reach.allows(entity_id))
		.unwrap_or(true)
}

/// Whether an outside caller is being served, so the person's own answers do
/// not apply.
#[must_use]
pub fn serves_connection() -> bool {
	CONNECTION_REACH.try_with(|_| ()).is_ok()
}

/// The outside app being served, credited on the suggestions it leaves.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ServedApp {
	/// The connection's id, as `agentOAuth/listConnections` gives it.
	pub connection_id: String,
	/// An access token's name. A connected app has none here: its registered
	/// name is read only when something is saved.
	pub token_name: Option<String>,
}

tokio::task_local! {
	/// Set while an outside app is served, so whatever it suggests is
	/// credited where it is saved, whichever tool made it.
	static SERVED_APP: ServedApp;
}

/// Runs `work` for the outside app `app`.
pub async fn as_app<F: std::future::Future>(app: ServedApp, work: F) -> F::Output {
	SERVED_APP.scope(app, work).await
}

/// The outside app being served, or `None` for the person's own requests and
/// the in-app guide.
#[must_use]
pub fn served_app() -> Option<ServedApp> {
	SERVED_APP.try_with(Clone::clone).ok()
}

/// The answer for a budget outside the outside caller's reach.
#[must_use]
pub fn outside_reach() -> ApiError {
	ApiError::forbidden("This connection does not include this budget.")
}

/// The kind of action an endpoint performs on an entity, checked against the
/// caller's role with [`RoleLevel::granted_by`].
///
/// The names predate the role table: `Viewer` is reading, `Editor` is moving
/// money and editing the plan, and `Owner` is the owner-only tasks (delete,
/// archive, export, rename, base currency, accounting mode, admins).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoleLevel {
	/// See the entity and everything in it.
	Viewer = 0,
	/// Move money, edit the plan, accounts, payees, rules and connections.
	Editor = 1,
	/// Owner-only tasks; an admin is refused.
	Owner = 2,
	/// Keep the books and tax records: journals, ledger accounts, period
	/// locks, tax profiles, tax categories, invoices and tax exports.
	Books = 3,
	/// Invite, remove and change the roles of editors, accountants and viewers.
	ManageMembers = 4,
}

impl RoleLevel {
	/// The coarse level a stored role string used to map to. Kept for callers
	/// that display a role; access checks use [`RoleLevel::granted_by`], because
	/// an accountant may keep the books without being able to move money.
	#[must_use]
	pub fn parse(role: &str) -> Self {
		match role {
			"owner" => Self::Owner,
			"editor" => Self::Editor,
			_ => Self::Viewer,
		}
	}

	/// Whether a member holding `role` may perform this kind of action. This is
	/// the earlier server's fixed role table: the owner may do everything, an
	/// admin everything but the owner-only tasks, an editor reads and moves
	/// money, an accountant reads and keeps the books, and a viewer only reads.
	/// An unknown role grants nothing.
	#[must_use]
	pub fn granted_by(self, role: &str) -> bool {
		match role {
			"owner" => true,
			"admin" => self != Self::Owner,
			"editor" => matches!(self, Self::Viewer | Self::Editor),
			"accountant" => matches!(self, Self::Viewer | Self::Books),
			"viewer" => self == Self::Viewer,
			_ => false,
		}
	}

	/// Whether a member row holding `role` may perform this kind of action.
	/// Only `entity.owner_id` is the owner, so a member row claiming that role
	/// is given a viewer's access.
	#[must_use]
	pub fn granted_to_member(self, role: &str) -> bool {
		self.granted_by(if role == "owner" { "viewer" } else { role })
	}
}

#[derive(Default)]
struct SessionCache {
	entries: HashMap<[u8; 32], (Id<AuthAccount>, Instant)>,
	// A lookup already in flight at rotation must not put a retired token back.
	last_eviction: Option<Instant>,
}

struct AuthMailer {
	mailbox: Mailbox,
	sender: Option<Arc<dyn Sender>>,
}

impl Mailer for AuthMailer {
	fn send(&self, mail: leptoskit_auth::Mail) -> MailFuture<'_> {
		// LeptosKit 0.5.2 gives the transport rendered mail without an event
		// kind. Only its exact MFA notice subjects may leave the SDK mailbox.
		// Registration and reset codes have their own delivery paths.
		let Some(sender) = &self.sender else {
			return self.mailbox.send(mail);
		};
		if !matches!(
			mail.subject.as_str(),
			"OpenBudget: Two-step verification is on"
				| "OpenBudget: Two-step verification is off"
				| "OpenBudget: Two-step verification was reset"
				| "OpenBudget: A passkey was added"
				| "OpenBudget: A passkey was saved"
				| "OpenBudget: A passkey was removed"
				| "OpenBudget: A recovery code was used"
				| "OpenBudget: Sign-in is locked for a while"
		) {
			return self.mailbox.send(mail);
		}
		Box::pin(async move {
			let failed = || MailError("Security notice delivery failed.".into());
			if !valid_recipient(&mail.to) {
				return Err(failed());
			}
			sender
				.send(Mail {
					to: mail.to,
					reply_to: None,
					subject: mail.subject,
					text: mail.text,
					html: mail.html.ok_or_else(failed)?,
				})
				.await
				.map_err(|_| failed())
		})
	}
}

/// Core shared state for the native LeptosKit OpenBudget backend.
#[derive(Clone)]
pub struct BackendState {
	pub db: Db,
	pub auth: Auth,
	pub(super) provider_package: &'static str,
	/// The site and the relying party must trust the same signed native apps.
	pub native_apps: Arc<NativeConfig>,
	pub idp: Idp,
	/// Apple's published keys, for its server-to-server notices.
	pub apple_keys: Arc<dyn super::apple_notifications::AppleKeys>,
	pub mailbox: Mailbox,
	pub mail: Option<InvoiceMail>,
	/// Configured real or injected sender for authentication codes and MFA
	/// notices. Never set for `LogSender`.
	pub(crate) auth_mailer: Option<Arc<dyn Sender>>,
	pub public_origin: String,
	pub signing_key: Arc<[u8; 32]>,
	/// Fast in-memory FX rate cache keyed by `(currency_code, YYYY-MM-DD)`.
	pub fx_cache: Arc<RwLock<HashMap<(String, String), String>>>,
	/// Shared bounded throttle for registration and password-reset sends.
	pub(crate) auth_send_throttle: AuthSendThrottle,
	/// Independent of code delivery so support requests cannot starve sign-in.
	pub(crate) deletion_throttle: AuthSendThrottle,
	/// Bounded short-TTL cache of verified session tokens (`sha256(token) -> (user_id, at)`).
	session_cache: Arc<RwLock<SessionCache>>,
	/// Bounded short-TTL cache of verified entity memberships (`(user_id, entity_id) -> (Entity, role, at)`).
	entity_cache: Arc<RwLock<HashMap<(Id<AuthAccount>, Id<Entity>), (Entity, String, Instant)>>>,
	/// Each recently read budget's months, already added up.
	pub(super) month_facts: super::budget::KeptFacts,
	/// Answers to reads of budgets that have not changed since.
	pub(super) kept_answers: super::reads::KeptAnswers,
	/// Server-held provider configuration (billing rails, bank links, wallet
	/// data sources, enclave keys). Only the application server supplies it.
	secrets: SecretLookup,
}

/// Reads one named server-held setting. Never logged, never sent to a client.
type SecretLookup = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

const ASSOCIATIONS: (&str, Option<&str>, &[&str]) =
	include!(concat!(env!("OUT_DIR"), "/associations.rs"));

fn native_associations(
	origin: &str,
	provider_package: &str,
	(package, team, certificates): (&str, Option<&str>, &[&str]),
) -> NativeConfig {
	let mut native = NativeConfig {
		package_id: package.to_owned(),
		..NativeConfig::default()
	};
	if provider_package == package && origin.starts_with("https://") {
		native.apple_team_id = team.map(str::to_owned);
		native.android_certificates = certificates.iter().copied().map(str::to_owned).collect();
	}
	native
}

impl BackendState {
	/// Builds a native LeptosKit backend wired to `db`, `public_origin`, and
	/// `signing_key` (creating both `leptoskit_auth::Auth` and `leptoskit_idp::Idp`
	/// on the same database pool).
	pub fn new(
		db: Db,
		public_origin: impl Into<String>,
		signing_key: &[u8],
		mail: Option<InvoiceMail>,
	) -> Result<Self, String> {
		Self::new_with_providers(db, public_origin, signing_key, mail, |_| None)
	}

	/// Only the application server supplies provider credentials. Embedded
	/// backends and tests stay independent of the process environment.
	pub fn new_with_providers(
		db: Db,
		public_origin: impl Into<String>,
		signing_key: &[u8],
		mail: Option<InvoiceMail>,
		lookup: impl Fn(&str) -> Option<String> + Send + Sync + 'static,
	) -> Result<Self, String> {
		let origin = public_origin.into().trim_end_matches('/').to_owned();
		let mut key_arr = [0u8; 32];
		let digest = Sha256::digest(
			[b"openbudget-leptoskit-signing-v1:".as_slice(), signing_key].concat(),
		);
		key_arr.copy_from_slice(&digest);

		let mailbox = Mailbox::new();
		let auth_mailer = mail.as_ref().and_then(InvoiceMail::auth_sender);
		let auth = Auth::builder(&db, Keys::single("openbudget", key_arr))
			.origin(&origin)
			.app_name("OpenBudget")
			.automatic_passkeys(false)
			.mailer(AuthMailer {
				mailbox: mailbox.clone(),
				sender: auth_mailer.clone(),
			})
			// On for `Auth::delete_own_account`, which `settings/deleteAccount`
			// calls for its recent sign-in check. The library's own
			// `/auth/account/delete` URL is not served (`api::router`): only
			// `settings/deleteAccount` disconnects banks and sends the notice
			// after the commit. Every deletion, however started, runs
			// OpenBudget's erasure in the same transaction.
			.account_deletion(true)
			.on_delete_account::<super::lifecycle::AccountErasure>()
			.passwords(super::auth::password_options());
		let (auth, provider_package) = super::providers::configure(auth, &origin, &lookup);
		let native = native_associations(&origin, provider_package, ASSOCIATIONS);
		let auth = auth
			.native_apps(leptoskit_auth::NativeApps {
				package_id: provider_package.into(),
				apple_team_id: native.apple_team_id.clone(),
				android_certificates: native.android_certificate_digests(),
			})
			.build()
			.map_err(|e| format!("failed to initialize leptoskit_auth: {e}"))?;

		let idp = super::agent_oauth::configure(Idp::builder(&db, &auth).issuer(&origin), &lookup)?
			.build()
			.map_err(|e| format!("failed to initialize leptoskit_idp: {e}"))?;

		Ok(Self {
			db,
			auth,
			provider_package,
			native_apps: Arc::new(native),
			idp,
			apple_keys: Arc::new(super::apple_notifications::FetchAppleKeys::default()),
			mailbox,
			mail,
			auth_mailer,
			public_origin: origin,
			signing_key: Arc::new(key_arr),
			fx_cache: Arc::new(RwLock::new(HashMap::new())),
			auth_send_throttle: AuthSendThrottle::default(),
			deletion_throttle: AuthSendThrottle::default(),
			session_cache: Arc::default(),
			entity_cache: Arc::new(RwLock::new(HashMap::new())),
			month_facts: super::budget::KeptFacts::default(),
			kept_answers: super::reads::KeptAnswers::default(),
			secrets: Arc::new(lookup),
		})
	}

	/// The trimmed value of one server-held setting, such as a provider API
	/// key, or `None` when it is unset or blank. A feature whose settings are
	/// missing must refuse the request rather than guess.
	#[must_use]
	pub fn secret(&self, name: &str) -> Option<String> {
		(self.secrets)(name)
			.map(|value| value.trim().to_owned())
			.filter(|value| !value.is_empty())
	}

	/// Extracts `Authorization: Bearer <token>`.
	pub fn bearer_token(headers: &HeaderMap) -> Option<&str> {
		let raw = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
		let (scheme, token) = raw.split_once(' ')?;
		if scheme.eq_ignore_ascii_case("bearer") {
			let t = token.trim();
			(!t.is_empty()).then_some(t)
		} else {
			None
		}
	}

	/// Authenticates a first-party session token via `leptoskit_auth::Auth::resolve`.
	pub async fn authenticate(&self, headers: &HeaderMap) -> Result<Id<AuthAccount>, ApiError> {
		let raw = Self::bearer_token(headers).ok_or_else(ApiError::auth_required)?;
		self.resolve_user_token(raw).await
	}

	/// Resolves a raw session bearer token into the signed-in account ID.
	///
	/// Only a read-only request (see [`as_cached_read`]) may be answered from
	/// the bounded 10-second cache; every other request reads the session
	/// from the database, so a session ended on any server cannot change
	/// anything afterwards.
	pub async fn resolve_user_token(&self, raw: &str) -> Result<Id<AuthAccount>, ApiError> {
		let key: [u8; 32] = Sha256::digest(raw.as_bytes()).into();
		let now = Instant::now();
		if CACHED_READ.try_with(|()| ()).is_ok()
			&& let Ok(cache) = self.session_cache.read()
			&& let Some(&(account_id, cached_at)) = cache.entries.get(&key)
			&& now.duration_since(cached_at) < AUTH_CACHE_TTL
		{
			return Ok(account_id);
		}

		let token = SessionToken::new(raw);
		let signed_in = self
			.auth
			.resolve(&token)
			.await?
			.ok_or_else(ApiError::auth_required)?;

		if let Ok(mut cache) = self.session_cache.write()
			&& cache.last_eviction.is_none_or(|at| at < now)
		{
			let cache = &mut cache.entries;
			if cache.len() >= AUTH_CACHE_MAX && !cache.contains_key(&key) {
				cache.retain(|_, (_, at)| now.duration_since(*at) < AUTH_CACHE_TTL);
				if cache.len() >= AUTH_CACHE_MAX {
					cache.clear();
				}
			}
			cache.insert(key, (signed_in.account, Instant::now()));
		}
		Ok(signed_in.account)
	}

	/// Immediately evicts a single raw session token from the auth cache.
	pub fn invalidate_session_token(&self, raw: &str) {
		let key: [u8; 32] = Sha256::digest(raw.as_bytes()).into();
		self.invalidate_session_hash(&key);
	}

	/// LeptosKit commits a reuse revocation before reporting SignedOut. Match
	/// its indexed SHA-256 digest and revocation time so unknown tokens and
	/// subsequent replays cannot flush unrelated reads or block cache fills.
	pub(super) async fn invalidate_reused_refresh(
		&self,
		token: &SessionToken,
		started: leptoskit_db::Timestamp,
	) -> Result<(), ApiError> {
		let digest = Sha256::digest(token.expose().as_bytes()).to_vec();
		if let Some(session) = leptoskit_auth::Session::query()
			.filter(|s| s.previous_refresh_hash.eq(digest) & s.revoked_at.gte(started))
			.first(&self.db.system("openbudget-auth"))
			.await?
		{
			self.invalidate_session_hash(&session.token_hash);
		}
		Ok(())
	}

	fn invalidate_session_hash(&self, key: &[u8]) {
		if let Ok(mut cache) = self.session_cache.write() {
			cache.last_eviction = Some(Instant::now());
			cache.entries.remove(key);
		}
	}

	/// Immediately evicts all cached session tokens belonging to `user_id`.
	pub fn invalidate_user_sessions(&self, user_id: Id<AuthAccount>) {
		if let Ok(mut cache) = self.session_cache.write() {
			cache.last_eviction = Some(Instant::now());
			cache.entries.retain(|_, (uid, _)| *uid != user_id);
		}
	}

	/// Forgets everything cached about a deleted account: its sessions, its
	/// roles, and the budgets it owned. Access tokens are not cached.
	pub(crate) fn forget_account(&self, user_id: Id<AuthAccount>, budgets: &[Id<Entity>]) {
		self.invalidate_user_sessions(user_id);
		self.month_facts.forget(budgets);
		self.kept_answers.forget(user_id);
		if let Ok(mut cache) = self.entity_cache.write() {
			cache.retain(|(uid, eid), _| *uid != user_id && !budgets.contains(eid));
		}
	}

	/// Checks that `user_id` is owner or a member with at least `min_role` on `entity_id`.
	///
	/// Only a read-level check inside [`as_cached_read`] may be answered from
	/// the short-lived cache. Every other check reads the membership from the
	/// database, so a removed or demoted member cannot write, manage the
	/// budget or act through an AI app once the change commits, on any server.
	pub async fn require_entity(
		&self,
		user_id: Id<AuthAccount>,
		entity_id: Id<Entity>,
		min_role: RoleLevel,
	) -> Result<(Entity, String), ApiError> {
		if !budget_granted(entity_id) {
			return Err(outside_reach());
		}
		let key = (user_id, entity_id);
		let now = Instant::now();
		let may_use_cache =
			matches!(min_role, RoleLevel::Viewer) && CACHED_READ.try_with(|()| ()).is_ok();
		if may_use_cache
			&& let Ok(cache) = self.entity_cache.read()
			&& let Some((entity, role, cached_at)) = cache.get(&key)
			&& now.duration_since(*cached_at) < AUTH_CACHE_TTL
		{
			if !min_role.granted_by(role) {
				return Err(ApiError::forbidden(
					"Your role on this budget does not allow this action.",
				));
			}
			return Ok((entity.clone(), role.clone()));
		}

		let entity = Entity::query()
			.filter(|e| e.id.eq(entity_id))
			.first(&self.db)
			.await?
			.ok_or_else(|| ApiError::not_found("Budget not found."))?;

		let role = if entity.owner_id == user_id {
			"owner".to_owned()
		} else {
			let member = EntityMember::query()
				.filter(|m| m.entity_id.eq(entity_id) & m.user_id.eq(user_id))
				.first(&self.db)
				.await?
				.ok_or_else(|| ApiError::forbidden("You do not have access to this budget."))?;
			// Only `entity.owner_id` is the owner. A member row claiming that
			// role is not trusted with the owner's authority.
			if member.role == "owner" {
				"viewer".to_owned()
			} else {
				member.role
			}
		};

		if let Ok(mut cache) = self.entity_cache.write() {
			if cache.len() >= AUTH_CACHE_MAX && !cache.contains_key(&key) {
				cache.retain(|_, (_, _, at)| now.duration_since(*at) < AUTH_CACHE_TTL);
				if cache.len() >= AUTH_CACHE_MAX {
					cache.clear();
				}
			}
			cache.insert(key, (entity.clone(), role.clone(), Instant::now()));
		}

		if !min_role.granted_by(&role) {
			return Err(ApiError::forbidden(
				"Your role on this budget does not allow this action.",
			));
		}

		Ok((entity, role))
	}

	/// Immediately evicts cached entity metadata and roles for `entity_id`.
	pub fn invalidate_entity(&self, entity_id: Id<Entity>) {
		if let Ok(mut cache) = self.entity_cache.write() {
			cache.retain(|(_, eid), _| *eid != entity_id);
		}
	}

	/// Signs a short-lived capability string for blob downloads/uploads.
	#[must_use]
	pub fn sign_capability(&self, payload: &str) -> String {
		let mut mac =
			HmacSha256::new_from_slice(&*self.signing_key).expect("HMAC accepts any key size");
		mac.update(payload.as_bytes());
		URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
	}

	/// Verifies a signed capability token in constant time.
	#[must_use]
	pub fn verify_capability(&self, payload: &str, sig: &str) -> bool {
		let Ok(decoded) = URL_SAFE_NO_PAD.decode(sig) else {
			return false;
		};
		let mut mac =
			HmacSha256::new_from_slice(&*self.signing_key).expect("HMAC accepts any key size");
		mac.update(payload.as_bytes());
		mac.verify_slice(&decoded).is_ok()
	}

	/// SHA-256 hex digest helper for tokens and blob integrity.
	#[must_use]
	pub fn sha256_hex(input: &[u8]) -> String {
		Self::hex(&Sha256::digest(input))
	}

	/// `bytes` in lower-case hexadecimal.
	#[must_use]
	pub fn hex(bytes: &[u8]) -> String {
		let mut out = String::with_capacity(bytes.len() * 2);
		for b in bytes {
			use std::fmt::Write;
			let _ = write!(&mut out, "{b:02x}");
		}
		out
	}
}

/// A boxed row lookup. The tool and RPC dispatchers are single large futures;
/// boxing keeps each check from adding its state to theirs.
pub type RowFuture<'a, T> =
	std::pin::Pin<Box<dyn std::future::Future<Output = Result<T, ApiError>> + Send + 'a>>;

/// Defines a loader for one row of one entity. A missing row and a row of
/// another entity give the same not-found answer, so an id copied from another
/// budget reveals nothing. Every id a client puts into a write (an account,
/// envelope, payee, journal, document or transaction) goes through one of
/// these before it is stored.
macro_rules! row_in_entity {
	($(#[$doc:meta])* $name:ident, $model:ident, $message:literal) => {
		$(#[$doc])*
		pub fn $name(
			db: &Db,
			entity_id: Id<Entity>,
			id: Id<$model>,
		) -> RowFuture<'_, $model> {
			Box::pin(async move {
				$model::query()
					.filter(|row| row.id.eq(id) & row.entity_id.eq(entity_id))
					.first(db)
					.await?
					.ok_or_else(|| ApiError::not_found($message))
			})
		}
	};
}

row_in_entity!(
	/// The account `id` of `entity_id`.
	account_in, Account, "Account not found."
);
row_in_entity!(
	/// The import `id` of `entity_id`.
	data_import_in, DataImport, "Import not found."
);
row_in_entity!(
	/// The category `id` of `entity_id`.
	category_in, Category, "Category not found."
);
row_in_entity!(
	/// The envelope `id` of `entity_id`.
	envelope_in, Envelope, "Envelope not found."
);
row_in_entity!(
	/// The payee `id` of `entity_id`.
	payee_in, Payee, "Payee not found."
);
row_in_entity!(
	/// The contact `id` of `entity_id`.
	contact_in, Contact, "Contact not found."
);
row_in_entity!(
	/// The transaction `id` of `entity_id`.
	transaction_in, Transaction, "Transaction not found."
);
row_in_entity!(
	/// The journal `id` of `entity_id`.
	journal_in, Journal, "Journal not found."
);
row_in_entity!(
	/// The receipt or kept document `id` of `entity_id`.
	document_in, ReceiptAttachment, "Document not found."
);

/// A transaction line and the transaction it belongs to. A line carries no
/// entity of its own, so its header is how a caller's access is proved.
pub fn transaction_line_with_header(
	db: &Db,
	id: Id<TransactionLine>,
) -> RowFuture<'_, (TransactionLine, Transaction)> {
	Box::pin(async move {
		let line = TransactionLine::query()
			.filter(|l| l.id.eq(id))
			.first(db)
			.await?
			.ok_or_else(|| ApiError::not_found("Transaction line not found."))?;
		let header = Transaction::query()
			.filter(|t| t.id.eq(line.transaction_id))
			.first(db)
			.await?
			.ok_or_else(|| ApiError::not_found("Transaction line not found."))?;
		Ok((line, header))
	})
}

/// Parses a UUID string into a typed `openbudget_db::Id<T>`.
pub fn parse_id<T>(raw: &str, field: &str) -> Result<Id<T>, ApiError> {
	let uuid = Uuid::parse_str(raw.trim())
		.map_err(|_| ApiError::validation(format!("invalid {field} UUID")))?;
	Ok(Id::from_uuid(uuid))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn auth_native_associations_match_the_validated_manifest() {
		let expected = leptoskit_config::LeptoskitConfig::from_toml(
			include_str!("../../../leptoskit.toml"),
			std::path::Path::new("."),
		)
		.unwrap()
		.native;
		let actual =
			native_associations("https://example.test", &expected.package_id, ASSOCIATIONS);
		assert_eq!(actual.package_id, expected.package_id);
		assert_eq!(actual.apple_team_id, expected.apple_team_id);
		assert_eq!(actual.android_certificates, expected.android_certificates);
		assert!(actual.plugin_options.is_empty());
	}

	#[test]
	fn auth_native_associations_require_https_and_the_configured_package() {
		let fingerprint = "ab".repeat(32);
		let certificates = [fingerprint.as_str()];
		let apps = ("test.app", Some("ABCDE12345"), certificates.as_slice());
		let trusted = native_associations("https://example.test", "test.app", apps);
		assert_eq!(trusted.apple_team_id.as_deref(), Some("ABCDE12345"));
		assert_eq!(trusted.android_certificate_digests(), [[0xab; 32]]);
		for (origin, package) in [
			("http://example.test", "test.app"),
			("https://example.test", "test.app.debug"),
		] {
			let untrusted = native_associations(origin, package, apps);
			assert!(untrusted.apple_team_id.is_none());
			assert!(untrusted.android_certificates.is_empty());
		}
	}

	#[tokio::test]
	async fn auth_mailer_forwards_passkey_notices_and_keeps_sdk_codes_local() {
		use leptoskit_auth::DefaultEmailRenderer;
		use leptoskit_auth::EmailRenderer;
		use leptoskit_auth::SecurityNoticeEmail;
		use leptoskit_auth::SignInCodeEmail;

		let outbox = Arc::new(crate::mail::Outbox::default());
		let mailer = AuthMailer {
			mailbox: Mailbox::new(),
			sender: Some(outbox.clone()),
		};
		let recipient = "key@example.test";
		for title in ["A passkey was added", "A passkey was removed"] {
			let notice = DefaultEmailRenderer.security_notice(&SecurityNoticeEmail {
				app_name: "OpenBudget",
				origin: None,
				recipient,
				title,
				message: "Your passkeys changed.",
			});
			mailer
				.send(leptoskit_auth::Mail::html(
					recipient,
					notice.subject,
					notice.text,
					notice.html.unwrap(),
				))
				.await
				.unwrap();
		}
		let code = DefaultEmailRenderer.sign_in_code(&SignInCodeEmail {
			app_name: "OpenBudget",
			origin: None,
			recipient,
			code: "TESTONLY",
			expires_minutes: 5,
		});
		mailer
			.send(leptoskit_auth::Mail::html(
				recipient,
				code.subject,
				code.text,
				code.html.unwrap(),
			))
			.await
			.unwrap();
		let sent = outbox.messages();
		assert_eq!(sent.len(), 2);
		assert!(sent[0].subject == "OpenBudget: A passkey was added");
		assert!(sent[1].subject == "OpenBudget: A passkey was removed");
		assert_eq!(mailer.mailbox.messages().len(), 1);
		assert!(
			mailer
				.mailbox
				.latest_to(recipient)
				.unwrap()
				.text
				.contains("TESTONLY")
		);
	}

	/// The earlier server's `EntityRoles.grants` table, row by row.
	#[test]
	fn role_table_matches_the_earlier_server() {
		use RoleLevel::*;
		let levels = [Viewer, Editor, Books, ManageMembers, Owner];
		let table: [(&str, [bool; 5]); 6] = [
			("owner", [true, true, true, true, true]),
			("admin", [true, true, true, true, false]),
			("editor", [true, true, false, false, false]),
			("accountant", [true, false, true, false, false]),
			("viewer", [true, false, false, false, false]),
			("stranger", [false, false, false, false, false]),
		];
		for (role, expected) in table {
			for (level, granted) in levels.into_iter().zip(expected) {
				assert_eq!(level.granted_by(role), granted, "{role} / {level:?}");
			}
		}
	}

	#[tokio::test]
	async fn auth_send_throttle_bounds_recipient_and_global_windows() {
		let throttle = AuthSendThrottle::default();
		let base = TokioInstant::now();
		for i in 0..AUTH_SEND_LIMIT {
			assert!(throttle.try_acquire_at(&format!("user{i}@example.com"), base));
		}
		assert!(!throttle.try_acquire_at("one-more@example.com", base));
		{
			let recipients = throttle.recipients.lock().expect("auth throttle lock");
			assert_eq!(recipients.len(), AUTH_SEND_LIMIT);
		}

		let after_window = base + AUTH_SEND_WINDOW;
		assert!(throttle.try_acquire_at("user0@example.com", after_window));
		{
			let recipients = throttle.recipients.lock().expect("auth throttle lock");
			assert_eq!(recipients.len(), 1);
		}
		assert!(!throttle.try_acquire_at(
			"user0@example.com",
			after_window + AUTH_SEND_WINDOW - Duration::from_nanos(1)
		));
		assert!(throttle.try_acquire_at(
			"user0@example.com",
			after_window + AUTH_SEND_WINDOW
		));
	}
}
