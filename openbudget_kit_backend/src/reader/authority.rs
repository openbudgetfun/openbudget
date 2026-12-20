//! Native LeptosKit reader authority: verifies the caller's session token,
//! confirms entity access, and loads kept receipt blobs directly from
//! `openbudget_db` (`ObjectBlob` + `ReceiptAttachment`) with zero HTTP hops.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use openbudget_db::Entity;
use openbudget_db::Id;
use openbudget_db::ObjectBlob;
use openbudget_db::ReceiptAttachment;
use openbudget_reader_types::CurrencyCode;
use openbudget_reader_types::MAX_FILE_BYTES;
use openbudget_reader_types::ProblemCode;
use reqwest::Client;
use reqwest::StatusCode;
use reqwest::Url;
use serde::Deserialize;
use serde_json::json;
use sha2::Digest;
use sha2::Sha256;
use tokio::time::Instant;
use uuid::Uuid;

use super::read_body;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;

pub(super) const AUTH_REPLY_BYTES: usize = 16 * 1024;
/// How long a verified `(token, entity)` pair is trusted before re-checking
/// in HTTP mode. Polling a running reader job hits `check` frequently, so
/// this short TTL avoids an upstream round-trip per poll while keeping
/// revocation windows tightly bounded.
const TRUST_FOR: Duration = Duration::from_secs(20);
/// The most verified `(token_hash, entity_id)` entries remembered at once.
const MAX_REMEMBERED: usize = 1024;
const SCAN_TIMEOUT: Duration = Duration::from_secs(10);
/// A durable scan is at most 6 MiB, but a small original kept exactly as
/// uploaded can reach the 12 MiB receipt limit. The fetch stays server-side,
/// so this bound is about memory and abuse, not the native bridge.
const MAX_KEPT_SCAN_BYTES: usize = MAX_FILE_BYTES;
const CAPABILITY_PATH: &str = "/api/storage/v1/blob";

pub(super) enum Authority {
	Native(BackendState),
	/// Loopback / HTTPS HTTP authority used by isolated HTTP-contract tests.
	Http(HttpAuthority),
}

pub(super) struct HttpAuthority {
	http: Client,
	origin: Url,
	entity_get: Url,
	receipt_get: Url,
	remembered: Mutex<HashMap<([u8; 32], Uuid), (Instant, OwnedBudget)>>,
	trust_for: Duration,
}

#[derive(Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct OwnedBudget {
	id: Uuid,
	pub(super) owner_id: Uuid,
	pub(super) base_currency_code: CurrencyCode,
}

impl Authority {
	/// Direct in-process authority backed by native LeptosKit `BackendState`.
	#[must_use]
	pub(super) fn native(state: BackendState) -> Self {
		Self::Native(state)
	}

	/// HTTP authority targeting an OpenBudget API origin (primarily for tests).
	#[must_use]
	pub(super) fn new(http: Client, origin: &str) -> Option<Self> {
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
		let mut entity_get = origin.clone();
		entity_get.set_path("/entity/get");
		let mut receipt_get = origin.clone();
		receipt_get.set_path("/receipt/getInboxDownload");
		Some(Self::Http(HttpAuthority {
			http,
			origin,
			entity_get,
			receipt_get,
			remembered: Mutex::new(HashMap::new()),
			trust_for: TRUST_FOR,
		}))
	}

	#[cfg(test)]
	pub(super) fn with_cache_ttl(mut self, ttl: Duration) -> Self {
		if let Self::Http(ref mut h) = self {
			h.trust_for = ttl;
		}
		self
	}

	pub(super) async fn check(
		&self,
		token: &str,
		entity: Uuid,
	) -> Result<OwnedBudget, ProblemCode> {
		match self {
			Self::Native(state) => {
				let user_id = state
					.resolve_user_token(token)
					.await
					.map_err(|_| ProblemCode::AuthenticationRequired)?;
				let eid: Id<Entity> = Id::from_uuid(entity);
				let (ent, _) = state
					.require_entity(user_id, eid, RoleLevel::Viewer)
					.await
					.map_err(|_| ProblemCode::BudgetUnavailable)?;
				let base_currency_code: CurrencyCode =
					serde_json::from_value(json!(ent.base_currency_code))
						.map_err(|_| ProblemCode::ServiceUnavailable)?;
				Ok(OwnedBudget {
					id: ent.id.uuid(),
					owner_id: ent.owner_id.uuid(),
					base_currency_code,
				})
			}
			Self::Http(h) => h.check(token, entity).await,
		}
	}

