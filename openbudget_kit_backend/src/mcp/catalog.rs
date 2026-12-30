//! The tools, prompts, and resources served by OpenBudget's native LeptosKit
//! MCP server, registered with `leptoskit_mcp`.
//!
//! `catalog.json` is the single source of truth; `scripts/generate-integrations.py`
//! keeps `integrations/openbudget/` synced to it and CI checks `--check`.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::LazyLock;

use leptoskit_mcp::AgentUiViews;
use leptoskit_mcp::CallToolResult;
use leptoskit_mcp::DynamicPrompt;
use leptoskit_mcp::DynamicResource;
use leptoskit_mcp::DynamicTool;
use leptoskit_mcp::McpError;
use leptoskit_mcp::PromptMessages;
use leptoskit_mcp::ResourceContent;
use leptoskit_mcp::ReviewClass;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;

use super::AccessLevel;
use super::gateway::Gateway;
use super::gateway::GatewayError;
use super::verifier::Upstream;

const CATALOG: &str = include_str!("catalog.json");

/// The parsed catalog. It is checked in and tested, so parsing cannot fail
/// at run time.
pub(super) static CATALOG_DATA: LazyLock<Catalog> =
	LazyLock::new(|| serde_json::from_str(CATALOG).expect("catalog.json is valid"));

