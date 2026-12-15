//! Gateway trait decoupling `leptoskit_mcp` protocol dispatch from tool/resource
//! execution. In production OpenBudget runs [`crate::mcp::native::NativeGateway`]
//! directly in-process against `BackendState` (zero HTTP hops); tests may also
//! inject deterministic mock gateways.

use async_trait::async_trait;
use serde_json::Value;

/// Why a gateway call produced no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayError {
	/// Token is missing, unknown, expired, or revoked.
	Unauthorized,
	/// Tool or resource returned a JSON-RPC error.
	Rpc {
		/// The JSON-RPC error code, such as `-32602` or `-32002`.
		code: i64,
		/// Safe error message for the model.
		message: String,
	},
	/// Backend storage or service is unavailable.
	Unavailable,
}

/// Executes one MCP gateway request for the holder of `token`.
#[async_trait]
pub trait Gateway: Send + Sync + 'static {
	/// Calls `method` (`caller/get`, `tools/call`, `prompts/get`, `resources/read`)
	/// with `params` and returns the JSON-RPC `result`.
	async fn send(&self, token: &str, method: &str, params: Value) -> Result<Value, GatewayError>;
}
