//! What the privacy relay forwards, and to where.
//!
//! The relay sends sealed request bodies to a Tinfoil enclave. It holds the
//! provider key, so a person's device never does, but it has no key that
//! opens a body: the device encrypts each request to a key it has already
//! checked belongs to an attested enclave.

use std::time::Duration;

use url::Host;
use url::Url;

use crate::api::state::BackendState;

/// The setting holding the enclave provider's API key. Without it privacy
/// mode is not offered and every relay route refuses.
pub const API_KEY: &str = "TINFOIL_API_KEY";

/// Where the relay is mounted on the web server.
pub const RELAY_PATH: &str = "/private-ai";

/// The attestation bundle the device verifies before sending anything.
/// Fixed: neither a caller nor a setting chooses where it is read from.
pub const ATTESTATION_URL: &str = "https://atc.tinfoil.sh/attestation";

/// Enclave URLs must be on this host or one of its subdomains, and also be
/// a domain an attestation bundle the relay fetched named; see
/// [`ATTESTED_DOMAIN_GRACE`].
pub const ENCLAVE_HOST: &str = "tinfoil.sh";

/// The chat model the app asks for unless the person picks another. The
/// same DeepSeek model the reader uses, served inside an enclave.
pub const DEFAULT_MODEL: &str = "deepseek-v4-1-flash";

/// The speech-to-text model for spoken notes.
pub const TRANSCRIPTION_MODEL: &str = "whisper-large-v3-turbo";

/// The most output tokens one chat request may produce.
pub const MAX_OUTPUT_TOKENS: i64 = 8192;

/// The largest sealed chat request the relay reads.
pub const MAX_CHAT_REQUEST_BYTES: usize = 512 * 1024;

/// The largest sealed audio upload the relay reads: a few minutes of
/// compressed speech.
pub const MAX_AUDIO_REQUEST_BYTES: usize = 8 * 1024 * 1024;

/// The largest enclave reply the relay passes back.
pub const MAX_RESPONSE_BYTES: usize = 4 * 1024 * 1024;

/// How long the relay waits for the enclave.
pub const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(120);

/// How long a caller may take to send a sealed body. Long enough for the
/// largest recording on a slow connection.
pub const REQUEST_READ_TIMEOUT: Duration = Duration::from_secs(60);

/// The hold for one audio transcription: $0.05.
pub const AUDIO_HOLD_MICRO_USD: i64 = 50_000;

/// The largest attestation bundle the relay passes on.
pub const MAX_ATTESTATION_BYTES: usize = 2 * 1024 * 1024;

/// How long the relay waits for the attestation bundle.
pub const ATTESTATION_TIMEOUT: Duration = Duration::from_secs(20);

/// How long a fetched attestation bundle is served from memory.
pub const ATTESTATION_CACHE: Duration = Duration::from_secs(5 * 60);

/// After a failed attestation fetch, how long the relay answers from that
/// failure instead of calling the provider again.
pub const ATTESTATION_RETRY: Duration = Duration::from_secs(30);

/// How long an enclave domain a fetched bundle named stays one the relay
/// forwards to, so a device holding the previous bundle keeps working
/// across a refresh.
pub const ATTESTED_DOMAIN_GRACE: Duration = Duration::from_secs(60 * 60);

/// Ceiling rates for one enclave model, in micro-dollars per million tokens.
///
/// These are not the provider's prices. The enclave reports the real cost
/// of each call; these ceilings only size the allowance hold before a
/// call, and price a call whose cost the enclave did not report. They sit
/// above the rates published at <https://tinfoil.sh/pricing> on 2026-12-06,
/// so a hold never runs short. Recheck them when the provider's prices
/// change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModelRate {
	pub input_micro_usd_per_million: i64,
	pub output_micro_usd_per_million: i64,
}

