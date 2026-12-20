//! URL checks for provider endpoints and the return URLs clients send.

/// Whether `url` may carry billing traffic: HTTPS, or plain HTTP only to
/// this machine (a local validator or mock). URLs carrying credentials are
/// refused.
#[must_use]
pub fn is_secure_endpoint(url: &str) -> bool {
	let Ok(parsed) = url::Url::parse(url) else {
		return false;
	};
	if !parsed.username().is_empty() || parsed.password().is_some() {
		return false;
	}
	match parsed.scheme() {
		"https" => parsed.host().is_some(),
		"http" => {
			match parsed.host() {
				Some(url::Host::Domain(host)) => host.eq_ignore_ascii_case("localhost"),
				Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
				Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
				None => false,
			}
		}
		_ => false,
	}
}

/// Whether `url` is an absolute URL on `origin` (same scheme, host and
/// port) without credentials. Every platform's plan sheet returns people to
/// the app's own web origin, so nothing else is accepted.
#[must_use]
pub fn is_on_origin(url: &str, origin: &str) -> bool {
	let (Ok(url), Ok(origin)) = (url::Url::parse(url), url::Url::parse(origin)) else {
		return false;
	};
	if !url.username().is_empty() || url.password().is_some() {
		return false;
	}
	matches!(url.scheme(), "https" | "http")
		&& url.origin() == origin.origin()
		&& url.origin().is_tuple()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn provider_endpoints_must_be_https_unless_loopback() {
		assert!(is_secure_endpoint("https://api.stripe.com"));
		assert!(is_secure_endpoint("https://rpc.example.test/key"));
		assert!(is_secure_endpoint("http://127.0.0.1:8899"));
		assert!(is_secure_endpoint("http://localhost:12111"));
		assert!(is_secure_endpoint("http://[::1]:8899"));
		assert!(!is_secure_endpoint("http://api.stripe.com"));
		assert!(!is_secure_endpoint("http://10.0.0.5:8899"));
		assert!(!is_secure_endpoint("http://localhost.evil.test"));
		assert!(!is_secure_endpoint("ftp://127.0.0.1"));
		assert!(!is_secure_endpoint("https://user:pass@api.stripe.com"));
		assert!(!is_secure_endpoint("not a url"));
	}

	#[test]
	fn return_urls_must_be_on_the_app_origin() {
		let origin = "https://app.openbudget.test";
		assert!(is_on_origin(
			"https://app.openbudget.test/budgets/1/more",
			origin
		));
		assert!(is_on_origin("https://app.openbudget.test", origin));
		assert!(!is_on_origin("https://evil.test/budgets/1/more", origin));
		assert!(!is_on_origin("http://app.openbudget.test/budgets", origin));
		assert!(!is_on_origin("https://app.openbudget.test:8443/", origin));
		assert!(!is_on_origin(
			"https://app.openbudget.test.evil.test/",
			origin
		));
		assert!(!is_on_origin("https://x@app.openbudget.test/", origin));
		assert!(!is_on_origin("javascript:alert(1)", origin));
		assert!(!is_on_origin("/budgets/1/more", origin));
		assert!(is_on_origin(
			"http://127.0.0.1:3000/more",
			"http://127.0.0.1:3000"
		));
	}
}
