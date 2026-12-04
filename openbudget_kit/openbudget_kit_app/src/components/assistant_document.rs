//! Restricts model documents to read-only views and bounded local controls.
use std::collections::HashMap;
use std::collections::HashSet;

use markdown::Constructs;
use markdown::ParseOptions;
use markdown::mdast::AttributeContent;
use markdown::mdast::AttributeValue;
use markdown::mdast::Node;

fn attribute<'a>(attributes: &'a [AttributeContent], name: &str) -> Option<&'a AttributeValue> {
	attributes.iter().find_map(|attribute| {
		match attribute {
			AttributeContent::Property(property) if property.name == name => {
				property.value.as_ref()
			}
			_ => None,
		}
	})
}
fn literal<'a>(attributes: &'a [AttributeContent], name: &str) -> Option<&'a str> {
	match attribute(attributes, name)? {
		AttributeValue::Literal(value) => Some(value),
		_ => None,
	}
}
fn number(attributes: &[AttributeContent], name: &str) -> Option<f64> {
	let text = match attribute(attributes, name)? {
		AttributeValue::Literal(value) => value.as_str(),
		AttributeValue::Expression(value) => value.value.trim(),
	};
	let value = text.parse::<f64>().ok()?;
	(value.is_finite() && value.abs() <= 1_000_000_000_000.0).then_some(value)
}

/// Whether a document asks the reader a question with a button.
///
/// A question needs at least one `ask` button; without one it is only text.
pub fn asks(source: &str) -> bool {
	inspect_document(source).is_some_and(|asks| asks > 0)
}

/// Reject unsupported widgets, dynamic bounds, disallowed actions and links.
pub fn supported(source: &str) -> bool {
	inspect_document(source).is_some()
}

/// The number of `ask` buttons in a supported document, when it is valid.
fn inspect_document(source: &str) -> Option<usize> {
	let options = ParseOptions {
		constructs: Constructs {
			code_indented: false,
			html_flow: false,
			html_text: false,
			mdx_jsx_flow: true,
			mdx_jsx_text: true,
			mdx_expression_flow: true,
			mdx_expression_text: true,
			..Constructs::gfm()
		},
		..ParseOptions::gfm()
	};
	let root = markdown::to_mdast(source, &options).ok()?;
	let mut variables = HashMap::new();
	let mut controls = Vec::new();
	let mut asks = 0;
	if !inspect(&root, &mut variables, &mut controls, &mut asks) {
		return None;
	}
	let mut used = HashSet::new();
	if !controls.into_iter().all(|(name, min, max)| {
		used.insert(name.clone())
			&& variables
				.get(&name)
				.is_some_and(|value| value.is_some_and(|value| value >= min && value <= max))
	}) {
		return None;
	}
	Some(asks)
}

fn inspect(
	node: &Node,
	variables: &mut HashMap<String, Option<f64>>,
	controls: &mut Vec<(String, f64, f64)>,
	asks: &mut usize,
) -> bool {
	let tag = match node {
		Node::MdxJsxFlowElement(element) => {
			Some((element.name.as_deref(), element.attributes.as_slice()))
		}
		Node::MdxJsxTextElement(element) => {
			Some((element.name.as_deref(), element.attributes.as_slice()))
		}
		Node::Link(_) | Node::Image(_) | Node::LinkReference(_) | Node::ImageReference(_) => {
			return false;
		}
		_ => None,
	};
	if let Some((name, attributes)) = tag {
		let mut keys = HashSet::new();
		if attributes.iter().any(|attribute| {
			match attribute {
				AttributeContent::Property(property) => !keys.insert(&property.name),
				AttributeContent::Expression(_) => true,
			}
		}) {
			return false;
		}
		if attributes
			.iter()
			.any(|attribute| matches!(attribute, AttributeContent::Property(property) if property.name == "action"))
		{
			// The only action a budget view may send is a question answer.
			if !matches!(name, Some("Button" | "Pressable"))
				|| literal(attributes, "action") != Some("ask")
				|| !attributes
					.iter()
					.any(|attribute| matches!(attribute, AttributeContent::Property(property) if property.name == "value"))
			{
				return false;
			}
			*asks += 1;
		}
		match name {
			Some("Var") => {
				let Some(name) = literal(attributes, "name") else {
					return false;
				};
				if !attributes.iter().any(
					|attribute| matches!(attribute, AttributeContent::Property(property) if property.name == "value"),
				) {
					return false;
				}
				if let Some(AttributeValue::Literal(text)) = attribute(attributes, "value")
					&& (text.is_empty() || text.len() > 256)
				{
					return false;
				}
				let value = number(attributes, "value");
				if variables.insert(name.to_owned(), value).is_some() {
					return false;
				}
			}
			Some("Stepper" | "Slider") => {
				let (Some(name), Some(min), Some(max), Some(step)) = (
					literal(attributes, "bind"),
					number(attributes, "min"),
					number(attributes, "max"),
					number(attributes, "step"),
				) else {
					return false;
				};
				if min >= max
					|| max - min > 1_000_000_000_000.0
					|| step <= 0.0
					|| step > max - min
					|| controls.len() >= 32
				{
					return false;
				}
				controls.push((name.to_owned(), min, max));
			}
			Some(
				"Button" | "Callout" | "Card" | "Chart" | "Choice" | "DataTable" | "Divider" | "Let"
				| "NumberField" | "Pressable" | "Progress" | "Row" | "Series" | "Show" | "Spinner"
				| "Stack" | "Stat" | "Text" | "TextField" | "Toggle" | "View",
			) => {}
			_ => return false,
		}
	}
	node.children().is_none_or(|children| {
		children
			.iter()
			.all(|child| inspect(child, variables, controls, asks))
	})
}