/// Chat models the relay forwards, with ceiling rates, in the order the
/// status lists them.
pub const CHAT_MODELS: [(&str, ModelRate); 4] = [
	(
		"deepseek-v4-1-flash",
		ModelRate {
			input_micro_usd_per_million: 1_000_000,
			output_micro_usd_per_million: 4_000_000,
		},
	),
	(
		"gpt-oss-120b",
		ModelRate {
			input_micro_usd_per_million: 1_000_000,
			output_micro_usd_per_million: 4_000_000,
		},
	),
	(
		"glm-5-3",
		ModelRate {
			input_micro_usd_per_million: 3_000_000,
			output_micro_usd_per_million: 12_000_000,
		},
	),
	(
		"kimi-k3-1-pro",
		ModelRate {
			input_micro_usd_per_million: 3_000_000,
			output_micro_usd_per_million: 12_000_000,
		},
	),
];

/// Speech-to-text models the relay forwards.
pub const AUDIO_MODELS: [&str; 2] = ["whisper-large-v3-turbo", "voxtral-small-24b"];

/// The ceiling rate of an allowed chat model.
#[must_use]
pub fn chat_rate(model: &str) -> Option<ModelRate> {
	CHAT_MODELS.iter().find(|(name, _)| *name == model).map(|(_, rate)| *rate)
}

/// The names of the allowed chat models.
#[must_use]
pub fn chat_model_names() -> Vec<&'static str> {
	CHAT_MODELS.iter().map(|(name, _)| *name).collect()
}

/// The provider key, or `None` when privacy mode is not configured.
#[must_use]
pub fn api_key(state: &BackendState) -> Option<String> {
	state.secret(API_KEY)
}

/// The enclave `raw` names, when the relay may forward to it: HTTPS on the
/// provider's host or a subdomain, the default port, no credentials, and
/// no path, query or fragment of its own.
#[must_use]
pub fn enclave_url(raw: &str) -> Option<Url> {
	let url = Url::parse(raw.trim()).ok()?;
	let Some(Host::Domain(host)) = url.host() else {
		return None;
	};
	let host = host.to_ascii_lowercase();
	let on_provider = host == ENCLAVE_HOST || host.ends_with(&format!(".{ENCLAVE_HOST}"));
	let allowed = url.scheme() == "https"
		&& url.username().is_empty()
		&& url.password().is_none()
		// `:443`, the default, parses away; any other port remains.
		&& url.port().is_none()
		&& on_provider
		&& url.path() == "/"
		&& url.query().is_none()
		&& url.fragment().is_none();
	allowed.then_some(url)
}

#[cfg(test)]
mod tests {
	use super::*;

	// the earlier private_ai_rules_test: Given an enclave URL from the device
	#[test]
	fn then_https_on_the_provider_host_or_a_subdomain_is_allowed() {
		assert!(enclave_url("https://inference.tinfoil.sh").is_some());
		assert!(enclave_url("https://inference.tinfoil.sh/").is_some());
		assert!(enclave_url("https://tinfoil.sh").is_some());
		assert!(enclave_url("https://router.inf6.tinfoil.sh").is_some());
		assert!(enclave_url("https://Inference.TINFOIL.sh").is_some());
	}

	#[test]
	fn then_anything_that_could_reach_another_host_is_refused() {
		for url in [
			"http://inference.tinfoil.sh",
			"https://tinfoil.sh.example.com",
			"https://eviltinfoil.sh",
			"https://user:pw@inference.tinfoil.sh",
			"https://user@inference.tinfoil.sh",
			"https://inference.tinfoil.sh:8443",
			"https://inference.tinfoil.sh/v1",
			"https://inference.tinfoil.sh?x=1",
			"https://inference.tinfoil.sh#x",
			"https://inference.tinfoil.sh.",
			"https://127.0.0.1",
			"https://[::1]",
			"https://example.com",
			"inference.tinfoil.sh",
			"",
		] {
			assert!(enclave_url(url).is_none(), "{url}");
		}
	}

	#[test]
	fn every_listed_model_has_a_positive_ceiling() {
		assert_eq!(chat_model_names()[0], DEFAULT_MODEL);
		for (name, rate) in CHAT_MODELS {
			assert!(rate.input_micro_usd_per_million > 0, "{name}");
			assert!(rate.output_micro_usd_per_million > 0, "{name}");
		}
		assert!(AUDIO_MODELS.contains(&TRANSCRIPTION_MODEL));
		assert_eq!(chat_rate("some-other-model"), None);
	}
}