	/// Resolves a kept receipt either as a native storage reference or a
	/// signed `/api/storage/v1/blob` capability URL.
	pub(super) async fn kept_scan_url(
		&self,
		token: &str,
		entity: Uuid,
		receipt_id: Uuid,
	) -> Result<Url, ProblemCode> {
		match self {
			Self::Native(state) => {
				let user_id = state
					.resolve_user_token(token)
					.await
					.map_err(|_| ProblemCode::AuthenticationRequired)?;
				let eid: Id<Entity> = Id::from_uuid(entity);
				let _ = state
					.require_entity(user_id, eid, RoleLevel::Viewer)
					.await
					.map_err(|_| ProblemCode::BudgetUnavailable)?;
				let rid: Id<ReceiptAttachment> = Id::from_uuid(receipt_id);
				let row = ReceiptAttachment::query()
					.filter(|r| {
						r.id.eq(rid)
							& r.entity_id.eq(eid)
							& r.inbox_upload.eq(true)
							& r.inbox_kept_at.is_not_null()
					})
					.first(&state.db)
					.await
					.map_err(|_| ProblemCode::ServiceUnavailable)?
					.ok_or(ProblemCode::UnreadableDocument)?;
				// A kept PDF keeps its upload; only a compacted photo has its
				// own path.
				let path = row
					.storage_path
					.unwrap_or_else(|| format!("receipts/{}/{}", row.entity_id, row.id));
				Url::parse(&format!("https://blob.internal/{path}"))
					.map_err(|_| ProblemCode::ServiceUnavailable)
			}
			Self::Http(h) => h.kept_scan_url(token, entity, receipt_id).await,
		}
	}

	/// Loads kept scan bytes directly from `ObjectBlob` (native) or via signed capability URL (HTTP).
	pub(super) async fn kept_scan(&self, url: &Url) -> Result<Vec<u8>, ProblemCode> {
		match self {
			Self::Native(state) => {
				let path = url.path().trim_start_matches('/').to_owned();
				let blob = ObjectBlob::query()
					.filter(|b| b.storage_path.eq(path))
					.first(&state.db)
					.await
					.map_err(|_| ProblemCode::ServiceUnavailable)?
					.ok_or(ProblemCode::UnreadableDocument)?;
				if blob.bytes.len() > MAX_KEPT_SCAN_BYTES {
					return Err(ProblemCode::InputTooLarge);
				}
				if blob.bytes.is_empty() {
					return Err(ProblemCode::BlankInput);
				}
				Ok(blob.bytes)
			}
			Self::Http(h) => h.kept_scan(url).await,
		}
	}
}

impl HttpAuthority {
	async fn check(&self, token: &str, entity: Uuid) -> Result<OwnedBudget, ProblemCode> {
		use ProblemCode::*;

		let key: ([u8; 32], Uuid) = (Sha256::digest(token.as_bytes()).into(), entity);
		if !self.trust_for.is_zero() {
			let now = Instant::now();
			let remembered = self.remembered.lock().map_err(|_| ServiceUnavailable)?;
			if let Some((at, owned)) = remembered.get(&key)
				&& now.duration_since(*at) < self.trust_for
			{
				return Ok(owned.clone());
			}
		}

		let checked_at = Instant::now();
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
			StatusCode::UNAUTHORIZED => {
				if let Ok(mut remembered) = self.remembered.lock() {
					remembered.remove(&key);
				}
				return Err(AuthenticationRequired);
			}
			StatusCode::FORBIDDEN => {
				if let Ok(mut remembered) = self.remembered.lock() {
					remembered.remove(&key);
				}
				return Err(BudgetUnavailable);
			}
			StatusCode::OK | StatusCode::BAD_REQUEST => {}
			_ => return Err(ServiceUnavailable),
		}

		let body = read_body(response, AUTH_REPLY_BYTES)
			.await
			.ok_or(ServiceUnavailable)?;
		if status == StatusCode::BAD_REQUEST {
			let error: ApiErrorBody =
				serde_json::from_slice(&body).map_err(|_| ServiceUnavailable)?;
			let code = match error.class_name.as_str() {
				"NotFoundException" | "ForbiddenException" => BudgetUnavailable,
				"AuthenticationRequiredException" => AuthenticationRequired,
				_ => ServiceUnavailable,
			};
			if matches!(code, AuthenticationRequired | BudgetUnavailable)
				&& let Ok(mut remembered) = self.remembered.lock()
			{
				remembered.remove(&key);
			}
			return Err(code);
		}

