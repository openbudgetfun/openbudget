//! Which addresses this server may call, and the two kinds it is given: the
//! claim address inside a pasted token, and the access address a claim
//! returns.

use base64::Engine;
use base64::alphabet;
use base64::engine::DecodePaddingMode;
use base64::engine::GeneralPurpose;
use base64::engine::GeneralPurposeConfig;
use url::Host;
use url::Url;

use super::SimplefinError;

/// The longest token or access address read. Real ones are under 200 bytes.
pub(super) const MAX_ADDRESS_BYTES: usize = 4096;

/// Tokens lose their `=` padding when people copy them by double-clicking.
const SETUP_TOKEN: GeneralPurpose = GeneralPurpose::new(
	&alphabet::STANDARD,
	GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
);

/// The exact hosts this server may call. Never empty.
#[derive(Clone, Debug)]
pub struct AllowedHosts(Vec<String>);

impl AllowedHosts {
	/// Reads the comma-separated `SIMPLEFIN_ALLOWED_HOSTS` setting.
	///
	/// # Errors
	///
	/// `Off` when the list is empty. `InvalidSetting` when any entry is not a
	/// plain host name, so a wildcard or a pasted URL fails loudly instead of
	/// quietly matching nothing.
	pub fn parse(setting: &str) -> Result<Self, SimplefinError> {
		let hosts = setting
			.split(',')
			.map(str::trim)
			.filter(|entry| !entry.is_empty())
			.map(host_name)
			.collect::<Option<Vec<_>>>()
			.ok_or(SimplefinError::InvalidSetting)?;

		if hosts.is_empty() {
			return Err(SimplefinError::Off);
		}

		Ok(Self(hosts))
	}

	pub(super) fn names(&self) -> &[String] {
		&self.0
	}

	/// Whether `url` is HTTPS on the default port of a listed host.
	pub(super) fn allow(&self, url: &Url) -> bool {
		// `Url` drops `:443` from an https address, so any port left is another.
		url.scheme() == "https"
			&& url.port().is_none()
			&& url
				.host_str()
				.is_some_and(|host| self.0.iter().any(|allowed| allowed == host))
	}
}

fn host_name(entry: &str) -> Option<String> {
	let host = entry.to_ascii_lowercase();
	let plain = host
		.bytes()
		.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'));

	let labels: Vec<_> = host.split('.').collect();

	if !plain || labels.len() < 2 || labels.contains(&"") {
		return None;
	}

	// The parser that reads provider addresses decides what a name is, so an
	// IP address in any spelling is refused here too.
	let url = Url::parse(&format!("https://{host}/")).ok()?;

	matches!(url.host(), Some(Host::Domain(name)) if name == host).then_some(host)
}

/// The address inside a pasted setup token.
///
/// # Errors
///
/// `InvalidToken` when the text is not an encoded web address, and
/// `UnsupportedProvider` when the address is not one this server may call.
pub(super) fn claim_address(pasted: &str, hosts: &AllowedHosts) -> Result<Url, SimplefinError> {
	if pasted.len() > MAX_ADDRESS_BYTES {
		return Err(SimplefinError::InvalidToken);
	}

	// Email and chat apps wrap long tokens over several lines.
	let token: String = pasted.split_whitespace().collect();
	let url = SETUP_TOKEN
		.decode(token)
		.ok()
		.and_then(|bytes| String::from_utf8(bytes).ok())
		.and_then(|address| Url::parse(address.trim()).ok())
		.ok_or(SimplefinError::InvalidToken)?;
	let has_credentials = !url.username().is_empty() || url.password().is_some();

	if has_credentials || !hosts.allow(&url) {
		return Err(SimplefinError::UnsupportedProvider);
	}

	Ok(url)
}

/// Where one person's bank data is read, with the credentials that open it.
///
/// It has no `Display` or `Serialize`, and its `Debug` shows nothing.
#[derive(Clone)]
pub struct AccessAddress {
	original: String,
	/// The accounts endpoint, without the credentials.
	pub(super) accounts: Url,
	pub(super) username: String,
	pub(super) password: String,
}

