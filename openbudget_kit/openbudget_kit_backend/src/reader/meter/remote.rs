use std::io;
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use chrono::DateTime;
use chrono::Utc;
use openbudget_reader_types::ProblemCode;
use openbudget_reader_types::ProblemCode::*;
use reqwest::Client;
use reqwest::StatusCode;
use reqwest::Url;
use reqwest::dns::Addrs;
use reqwest::dns::Name;
use reqwest::dns::Resolve;
use reqwest::dns::Resolving;
use reqwest::header::CONTENT_TYPE;
use reqwest::header::HeaderValue;
use serde::Deserialize;
use serde::Serialize;
use url::Host;
use uuid::Uuid;

use super::Attempt;
use super::Meter;
use super::Reservation;
use super::Settlement;
use crate::reader::read_body;

const PATH: &str = "/internal/reader/usage";
const KEY_HEADER: &str = "x-reader-usage-key";
const KEY_CONFIG: &str = "readerUsageServiceKey";
const ORIGIN_CONFIG: &str = "OPENBUDGET_READER_USAGE_URL";
const REQUEST_TIMEOUT: Duration = Duration::from_millis(1200);
const MAX_REPLY_BYTES: usize = 1024;
const RETRY_BACKOFFS: [Duration; 2] = [Duration::from_millis(100), Duration::from_millis(300)];

pub(in crate::reader) struct HttpMeter {
	http: Client,
	endpoint: Url,
	key: HeaderValue,
}

impl HttpMeter {
	pub(in crate::reader) fn from_env() -> Option<Self> {
		let (Ok(origin), Ok(key)) = (std::env::var(ORIGIN_CONFIG), std::env::var(KEY_CONFIG))
		else {
			return None;
		};
		let meter = Self::new(&origin, &key, REQUEST_TIMEOUT);
		if meter.is_none() {
			eprintln!("Invalid reader metering configuration for {ORIGIN_CONFIG} or {KEY_CONFIG}");
		}
		meter
	}

	fn new(origin: &str, key: &str, timeout: Duration) -> Option<Self> {
		let endpoint = endpoint(origin)?;
		let key = key.trim();
		if !(32..=256).contains(&key.len())
			|| !key
				.bytes()
				.all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
		{
			return None;
		}
		let mut key = HeaderValue::from_str(key).ok()?;
		key.set_sensitive(true);
		let http = Client::builder()
			.redirect(reqwest::redirect::Policy::none())
			.retry(reqwest::retry::never())
			.no_proxy()
			.dns_resolver(Arc::new(PrivateDns))
			.connect_timeout(timeout)
			.timeout(timeout)
			.build()
			.ok()?;
		Some(Self {
			http,
			endpoint,
			key,
		})
	}

	async fn request(&self, attempt: Attempt, operation: Operation) -> Result<Reply, ProblemCode> {
		// Serialize once. Retries use the same operation, UUIDs and counts.
		let body = serde_json::to_vec(&Command {
			attempt_id: attempt.id,
			user_id: attempt.owner,
			purpose: attempt.purpose.wire(),
			operation,
		})
		.map_err(|_| MeteringInvalidRequest)?;
		let mut ambiguous = false;
		let mut backoffs = RETRY_BACKOFFS.into_iter();
		loop {
			match self.send(&body).await {
				Ok(reply) => return Ok(reply),
				Err(failure) => {
					ambiguous |= failure.ambiguous;
					if failure.retry
						&& let Some(delay) = backoffs.next()
					{
						tokio::time::sleep(delay).await;
						continue;
					}
					return Err(
						if ambiguous
							&& matches!(
								operation,
								Operation::Settle { .. } | Operation::SettleHeard { .. }
							)
							&& failure.retry
						{
							MeteringSettlementUnconfirmed
						} else {
							failure.code
						},
					);
				}
			}
		}
	}

	async fn send(&self, body: &[u8]) -> Result<Reply, Failure> {
		let response = self
			.http
			.post(self.endpoint.clone())
			.header(KEY_HEADER, self.key.clone())
			.header(CONTENT_TYPE, "application/json")
			.body(body.to_vec())
			.send()
			.await
			.map_err(|error| {
				Failure {
					code: MeteringUnavailable,
					retry: true,
					ambiguous: !error.is_connect(),
				}
			})?;
		let status = response.status();
		let protocol = || {
			Failure {
				code: if status.is_server_error() {
					MeteringUnavailable
				} else {
					MeteringProtocolError
				},
				retry: status.is_success() || status.is_server_error(),
				ambiguous: status.is_success() || status.is_server_error(),
			}
		};
		let body = read_body(response, MAX_REPLY_BYTES)
			.await
			.ok_or_else(protocol)?;
		if status == StatusCode::OK {
			return serde_json::from_slice(&body).map_err(|_| protocol());
		}
		let wire: Refusal = serde_json::from_slice(&body).map_err(|_| protocol())?;
		let code = refusal(status.as_u16(), &wire.code).ok_or_else(protocol)?;
		Err(Failure {
			code,
			retry: matches!(
				code,
				MeteringRequestTimeout | MeteringRateLimited | MeteringUnavailable
			),
			ambiguous: status.is_server_error(),
		})
	}
}

#[async_trait]
impl Meter for HttpMeter {
	async fn reserve(&self, attempt: Attempt) -> Result<Reservation, ProblemCode> {
		let reply = self.request(attempt, Operation::Reserve).await?;
		reservation(attempt, reply)
	}

