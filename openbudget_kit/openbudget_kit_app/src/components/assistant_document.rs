//! Restricts model documents to read-only views and bounded local controls.
use std::cell::RefCell;
use std::collections::HashMap;
use std::collections::HashSet;

use markdown::Constructs;
use markdown::ParseOptions;
use markdown::mdast::AttributeContent;
use markdown::mdast::AttributeValue;
use markdown::mdast::Node;

const CACHE_LIMIT: usize = 64;
const MAX_CACHED_BYTES: usize = 8192;

/// Result of inspecting a model document once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inspection {
	pub supported: bool,
	pub asks: bool,
}

struct CacheEntry {
	hash: u64,
	source: Box<str>,
	result: Inspection,
}

thread_local! {
	static CACHE: RefCell<Vec<CacheEntry>> = const { RefCell::new(Vec::new()) };
}

fn fnv1a_64(bytes: &[u8]) -> u64 {
	let mut hash = 0xcbf2_9ce4_8422_2325_u64;
	for &byte in bytes {
		hash ^= u64::from(byte);
		hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
	}
	hash
}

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

/// Reject unsupported widgets, dynamic bounds, disallowed actions and links,
/// and report whether the document asks a question with at least one `ask`
/// button — all in one cached Markdown parse.
pub fn inspect(source: &str) -> Inspection {
	if source.len() > MAX_CACHED_BYTES {
		return inspect_uncached(source);
	}
	let hash = fnv1a_64(source.as_bytes());
	if let Some(hit) = CACHE.with(|cache| {
		let mut entries = cache.borrow_mut();
		let pos = entries.iter().rposition(|entry| {
			entry.hash == hash
				&& entry.source.len() == source.len()
				&& entry.source.as_ref() == source
		})?;
		let result = entries[pos].result;
		if pos + 1 != entries.len() {
			let entry = entries.remove(pos);
			entries.push(entry);
		}
		Some(result)
	}) {
		return hit;
	}
	let result = inspect_uncached(source);
	CACHE.with(|cache| {
		let mut entries = cache.borrow_mut();
		if entries.len() >= CACHE_LIMIT {
			entries.remove(0);
		}
		entries.push(CacheEntry {
			hash,
			source: source.into(),
			result,
		});
	});
	result
}

/// Parses and validates `source` in a single AST walk.
fn inspect_uncached(source: &str) -> Inspection {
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
		return Inspection {
			supported: false,
			asks: false,
		};
	};
	let mut variables: HashMap<&str, Option<f64>> = HashMap::new();
	let mut controls: Vec<(&str, f64, f64)> = Vec::new();
	let mut asks = 0;
	if !walk(&root, &mut variables, &mut controls, &mut asks) {
		return Inspection {
			supported: false,
			asks: false,
		};
	}
	let mut used: HashSet<&str> = HashSet::with_capacity(controls.len());
	if !controls.into_iter().all(|(name, min, max)| {
		used.insert(name)
			&& variables
				.get(name)
				.is_some_and(|value| value.is_some_and(|value| value >= min && value <= max))
	}) {
		return Inspection {
			supported: false,
			asks: false,
		};
	}
	Inspection {
		supported: true,
		asks: asks > 0,
	}
}

fn has_valid_unique_attributes(attributes: &[AttributeContent]) -> bool {
	if attributes.len() <= 16 {
		for (index, attribute) in attributes.iter().enumerate() {
			let AttributeContent::Property(property) = attribute else {
				return false;
			};
			if attributes[..index].iter().any(|previous| {
				matches!(previous, AttributeContent::Property(other) if other.name == property.name)
			}) {
				return false;
			}
		}
		true
	} else {
		let mut keys = HashSet::with_capacity(attributes.len());
		attributes.iter().all(|attribute| {
			match attribute {
				AttributeContent::Property(property) => keys.insert(property.name.as_str()),
				AttributeContent::Expression(_) => false,
			}
		})
	}
}

fn walk<'a>(
	node: &'a Node,
	variables: &mut HashMap<&'a str, Option<f64>>,
	controls: &mut Vec<(&'a str, f64, f64)>,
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
		if !has_valid_unique_attributes(attributes) {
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
				if variables.insert(name, value).is_some() {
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
				controls.push((name, min, max));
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
			.all(|child| walk(child, variables, controls, asks))
	})
}
