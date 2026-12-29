//! Links the operating system hands a native app: an invite to a shared
//! budget, an AI app asking to connect, and the pages bank linking and
//! checkout come back to.
//!
//! A link reaches the app from anywhere: a message, a web page, another app.
//! So only this app's own scheme (`openbudget:`) and its own web origins are
//! read, only the few screens a link is meant to open are opened, and any
//! other link is dropped without a word. Tokens a link carries are passed to
//! the screen that needs them and never written to a log.

use crate::routes::Accounts;
use crate::routes::Connect;
use crate::routes::Create;
use crate::routes::Join;
use crate::routes::More;
use crate::routes::Plans;
use crate::routes::Route;

/// The app's own URL scheme, as the native hosts register it.
pub(crate) const SCHEME: &str = "openbudget";

/// The longest link read at all. Real links are a few hundred bytes.
const MAX_LINK_BYTES: usize = 2048;

/// The longest invite token or connection handle accepted. The server's are
/// far shorter; anything longer is not one of them.
const MAX_TOKEN_BYTES: usize = 256;

/// The longest budget id accepted (the server's are UUIDs).
const MAX_ID_BYTES: usize = 64;

/// The Plaid return sheet, as the server's completion redirect names it.
const BANK_RETURN: &str = "bank-return";

/// This app's web origins: where invite links and the pages that come back
/// from bank linking and checkout live. The production web app, the API
/// origin native builds talk to, staging, and the origin a build was
/// configured with.
pub(crate) fn origins() -> Vec<String> {
	let mut origins = vec![
		"https://app.openbudget.app".to_owned(),
		openbudget_api::PRODUCTION_API_ORIGIN.to_owned(),
		openbudget_api::STAGING_API_URL
			.trim_end_matches('/')
			.to_owned(),
	];
	if let Some(configured) = option_env!("OPENBUDGET_KIT_URL")
		.map(|url| url.trim().trim_end_matches('/').to_ascii_lowercase())
		.filter(|url| url.starts_with("https://"))
		&& !origins.contains(&configured)
	{
		origins.push(configured);
	}
	origins
}

/// The screen a link opens, or `None` for anything this app does not take
/// from outside.
pub(crate) fn route_for(link: &str, origins: &[String]) -> Option<Route> {
	let (path, query) = path_of(link, origins)?;
	let segments = segments(path)?;
	match segments.as_slice() {
		["join"] => token(param(query, "invite")?).map(|invite| {
			Route::Join(Join {
				invite: Some(invite.to_owned()),
			})
		}),
		["join", invite] => token(invite).map(|invite| {
			Route::Join(Join {
				invite: Some(invite.to_owned()),
			})
		}),
		["connect"] => token(param(query, "request")?).map(|request| {
			Route::Connect(Connect {
				request: Some(request.to_owned()),
			})
		}),
		// Hosted Link's return to budget setup. The budget and the link are
		// in the app's own memory, so the link carries only the two words.
		["entities", "create"] => {
			let back = Create::bank_return();
			(param(query, "step")? == back.step.as_deref()?
				&& param(query, "bank")? == back.bank.as_deref()?)
			.then_some(Route::Create(back))
		}
		["budgets", entity, "accounts"] => {
			let entity = id(entity)?;
			(param(query, "sheet")? == BANK_RETURN)
				.then(|| Route::Accounts(Accounts::new(entity).with_sheet(BANK_RETURN)))
		}
		["budgets", entity, "more"] => id(entity).map(|entity| {
			Route::More(More {
				entity_id: entity.to_owned(),
			})
		}),
		// Checkout's return. The page reads the plan from the server; the
		// link proves nothing, so only the two known words pass through.
		["budgets", entity, "more", "plans"] => {
			let entity = id(entity)?;
			let checkout = match param(query, "checkout") {
				Some(word @ ("success" | "cancelled")) => Some(word.to_owned()),
				_ => None,
			};
			Some(Route::Plans(Plans {
				entity_id: entity.to_owned(),
				checkout,
			}))
		}
		_ => None,
	}
}

