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

/// Reject unsupported widgets, dynamic bounds, action handlers and links.
pub fn supported(source: &str) -> bool {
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
	let Ok(root) = markdown::to_mdast(source, &options) else {
		return false;
	};
	let mut variables = HashMap::new();
	let mut controls = Vec::new();
	if !inspect(&root, &mut variables, &mut controls) {
		return false;
	}
	let mut used = HashSet::new();
	controls.into_iter().all(|(name, min, max)| {
		used.insert(name.clone())
			&& variables
				.get(&name)
				.is_some_and(|value| *value >= min && *value <= max)
	})
}

fn inspect(
	node: &Node,
	variables: &mut HashMap<String, f64>,
	controls: &mut Vec<(String, f64, f64)>,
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
		match name {
			Some("Var") => {
				let (Some(name), Some(value)) =
					(literal(attributes, "name"), number(attributes, "value"))
				else {
					return false;
				};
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
				"Callout" | "Card" | "Chart" | "DataTable" | "Divider" | "Let" | "Progress" | "Row"
				| "Series" | "Show" | "Spinner" | "Stack" | "Stat" | "Text" | "View",
			) => {}
			_ => return false,
		}
	}
	node.children().is_none_or(|children| {
		children
			.iter()
			.all(|child| inspect(child, variables, controls))
	})
}