impl std::fmt::Debug for AccessAddress {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str("AccessAddress([redacted])")
	}
}

impl AccessAddress {
	/// Splits the credentials from `text`. Returns `None` when the address is
	/// not one this server may call, or carries no credentials.
	pub(super) fn parse(text: &str, hosts: &AllowedHosts) -> Option<Self> {
		let original = text.trim();

		if original.len() > MAX_ADDRESS_BYTES {
			return None;
		}

		let mut url = Url::parse(original).ok()?;

		if !hosts.allow(&url) || url.query().is_some() || url.fragment().is_some() {
			return None;
		}

		let username = percent_decoded(url.username())?;
		let password = percent_decoded(url.password()?)?;

		if username.is_empty() || password.is_empty() {
			return None;
		}

		url.set_username("").ok()?;
		url.set_password(None).ok()?;
		url.path_segments_mut()
			.ok()?
			.pop_if_empty()
			.push("accounts");

		Some(Self {
			original: original.to_owned(),
			accounts: url,
			username,
			password,
		})
	}

	/// The provider's host name, which is not secret.
	pub(super) fn host(&self) -> &str {
		self.accounts.host_str().unwrap_or_default()
	}

	/// The whole address, credentials included. Only for `secret_box::seal`.
	#[must_use]
	pub fn expose_for_sealing(&self) -> &str {
		&self.original
	}
}

/// Reads `%xx` escapes, which a URL uses for any `@`, `:` or `/` inside the
/// credentials. Basic Auth needs the characters themselves.
fn percent_decoded(text: &str) -> Option<String> {
	let mut decoded = Vec::with_capacity(text.len());
	let mut bytes = text.bytes();

	while let Some(byte) = bytes.next() {
		if byte != b'%' {
			decoded.push(byte);
			continue;
		}

		let high = char::from(bytes.next()?).to_digit(16)?;
		let low = char::from(bytes.next()?).to_digit(16)?;

		decoded.push(u8::try_from(high * 16 + low).ok()?);
	}

	String::from_utf8(decoded).ok()
}

#[cfg(test)]
mod tests {
	use base64::engine::general_purpose::STANDARD;

	use super::*;

	fn hosts() -> AllowedHosts {
		AllowedHosts::parse("bridge.example.org, feeds.example.net").unwrap()
	}

	fn claim(address: &str) -> Result<Url, SimplefinError> {
		claim_address(&STANDARD.encode(address), &hosts())
	}

	#[test]
	fn an_empty_list_is_off_and_a_malformed_one_is_an_error() {
		for setting in ["", "  ", " , ,"] {
			assert_eq!(
				AllowedHosts::parse(setting).unwrap_err(),
				SimplefinError::Off
			);
		}

		for entry in [
			"https://bridge.example.org",
			"bridge.example.org/simplefin",
			"bridge.example.org:443",
			"bridge.example.org:8443",
			"bridge.example.org.",
			"*.example.org",
			".example.org",
			"bridge..example.org",
			"user@bridge.example.org",
			"localhost",
			"127.0.0.1",
			"0x7f.1",
			"2130706433",
			"[::1]",
			"bücher.example",
		] {
			let setting = format!("feeds.example.net,{entry}");
			assert_eq!(
				AllowedHosts::parse(&setting).unwrap_err(),
				SimplefinError::InvalidSetting,
				"{entry}"
			);
		}
	}

	#[test]
	fn a_token_is_read_with_line_breaks_and_without_padding() {
		let address = "https://bridge.example.org/simplefin/claim/abcd";
		let token = STANDARD.encode(address);
		assert!(token.ends_with('='));
		let wrapped = format!(" {}\r\n{}\n", &token[..20], &token[20..]);

		for pasted in [token.as_str(), token.trim_end_matches('='), &wrapped] {
			assert_eq!(
				claim_address(pasted, &hosts()).unwrap().as_str(),
				address,
				"{pasted}"
			);
		}
	}

