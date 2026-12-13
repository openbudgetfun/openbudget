//! Minimal, zero-dependency HTTP(S) URL and origin validation.

use std::net::Ipv4Addr;
use std::net::Ipv6Addr;

use crate::Error;

/// Validated HTTP(S) base URL normalized with a trailing slash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct BaseUrl {
	full: String,
	origin_len: usize,
}

impl BaseUrl {
	pub(crate) fn parse(raw: &str) -> Result<Self, Error> {
		let parsed = ParsedUrl::parse(raw).map_err(|()| Error::InvalidUrl)?;
		if parsed.query.is_some()
			|| parsed.fragment.is_some()
			|| parsed.path.split('/').any(|seg| seg == "." || seg == "..")
		{
			return Err(Error::InvalidUrl);
		}
		let origin_len = parsed.origin.len();
		let mut full = parsed.origin;
		full.push_str(parsed.path);
		if !full.ends_with('/') {
			full.push('/');
		}
		Ok(Self { full, origin_len })
	}

	#[cfg(test)]
	pub(crate) fn as_str(&self) -> &str {
		&self.full
	}

	pub(crate) fn origin(&self) -> &str {
		&self.full[..self.origin_len]
	}

	pub(crate) fn join_rpc(&self, endpoint: &str, method: &str) -> Result<String, Error> {
		if endpoint.is_empty()
			|| method.is_empty()
			|| endpoint == "."
			|| endpoint == ".."
			|| !endpoint
				.bytes()
				.all(|c| c.is_ascii_alphanumeric() || c == b'_' || c == b'.')
			|| !method
				.bytes()
				.all(|c| c.is_ascii_alphanumeric() || c == b'_')
		{
			return Err(Error::InvalidUrl);
		}
		let mut joined = String::with_capacity(self.full.len() + endpoint.len() + 1 + method.len());
		joined.push_str(&self.full);
		joined.push_str(endpoint);
		joined.push('/');
		joined.push_str(method);
		Ok(joined)
	}

	/// Verifies a Serverpod private-storage capability URL and rewrites it to
	/// this client's configured origin while preserving the capability query.
	pub(crate) fn capability_url(&self, raw: &str, method: &str) -> Result<String, Error> {
		let parsed = ParsedUrl::parse(raw).map_err(|()| Error::InvalidPayload)?;
		if parsed.path != "/serverpod_cloud_storage" {
			return Err(Error::InvalidPayload);
		}
		let Some(query) = parsed.query else {
			return Err(Error::InvalidPayload);
		};
		if !query_has_pair(query, "method", method) || !query_has_pair(query, "storage", "private")
		{
			return Err(Error::InvalidPayload);
		}
		Ok(format!("{}/serverpod_cloud_storage?{query}", self.origin()))
	}
}

pub(crate) struct ParsedUrl<'a> {
	pub(crate) scheme: &'static str,
	pub(crate) host: String,
	pub(crate) origin: String,
	pub(crate) path: &'a str,
	pub(crate) query: Option<&'a str>,
	pub(crate) fragment: Option<&'a str>,
}

impl<'a> ParsedUrl<'a> {
	pub(crate) fn parse(raw: &'a str) -> Result<Self, ()> {
		if raw
			.bytes()
			.any(|b| b <= 0x20 || b == 0x7F || b == b'\\')
		{
			return Err(());
		}
		let (raw_scheme, after_scheme) = raw.split_once("://").ok_or(())?;
		let scheme = if raw_scheme.eq_ignore_ascii_case("https") {
			"https"
		} else if raw_scheme.eq_ignore_ascii_case("http") {
			"http"
		} else {
			return Err(());
		};

		let auth_end = after_scheme
			.find(['/', '?', '#'])
			.unwrap_or(after_scheme.len());
		let authority = &after_scheme[..auth_end];
		let rest = &after_scheme[auth_end..];
		if authority.is_empty() || authority.contains('@') {
			return Err(());
		}

		let (host, port) = parse_authority(authority)?;
		let port = match (scheme, port) {
			("http", Some(80)) | ("https", Some(443)) => None,
			(_, port) => port,
		};
		let origin = match port {
			Some(port) => format!("{scheme}://{host}:{port}"),
			None => format!("{scheme}://{host}"),
		};

		let (before_fragment, fragment) = match rest.split_once('#') {
			Some((before, frag)) => (before, Some(frag)),
			None => (rest, None),
		};
		let (raw_path, query) = match before_fragment.split_once('?') {
			Some((path, query)) => (path, Some(query)),
			None => (before_fragment, None),
		};
		let path = if raw_path.is_empty() { "/" } else { raw_path };

		Ok(Self {
			scheme,
			host,
			origin,
			path,
			query,
			fragment,
		})
	}

	pub(crate) fn is_https_or_local_http(&self) -> bool {
		self.scheme == "https"
			|| (self.scheme == "http"
				&& matches!(self.host.as_str(), "localhost" | "127.0.0.1" | "[::1]"))
	}
}

fn parse_authority(authority: &str) -> Result<(String, Option<u16>), ()> {
	if let Some(after_open) = authority.strip_prefix('[') {
		let close = after_open.find(']').ok_or(())?;
		let ip: Ipv6Addr = after_open[..close].parse().map_err(|_| ())?;
		let rest = &after_open[close + 1..];
		let port = if rest.is_empty() {
			None
		} else if let Some(port_str) = rest.strip_prefix(':') {
			Some(parse_port(port_str)?)
		} else {
			return Err(());
		};
		return Ok((format!("[{ip}]"), port));
	}

	if authority.contains(['[', ']']) {
		return Err(());
	}
	let (raw_host, port) = match authority.split_once(':') {
		Some((host, port_str)) => (host, Some(parse_port(port_str)?)),
		None => (authority, None),
	};
	if raw_host.is_empty() {
		return Err(());
	}
	if let Ok(ip) = raw_host.parse::<Ipv4Addr>() {
		return Ok((ip.to_string(), port));
	}
	validate_domain(raw_host)?;
	Ok((raw_host.to_ascii_lowercase(), port))
}

