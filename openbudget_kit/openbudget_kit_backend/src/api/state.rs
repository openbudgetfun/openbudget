//! Shared native LeptosKit backend state: database pool, LeptosKit Auth,
//! LeptosKit IDP (OAuth 2.1), in-process email sender, in-memory caches, and
//! fast entity authorization helpers.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::RwLock;

use axum::http::HeaderMap;
use axum::http::header;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use hmac::Hmac;
use hmac::Mac;
use leptoskit_auth::Account as AuthAccount;
use leptoskit_auth::Auth;
use leptoskit_auth::Keys;
use leptoskit_auth::Mailbox;
use leptoskit_auth::PasswordOptions;
use leptoskit_auth::SessionToken;
use leptoskit_idp::ClientDocuments;
use leptoskit_idp::Idp;
use leptoskit_idp::Registration;
use openbudget_db::Db;
use openbudget_db::Entity;
use openbudget_db::EntityMember;
use openbudget_db::Id;
use sha2::Digest;
use sha2::Sha256;
use uuid::Uuid;

use crate::InvoiceMail;
use crate::api::codec::ApiError;

type HmacSha256 = Hmac<Sha256>;

/// Minimum entity membership role required by an endpoint.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RoleLevel {
	Viewer = 0,
	Editor = 1,
	Owner = 2,
}

impl RoleLevel {
	#[must_use]
	pub fn parse(role: &str) -> Self {
		match role {
			"owner" => Self::Owner,
			"editor" => Self::Editor,
			_ => Self::Viewer,
		}
	}
}

/// Core shared state for the native LeptosKit OpenBudget backend.
#[derive(Clone)]
pub struct BackendState {
	pub db: Db,
	pub auth: Auth,
	pub idp: Idp,
	pub mailbox: Mailbox,
	pub mail: Option<InvoiceMail>,
	pub public_origin: String,
	pub signing_key: Arc<[u8; 32]>,
	/// Fast in-memory FX rate cache keyed by `(currency_code, YYYY-MM-DD)`.
	pub fx_cache: Arc<RwLock<HashMap<(String, String), String>>>,
	/// Pending registration / password-reset codes keyed by request UUID.
	pub pending_codes: Arc<RwLock<HashMap<Uuid, PendingCode>>>,
}

#[derive(Clone, Debug)]
pub struct PendingCode {
	pub kind: &'static str,
	pub email: String,
	pub code: String,
	pub verified_token: Option<String>,
	pub expires_at: chrono::DateTime<chrono::Utc>,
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
		let origin = public_origin.into().trim_end_matches('/').to_owned();
		let mut key_arr = [0u8; 32];
		let digest = Sha256::digest(
			[b"openbudget-leptoskit-signing-v1:".as_slice(), signing_key].concat(),
		);
		key_arr.copy_from_slice(&digest);

		let mailbox = Mailbox::new();
		let auth = Auth::builder(&db, Keys::single("openbudget", key_arr))
			.origin(&origin)
			.app_name("OpenBudget")
			.mailer(mailbox.clone())
			.passwords(PasswordOptions {
				min_length: 8,
				breach_check: false,
				confirm_new_devices: false,
			})
			.build()
			.map_err(|e| format!("failed to initialize leptoskit_auth: {e}"))?;

		let idp = Idp::builder(&db, &auth)
			.issuer(&origin)
			.sign_in_page("/login")
			.consent_page("/connect")
			.dynamic_registration(Registration::default())
			.client_documents(ClientDocuments::from_anywhere())
			.resource("/mcp")
			.build()
			.map_err(|e| format!("failed to initialize leptoskit_idp: {e}"))?;

		Ok(Self {
			db,
			auth,
			idp,
			mailbox,
			mail,
			public_origin: origin,
			signing_key: Arc::new(key_arr),
			fx_cache: Arc::new(RwLock::new(HashMap::new())),
			pending_codes: Arc::new(RwLock::new(HashMap::new())),
		})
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
	pub async fn resolve_user_token(&self, raw: &str) -> Result<Id<AuthAccount>, ApiError> {
		let token = SessionToken::new(raw);
		let signed_in = self
			.auth
			.resolve(&token)
			.await
			.map_err(|_| ApiError::auth_required())?
			.ok_or_else(ApiError::auth_required)?;
		Ok(signed_in.account)
	}

	/// Checks that `user_id` is owner or a member with at least `min_role` on `entity_id`.
	pub async fn require_entity(
		&self,
		user_id: Id<AuthAccount>,
		entity_id: Id<Entity>,
		min_role: RoleLevel,
	) -> Result<(Entity, String), ApiError> {
		let entity = Entity::query()
			.filter(|e| e.id.eq(entity_id))
			.first(&self.db)
			.await?
			.ok_or_else(|| ApiError::not_found("Budget not found."))?;

		if entity.owner_id == user_id {
			return Ok((entity, "owner".to_owned()));
		}

		let member = EntityMember::query()
			.filter(|m| m.entity_id.eq(entity_id) & m.user_id.eq(user_id))
			.first(&self.db)
			.await?
			.ok_or_else(|| ApiError::forbidden("You do not have access to this budget."))?;

		if RoleLevel::parse(&member.role) < min_role {
			return Err(ApiError::forbidden(
				"Your role on this budget does not allow this action.",
			));
		}

		Ok((entity, member.role))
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
		let digest = Sha256::digest(input);
		let mut out = String::with_capacity(64);
		for b in digest {
			use std::fmt::Write;
			let _ = write!(&mut out, "{b:02x}");
		}
		out
	}
}

/// Parses a UUID string into a typed `openbudget_db::Id<T>`.
pub fn parse_id<T>(raw: &str, field: &str) -> Result<Id<T>, ApiError> {
	let uuid = Uuid::parse_str(raw.trim())
		.map_err(|_| ApiError::validation(format!("invalid {field} UUID")))?;
	Ok(Id::from_uuid(uuid))
}