/// The path and query of a link to this app, or `None` when it is not one.
fn path_of<'a>(link: &'a str, origins: &[String]) -> Option<(&'a str, Option<&'a str>)> {
	// Printable ASCII only: no spaces, controls, backslashes or raw Unicode,
	// any of which a browser or the OS might read differently from here.
	if link.is_empty()
		|| link.len() > MAX_LINK_BYTES
		|| link
			.bytes()
			.any(|byte| !byte.is_ascii_graphic() || byte == b'\\')
	{
		return None;
	}
	let link = link.split_once('#').map_or(link, |(before, _)| before);
	let (scheme, rest) = link.split_once(':')?;
	let rest = rest.strip_prefix("//")?;
	let (authority, path_and_query) = match rest.find(['/', '?']) {
		Some(at) => rest.split_at(at),
		None => (rest, ""),
	};
	// Credentials in a link are never this app's, and `user@host` is how a
	// link pretends to be one host while going to another.
	if authority.contains('@') {
		return None;
	}
	let (path, query) = match path_and_query.split_once('?') {
		Some((path, query)) => (path, Some(query)),
		None => (path_and_query, None),
	};
	if scheme.eq_ignore_ascii_case(SCHEME) {
		// `openbudget://join?invite=…`: the first path segment stands where a
		// host would. `openbudget:///join?…` says the same with an empty one.
		if authority.contains(':') {
			return None;
		}
		if authority.is_empty() {
			return Some((path, query));
		}
		// The authority is the first segment; the path continues after it.
		let start = link.len() - rest.len();
		let end = start + authority.len() + path.len();
		return Some((&link[start..end], query));
	}
	if !scheme.eq_ignore_ascii_case("https") {
		return None;
	}
	let origin = format!("https://{}", authority.to_ascii_lowercase());
	let origin = origin.strip_suffix(":443").unwrap_or(&origin);
	origins
		.iter()
		.any(|allowed| allowed.eq_ignore_ascii_case(origin))
		.then_some((path, query))
}

/// The path's segments, refusing anything that could step outside it once
/// decoded: `.` and `..`, empty segments and percent escapes.
fn segments(path: &str) -> Option<Vec<&str>> {
	let path = path.strip_prefix('/').unwrap_or(path);
	let path = path.strip_suffix('/').unwrap_or(path);
	if path.is_empty() || path.contains('%') {
		return None;
	}
	let segments: Vec<&str> = path.split('/').collect();
	if segments
		.iter()
		.any(|segment| segment.is_empty() || *segment == "." || *segment == "..")
	{
		return None;
	}
	Some(segments)
}

/// The one value of `name` in the query. Two of them is ambiguous, so none.
fn param<'a>(query: Option<&'a str>, name: &str) -> Option<&'a str> {
	let mut found = None;
	for pair in query?.split('&') {
		let (key, value) = pair.split_once('=').unwrap_or((pair, ""));
		if key == name {
			if found.is_some() {
				return None;
			}
			found = Some(value);
		}
	}
	found
}