fn parse_port(raw: &str) -> Result<u16, ()> {
	if raw.is_empty() || !raw.bytes().all(|b| b.is_ascii_digit()) {
		return Err(());
	}
	raw.parse::<u16>().map_err(|_| ())
}

fn validate_domain(raw: &str) -> Result<(), ()> {
	let trimmed = raw.strip_suffix('.').unwrap_or(raw);
	if trimmed.is_empty() || trimmed.starts_with('.') {
		return Err(());
	}
	let mut last_label = "";
	for label in trimmed.split('.') {
		if label.is_empty()
			|| label.starts_with('-')
			|| label.ends_with('-')
			|| !label
				.bytes()
				.all(|b| b.is_ascii_alphanumeric() || b == b'-')
		{
			return Err(());
		}
		last_label = label;
	}
	if last_label.bytes().all(|b| b.is_ascii_digit()) {
		return Err(());
	}
	Ok(())
}

fn query_has_pair(query: &str, expected_key: &str, expected_value: &str) -> bool {
	query.split('&').any(|pair| {
		if pair.is_empty() {
			return false;
		}
		let (raw_key, raw_value) = pair.split_once('=').unwrap_or((pair, ""));
		decode_query_component(raw_key).as_deref() == Some(expected_key)
			&& decode_query_component(raw_value).as_deref() == Some(expected_value)
	})
}

fn decode_query_component(input: &str) -> Option<String> {
	let bytes = input.as_bytes();
	let mut out = Vec::with_capacity(bytes.len());
	let mut index = 0;
	while index < bytes.len() {
		match bytes[index] {
			b'+' => {
				out.push(b' ');
				index += 1;
			}
			b'%' if index + 2 < bytes.len() => {
				let hi = (bytes[index + 1] as char).to_digit(16);
				let lo = (bytes[index + 2] as char).to_digit(16);
				if let (Some(hi), Some(lo)) = (hi, lo) {
					out.push(((hi << 4) | lo) as u8);
					index += 3;
				} else {
					out.push(b'%');
					index += 1;
				}
			}
			byte => {
				out.push(byte);
				index += 1;
			}
		}
	}
	String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
	use super::BaseUrl;
	use super::ParsedUrl;

	#[test]
	fn base_url_normalizes_origins_and_rejects_unsafe_inputs() {
		let base = BaseUrl::parse("HTTPS://Api.Example.Test:443/api").unwrap();
		assert_eq!(base.as_str(), "https://api.example.test/api/");
		assert_eq!(base.origin(), "https://api.example.test");
		assert_eq!(
			base.join_rpc("serverpod_auth_core.status", "signOutDevice")
				.unwrap(),
			"https://api.example.test/api/serverpod_auth_core.status/signOutDevice"
		);

		let ipv6 = BaseUrl::parse("http://[0:0:0:0:0:0:0:1]:8080/api").unwrap();
		assert_eq!(ipv6.as_str(), "http://[::1]:8080/api/");
		assert_eq!(ipv6.origin(), "http://[::1]:8080");

		for bad in [
			"",
			"ftp://example.test",
			"https://user:secret@example.test",
			"https://example.test/api?x=1",
			"https://example.test/api#frag",
			"https://example.test/api/../secret",
			"https://*.example.test",
			"https://example.test:99999",
			"https://999.999.999.999",
		] {
			assert!(BaseUrl::parse(bad).is_err(), "expected error for {bad:?}");
		}
		assert!(base.join_rpc("..", "login").is_err());
		assert!(base.join_rpc("a/b", "login").is_err());
	}

	#[test]
	fn capability_url_checks_private_storage_and_rewrites_origin() {
		let base = BaseUrl::parse("http://127.0.0.1:8080/api").unwrap();
		let rewritten = base
			.capability_url(
				"https://upstream.invalid/serverpod_cloud_storage?method=upload&storage=%70rivate&key=abc#frag",
				"upload",
			)
			.unwrap();
		assert_eq!(
			rewritten,
			"http://127.0.0.1:8080/serverpod_cloud_storage?method=upload&storage=%70rivate&key=abc"
		);
		assert!(
			base.capability_url(
				"https://upstream.invalid/other?method=upload&storage=private",
				"upload",
			)
			.is_err()
		);
		assert!(
			base.capability_url(
				"https://upstream.invalid/serverpod_cloud_storage?method=upload&storage=public",
				"upload",
			)
			.is_err()
		);
	}

	#[test]
	fn transfer_url_allows_only_https_or_local_http() {
		assert!(
			ParsedUrl::parse("https://api.openbudget.app/x")
				.unwrap()
				.is_https_or_local_http()
		);
		assert!(
			ParsedUrl::parse("http://127.0.0.1:8080/x")
				.unwrap()
				.is_https_or_local_http()
		);
		assert!(
			ParsedUrl::parse("http://localhost:8080/x")
				.unwrap()
				.is_https_or_local_http()
		);
		assert!(
			ParsedUrl::parse("http://[::1]:8080/x")
				.unwrap()
				.is_https_or_local_http()
		);
		assert!(
			!ParsedUrl::parse("http://192.0.2.1/x")
				.unwrap()
				.is_https_or_local_http()
		);
	}
}
