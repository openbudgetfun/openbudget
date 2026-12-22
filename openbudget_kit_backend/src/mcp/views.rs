//! Views: interfaces an AI app writes for the person, shown inside the chat
//! and on OpenBudget.
//!
//! The tools `show_view` and `forecast_what_if` return a `view` object, a
//! document in the agent views language and the data it reads. This server
//! renders it with LeptosKit's agent UI into the MCP Apps widget, so Claude,
//! ChatGPT, Gemini and Grok show charts and what-ifs in the conversation,
//! and the person can move sliders without asking the model again. The gateway
//! also saves every view, which the app shows at `/views/<id>` through
//! [`super::pages`].

use std::sync::LazyLock;

use leptoskit_agent_ui::AgentUi;
use leptoskit_mcp::AgentUiViews;
use leptoskit_mcp::CallToolResult;
use leptoskit_mcp::Content;
use leptoskit_mcp::DynamicResource;
use leptoskit_mcp::DynamicTool;
use leptoskit_mcp::ResourceContent;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use super::AccessLevel;

/// The widget's `ui://` resource.
pub(super) const WIDGET_URI: &str = "ui://openbudget/view";

/// The tool that teaches the language, for apps that do not read resources.
pub(super) const GUIDE_TOOL: &str = "get_view_guide";
const WIDGET_GUIDE_TOOL: &str = "get_widget_guide";

/// The same guide as a resource.
pub(super) const GUIDE_URI: &str = "openbudget://guide/views";

/// What OpenBudget adds to LeptosKit's reference of the language.
const RULES: &str = "\
## OpenBudget rules

- Call `show_view` with a `title`, the `document`, and the `data` it reads. \
Claude, ChatGPT, Gemini and Grok show the view in the chat; other apps show \
your text. Every view is also saved, and the result's `url` opens it in \
OpenBudget: always give the person that link.
- For a what-if about money coming in or going out, a bonus, a windfall, a \
new cost or investing, call `forecast_what_if` first. It returns the paths \
and a ready-made view; build your own view only to show something else.
- Amounts from OpenBudget tools are integer minor units. Divide by 100 (by 1 \
for currencies without decimals, such as JPY) before putting them in `data`.
- Every amount is in one currency. Pass its symbol to each money format, \
`format=\"money\" symbol=\"£\"` on components and `money(x, \"£\")` in \
formulas, and say which currency it is. Never add up amounts in different \
currencies.
- Put figures in `data` rather than typing them into the document, and \
read them by name, so the view shows exactly what the tools returned.
- Charts take up to 8 series. Use `line` or `area` for change over time, \
`bar` to compare, `donut` for parts of a whole. Give every chart a `title`.
- Diagrams are built from components: `<Row>` and `<Card>` for steps and \
flows, `<Progress>` for goals, `<Stat>` for headline numbers.
- A `<Button action=\"ask\" value=\"…\">` sends its value to the chat as the \
person's next message, for a follow-up such as \"Show me 10 years\". Other \
actions do nothing in the chat.
- Views are guidance, not regulated financial advice. Never recommend a \
specific investment, lender or product, and say when a figure is an \
assumption, such as an investment return.
";

static GUIDE_TEXT: LazyLock<String> = LazyLock::new(|| {
	let mut text = agent_ui().reference();
	text.push_str("\n\n");
	text.push_str(RULES);
	text
});

/// The agent UI every view is rendered with. Problems go back to the model
/// to fix rather than into the person's view.
fn agent_ui() -> AgentUi {
	AgentUi::new().show_errors(false)
}

/// The widget and its render tool, readable by every connection.
pub(super) fn widget() -> AgentUiViews {
	AgentUiViews::new(agent_ui)
		.with_uri(WIDGET_URI)
		.title("OpenBudget view")
		.scope(AccessLevel::Read.as_str())
}

/// The language reference with OpenBudget's rules.
pub(super) fn guide_text() -> &'static str {
	&GUIDE_TEXT
}