#[derive(Deserialize)]
pub(super) struct Catalog {
	pub server: ServerFacts,
	pub instructions: Instructions,
	pub tools: Vec<ToolEntry>,
	pub prompts: Vec<PromptEntry>,
	pub resources: Vec<ResourceEntry>,
	#[serde(rename = "resourceTemplates")]
	pub resource_templates: Vec<TemplateEntry>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ServerFacts {
	pub name: String,
	pub title: String,
	pub version: String,
	/// The production `/mcp` URL people paste into an AI app. The setup guides
	/// and plugin manifests take it from here too.
	pub url: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Instructions {
	pub shared: String,
	pub read: String,
	pub propose: String,
	pub write: String,
	/// Follows `write`, in the full rules and the plugin's skill too. One
	/// sentence for every tool that changes an existing item.
	pub ask_which: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ToolEntry {
	pub name: String,
	pub title: String,
	pub description: String,
	pub input_schema: Value,
	pub annotations: Annotations,
	pub level: CatalogLevel,
	/// Whether the result carries a `view` to show in the widget.
	#[serde(default)]
	pub view: bool,
}

/// A tool's access level in the catalog.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum CatalogLevel {
	Read,
	Propose,
	Write,
}

impl CatalogLevel {
	pub(super) const fn access(self) -> AccessLevel {
		match self {
			Self::Read => AccessLevel::Read,
			Self::Propose => AccessLevel::Propose,
			Self::Write => AccessLevel::Write,
		}
	}
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct Annotations {
	pub read_only_hint: bool,
	pub destructive_hint: bool,
	pub idempotent_hint: bool,
	pub open_world_hint: bool,
}

#[derive(Deserialize)]
pub(super) struct PromptEntry {
	pub name: String,
	pub title: String,
	pub description: String,
	pub arguments: Vec<PromptArgumentEntry>,
}

#[derive(Deserialize)]
pub(super) struct PromptArgumentEntry {
	pub name: String,
	pub description: String,
	pub required: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ResourceEntry {
	pub uri: String,
	pub name: String,
	pub title: String,
	pub description: String,
	pub mime_type: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct TemplateEntry {
	pub uri_template: String,
	pub name: String,
	pub title: String,
	pub description: String,
	pub mime_type: String,
}

/// The caller's forwarded token, which the verifier always attaches.
fn token(caller: &leptoskit_mcp::Caller) -> Result<Arc<str>, McpError> {
	caller
		.extension::<Upstream>()
		.map(|upstream| upstream.token.clone())
		.ok_or_else(|| McpError::Unauthorized("no OpenBudget token on this call".to_owned()))
}

/// A gateway failure as the MCP error a client understands.
fn failure(error: GatewayError) -> McpError {
	match error {
		GatewayError::Unauthorized => McpError::Unauthorized("invalid bearer token".to_owned()),
		GatewayError::Rpc { code: -32002, .. } => McpError::internal("resource not found"),
		GatewayError::Rpc {
			code: -32602,
			message,
		} => McpError::InvalidParams(message),
		GatewayError::Rpc { message, .. } => McpError::internal(message),
		GatewayError::Unavailable => McpError::internal("OpenBudget is not reachable right now"),
	}
}

/// Every registered tool, forwarding `tools/call`. Tools that return a view are
/// linked to `widget`, which shows it.
pub(super) fn tools(gateway: &Arc<dyn Gateway>, widget: &AgentUiViews) -> Vec<DynamicTool> {
	CATALOG_DATA
		.tools
		.iter()
		.map(|entry| {
			let gateway = gateway.clone();
			let name = entry.name.clone();
			let shows = entry.view.then(|| widget.clone());
			let mut tool = DynamicTool::new(
				entry.name.clone(),
				entry.description.clone(),
				entry.input_schema.clone(),
				move |cx, arguments| {
					let gateway = gateway.clone();
					let name = name.clone();
					let shows = shows.clone();
					async move {
						let token = token(cx.caller())?;
						let params = json!({ "name": name, "arguments": arguments });
						match gateway.send(&token, "tools/call", params).await {
							Ok(result) => {
								let result = serde_json::from_value::<CallToolResult>(result)
									.map_err(|_| McpError::internal("the tool answered oddly"))?;
								Ok(match shows {
									Some(widget) if !result.is_error => {
										tokio::task::spawn_blocking(move || {
											super::views::with_view(&widget, result)
										})
										.await
										.map_err(|_| {
											McpError::internal("the view could not be rendered")
										})?
									}
									_ => result,
								})
							}
							// A tool that could not run is a tool error the
							// model can explain, not a protocol failure.
							Err(GatewayError::Unavailable) => Ok(CallToolResult::error(
								"OpenBudget is not reachable right now. Try again in a moment.",
							)),
							Err(error) => Err(failure(error)),
						}
					}
				},
			)
			.title(entry.title.clone())
			.scope(entry.level.access().as_str());
			if entry.view {
				tool = tool.ui(widget.uri());
			}
			tool.annotations.title = Some(entry.title.clone());
			tool.annotations.read_only_hint = Some(entry.annotations.read_only_hint);
			tool.annotations.destructive_hint = Some(entry.annotations.destructive_hint);
			tool.annotations.idempotent_hint = Some(entry.annotations.idempotent_hint);
			tool.annotations.open_world_hint = Some(entry.annotations.open_world_hint);
			tool.review_class = if entry.annotations.read_only_hint {
				ReviewClass::Read
			} else if entry.annotations.destructive_hint {
				ReviewClass::SensitiveWrite
			} else {
				ReviewClass::Write
			};
			tool
		})
		.collect()
}

/// Every registered prompt, forwarding `prompts/get`.
pub(super) fn prompts(gateway: &Arc<dyn Gateway>) -> Vec<DynamicPrompt> {
	CATALOG_DATA
		.prompts
		.iter()
		.map(|entry| {
			let gateway = gateway.clone();
			let name = entry.name.clone();
			let mut prompt = DynamicPrompt::new(
				entry.name.clone(),
				entry.description.clone(),
				move |cx, arguments: BTreeMap<String, String>| {
					let gateway = gateway.clone();
					let name = name.clone();
					async move {
						let token = token(cx.caller())?;
						let params = json!({ "name": name, "arguments": arguments });
						let result = gateway
							.send(&token, "prompts/get", params)
							.await
							.map_err(failure)?;
						serde_json::from_value::<PromptMessages>(result)
							.map_err(|_| McpError::internal("the prompt answered oddly"))
					}
				},
			);
			prompt.title = Some(entry.title.clone());
			let mut prompt = prompt.scope(AccessLevel::Read.as_str());
			for argument in &entry.arguments {
				prompt = prompt.argument(&argument.name, &argument.description, argument.required);
			}
			prompt
		})
		.collect()
}

/// Every registered resource and template, forwarding `resources/read`.
pub(super) fn resources(gateway: &Arc<dyn Gateway>) -> Vec<DynamicResource> {
	let fixed = CATALOG_DATA.resources.iter().map(|entry| {
		(
			entry.uri.as_str(),
			entry.name.as_str(),
			entry.title.as_str(),
			entry.description.as_str(),
			entry.mime_type.as_str(),
		)
	});
	let templates = CATALOG_DATA.resource_templates.iter().map(|entry| {
		(
			entry.uri_template.as_str(),
			entry.name.as_str(),
			entry.title.as_str(),
			entry.description.as_str(),
			entry.mime_type.as_str(),
		)
	});
	fixed
		.chain(templates)
		.map(|(uri, name, title, description, mime_type)| {
			let gateway = gateway.clone();
			let mut resource = DynamicResource::new(uri, name, description, move |cx, _params| {
				let gateway = gateway.clone();
				async move {
					let token = token(cx.caller())?;
					let uri = cx.uri().to_owned();
					let result = gateway
						.send(&token, "resources/read", json!({ "uri": uri }))
						.await
						.map_err(|error| match error {
							GatewayError::Rpc { code: -32002, .. } => {
								McpError::resource_not_found(&uri)
							}
							other => failure(other),
						})?;
					let first = result
						.get("contents")
						.and_then(Value::as_array)
						.and_then(|contents| contents.first())
						.ok_or_else(|| McpError::resource_not_found(&uri))?;
					let mime_type = first.get("mimeType").and_then(Value::as_str);
					let text = first
						.get("text")
						.and_then(Value::as_str)
						.unwrap_or_default();
					let mut content = ResourceContent::text(text);
					content.mime_type = mime_type.map(str::to_owned);
					Ok(content)
				}
			})
			.mime_type(mime_type)
			.scope(AccessLevel::Read.as_str());
			resource.title = Some(title.to_owned());
			resource
		})
		.collect()
}