	async fn settle(&self, attempt: Attempt, settlement: Settlement) -> Result<(), ProblemCode> {
		let (operation, expected) = match settlement {
			Settlement::Released => (Operation::Release, State::Released),
			Settlement::Charged(usage) => {
				let usage = usage.checked().ok_or(MeteringAnomaly)?;
				(
					Operation::Settle {
						prompt_tokens: usage.prompt_tokens,
						cached_tokens: usage.cached_tokens,
						completion_tokens: usage.completion_tokens,
					},
					State::Settled,
				)
			}
			Settlement::Heard { seconds } => {
				if seconds > super::MAX_REPORTED_SPEECH_SECONDS {
					return Err(MeteringAnomaly);
				}
				(
					Operation::SettleHeard {
						audio_seconds: seconds,
					},
					State::Settled,
				)
			}
			// Keep the lease on Dart. Reconciliation uses the original attempt ID.
			Settlement::UnreportedUsage => return Ok(()),
		};
		match self.request(attempt, operation).await?.state {
			state if state == expected => Ok(()),
			State::Settled => Err(ReservationAlreadySettled),
			State::Released => Err(ReservationAlreadyReleased),
			State::Reserved => Err(MeteringProtocolError),
		}
	}
}

fn reservation(attempt: Attempt, reply: Reply) -> Result<Reservation, ProblemCode> {
	match reply.state {
		State::Reserved if reply.expires_at > Utc::now() => {
			Ok(Reservation {
				attempt,
				expires_at: reply.expires_at,
			})
		}
		State::Reserved => Err(ReservationExpired),
		State::Settled => Err(ReservationAlreadySettled),
		State::Released => Err(ReservationAlreadyReleased),
	}
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Command {
	attempt_id: Uuid,
	user_id: Uuid,
	purpose: &'static str,
	#[serde(flatten)]
	operation: Operation,
}

#[derive(Clone, Copy, Serialize)]
#[serde(
	tag = "operation",
	rename_all = "snake_case",
	rename_all_fields = "camelCase"
)]
enum Operation {
	Reserve,
	Settle {
		prompt_tokens: u32,
		cached_tokens: u32,
		completion_tokens: u32,
	},
	/// A transcription settles the length of what it heard.
	#[serde(rename = "settle")]
	SettleHeard {
		audio_seconds: u32,
	},
	Release,
}

#[derive(Clone, Copy, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
enum State {
	Reserved,
	Settled,
	Released,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Reply {
	state: State,
	expires_at: DateTime<Utc>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Refusal {
	code: String,
}

struct Failure {
	code: ProblemCode,
	retry: bool,
	ambiguous: bool,
}

fn refusal(status: u16, code: &str) -> Option<ProblemCode> {
	Some(match (status, code) {
		(400, "invalid_request") => MeteringInvalidRequest,
		(401, "unauthorized") => MeteringUnauthorized,
		(403, "entitlement_required") => EntitlementRequired,
		(403, "byo_required") => ByoRequired,
		(404, "reservation_missing") => ReservationMissing,
		(404, "not_found") => MeteringNotFound,
		(408, "request_timeout") => MeteringRequestTimeout,
		(409, "attempt_conflict") => AttemptConflict,
		(409 | 410, "reservation_expired") => ReservationExpired,
		(413, "request_too_large") => MeteringRequestTooLarge,
		(415, "unsupported_media_type") => MeteringUnsupportedMediaType,
		(429, "allowance_exhausted") => AllowanceExhausted,
		(429, "rate_limited") => MeteringRateLimited,
		(503, "metering_unavailable") => MeteringUnavailable,
		_ => return None,
	})
}

fn endpoint(origin: &str) -> Option<Url> {
	let mut url = Url::parse(origin.trim()).ok()?;
	if !url.username().is_empty()
		|| url.password().is_some()
		|| url.path() != "/"
		|| url.query().is_some()
		|| url.fragment().is_some()
	{
		return None;
	}
	let host_allowed = match url.host()? {
		Host::Ipv4(ip) => allowed_ip(ip.into(), url.scheme()),
		Host::Ipv6(ip) => allowed_ip(ip.into(), url.scheme()),
		Host::Domain(host) => url.scheme() == "https" && host.ends_with(".internal"),
	};
	if !host_allowed {
		return None;
	}
	url.set_path(PATH);
	Some(url)
}

fn allowed_ip(ip: IpAddr, scheme: &str) -> bool {
	match scheme {
		"http" => ip.is_loopback(),
		"https" => ip.is_loopback() || private_ip(ip),
		_ => false,
	}
}

fn private_ip(ip: IpAddr) -> bool {
	match ip {
		IpAddr::V4(ip) => ip.is_private(),
		IpAddr::V6(ip) => ip.is_unique_local(),
	}
}

struct PrivateDns;

impl Resolve for PrivateDns {
	fn resolve(&self, name: Name) -> Resolving {
		Box::pin(async move {
			let addresses: Vec<_> = tokio::net::lookup_host((name.as_str(), 0)).await?.collect();
			if addresses.is_empty() || addresses.iter().any(|address| !private_ip(address.ip())) {
				return Err(io::Error::new(
					io::ErrorKind::PermissionDenied,
					"non-private metering destination",
				)
				.into());
			}
			Ok(Box::new(addresses.into_iter()) as Addrs)
		})
	}
}

#[cfg(test)]
mod tests;
