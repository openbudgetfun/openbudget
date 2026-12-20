//! Which provider a guide turn uses: the person's own OpenAI-compatible
//! provider when they saved one, otherwise the built-in hosted provider.
//!
//! A saved provider always wins and needs no plan. Its API key is sealed
//! with `secret_box` under `AGENT_KEY_ENCRYPTION_KEY`; only the ciphertext,
//! the nonce and the last four characters reach the database, and the key
//! never goes back to a client. Without a saved provider the built-in one
//! needs an active plan and allowance, and a missing server key fails
//! closed instead of answering from anywhere else.

use std::net::IpAddr;

use chrono::Utc;
use leptoskit_auth::Account as AuthAccount;
use openbudget_db::AgentProviderSettings;
use openbudget_db::Id;
use openbudget_db::NewAgentProviderSettings;
use serde_json::Value;
use serde_json::json;
use url::Url;

use super::egress;
use super::errors;
use super::pricing;
use super::transport;
use super::usage;
use crate::api::codec::ApiError;
use crate::api::state::BackendState;
use crate::secret_box;

/// The built-in OpenAI-compatible completions endpoint.
pub const ZEN_ENDPOINT: &str = "https://opencode.ai/inference/openai/v1/chat/completions";

/// The setting that seals bring-your-own API keys.
pub const ENCRYPTION_KEY_SETTING: &str = "AGENT_KEY_ENCRYPTION_KEY";

/// The built-in provider's key: the cloud name first, then the local name
/// the reader already reads.
pub const ZEN_KEY_SETTINGS: [&str; 2] = ["OPENCODE_ZEN_API_KEY", "opencodeZenApiKey"];

/// Which provider served a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProviderKind {
	Zen,
	Byo,
}

impl ProviderKind {
	#[must_use]
	pub fn as_str(self) -> &'static str {
		match self {
			Self::Zen => "zen",
			Self::Byo => "byo",
		}
	}
}

/// The provider one call uses, already authorised and decrypted.
pub struct Selection {
	pub kind: ProviderKind,
	pub endpoint: Url,
	pub model: String,
	pub api_key: String,
	/// The addresses the egress check resolved, so the call connects to
	/// exactly those and a DNS change between check and call is refused.
	pub pinned: Option<Vec<IpAddr>>,
}

impl std::fmt::Debug for Selection {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Selection")
			.field("kind", &self.kind)
			.field("endpoint", &self.endpoint.as_str())
			.field("model", &self.model)
			.field("api_key", &"<redacted>")
			.finish()
	}
}

impl Selection {
	/// Whether this call counts against the included allowance.
	#[must_use]
	pub fn metered(&self) -> bool {
		self.kind == ProviderKind::Zen
	}
}

/// Validates and normalises a base URL: HTTPS, no credentials, a public
/// host, no trailing slash, and nothing past the path.
///
/// # Errors
///
/// `ValidationException` for any other URL.
pub fn base_uri(base_url: &str) -> Result<Url, ApiError> {
	let invalid = || ApiError::validation("baseUrl must be an HTTPS URL without credentials.");
	let parsed = Url::parse(base_url.trim()).map_err(|_| invalid())?;
	let host = parsed.host_str().unwrap_or_default().to_owned();
	if parsed.scheme() != "https" || host.is_empty() || !parsed.username().is_empty() || parsed.password().is_some() {
		return Err(invalid());
	}
	egress::check_host_name(&host)?;
	let path = parsed.path().strip_suffix('/').unwrap_or(parsed.path()).to_owned();
	let mut clean = parsed;
	clean.set_query(None);
	clean.set_fragment(None);
	clean.set_path(&path);
	Ok(clean)
}

/// The stored base URL, written without the trailing slash `Url` keeps on
/// an empty path.
fn stored_base(url: &Url) -> String {
	let text = url.as_str();
	if url.path() == "/" {
		text.trim_end_matches('/').to_owned()
	} else {
		text.to_owned()
	}
}

/// The completions endpoint for a saved base URL.
///
/// # Errors
///
/// As [`base_uri`].
pub fn chat_completions_uri(base_url: &str) -> Result<Url, ApiError> {
	let mut url = base_uri(base_url)?;
	let path = url.path().trim_end_matches('/').to_owned();
	if !path.ends_with("/chat/completions") {
		url.set_path(&format!("{path}/chat/completions"));
	}
	Ok(url)
}

fn encryption_key(state: &BackendState) -> Result<String, ApiError> {
	state
		.secret(ENCRYPTION_KEY_SETTING)
		.ok_or_else(|| errors::provider_unavailable("agentKeyEncryptionKey is not configured."))
}

