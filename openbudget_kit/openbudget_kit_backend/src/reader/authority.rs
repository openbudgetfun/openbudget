use openbudget_reader_types::CurrencyCode;
use openbudget_reader_types::ProblemCode;
use reqwest::Client;
use reqwest::StatusCode;
use reqwest::Url;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use super::read_body;

pub(super) const AUTH_REPLY_BYTES: usize = 16 * 1024;

pub(super) struct Authority {
	http: Client,
	entity_get: Url,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OwnedBudget {
	id: Uuid,
	pub(super) owner_id: Uuid,
	pub(super) base_currency_code: CurrencyCode,
}

impl Authority {
	pub(super) fn new(http: Client, origin: &str) -> Option<Self> {
		let mut origin = Url::parse(origin).ok()?;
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
		origin.set_path("/entity/get");
		Some(Self {
			http,
			entity_get: origin,
		})
	}

	pub(super) async fn check(
		&self,
		token: &str,
		entity: Uuid,
	) -> Result<OwnedBudget, ProblemCode> {
		use ProblemCode::*;

		let response = self
			.http
			.post(self.entity_get.clone())
			.bearer_auth(token)
			.json(&json!({ "entityId": entity }))
			.send()
			.await
			.map_err(|_| ServiceUnavailable)?;
		let status = response.status();
		match status {
			StatusCode::UNAUTHORIZED => return Err(AuthenticationRequired),
			StatusCode::FORBIDDEN => return Err(BudgetUnavailable),
			StatusCode::OK | StatusCode::BAD_REQUEST => {}
			_ => return Err(ServiceUnavailable),
		}

		let body = read_body(response, AUTH_REPLY_BYTES)
			.await
			.ok_or(ServiceUnavailable)?;
		if status == StatusCode::BAD_REQUEST {
			let error: ServerpodError =
				serde_json::from_slice(&body).map_err(|_| ServiceUnavailable)?;
			return Err(match error.class_name.as_str() {
				"NotFoundException" | "ForbiddenException" => BudgetUnavailable,
				"AuthenticationRequiredException" => AuthenticationRequired,
				_ => ServiceUnavailable,
			});
		}

		let owned: OwnedBudget = serde_json::from_slice(&body).map_err(|_| ServiceUnavailable)?;
		if owned.id != entity {
			return Err(ServiceUnavailable);
		}
		Ok(owned)
	}
}

#[derive(Deserialize)]
struct ServerpodError {
	#[serde(rename = "__className__", alias = "className")]
	class_name: String,
}
