//! Saved views in OpenBudget itself, for the app's `/views/<id>` page.
//!
//! The page hosts the same MCP Apps widget AI apps show, in a sandboxed
//! frame from [`FRAME_PATH`], and asks [`RENDER_PATH`] to draw the view
//! with the person's inputs. The page sends the person's own OpenBudget
//! sign-in, which Serverpod checks when this server reads the view, so a
//! view only ever opens for its owner.

use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::Router;
use axum::extract::Path;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header;
use axum::response::IntoResponse;
use axum::response::Response;
use axum::routing::get;
use axum::routing::post;
use leptoskit_mcp::AgentUiViews;
use leptoskit_mcp::CallToolResult;
use leptoskit_mcp::agent_ui::DEFAULT_RENDER_TOOL;
use leptoskit_mcp::agent_ui::VIEW_META_KEY;
use leptoskit_mcp::agent_ui::render_widget_html;
use reqwest::Client;
use reqwest::Url;
use serde::Deserialize;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;
use uuid::Uuid;

/// The widget page the app frames.
pub const FRAME_PATH: &str = "/api/views/v1/frame";

/// Draws a saved view with the person's inputs.
pub const RENDER_PATH: &str = "/api/views/v1/{id}/render";

/// The widget runs its own small script and styles, and may only be framed
/// by the app.
const FRAME_POLICY: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src \
                            'unsafe-inline'; img-src data:; frame-ancestors 'self'; base-uri \
                            'none'; form-action 'none'";

const READ_TIMEOUT: Duration = Duration::from_secs(10);

/// A saved view is at most 32 KiB of document and 256 KiB of data.
const MAX_VIEW_BYTES: usize = 512 * 1024;

/// What the page sends: the inputs the person set.
const MAX_INPUT_BYTES: usize = 64 * 1024;

/// Where saved views are read.
#[derive(Clone)]
pub(super) struct Pages {
	inner: Arc<Inner>,
}

struct Inner {
	widget: AgentUiViews,
	http: Client,
	view_get: Url,
	frame: String,
}

/// A saved view as Serverpod returns it.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SavedView {
	id: Uuid,
	title: String,
	source: String,
	data_json: String,
	#[serde(default)]
	app_name: Option<String>,
	created_at: String,
}

/// Why a view could not be drawn.
#[derive(Debug, PartialEq, Eq)]
enum Failure {
	SignIn,
	NotFound,
	Invalid,
	Unavailable,
}

impl IntoResponse for Failure {
	fn into_response(self) -> Response {
		let (status, message) = match self {
			Self::SignIn => (StatusCode::UNAUTHORIZED, "Sign in to open this view."),
			Self::NotFound => (
				StatusCode::NOT_FOUND,
				"This view is not yours, has expired or was deleted.",
			),
			Self::Invalid => (StatusCode::BAD_REQUEST, "The request was not valid."),
			Self::Unavailable => (
				StatusCode::SERVICE_UNAVAILABLE,
				"OpenBudget is not reachable right now. Try again in a moment.",
			),
		};
		(status, no_store(), Json(json!({ "error": message }))).into_response()
	}
}

impl Pages {
	/// Pages that read views from the Serverpod API at `api_origin`.
	pub(super) fn new(widget: AgentUiViews, api_origin: &Url) -> Option<Self> {
		let mut view_get = api_origin.clone();
		view_get.set_path("/agentView/get");
		let http = Client::builder()
			.redirect(reqwest::redirect::Policy::none())
			.no_proxy()
			.timeout(READ_TIMEOUT)
			.build()
			.ok()?;
		Some(Self {
			inner: Arc::new(Inner {
				widget,
				http,
				view_get,
				frame: render_widget_html("OpenBudget view", DEFAULT_RENDER_TOOL).replacen(
					"</body>",
					concat!(include_str!("view_focus.html"), "</body>"),
					1,
				),
			}),
		})
	}

	pub(super) fn router<S: Clone + Send + Sync + 'static>(&self) -> Router<S> {
		Router::new()
			.route(FRAME_PATH, get(frame))
			.route(RENDER_PATH, post(render))
			.with_state(self.clone())
	}

	async fn read(&self, token: &str, id: Uuid) -> Result<SavedView, Failure> {
		let mut response = self
			.inner
			.http
			.post(self.inner.view_get.clone())
			.bearer_auth(token)
			.json(&json!({ "viewId": id }))
			.send()
			.await
			.map_err(|_| Failure::Unavailable)?;
		let status = response.status();
		if status == StatusCode::UNAUTHORIZED {
			return Err(Failure::SignIn);
		}
		if status == StatusCode::NOT_FOUND || status == StatusCode::FORBIDDEN {
			return Err(Failure::NotFound);
		}
		if response
			.content_length()
			.is_some_and(|length| length > MAX_VIEW_BYTES as u64)
		{
			return Err(Failure::Unavailable);
		}
		let mut bytes = Vec::new();
		while let Some(chunk) = response.chunk().await.map_err(|_| Failure::Unavailable)? {
			if chunk.len() > MAX_VIEW_BYTES - bytes.len() {
				return Err(Failure::Unavailable);
			}
			bytes.extend_from_slice(&chunk);
		}
		if status == StatusCode::BAD_REQUEST {
			// Serverpod sends thrown exceptions as 400 with their class name.
			let error: Value = serde_json::from_slice(&bytes).map_err(|_| Failure::Unavailable)?;
			return Err(match error.get("className").and_then(Value::as_str) {
				Some("NotFoundException" | "ForbiddenException") => Failure::NotFound,
				Some("AuthenticationRequiredException") => Failure::SignIn,
				_ => Failure::Unavailable,
			});
		}
		if status != StatusCode::OK {
			return Err(Failure::Unavailable);
		}
		let view: SavedView = serde_json::from_slice(&bytes).map_err(|_| Failure::Unavailable)?;
		if view.id != id {
			return Err(Failure::Unavailable);
		}
		Ok(view)
	}
}

