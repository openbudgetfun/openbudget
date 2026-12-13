//! The Dart side of the MCP server: `POST /agent/v1/mcp-gateway`.
//!
//! Every call carries the AI app's own bearer token. Dart checks it again,
//! runs the tool, prompt or read as the token's owner and keeps tools within
//! the token's level, so this server can never widen what a connection may
//! do. Requests and answers are JSON-RPC 2.0, so results pass through to the
//! MCP client unchanged.

use std::time::Duration;

use async_trait::async_trait;
use reqwest::Client;
use reqwest::StatusCode;
use reqwest::Url;
use serde_json::Value;
use serde_json::json;

/// Where Dart serves the gateway, on its web server.
pub const GATEWAY_PATH: &str = "/agent/v1/mcp-gateway";

/// The longest a tool may run: a tax report or an import can take a while.
const CALL_TIMEOUT: Duration = Duration::from_secs(60);

/// The largest answer read back. Tool results are compact JSON; this only
/// stops a broken upstream from filling memory.
const MAX_REPLY_BYTES: usize = 8 * 1024 * 1024;

/// Why a gateway call produced no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayError {
	/// Dart refused the token: missing, unknown, expired or revoked.
	Unauthorized,
	/// Dart answered with a JSON-RPC error.
	Rpc {
		/// The JSON-RPC error code, such as `-32602` or `-32002`.
		code: i64,
		/// Dart's message, safe to show the model.
		message: String,
	},
	/// Dart could not be reached or answered with something unexpected.
	Unavailable,
}

/// Sends one gateway request for the holder of `token`.
#[async_trait]
pub trait Gateway: Send + Sync + 'static {
	/// Calls `method` with `params` and returns the JSON-RPC `result`.
	async fn send(&self, token: &str, method: &str, params: Value) -> Result<Value, GatewayError>;
}

/// The gateway over HTTPS (or HTTP to a loopback address in development).
pub struct HttpGateway {
	http: Client,
	endpoint: Url,
}

impl HttpGateway {
	/// A gateway client for the Dart web server at `origin`, or `None` when
	/// the origin is not `https://`, or `http://` to a loopback address, with
	/// nothing after the host.
	#[must_use]
	pub fn new(origin: &str) -> Option<Self> {
		let origin = Url::parse(origin).ok()?;
		let loopback = match origin.host()? {
			url::Host::Ipv4(ip) => ip.is_loopback(),
			url::Host::Ipv6(ip) => ip.is_loopback(),
			url::Host::Domain(domain) => domain == "localhost",
		};
		if !(origin.scheme() == "https" || origin.scheme() == "http" && loopback)
			|| !origin.username().is_empty()
			|| origin.password().is_some()
			|| origin.query().is_some()
			|| origin.fragment().is_some()
			|| origin.path() != "/"
		{
			return None;
		}
		let mut endpoint = origin;
		endpoint.set_path(GATEWAY_PATH);
		let http = Client::builder()
			.redirect(reqwest::redirect::Policy::none())
			.no_proxy()
			.timeout(CALL_TIMEOUT)
			.build()
			.ok()?;
		Some(Self { http, endpoint })
	}

	/// The gateway URL requests go to.
	#[must_use]
	pub fn endpoint(&self) -> &Url {
		&self.endpoint
	}
}

#[async_trait]
impl Gateway for HttpGateway {
	async fn send(&self, token: &str, method: &str, params: Value) -> Result<Value, GatewayError> {
		let mut response = self
			.http
			.post(self.endpoint.clone())
			.bearer_auth(token)
			.json(&json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }))
			.send()
			.await
			.map_err(|_| GatewayError::Unavailable)?;
		let status = response.status();
		if status == StatusCode::UNAUTHORIZED {
			return Err(GatewayError::Unauthorized);
		}
		if status != StatusCode::OK && status != StatusCode::BAD_REQUEST {
			return Err(GatewayError::Unavailable);
		}
		if response
			.content_length()
			.is_some_and(|length| length > MAX_REPLY_BYTES as u64)
		{
			return Err(GatewayError::Unavailable);
		}
		let mut bytes = Vec::new();
		while let Some(chunk) = response
			.chunk()
			.await
			.map_err(|_| GatewayError::Unavailable)?
		{
			if chunk.len() > MAX_REPLY_BYTES - bytes.len() {
				return Err(GatewayError::Unavailable);
			}
			bytes.extend_from_slice(&chunk);
		}
		let reply: Value = serde_json::from_slice(&bytes).map_err(|_| GatewayError::Unavailable)?;
		answer(reply)
	}
}

/// The `result` of a JSON-RPC reply, or its error.
pub(super) fn answer(mut reply: Value) -> Result<Value, GatewayError> {
	if let Some(error) = reply.get("error") {
		let code = error.get("code").and_then(Value::as_i64).unwrap_or(-32603);
		let message = error
			.get("message")
			.and_then(Value::as_str)
			.unwrap_or("The request failed.")
			.to_owned();
		if code == -32001 {
			return Err(GatewayError::Unauthorized);
		}
		return Err(GatewayError::Rpc { code, message });
	}
	reply
		.get_mut("result")
		.map(Value::take)
		.ok_or(GatewayError::Unavailable)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_https_or_loopback_origins_are_accepted() {
		assert!(HttpGateway::new("https://app.openbudget.app").is_some());
		assert!(HttpGateway::new("http://127.0.0.1:8082").is_some());
		assert!(HttpGateway::new("http://localhost:8082/").is_some());
		assert!(HttpGateway::new("http://app.openbudget.app").is_none());
		assert!(HttpGateway::new("https://app.openbudget.app/api").is_none());
		assert!(HttpGateway::new("https://user:pass@app.openbudget.app").is_none());
		assert!(HttpGateway::new("not a url").is_none());
		let gateway = HttpGateway::new("https://app.openbudget.app").unwrap();
		assert_eq!(
			gateway.endpoint().as_str(),
			"https://app.openbudget.app/agent/v1/mcp-gateway"
		);
	}

	#[test]
	fn replies_become_results_or_errors() {
		assert_eq!(
			answer(json!({ "jsonrpc": "2.0", "id": 1, "result": { "ok": true } })),
			Ok(json!({ "ok": true }))
		);
		assert_eq!(
			answer(
				json!({ "jsonrpc": "2.0", "id": 1, "error": { "code": -32602, "message": "entityId is required." } })
			),
			Err(GatewayError::Rpc {
				code: -32602,
				message: "entityId is required.".to_owned()
			})
		);
		assert_eq!(
			answer(
				json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32001, "message": "Unauthorized" } })
			),
			Err(GatewayError::Unauthorized)
		);
		assert_eq!(
			answer(json!({ "jsonrpc": "2.0" })),
			Err(GatewayError::Unavailable)
		);
	}
}