	#[test]
	fn only_plain_https_addresses_on_a_listed_host_can_be_claimed() {
		for address in [
			"https://bridge.example.org/simplefin/claim/a",
			"https://BRIDGE.example.org:443/simplefin/claim/a",
			"https://feeds.example.net/api/claim/a",
		] {
			assert!(claim(address).is_ok(), "{address}");
		}

		for address in [
			// Another host, including ones that look like a listed one.
			"https://evil.test/claim/a",
			"https://bridge.example.org.evil.test/claim/a",
			"https://evil-bridge.example.org/claim/a",
			"https://sub.bridge.example.org/claim/a",
			"https://example.org/claim/a",
			"https://bridge.example.org./claim/a",
			"https://evil.test/https://bridge.example.org/claim/a",
			"https://evil.test?bridge.example.org",
			"https://evil.test#bridge.example.org",
			// This server's own network.
			"https://127.0.0.1/claim/a",
			"https://2130706433/claim/a",
			"https://[::1]/claim/a",
			"https://localhost/claim/a",
			"https://169.254.169.254/latest/meta-data",
			// Another scheme or port.
			"http://bridge.example.org/claim/a",
			"ftp://bridge.example.org/claim/a",
			"file:///etc/passwd",
			"https://bridge.example.org:8443/claim/a",
			"https://bridge.example.org:80/claim/a",
			// Credentials, including a listed host used as a username.
			"https://user@bridge.example.org/claim/a",
			"https://user:pass@bridge.example.org/claim/a",
			"https://:pass@bridge.example.org/claim/a",
			"https://bridge.example.org@evil.test/claim/a",
		] {
			assert_eq!(
				claim(address),
				Err(SimplefinError::UnsupportedProvider),
				"{address}"
			);
		}
	}

	#[test]
	fn text_that_is_not_an_encoded_address_is_not_a_token() {
		let long = STANDARD.encode(format!(
			"https://bridge.example.org/{}",
			"a".repeat(MAX_ADDRESS_BYTES)
		));

		for pasted in [
			"",
			"hello",
			"https://bridge.example.org/simplefin/claim/a",
			&STANDARD.encode("not an address"),
			&STANDARD.encode([0xff, 0xfe, 0x00]),
			&long,
		] {
			assert_eq!(
				claim_address(pasted, &hosts()),
				Err(SimplefinError::InvalidToken),
				"{pasted}"
			);
		}
	}

	#[test]
	fn an_access_address_is_split_from_its_credentials() {
		let text = "https://us%40er:p%3Ass%2Fw%25+rd@bridge.example.org/simplefin";
		let access = AccessAddress::parse(&format!("{text}\n"), &hosts()).unwrap();

		assert_eq!(
			access.accounts.as_str(),
			"https://bridge.example.org/simplefin/accounts"
		);
		assert_eq!(access.username, "us@er");
		assert_eq!(access.password, "p:ss/w%+rd");
		assert_eq!(access.expose_for_sealing(), text);
		assert_eq!(format!("{access:?}"), "AccessAddress([redacted])");

		let slashed = AccessAddress::parse("https://u:p@feeds.example.net/sfin/", &hosts());
		assert_eq!(
			slashed.unwrap().accounts.as_str(),
			"https://feeds.example.net/sfin/accounts"
		);
	}

	#[test]
	fn an_access_address_passes_the_same_checks_as_a_token() {
		for text in [
			"",
			"not an address",
			"http://u:p@bridge.example.org/simplefin",
			"https://u:p@bridge.example.org:8443/simplefin",
			"https://u:p@evil.test/simplefin",
			"https://u:p@bridge.example.org.evil.test/simplefin",
			"https://u:p@127.0.0.1/simplefin",
			"https://bridge.example.org/simplefin",
			"https://u@bridge.example.org/simplefin",
			"https://:p@bridge.example.org/simplefin",
			"https://u:@bridge.example.org/simplefin",
			"https://u:p%zz@bridge.example.org/simplefin",
			"https://u:p%f@bridge.example.org/simplefin",
			"https://u:p%ff@bridge.example.org/simplefin",
			"https://u:p@bridge.example.org/simplefin?next=1",
			"https://u:p@bridge.example.org/simplefin#here",
		] {
			assert!(AccessAddress::parse(text, &hosts()).is_none(), "{text}");
		}
	}
}