		let owned: OwnedBudget = serde_json::from_slice(&body).map_err(|_| ServiceUnavailable)?;
		if owned.id != entity {
			return Err(ServiceUnavailable);
		}

		if !self.trust_for.is_zero()
			&& let Ok(mut remembered) = self.remembered.lock()
		{
			let now = Instant::now();
			if remembered.len() >= MAX_REMEMBERED && !remembered.contains_key(&key) {
				remembered.retain(|_, (at, _)| now.duration_since(*at) < self.trust_for);
				if remembered.len() >= MAX_REMEMBERED {
					remembered.clear();
				}
			}
			remembered.insert(key, (checked_at, owned.clone()));
		}

		Ok(owned)
	}

	async fn kept_scan_url(
		&self,
		token: &str,
		entity: Uuid,
		receipt_id: Uuid,
	) -> Result<Url, ProblemCode> {
		use ProblemCode::*;

		let response = self
			.http
			.post(self.receipt_get.clone())
			.timeout(SCAN_TIMEOUT)
			.bearer_auth(token)
			.json(&json!({ "entityId": entity, "receiptId": receipt_id }))
			.send()
			.await
			.map_err(|_| ServiceUnavailable)?;
		let status = response.status();
		match status {
			StatusCode::UNAUTHORIZED => return Err(AuthenticationRequired),
			StatusCode::FORBIDDEN => return Err(BudgetUnavailable),
			StatusCode::OK | StatusCode::BAD_REQUEST | StatusCode::NOT_FOUND => {}
			_ => return Err(ServiceUnavailable),
		}

		let body = read_body(response, AUTH_REPLY_BYTES)
			.await
			.ok_or(ServiceUnavailable)?;
		if status != StatusCode::OK {
			let error: ApiErrorBody =
				serde_json::from_slice(&body).map_err(|_| ServiceUnavailable)?;
			return Err(match error.class_name.as_str() {
				"AuthenticationRequiredException" => AuthenticationRequired,
				"NotFoundException" | "ForbiddenException" => UnreadableDocument,
				_ => ServiceUnavailable,
			});
		}

		let raw: String = serde_json::from_slice(&body).map_err(|_| ServiceUnavailable)?;
		self.capability_url(&raw)
	}

	async fn kept_scan(&self, url: &Url) -> Result<Vec<u8>, ProblemCode> {
		use ProblemCode::*;

		let mut response = self
			.http
			.get(url.clone())
			.timeout(SCAN_TIMEOUT)
			.send()
			.await
			.map_err(|_| ServiceUnavailable)?;
		if response.status() != StatusCode::OK {
			return Err(UnreadableDocument);
		}
		if response
			.content_length()
			.is_some_and(|length| length > MAX_KEPT_SCAN_BYTES as u64)
		{
			return Err(InputTooLarge);
		}

		let mut body = Vec::new();
		while let Some(chunk) = response
			.chunk()
			.await
			.map_err(|_| ServiceUnavailable)?
		{
			if chunk.len() > MAX_KEPT_SCAN_BYTES - body.len() {
				return Err(InputTooLarge);
			}
			body.extend_from_slice(&chunk);
		}
		if body.is_empty() {
			return Err(BlankInput);
		}
		Ok(body)
	}

	fn capability_url(&self, raw: &str) -> Result<Url, ProblemCode> {
		use ProblemCode::*;

		let capability = Url::parse(raw).map_err(|_| ServiceUnavailable)?;
		if capability.path() != CAPABILITY_PATH
			|| !capability
				.query_pairs()
				.any(|(key, value)| key == "method" && value == "temporaryFile")
			|| !capability
				.query_pairs()
				.any(|(key, value)| key == "storage" && value == "private")
		{
			return Err(ServiceUnavailable);
		}

		let mut destination = self.origin.clone();
		destination.set_path(capability.path());
		destination.set_query(capability.query());
		destination.set_fragment(None);
		Ok(destination)
	}
}

#[derive(Deserialize)]
struct ApiErrorBody {
	#[serde(rename = "className", alias = "code")]
	class_name: String,
}