fn settings_view(row: &AgentProviderSettings) -> Value {
	json!({"baseUrl": row.base_url, "model": row.model, "keyHint": row.key_hint})
}

/// Creates or replaces the person's provider and returns it without the key.
///
/// # Errors
///
/// `ValidationException` for a bad URL, model or key, and
/// `AgentProviderUnavailableException` when keys cannot be sealed.
pub async fn save_settings(
	state: &BackendState,
	user_id: Id<AuthAccount>,
	base_url: &str,
	model: &str,
	api_key: &str,
) -> Result<Value, ApiError> {
	let base = base_uri(base_url)?;
	let model = model.trim();
	if model.is_empty() {
		return Err(ApiError::validation("model must not be empty."));
	}
	let api_key = api_key.trim();
	if api_key.is_empty() {
		return Err(ApiError::validation("apiKey must not be empty."));
	}
	let key = encryption_key(state)?;
	let sealed = secret_box::seal(api_key, &key)
		.map_err(|_| errors::provider_unavailable("agentKeyEncryptionKey is not configured."))?;
	let chars: Vec<char> = api_key.chars().collect();
	let hint: String = chars[chars.len().saturating_sub(4)..].iter().collect();
	let stored = stored_base(&base);
	let existing = AgentProviderSettings::query()
		.filter(|s| s.user_id.eq(user_id))
		.first(&state.db)
		.await?;
	let row = match existing {
		Some(mut row) => {
			row.base_url = stored;
			row.model = model.to_owned();
			row.encrypted_api_key = sealed.ciphertext;
			row.nonce = sealed.nonce;
			row.key_hint = hint;
			row.save(&state.db).await?;
			row
		}
		None => {
			NewAgentProviderSettings {
				user_id,
				base_url: stored,
				model: model.to_owned(),
				encrypted_api_key: sealed.ciphertext,
				nonce: sealed.nonce,
				key_hint: hint,
			}
			.insert(&state.db)
			.await?
		}
	};
	Ok(settings_view(&row))
}

/// The person's provider without the key, or `null` on the built-in one.
///
/// # Errors
///
/// When the database cannot be read.
pub async fn view_settings(state: &BackendState, user_id: Id<AuthAccount>) -> Result<Value, ApiError> {
	Ok(AgentProviderSettings::query()
		.filter(|s| s.user_id.eq(user_id))
		.first(&state.db)
		.await?
		.map_or(Value::Null, |row| settings_view(&row)))
}

/// Removes the person's provider so the built-in one is used.
///
/// # Errors
///
/// When the database cannot be written.
pub async fn clear_settings(state: &BackendState, user_id: Id<AuthAccount>) -> Result<(), ApiError> {
	if let Some(row) = AgentProviderSettings::query()
		.filter(|s| s.user_id.eq(user_id))
		.first(&state.db)
		.await?
	{
		row.destroy(&state.db).await?;
	}
	Ok(())
}

/// Resolves the provider for one call. Only `preflight` checks the plan and
/// allowance here; every metered dispatch takes its own hold.
///
/// # Errors
///
/// `AgentProviderUnavailableException` when no provider can be used,
/// `EntitlementRequiredException` without a plan and
/// `AgentAllowanceExhaustedException` when nothing is left.
pub async fn resolve(state: &BackendState, user_id: Id<AuthAccount>, preflight: bool) -> Result<Selection, ApiError> {
	if let Some(row) = AgentProviderSettings::query()
		.filter(|s| s.user_id.eq(user_id))
		.first(&state.db)
		.await?
	{
		let key = encryption_key(state)?;
		let api_key = secret_box::open(&row.encrypted_api_key, &row.nonce, &key)
			.map_err(|_| errors::provider_unavailable("The saved provider key could not be read."))?;
		let endpoint = chat_completions_uri(&row.base_url)?;
		let pinned = egress::check_resolved(transport::for_state(state).as_ref(), &endpoint).await?;
		return Ok(Selection {
			kind: ProviderKind::Byo,
			endpoint,
			model: row.model,
			api_key,
			pinned: Some(pinned),
		});
	}
	if preflight {
		let entitlement = crate::billing::require_active(&state.db, user_id, Utc::now()).await?;
		usage::require_chat_allowance(&state.db, user_id, &entitlement).await?;
	}
	let api_key = ZEN_KEY_SETTINGS
		.iter()
		.find_map(|name| state.secret(name))
		.ok_or_else(|| errors::provider_unavailable("The built-in agent provider is not configured."))?;
	Ok(Selection {
		kind: ProviderKind::Zen,
		endpoint: Url::parse(ZEN_ENDPOINT).expect("valid endpoint"),
		model: pricing::ZEN_MODEL.to_owned(),
		api_key,
		pinned: None,
	})
}
