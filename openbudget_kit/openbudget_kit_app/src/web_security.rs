//! Per-response browser policy for the SSR shell.

use base64::Engine as _;
use leptoskit::reactive::use_context;
use leptoskit::server::axum::http::HeaderValue;
use leptoskit::server::axum::http::header::CONTENT_SECURITY_POLICY;

/// Generates a fresh cryptographic CSP nonce for one SSR response.
pub fn generate_nonce() -> String {
	base64::engine::general_purpose::STANDARD_NO_PAD.encode(uuid::Uuid::new_v4().as_bytes())
}

pub fn install(nonce: Option<&str>) {
	let Some(response) = use_context::<leptoskit::server::ResponseOptions>() else {
		return;
	};
	let policy = content_security_policy(&crate::services::configured_serverpod_api_url(), nonce);
	response.insert_header(CONTENT_SECURITY_POLICY, policy);
}

fn content_security_policy(api: &str, nonce: Option<&str>) -> HeaderValue {
	let mut script = String::from("'self' 'wasm-unsafe-eval'");
	if let Some(nonce) = nonce {
		script.push_str(&format!(" 'nonce-{nonce}'"));
	}

	let mut connect = String::from("'self'");
	if let Ok(url) = url::Url::parse(api)
		&& matches!(url.scheme(), "https" | "http")
		&& url.host().is_some()
		&& url.username().is_empty()
		&& url.password().is_none()
	{
		connect.push(' ');
		connect.push_str(&url.origin().ascii_serialization());
	}

	// The pinned native web renderer emits a dynamic, nonce-less <style>
	// for its component tree. The exception applies only to style elements.
	format!(
		"default-src 'none'; script-src {script}; style-src 'self'; \
		 style-src-elem 'self' 'unsafe-inline'; style-src-attr 'none'; \
		 img-src 'self' data: blob:; font-src 'self'; connect-src {connect}; \
		 frame-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'; object-src 'none'"
	)
	.parse()
	.expect("validated CSP directives")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn policy_uses_only_the_api_origin_and_the_response_nonce() {
		let header = content_security_policy("http://127.0.0.1:18474/rpc", Some("testNonce"));
		let header = header.to_str().unwrap();
		assert_eq!(
			header,
			"default-src 'none'; script-src 'self' 'wasm-unsafe-eval' 'nonce-testNonce'; style-src 'self'; style-src-elem 'self' 'unsafe-inline'; style-src-attr 'none'; img-src 'self' data: blob:; font-src 'self'; connect-src 'self' http://127.0.0.1:18474; frame-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'; object-src 'none'"
		);
		assert!(
			content_security_policy("https://staging.example.invalid/service", None)
				.to_str()
				.unwrap()
				.contains("connect-src 'self' https://staging.example.invalid;")
		);
	}
}
