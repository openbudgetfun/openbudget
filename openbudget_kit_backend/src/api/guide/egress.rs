//! Keeps user-supplied provider URLs pointed at the public internet.
//!
//! A bring-your-own provider makes the server send requests to a host the
//! user chose and feed the reply back to them. Without this guard that host
//! could be the server's own network: loopback, a private range, or a cloud
//! metadata address.
//!
//! [`check_host_name`] rejects names and IP literals that are obviously
//! internal when the URL is saved. [`check_resolved`] resolves the name
//! before each call and rejects it when any address is internal; the call
//! then connects only to the addresses it checked (see
//! [`super::transport::ProviderRequest::pinned`]), which closes the window
//! the earlier server left between the check and the connection.

use std::net::IpAddr;
use std::net::Ipv4Addr;
use std::net::Ipv6Addr;

use url::Url;

use super::errors;
use super::transport::GuideTransport;
use crate::api::codec::ApiError;

const INTERNAL_SUFFIXES: [&str; 4] = [".localhost", ".local", ".internal", ".home.arpa"];

fn strip_brackets(host: &str) -> &str {
	host.strip_prefix('[')
		.and_then(|h| h.strip_suffix(']'))
		.unwrap_or(host)
}

/// Rejects a host that names an internal destination.
///
/// # Errors
///
/// `ValidationException` "baseUrl must point at a public host."
pub fn check_host_name(host: &str) -> Result<(), ApiError> {
	let name = host.to_lowercase();
	let refuse = || ApiError::validation("baseUrl must point at a public host.");
	if name == "localhost" || INTERNAL_SUFFIXES.iter().any(|s| name.ends_with(s)) {
		return Err(refuse());
	}
	if let Ok(literal) = strip_brackets(&name).parse::<IpAddr>()
		&& is_internal(literal)
	{
		return Err(refuse());
	}
	Ok(())
}

/// Resolves `url`'s host and returns its addresses when every one is public.
///
/// # Errors
///
/// `AgentProviderUnavailableException` when the host does not resolve or any
/// address is internal; `ValidationException` for an internal name.
pub async fn check_resolved(
	transport: &dyn GuideTransport,
	url: &Url,
) -> Result<Vec<IpAddr>, ApiError> {
	let host = url.host_str().unwrap_or_default();
	check_host_name(host)?;
	let addresses = transport
		.lookup(strip_brackets(host))
		.await
		.map_err(|_| errors::provider_unavailable("The agent provider host could not be resolved."))?;
	if addresses.is_empty() || addresses.iter().any(|a| is_internal(*a)) {
		return Err(errors::provider_unavailable(
			"The agent provider host is not a public address.",
		));
	}
	Ok(addresses)
}

/// Whether `address` is loopback, private, link-local, shared or reserved.
#[must_use]
pub fn is_internal(address: IpAddr) -> bool {
	match address {
		IpAddr::V4(v4) => is_internal_v4(v4),
		IpAddr::V6(v6) => is_internal_v6(v6),
	}
}

fn is_internal_v4(address: Ipv4Addr) -> bool {
	let [a, b, c, _] = address.octets();
	a == 0 // this network
		|| a == 10
		|| a == 127
		|| (a == 100 && (64..=127).contains(&b)) // carrier-grade NAT
		|| (a == 169 && b == 254) // link-local and cloud metadata
		|| (a == 172 && (16..=31).contains(&b))
		|| (a == 192 && b == 168)
		|| (a == 192 && b == 0 && c == 0) // IETF protocol assignments
		|| (a == 198 && (b == 18 || b == 19)) // benchmarking
		|| a >= 224 // multicast and reserved
}

fn is_internal_v6(address: Ipv6Addr) -> bool {
	if address.is_loopback() || address.is_multicast() {
		return true;
	}
	let bytes = address.octets();
	// IPv4-mapped IPv6 (::ffff:a.b.c.d) inherits the IPv4 answer.
	if bytes[..10].iter().all(|b| *b == 0) && bytes[10] == 0xff && bytes[11] == 0xff {
		return is_internal_v4(Ipv4Addr::new(bytes[12], bytes[13], bytes[14], bytes[15]));
	}
	let link_local = bytes[0] == 0xfe && (bytes[1] & 0xc0) == 0x80; // fe80::/10
	let unspecified = bytes.iter().all(|b| *b == 0);
	let unique_local = (bytes[0] & 0xfe) == 0xfc; // fc00::/7
	link_local || unspecified || unique_local
}

#[cfg(test)]
mod tests {
	use std::net::IpAddr;
	use std::sync::Arc;

	use super::*;
	use crate::api::guide::provider::base_uri;
	use crate::api::guide::testing::ScriptedTransport;

	// the earlier agent_egress_guard_test: Given a provider base URL
	#[test]
	fn when_an_internal_base_url_is_given_then_saving_is_rejected() {
		for url in [
			"https://localhost/v1",
			"https://api.localhost/v1",
			"https://metadata.internal/v1",
			"https://printer.local/v1",
			"https://127.0.0.1/v1",
			"https://10.1.2.3/v1",
			"https://172.20.0.1/v1",
			"https://192.168.1.1/v1",
			"https://169.254.169.254/latest",
			"https://100.64.0.1/v1",
			"https://0.0.0.0/v1",
			"https://[::1]/v1",
			"https://[fd00::1]/v1",
			"https://[fe80::1]/v1",
			"https://[::ffff:10.0.0.1]/v1",
		] {
			let err = base_uri(url).expect_err(url);
			assert_eq!(err.code, "ValidationException", "{url}");
		}
	}

	#[test]
	fn when_a_public_base_url_is_given_then_it_is_accepted() {
		for url in [
			"https://api.openai.com/v1",
			"https://openrouter.ai/api/v1",
			"https://8.8.8.8/v1",
			"https://[2606:4700:4700::1111]/v1",
		] {
			assert_eq!(base_uri(url).expect(url).scheme(), "https");
		}
	}

	// Given a host checked before a call
	#[tokio::test]
	async fn when_it_resolves_to_a_public_address_then_it_passes() {
		let transport = ScriptedTransport::resolving(vec!["8.8.8.8".parse::<IpAddr>().unwrap()]);
		let url = Url::parse("https://api.test/v1").unwrap();
		let addrs = check_resolved(transport.as_ref(), &url).await.unwrap();
		assert_eq!(addrs, vec!["8.8.8.8".parse::<IpAddr>().unwrap()]);
	}

	#[tokio::test]
	async fn when_any_address_is_private_then_it_is_refused() {
		let transport = ScriptedTransport::resolving(vec![
			"8.8.8.8".parse().unwrap(),
			"10.0.0.7".parse().unwrap(),
		]);
		let url = Url::parse("https://api.test/v1").unwrap();
		let err = check_resolved(transport.as_ref(), &url).await.unwrap_err();
		assert_eq!(err.code, "AgentProviderUnavailableException");
	}

	#[tokio::test]
	async fn when_it_does_not_resolve_then_it_is_refused() {
		let transport: Arc<ScriptedTransport> = ScriptedTransport::unresolvable();
		let url = Url::parse("https://api.test/v1").unwrap();
		let err = check_resolved(transport.as_ref(), &url).await.unwrap_err();
		assert_eq!(err.code, "AgentProviderUnavailableException");
	}
}
