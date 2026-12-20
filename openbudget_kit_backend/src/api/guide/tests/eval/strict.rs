//! Strict readers over parsed YAML. Every failure names the place in the
//! file, so a reviewer can fix the line.

use yaml_serde::Value;

/// An eval file that breaks its schema.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EvalFormatError {
	/// Where in the file the problem is, such as `questions[2].expect.tools`.
	pub path: String,
	pub message: String,
}

impl EvalFormatError {
	pub fn new(path: impl Into<String>, message: impl Into<String>) -> Self {
		Self {
			path: path.into(),
			message: message.into(),
		}
	}
}

impl std::fmt::Display for EvalFormatError {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		write!(f, "{}: {}", self.path, self.message)
	}
}

pub type Result<T> = std::result::Result<T, EvalFormatError>;

/// A YAML map with string keys, in file order.
pub type StringMap = Vec<(String, Value)>;

pub fn get<'a>(map: &'a StringMap, key: &str) -> Option<&'a Value> {
	map.iter().find(|(k, _)| k == key).map(|(_, v)| v).filter(|v| !v.is_null())
}

pub fn contains(map: &StringMap, key: &str) -> bool {
	map.iter().any(|(k, _)| k == key)
}

/// Parses `source` and returns its top-level map.
pub fn parse_yaml_map(source: &str, name: &str) -> Result<StringMap> {
	let parsed: Value = yaml_serde::from_str(source).map_err(|e| EvalFormatError::new(name, format!("not valid YAML: {e}")))?;
	as_string_map(Some(&parsed), name)
}

/// Reads `value` as a map with string keys, or fails naming `path`.
pub fn as_string_map(value: Option<&Value>, path: &str) -> Result<StringMap> {
	let Some(Value::Mapping(mapping)) = value else {
		return Err(EvalFormatError::new(path, "expected a map"));
	};
	mapping
		.iter()
		.map(|(key, value)| match key {
			Value::String(key) => Ok((key.clone(), value.clone())),
			other => Err(EvalFormatError::new(path, format!("keys must be strings, got {other:?}"))),
		})
		.collect()
}

/// Rejects any key not in `required` or `optional`, and any required key
/// that is missing or null.
pub fn check_keys(map: &StringMap, path: &str, required: &[&str], optional: &[&str]) -> Result<()> {
	for (key, _) in map {
		if !required.contains(&key.as_str()) && !optional.contains(&key.as_str()) {
			return Err(EvalFormatError::new(path, format!("unknown key \"{key}\"")));
		}
	}
	for key in required {
		if get(map, key).is_none() {
			return Err(EvalFormatError::new(path, format!("missing required key \"{key}\"")));
		}
	}
	Ok(())
}

/// Reads a non-empty string.
pub fn as_string(value: Option<&Value>, path: &str) -> Result<String> {
	match value {
		Some(Value::String(s)) if !s.trim().is_empty() => Ok(s.clone()),
		_ => Err(EvalFormatError::new(path, "expected a non-empty string")),
	}
}

/// Reads an integer; `1.0` is not one.
pub fn as_int(value: Option<&Value>, path: &str) -> Result<i64> {
	match value {
		Some(Value::Number(n)) if n.is_i64() || n.is_u64() => {
			n.as_i64().ok_or_else(|| EvalFormatError::new(path, "expected an integer"))
		}
		_ => Err(EvalFormatError::new(path, "expected an integer")),
	}
}

/// Reads a boolean.
pub fn as_bool(value: Option<&Value>, path: &str) -> Result<bool> {
	match value {
		Some(Value::Bool(b)) => Ok(*b),
		_ => Err(EvalFormatError::new(path, "expected true or false")),
	}
}

/// Reads a list of non-empty strings. A missing value is an empty list.
pub fn as_string_list(value: Option<&Value>, path: &str) -> Result<Vec<String>> {
	match value {
		None | Some(Value::Null) => Ok(Vec::new()),
		Some(Value::Sequence(items)) => items
			.iter()
			.enumerate()
			.map(|(index, item)| as_string(Some(item), &format!("{path}[{index}]")))
			.collect(),
		Some(_) => Err(EvalFormatError::new(path, "expected a list")),
	}
}

/// Reads a list of maps.
pub fn as_map_list(value: Option<&Value>, path: &str) -> Result<Vec<StringMap>> {
	match value {
		Some(Value::Sequence(items)) => items
			.iter()
			.enumerate()
			.map(|(index, item)| as_string_map(Some(item), &format!("{path}[{index}]")))
			.collect(),
		_ => Err(EvalFormatError::new(path, "expected a list")),
	}
}

/// A YAML value as JSON, for tool arguments and tax profiles.
pub fn to_json(value: &Value) -> serde_json::Value {
	serde_json::to_value(value).unwrap_or(serde_json::Value::Null)
}
