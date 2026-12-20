//! Plaid transport. Provider bodies can contain credentials even on error.
use std::time::Duration;

use async_trait::async_trait;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::ApiError;
use super::BackendState;
use super::invalid;
use crate::secret_box;

#[async_trait]
pub(super) trait Provider: Sync {
	async fn post(&self, path: &str, body: Value) -> Result<Vec<u8>, ApiError>;
}

pub(super) struct Http {
	client: reqwest::Client,
	base: String,
	client_id: String,
	secret: String,
}

#[async_trait]
impl Provider for Http {
	async fn post(&self, path: &str, mut body: Value) -> Result<Vec<u8>, ApiError> {
		body["client_id"] = Value::String(self.client_id.clone());
		body["secret"] = Value::String(self.secret.clone());
		let response = self
			.client
			.post(format!("{}{path}", self.base))
			.json(&body)
			.send()
			.await
			.map_err(|_| invalid("Plaid request failed."))?;
		if !response.status().is_success() {
			return Err(invalid(format!(
				"Plaid request failed ({}).",
				response.status().as_u16()
			)));
		}
		crate::provider_body::read(response)
			.await
			.map_err(|_| invalid("Plaid response was incomplete or too large."))
	}
}

pub(super) struct Config {
	pub key: String,
	pub countries: Vec<String>,
	pub products: Vec<String>,
	pub sandbox: bool,
	pub http: Http,
}

fn csv(setting: Option<String>, default: &str) -> Vec<String> {
	let mut values = Vec::new();
	for value in setting
		.as_deref()
		.unwrap_or_default()
		.split(',')
		.map(str::trim)
	{
		if !value.is_empty() && !values.iter().any(|v| v == value) {
			values.push(value.to_owned())
		}
	}
	if values.is_empty() {
		return default.split(',').map(str::to_owned).collect();
	}
	values
}

impl Config {
	pub fn load(state: &BackendState) -> Result<Self, ApiError> {
		let missing = || {
			invalid("Plaid credentials are missing. Configure PLAID_CLIENT_ID and PLAID_SECRET.")
		};
		let client_id = state.secret("PLAID_CLIENT_ID").ok_or_else(missing)?;
		let secret = state.secret("PLAID_SECRET").ok_or_else(missing)?;
		let key = state
			.secret("PLAID_TOKEN_ENCRYPTION_KEY")
			.ok_or_else(|| invalid("PLAID_TOKEN_ENCRYPTION_KEY is not configured."))?;
		secret_box::seal("check", &key)
			.map_err(|_| invalid("Invalid PLAID_TOKEN_ENCRYPTION_KEY."))?;
		let env = state
			.secret("PLAID_ENV")
			.unwrap_or_else(|| "sandbox".into())
			.to_ascii_lowercase();
		if !matches!(env.as_str(), "production" | "development" | "sandbox") {
			return Err(invalid("Invalid PLAID_ENV."));
		}
		let base = state
			.secret("PLAID_BASE_URL")
			.unwrap_or_else(|| format!("https://{env}.plaid.com"));
		let url = url::Url::parse(&base).map_err(|_| invalid("Invalid PLAID_BASE_URL."))?;
		let local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "[::1]"));
		if !(url.scheme() == "https" || (local && url.scheme() == "http"))
			|| url.query().is_some()
			|| url.fragment().is_some()
			|| !url.username().is_empty()
			|| url.password().is_some()
		{
			return Err(invalid("Invalid PLAID_BASE_URL."));
		}
		let client = reqwest::Client::builder()
			.timeout(Duration::from_secs(30))
			.redirect(reqwest::redirect::Policy::none())
			.build()
			.map_err(|_| invalid("Plaid transport unavailable."))?;
		Ok(Self {
			http: Http {
				client,
				base: base.trim_end_matches('/').to_owned(),
				client_id,
				secret,
			},
			key,
			countries: csv(state.secret("PLAID_COUNTRY_CODES"), "US"),
			products: csv(state.secret("PLAID_PRODUCTS"), "auth,transactions"),
			sandbox: env == "sandbox" && (local || url.host_str() == Some("sandbox.plaid.com")),
		})
	}
}

pub(super) async fn post<T: DeserializeOwned>(
	provider: &dyn Provider,
	path: &str,
	body: Value,
) -> Result<T, ApiError> {
	let bytes = provider.post(path, body).await?;
	serde_json::from_slice(&bytes).map_err(|_| invalid("Plaid returned an unexpected response."))
}
