//! First-party wire adapter for LeptosKit's bearer provider flow. The SDK
//! owns the callback routes, PKCE, identity checks, and account creation.

use axum::body::Bytes;
use axum::extract::RawQuery;
use axum::http::HeaderMap;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;
use leptoskit_auth::AuthBuilder;
use leptoskit_auth::CallbackParams;
use leptoskit_auth::FinishProvider;
use leptoskit_auth::NativeApps;
use leptoskit_auth::NativeStart;
use leptoskit_auth::Provider;
use leptoskit_auth::ProviderOutcome;
use leptoskit_auth::ProviderResult;
use serde::Deserialize;
use url::Url;

use super::auth::request_info_from_headers;
use super::auth::sign_in_to_wire;
use super::codec::ApiError;
use super::codec::WireFormat;
use super::codec::decode_body;
use super::codec::encode_response;
use super::state::BackendState;

const APP: &str = "com.openbudget.app";
const DEBUG_APP: &str = "com.openbudget.app.kitdebug";

pub(super) fn configure(
	mut builder: AuthBuilder,
	origin: &str,
	lookup: impl Fn(&str) -> Option<String>,
) -> (AuthBuilder, &'static str) {
	if !Url::parse(origin).is_ok_and(|url| {
		url.scheme() == "https"
			&& url.port() != Some(0)
			&& url.origin().ascii_serialization() == origin
	}) {
		return (builder, APP);
	}
	let get = |name| {
		lookup(name)
			.map(|v| v.trim().to_owned())
			.filter(|v| !v.is_empty())
	};
	let package = match get("OPENBUDGET_AUTH_PACKAGE_ID").as_deref() {
		None | Some(APP) => APP,
		Some(DEBUG_APP) => DEBUG_APP,
		_ => return (builder, APP),
	};
	if let (Some(id), Some(secret)) = (get("GOOGLE_CLIENT_ID"), get("GOOGLE_CLIENT_SECRET")) {
		builder = builder.provider(Provider::google(id, secret));
	}
	if let (Some(id), Some(team), Some(key), Some(pem)) = (
		get("APPLE_SERVICES_ID"),
		get("APPLE_TEAM_ID"),
		get("APPLE_KEY_ID"),
		get("APPLE_PRIVATE_KEY"),
	) && let Ok(apple) = Provider::apple(id, team, key, &pem)
	{
		builder = builder.provider(apple);
	}
	(
		builder.native_apps(NativeApps {
			package_id: package.into(),
			..NativeApps::default()
		}),
		package,
	)
}

// The web client keeps the binding in this tab through the redirect. Pass
// the SDK relay's query to the login page without sending it to SSR.
pub(super) async fn browser_return(RawQuery(query): RawQuery) -> Response {
	(
		StatusCode::SEE_OTHER,
		[
			(
				header::LOCATION,
				format!("/login#provider-return={}", query.unwrap_or_default()),
			),
			(header::CACHE_CONTROL, "no-store".into()),
			(header::REFERRER_POLICY, "no-referrer".into()),
		],
	)
		.into_response()
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Options {
	// Desktop binds a fresh loopback port only once the person presses a button.
	return_to: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Start {
	provider: String,
	return_to: String,
}

#[derive(Deserialize)]
struct Finish {
	provider: String,
	token: String,
	query: String,
}

pub(super) async fn dispatch(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Response, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let info = request_info_from_headers(headers);
	let refused = || ApiError::validation("Could not complete provider sign-in.");
	match method {
		"providerOptions" => {
			let args: Options = decode_body(headers, body)?;
			let available = args.return_to.is_none_or(|address| {
				address == format!("{}/auth/native/return", state.public_origin)
					|| address == format!("{}:/auth/native/return", state.provider_package)
			});
			let ids: Vec<_> = state
				.auth
				.providers()
				.into_iter()
				.filter(|_| available)
				.map(|p| p.id)
				.collect();
			Ok(encode_response(fmt, &ids))
		}
		"startProvider" => {
			let args: Start = decode_body(headers, body).map_err(|_| refused())?;
			let native = NativeStart::Browser {
				return_to: args.return_to,
			};
			let start = state
				.auth
				.start_native_provider(&args.provider, None, None, &native, &info)
				.await
				.map_err(|_| refused())?;
			Ok(encode_response(
				fmt,
				&serde_json::json!({
					"url": start.url, "token": start.binding.expose()
				}),
			))
		}
		"finishProvider" => {
			let args: Finish = decode_body(headers, body).map_err(|_| refused())?;
			let params: CallbackParams =
				serde_urlencoded::from_str(&args.query).map_err(|_| refused())?;
			let finish = FinishProvider {
				provider: args.provider,
				token: args.token,
				state: params.state,
				code: params.code,
				error: params.error,
				user: params.user,
				..FinishProvider::default()
			};
			match state.auth.finish_native_provider(&finish, &info).await {
				Ok(ProviderResult::SignedIn(login)) => {
					Ok(encode_response(fmt, &sign_in_to_wire(state, *login)))
				}
				Ok(ProviderResult::SecondFactor(step)) => {
					Ok(super::auth::verification::pending(fmt, step))
				}
				Ok(ProviderResult::Outcome(ProviderOutcome::EmailInUse)) => {
					Err(ApiError {
						status: StatusCode::CONFLICT,
						..refused()
					})
				}
				_ => Err(refused()),
			}
		}
		_ => Err(ApiError::not_found("Unknown provider action.")),
	}
}

#[cfg(test)]
mod tests;
