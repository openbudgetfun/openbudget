use async_trait::async_trait;
use serde_json::Value;

/// Why a gateway call produced no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayError {
	/// The gateway refused the token: missing, unknown, expired or revoked.
	Unauthorized,
	/// The gateway answered with a JSON-RPC error.
	Rpc {
		/// The JSON-RPC error code, such as `-32602` or `-32002`.
		code: i64,
		/// The gateway's message, safe to show the model.
		message: String,
	},
	/// The gateway could not be reached or answered with something unexpected.
	Unavailable,
}

/// Sends one gateway request for the holder of `token`.
#[async_trait]
pub trait Gateway: Send + Sync + 'static {
	/// Calls `method` with `params` and returns the JSON-RPC `result`.
	async fn send(&self, token: &str, method: &str, params: Value) -> Result<Value, GatewayError>;
}