fn no_store() -> [(header::HeaderName, HeaderValue); 2] {
	[
		(header::CACHE_CONTROL, HeaderValue::from_static("no-store")),
		(
			header::X_CONTENT_TYPE_OPTIONS,
			HeaderValue::from_static("nosniff"),
		),
	]
}

async fn frame(State(pages): State<Pages>) -> Response {
	(
		[
			(
				header::CONTENT_TYPE,
				HeaderValue::from_static("text/html; charset=utf-8"),
			),
			(
				header::CONTENT_SECURITY_POLICY,
				HeaderValue::from_static(FRAME_POLICY),
			),
			(
				header::CACHE_CONTROL,
				HeaderValue::from_static("public, max-age=300"),
			),
			(
				header::X_CONTENT_TYPE_OPTIONS,
				HeaderValue::from_static("nosniff"),
			),
			(
				header::REFERRER_POLICY,
				HeaderValue::from_static("no-referrer"),
			),
		],
		pages.inner.frame.clone(),
	)
		.into_response()
}

/// The bearer token the app sends, which only Serverpod can check.
fn bearer(headers: &HeaderMap) -> Result<&str, Failure> {
	let mut values = headers.get_all(header::AUTHORIZATION).iter();
	let token = values
		.next()
		.and_then(|value| value.to_str().ok())
		.and_then(|value| value.split_once(' '))
		.filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
		.map(|(_, token)| token.trim())
		.filter(|token| !token.is_empty() && token.len() <= 8192)
		.ok_or(Failure::SignIn)?;
	if values.next().is_some() {
		return Err(Failure::SignIn);
	}
	Ok(token)
}

async fn render(
	State(pages): State<Pages>,
	Path(id): Path<String>,
	headers: HeaderMap,
	body: axum::body::Bytes,
) -> Result<Response, Failure> {
	let token = bearer(&headers)?;
	let id = Uuid::parse_str(&id).map_err(|_| Failure::NotFound)?;
	if body.len() > MAX_INPUT_BYTES {
		return Err(Failure::Invalid);
	}
	let inputs = if body.is_empty() {
		Map::new()
	} else {
		let request: Value = serde_json::from_slice(&body).map_err(|_| Failure::Invalid)?;
		match request.get("inputs") {
			None | Some(Value::Null) => Map::new(),
			Some(Value::Object(inputs)) => inputs.clone(),
			Some(_) => return Err(Failure::Invalid),
		}
	};
	let view = pages.read(token, id).await?;
	let widget = pages.inner.widget.clone();
	let source = view.source;
	let data_json = view.data_json;
	let (source, data, rendered) = tokio::task::spawn_blocking(move || {
		let data = match serde_json::from_str::<Value>(&data_json) {
			Ok(Value::Object(data)) => data,
			_ => Map::new(),
		};
		let rendered = super::views::render_saved(&widget, &source, &data, &inputs);
		(source, data, rendered)
	})
	.await
	.map_err(|_| Failure::Unavailable)?;
	let mut meta = Map::new();
	meta.insert(
		VIEW_META_KEY.to_owned(),
		json!({
			"source": source,
			"data": data,
			"inputs": rendered.inputs,
			"html": rendered.html,
		}),
	);
	let mut result = CallToolResult::text(view.title.clone());
	result.meta = Some(meta);
	Ok((
		no_store(),
		Json(json!({
			"title": view.title,
			"appName": view.app_name,
			"createdAt": view.created_at,
			"result": result,
		})),
	)
		.into_response())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_one_bearer_token_is_accepted() {
		let mut headers = HeaderMap::new();
		assert_eq!(bearer(&headers), Err(Failure::SignIn));
		headers.insert(
			header::AUTHORIZATION,
			HeaderValue::from_static("Bearer abc"),
		);
		assert_eq!(bearer(&headers), Ok("abc"));
		headers.append(
			header::AUTHORIZATION,
			HeaderValue::from_static("Bearer def"),
		);
		assert_eq!(bearer(&headers), Err(Failure::SignIn));
		let mut basic = HeaderMap::new();
		basic.insert(header::AUTHORIZATION, HeaderValue::from_static("Basic abc"));
		assert_eq!(bearer(&basic), Err(Failure::SignIn));
	}
}