/// An invite token or connection handle: URL-safe characters only, so it
/// needs no decoding and cannot carry a path or another parameter.
fn token(value: &str) -> Option<&str> {
	(!value.is_empty()
		&& value.len() <= MAX_TOKEN_BYTES
		&& value
			.bytes()
			.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~')))
	.then_some(value)
	.filter(|value| !value.starts_with('.'))
}

/// A budget id: letters, digits and dashes.
fn id(value: &str) -> Option<&str> {
	(!value.is_empty()
		&& value.len() <= MAX_ID_BYTES
		&& value
			.bytes()
			.all(|byte| byte.is_ascii_alphanumeric() || byte == b'-'))
	.then_some(value)
}

/// The host's `deep-link` queue: LeptosKit's wire format (method 0 drains
/// it), plus method 2 on the iOS, macOS and Android hosts, which answers
/// once a link is queued, so a link that arrives while the app is open is
/// opened at once. The desktop runners queue only the link they started
/// with and answer method 2 as unavailable.
#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
const PLUGIN: &str = "deep-link";

#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
const WAIT: leptoskit_bridge::MethodId = leptoskit_bridge::MethodId(2);

/// Opens the links the host queued at launch, then each one that arrives
/// later. Nothing is opened for a link this app does not take, and nothing
/// about any link is logged.
#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
pub(crate) async fn listen(navigation: crate::routes::Navigation) {
	use leptoskit_bridge::guest::Client;

	// A host without the queue (an older build) simply has no links.
	let Ok(client) = Client::new(PLUGIN) else {
		return;
	};
	loop {
		drain(client, &navigation).await;
		let Ok(call) = client.call(WAIT, &[]) else {
			return;
		};
		if call.await.is_err() {
			return;
		}
	}
}

#[cfg(all(target_arch = "wasm32", feature = "native", not(feature = "web")))]
async fn drain(client: leptoskit_bridge::guest::Client, navigation: &crate::routes::Navigation) {
	use leptoskit_plugin_deep_link::Activation;
	use leptoskit_plugin_deep_link::EVENTS;
	use leptoskit_plugin_deep_link::decode_events;

	let Ok(call) = client.call(EVENTS, &[]) else {
		return;
	};
	let Ok(reply) = call.await else {
		return;
	};
	let Ok((_, activations)) = decode_events(&reply) else {
		return;
	};
	let origins = origins();
	// The newest link is the one the person just followed.
	let route = activations
		.iter()
		.rev()
		.find_map(|activation| match activation {
			Activation::Url(link) => route_for(link, &origins),
			Activation::File(_) => None,
		});
	if let Some(route) = route {
		navigation.navigate(route);
	}
}

#[cfg(test)]
mod tests {
	use leptoskit_router::Routable;

	use super::*;

	fn allowed() -> Vec<String> {
		vec![
			"https://app.openbudget.app".to_owned(),
			"https://api-staging.openbudget.app".to_owned(),
		]
	}

	fn href(link: &str) -> Option<String> {
		route_for(link, &allowed()).map(|route| route.href().as_str().to_owned())
	}

	#[test]
	fn the_configured_origins_hold_production_staging_and_the_api() {
		let origins = origins();
		assert!(origins.contains(&"https://app.openbudget.app".to_owned()));
		assert!(origins.contains(&"https://api-staging.openbudget.app".to_owned()));
		assert!(origins.contains(&openbudget_api::PRODUCTION_API_ORIGIN.to_owned()));
		assert!(origins.iter().all(|origin| origin.starts_with("https://")));
	}

	#[test]
	fn invites_open_join_from_the_scheme_and_each_origin() {
		for link in [
			"https://app.openbudget.app/join?invite=abc_DEF-123",
			"https://APP.openbudget.app/join?invite=abc_DEF-123",
			"https://app.openbudget.app:443/join?invite=abc_DEF-123",
			"https://app.openbudget.app/join/abc_DEF-123",
			"https://app.openbudget.app/join/abc_DEF-123/",
			"https://api-staging.openbudget.app/join?invite=abc_DEF-123",
			"https://app.openbudget.app/join?utm=x&invite=abc_DEF-123#top",
			"openbudget://join?invite=abc_DEF-123",
			"openbudget:///join?invite=abc_DEF-123",
			"OpenBudget://join/abc_DEF-123",
		] {
			assert_eq!(
				route_for(link, &allowed()),
				Some(Route::Join(Join {
					invite: Some("abc_DEF-123".into())
				})),
				"{link}"
			);
		}
	}

	#[test]
	fn connect_requests_and_the_return_pages_open_their_screens() {
		assert_eq!(
			route_for("openbudget://connect?request=req.123~x", &allowed()),
			Some(Route::Connect(Connect {
				request: Some("req.123~x".into())
			}))
		);
		assert_eq!(
			href("https://app.openbudget.app/budgets/0b6f-12/accounts?sheet=bank-return")
				.as_deref(),
			Some("/budgets/0b6f-12/accounts?sheet=bank-return")
		);
		assert_eq!(
			href("https://app.openbudget.app/budgets/0b6f-12/more").as_deref(),
			Some("/budgets/0b6f-12/more")
		);
		assert_eq!(
			href("openbudget://budgets/0b6f-12/more").as_deref(),
			Some("/budgets/0b6f-12/more")
		);
	}

	#[test]
	fn bank_linking_comes_back_to_setup_only_from_its_own_address() {
		for link in [
			"https://app.openbudget.app/entities/create?step=money&bank=return",
			"https://APP.openbudget.app/entities/create?bank=return&step=money",
			"https://app.openbudget.app:443/entities/create/?step=money&bank=return",
			"https://api-staging.openbudget.app/entities/create?step=money&bank=return#done",
			"openbudget://entities/create?step=money&bank=return",
			"openbudget:///entities/create?step=money&bank=return",
		] {
			assert_eq!(
				href(link).as_deref(),
				Some("/entities/create?step=money&bank=return"),
				"{link}"
			);
		}
		for link in [
			"https://app.openbudget.app/entities/create",
			"https://app.openbudget.app/entities/create?step=money",
			"https://app.openbudget.app/entities/create?bank=return",
			"https://app.openbudget.app/entities/create?step=categories&bank=return",
			"https://app.openbudget.app/entities/create?step=money&bank=returned",
			"https://app.openbudget.app/entities/create?step=money&bank=Return",
			"https://app.openbudget.app/entities/create?step=money&bank=",
			"https://app.openbudget.app/entities/create?step=money&bank=return&bank=return",
			"https://app.openbudget.app/entities/create?step=money&step=money&bank=return",
			"https://app.openbudget.app/entities/create?step=money&sheet=bank-return",
			"https://app.openbudget.app/entities/create?step=money&bank=return%20",
			"https://app.openbudget.app/entities/create/money?bank=return",
			"https://app.openbudget.app/entities?step=money&bank=return",
			"https://app.openbudget.app/entities/../entities/create?step=money&bank=return",
			"https://app.openbudget.app/entities/%63reate?step=money&bank=return",
			"https://evil.example/entities/create?step=money&bank=return",
			"https://app.openbudget.app.evil.example/entities/create?step=money&bank=return",
			"https://user@app.openbudget.app/entities/create?step=money&bank=return",
			"http://app.openbudget.app/entities/create?step=money&bank=return",
			"openbudget://entities/create?step=money&bank=return\n",
		] {
			assert_eq!(route_for(link, &allowed()), None, "{link}");
		}
	}

	#[test]
	fn checkout_returns_open_the_plan_page_with_only_the_known_words() {
		assert_eq!(
			href("https://app.openbudget.app/budgets/0b6f-12/more/plans?checkout=success").as_deref(),
			Some("/budgets/0b6f-12/more/plans?checkout=success")
		);
		assert_eq!(
			href("openbudget://budgets/0b6f-12/more/plans?checkout=cancelled").as_deref(),
			Some("/budgets/0b6f-12/more/plans?checkout=cancelled")
		);
		for link in [
			"openbudget://budgets/0b6f-12/more/plans",
			"openbudget://budgets/0b6f-12/more/plans?checkout=paid",
			"openbudget://budgets/0b6f-12/more/plans?checkout=success&checkout=success",
		] {
			assert_eq!(
				href(link).as_deref(),
				Some("/budgets/0b6f-12/more/plans"),
				"{link}"
			);
		}
	}

	#[test]
	fn other_hosts_lookalikes_and_ports_are_ignored() {
		for link in [
			"https://evil.example/join?invite=abc",
			"https://app.openbudget.app.evil.example/join?invite=abc",
			"https://evil.example/app.openbudget.app/join?invite=abc",
			"https://openbudget.app/join?invite=abc",
			"https://xapp.openbudget.app/join?invite=abc",
			"https://app.openbudget.app:8443/join?invite=abc",
			"https://app.openbudget.app./join?invite=abc",
			"https:app.openbudget.app/join?invite=abc",
			"https:///join?invite=abc",
		] {
			assert_eq!(route_for(link, &allowed()), None, "{link}");
		}
	}

	#[test]
	fn other_schemes_are_ignored() {
		for link in [
			"http://app.openbudget.app/join?invite=abc",
			"javascript://app.openbudget.app/join?invite=abc",
			"file:///join?invite=abc",
			"data:text/html,join",
			"intent://join?invite=abc#Intent;scheme=openbudget;end",
			"com.openbudget.app:/auth/native/return?code=abc",
			"openbudgetx://join?invite=abc",
			"openbudget:join?invite=abc",
			"//app.openbudget.app/join?invite=abc",
			"/join?invite=abc",
		] {
			assert_eq!(route_for(link, &allowed()), None, "{link}");
		}
	}

	#[test]
	fn embedded_credentials_are_refused() {
		for link in [
			"https://user:pass@app.openbudget.app/join?invite=abc",
			"https://app.openbudget.app@evil.example/join?invite=abc",
			"https://@app.openbudget.app/join?invite=abc",
			"openbudget://user@join?invite=abc",
			"openbudget://join:80?invite=abc",
		] {
			assert_eq!(route_for(link, &allowed()), None, "{link}");
		}
	}

	#[test]
	fn path_traversal_and_escapes_are_refused() {
		for link in [
			"https://app.openbudget.app/join/../budgets/x/more",
			"https://app.openbudget.app/budgets/../join?invite=abc",
			"https://app.openbudget.app/./join?invite=abc",
			"https://app.openbudget.app//join?invite=abc",
			"https://app.openbudget.app/join/%2e%2e",
			"https://app.openbudget.app/%6Aoin?invite=abc",
			"https://app.openbudget.app/join/..",
			"https://app.openbudget.app/join/.hidden",
			"https://app.openbudget.app/join?invite=..%2Fbudgets",
			"https://app.openbudget.app/join?invite=a/b",
			"https://app.openbudget.app/budgets/a%2Fb/more",
			"https://app.openbudget.app/budgets/../more",
			"openbudget://../join?invite=abc",
			"https://app.openbudget.app/join\\..\\budgets?invite=abc",
		] {
			assert_eq!(route_for(link, &allowed()), None, "{link}");
		}
	}

	#[test]
	fn oversized_empty_or_ambiguous_tokens_are_refused() {
		let longest = "a".repeat(MAX_TOKEN_BYTES);
		assert!(route_for(&format!("openbudget://join?invite={longest}"), &allowed()).is_some());
		for link in [
			format!("openbudget://join?invite={longest}a"),
			format!("openbudget://join/{}", "b".repeat(MAX_LINK_BYTES)),
			"openbudget://join?invite=".to_owned(),
			"openbudget://join".to_owned(),
			"openbudget://join?invite=abc&invite=def".to_owned(),
			"openbudget://join?invite=a%20b".to_owned(),
			"openbudget://join?invite=a+b".to_owned(),
			"openbudget://connect?request=".to_owned(),
			"openbudget://connect?request=a;b".to_owned(),
			format!("openbudget://budgets/{}/more", "c".repeat(MAX_ID_BYTES + 1)),
		] {
			assert_eq!(route_for(&link, &allowed()), None, "{link}");
		}
	}

	#[test]
	fn control_characters_spaces_and_unicode_are_refused() {
		for link in [
			"openbudget://join?invite=abc\n",
			"openbudget://join?invite=abc\u{0}",
			" openbudget://join?invite=abc",
			"openbudget://join?invite=ab c",
			"openbudget://jöin?invite=abc",
			"https://app.openbudget.app/join?invite=abc\t",
			"",
		] {
			assert_eq!(route_for(link, &allowed()), None, "{link:?}");
		}
	}

	#[test]
	fn only_the_screens_a_link_is_for_open() {
		for link in [
			"openbudget://budgets/home/plan",
			"openbudget://budgets/home/accounts",
			"openbudget://budgets/home/accounts?sheet=new-account",
			"openbudget://budgets/home/more/invoices",
			"openbudget://login",
			"openbudget://auth/native/return?code=abc",
			"https://app.openbudget.app/",
			"https://app.openbudget.app",
			"openbudget://",
		] {
			assert_eq!(route_for(link, &allowed()), None, "{link}");
		}
	}
}
