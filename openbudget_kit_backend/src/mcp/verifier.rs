//! Verifies each `/mcp` bearer token against the gateway (`NativeGateway`
//! checks OAuth access tokens and `obk_` personal access tokens directly
//! in-process). Nothing is remembered between requests, so a revoked token
//! or connection is refused on its next request.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use leptoskit_mcp::AuthKind;
use leptoskit_mcp::BearerVerifier;
use leptoskit_mcp::Caller;
use leptoskit_mcp::McpError;
use serde::Deserialize;
use serde_json::json;

use super::gateway::Gateway;
use super::gateway::GatewayError;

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

/// The [`BearerVerifier`] that asks the gateway.
pub struct GatewayVerifier {
	gateway: Arc<dyn Gateway>,
}

impl GatewayVerifier {
	pub fn new(gateway: Arc<dyn Gateway>) -> Self {
		Self { gateway }
	}

	async fn check(&self, token: &str) -> Result<Caller, McpError> {
		let view = match self.gateway.send(token, "caller/get", json!({})).await {
			Ok(value) => serde_json::from_value::<CallerView>(value)
				.map_err(|_| McpError::internal("the gateway described the caller oddly"))?,
			Err(GatewayError::Unauthorized) => {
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