/// `get_view_guide`.
pub(super) fn guide_tool() -> DynamicTool {
	let mut tool = DynamicTool::new(
		GUIDE_TOOL,
		"Read how to write a view for show_view: the components, formulas and charts, with \
		 OpenBudget's rules for money and currencies. Read it once before your first view.",
		json!({ "type": "object", "properties": {}, "additionalProperties": false }),
		|_cx, _arguments| async move { Ok(CallToolResult::text(guide_text())) },
	)
	.title("Read the view guide")
	.scope(AccessLevel::Read.as_str());
	tool.annotations.title = Some("Read the view guide".to_owned());
	tool.annotations.read_only_hint = Some(true);
	tool.annotations.destructive_hint = Some(false);
	tool.annotations.idempotent_hint = Some(true);
	tool.annotations.open_world_hint = Some(false);
	tool
}

/// How to write a widget, for an AI app: the same guide the app's own
/// builder reads.
static WIDGET_GUIDE: LazyLock<String> = LazyLock::new(|| {
	format!(
		"{}\n\nPass the whole JSON object as `widget` to `create_widget`, or to `update_widget` to change one.",
		openbudget_widgets::server::guide(None)
	)
});

/// `get_widget_guide`.
pub(super) fn widget_guide_tool() -> DynamicTool {
	let mut tool = DynamicTool::new(
		WIDGET_GUIDE_TOOL,
		"Read how to write a widget for create_widget: the figures it can read, the components, \
		 and what its buttons can ask the person to do. Read it once before your first widget.",
		json!({ "type": "object", "properties": {}, "additionalProperties": false }),
		|_cx, _arguments| async move { Ok(CallToolResult::text(WIDGET_GUIDE.as_str())) },
	)
	.title("Read the widget guide")
	.scope(AccessLevel::Read.as_str());
	tool.annotations.title = Some("Read the widget guide".to_owned());
	tool.annotations.read_only_hint = Some(true);
	tool.annotations.destructive_hint = Some(false);
	tool.annotations.idempotent_hint = Some(true);
	tool.annotations.open_world_hint = Some(false);
	tool
}

/// `openbudget://guide/views`.
pub(super) fn guide_resource() -> DynamicResource {
	let mut resource = DynamicResource::new(
		GUIDE_URI,
		"views-guide",
		"How to write views: components, formulas, charts and OpenBudget's money rules.",
		|_cx, _params| async move {
			let mut content = ResourceContent::text(guide_text());
			content.mime_type = Some("text/markdown".to_owned());
			Ok(content)
		},
	)
	.mime_type("text/markdown")
	.scope(AccessLevel::Read.as_str());
	resource.title = Some("View guide".to_owned());
	resource
}

/// Renders the `view` in a tool result into the widget, keeping the tool's
/// text and structured content for the model. A result without a view, or
/// an error, passes through unchanged.
pub(super) fn with_view(widget: &AgentUiViews, result: CallToolResult) -> CallToolResult {
	if result.is_error {
		return result;
	}
	let Some(view) = result
		.structured_content
		.as_ref()
		.and_then(|structured| structured.get("view"))
		.and_then(Value::as_object)
	else {
		return result;
	};
	let Some(document) = view.get("document").and_then(Value::as_str) else {
		return result;
	};
	let data = view
		.get("data")
		.and_then(Value::as_object)
		.cloned()
		.unwrap_or_default();
	let text = result
		.content
		.iter()
		.find_map(|content| match content {
			Content::Text { text, .. } => Some(text.as_str()),
			_ => None,
		})
		.unwrap_or_default();
	let rendered = widget.result(document, &data, text);
	let problems = rendered
		.structured_content
		.as_ref()
		.and_then(|structured| structured.get("diagnostics"))
		.cloned();
	let mut structured = result.structured_content.clone();
	if let (Some(Value::Object(fields)), Some(problems)) = (structured.as_mut(), problems) {
		fields.insert("viewProblems".to_owned(), problems);
	}
	let mut meta = result.meta.clone().unwrap_or_default();
	meta.extend(rendered.meta.unwrap_or_default());
	let mut shown = result;
	shown.content = rendered.content;
	shown.structured_content = structured;
	shown.meta = Some(meta);
	shown
}

/// Renders a saved view for the app's `/views/<id>` page.
pub(super) fn render_saved(
	widget: &AgentUiViews,
	source: &str,
	data: &Map<String, Value>,
	inputs: &Map<String, Value>,
) -> leptoskit_mcp::agent_ui::RenderedView {
	widget.render(source, data, inputs)
}
