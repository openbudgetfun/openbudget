//! Checks each `/mcp` bearer token with the Dart gateway.
//!
//! OpenBudget's authorization server lives in Dart: it issues OAuth access
//! tokens (`oba_`) to AI apps and personal access tokens (`obk_`) from the
//! app. This verifier asks the gateway's `caller/get` who a token belongs to
//! and which level it carries, then keeps the token on the caller so tools
//! can forward it.

use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;
use std::time::Instant;

use leptoskit_mcp::AuthKind;
use leptoskit_mcp::BearerVerifier;
use leptoskit_mcp::Caller;
use leptoskit_mcp::McpError;
use serde::Deserialize;
use serde_json::json;
use sha2::Digest;
use sha2::Sha256;

use super::gateway::Gateway;
use super::gateway::GatewayError;

/// How long a checked token is trusted before it is checked again. Every
/// tool call is checked by Dart anyway, so a revoked token can at most still
/// list tools for this long.
const TRUST_FOR: Duration = Duration::from_secs(30);

/// The most checked tokens remembered at once.
const MAX_REMEMBERED: usize = 4096;

/// What a verified caller carries for the handlers that serve it.
#[derive(Clone)]
pub struct Upstream {
	/// The AI app's bearer token, forwarded to the gateway on every call.
	pub token: Arc<str>,
	/// The OpenBudget user the token belongs to.
	pub user_id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct CallerView {
	user_id: String,
	scopes: Vec<String>,
	grant_id: String,
	auth: String,
	client_id: Option<String>,
	client_name: Option<String>,
}

/// The [`BearerVerifier`] that asks the Dart gateway.
pub struct GatewayVerifier {
	gateway: Arc<dyn Gateway>,
	remembered: Mutex<HashMap<[u8; 32], (Instant, Caller)>>,
}

impl GatewayVerifier {
	pub fn new(gateway: Arc<dyn Gateway>) -> Self {
		Self {
			gateway,
			remembered: Mutex::new(HashMap::new()),
		}
	}

	async fn check(&self, token: &str) -> Result<Caller, McpError> {
		let key: [u8; 32] = Sha256::digest(token.as_bytes()).into();
		let now = Instant::now();
		if let Some((at, caller)) = self.remembered.lock().unwrap().get(&key)
			&& now.duration_since(*at) < TRUST_FOR
		{
			return Ok(caller.clone());
		}

		let view = match self.gateway.send(token, "caller/get", json!({})).await {
			Ok(value) => serde_json::from_value::<CallerView>(value)
				.map_err(|_| McpError::internal("the gateway described the caller oddly"))?,
			Err(GatewayError::Unauthorized) => {
				self.remembered.lock().unwrap().remove(&key);
				return Err(McpError::Unauthorized("invalid bearer token".to_owned()));
			}
			Err(_) => return Err(McpError::internal("the gateway is unavailable")),
		};

		let oauth = view.auth == "oauth";
		let mut caller = Caller::with_scopes(format!("openbudget:{}", view.grant_id), view.scopes)
			.with_extension(Upstream {
				token: Arc::from(token),
				user_id: view.user_id,
			});
		caller.auth_kind = if oauth {
			AuthKind::OAuth
		} else {
			AuthKind::Pat
		};
		caller.client_id = view
			.client_id
			.or_else(|| (!oauth).then(|| "pat".to_owned()));
		caller.client_name = view.client_name;

		let mut remembered = self.remembered.lock().unwrap();
		if remembered.len() >= MAX_REMEMBERED {
			remembered.retain(|_, (at, _)| now.duration_since(*at) < TRUST_FOR);
			if remembered.len() >= MAX_REMEMBERED {
				remembered.clear();
			}
		}
		remembered.insert(key, (now, caller.clone()));
		Ok(caller)
	}
}

impl BearerVerifier for GatewayVerifier {
	fn verify<'a>(
		&'a self,
		token: &'a str,
	) -> Pin<Box<dyn Future<Output = Result<Caller, McpError>> + Send + 'a>> {
		Box::pin(self.check(token))
	}
}
