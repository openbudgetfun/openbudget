//! Build-time policy shared with the app's host tests. Missing evidence of
//! a disabled public guest must never turn off admission.

use std::ffi::OsStr;

use toml::Value;

fn inert(value: &Value) -> bool {
	value.as_table().is_some_and(|policy| {
		policy.len() == 7
			&& policy.get("enabled").and_then(Value::as_bool) == Some(false)
			&& policy.get("allow_http").and_then(Value::as_bool) == Some(false)
			&& policy.get("server").and_then(Value::as_str) == Some("")
			&& policy.get("channel").and_then(Value::as_str) == Some("production")
			&& policy.get("mandatory").and_then(Value::as_bool) == Some(false)
			&& policy.get("staging_dir").and_then(Value::as_str) == Some("codepush")
			&& policy
				.get("public_keys")
				.and_then(Value::as_array)
				.is_some_and(|keys| keys.is_empty())
	})
}

// Only the root policy and a direct target override have defined semantics.
fn no_override(value: &Value) -> bool {
	match value {
		Value::Table(table) => !table.contains_key("codepush") && table.values().all(no_override),
		Value::Array(items) => items.iter().all(no_override),
		_ => true,
	}
}

fn public_target(name: &str, target: &Value) -> bool {
	target.as_table().is_some_and(|table| {
		table.get("platform").and_then(Value::as_str) == Some(name)
			&& table.iter().all(|(key, value)| {
				match key.as_str() {
					// An override replaces the entire policy. Otherwise inherit the root.
					"codepush" => inert(value),
					"frontend" => value.as_str() == Some("product"),
					"platform" => true,
					"db" if name == "web" => value.is_table() && no_override(value),
					_ => false,
				}
			})
	})
}

pub(crate) fn explicitly_disabled(
	source: &str,
	selected: Option<&OsStr>,
	ios: bool,
	android: bool,
) -> bool {
	let platform = match (ios, android) {
		(true, false) => "ios",
		(false, true) => "android",
		_ => return false,
	};
	let Ok(manifest) = source.parse::<toml::Table>() else {
		return false;
	};
	let Some(targets) = manifest.get("targets").and_then(Value::as_table) else {
		return false;
	};
	if !manifest.get("codepush").is_some_and(inert)
		|| !manifest.iter().all(|(key, value)| {
			matches!(key.as_str(), "targets" | "codepush") || no_override(value)
		}) || !targets
		.get(platform)
		.is_some_and(|target| public_target(platform, target))
	{
		return false;
	}

	// Only an exact SDK selection isolates this public guest from internal
	// siblings. A malformed selector is never equivalent to raw Cargo.
	if let Some(name) = selected {
		return name.to_str() == Some(platform);
	}
	targets.iter().all(|(name, target)| {
		matches!(
			name.as_str(),
			"ios" | "android" | "web" | "macos" | "windows" | "linux" | "extension"
		) && public_target(name, target)
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	const PUBLIC: &str = r#"
		[codepush]
		enabled = false
		allow_http = false
		server = ""
		channel = "production"
		mandatory = false
		staging_dir = "codepush"
		public_keys = []

		[targets.ios]
		frontend = "product"
		platform = "ios"

		[targets.android]
		frontend = "product"
		platform = "android"
	"#;

	fn assert_phone_selection(source: &str, raw_disabled: bool) {
		for (name, ios) in [("ios", true), ("android", false)] {
			let off = |selector: Option<&OsStr>| explicitly_disabled(source, selector, ios, !ios);
			let public = Some(OsStr::new(name));
			assert!(off(public), "{name}");
			assert!(!off(Some(OsStr::new(&format!("{name}-internal")))));
			assert_eq!(off(None), raw_disabled, "raw Cargo for {name}");
			assert!(off(public), "{name}");
		}
	}

	#[test]
	fn project_manifest_keeps_public_guests_inert() {
		let project = include_str!("../../../leptoskit.toml");
		let manifest = project.parse::<toml::Table>().unwrap();
		let targets = manifest["targets"].as_table().unwrap();
		let mixed =
			targets.contains_key("ios-internal") || targets.contains_key("android-internal");
		assert_phone_selection(project, !mixed);
	}

	#[test]
	fn changing_only_the_selector_isolates_public_and_internal_guests() {
		assert_phone_selection(PUBLIC, true);
		for name in ["ios", "android"] {
			let single = format!("{PUBLIC}\n[targets.{name}-internal]\nplatform='{name}'");
			assert_phone_selection(&single, false);
		}
		let mixed = format!(
			r#"{PUBLIC}
			[targets.ios-internal]
			platform = "ios"
			codepush.enabled = true
			codepush.native_track.distribution = "internal"
			[targets.android-internal]
			platform = "android"
			codepush.enabled = true
			codepush.native_track.distribution = "internal"
		"#
		);
		assert_phone_selection(&mixed, false);
	}

	#[test]
	fn invalid_selectors_and_features_cannot_opt_out() {
		for name in ["", "ios ", "IOS", "unknown", "android", "ios-internal"] {
			assert!(!explicitly_disabled(
				PUBLIC,
				Some(OsStr::new(name)),
				true,
				false
			));
		}
		#[cfg(unix)]
		{
			use std::os::unix::ffi::OsStrExt;

			assert!(!explicitly_disabled(
				PUBLIC,
				Some(OsStr::from_bytes(b"ios\xff")),
				true,
				false
			));
		}
		for selector in [None, Some(OsStr::new("ios"))] {
			assert!(!explicitly_disabled(PUBLIC, selector, true, true));
			assert!(!explicitly_disabled(PUBLIC, selector, false, false));
		}
	}

	#[test]
	fn missing_malformed_or_changed_policies_require_admission() {
		let both = |source: &str| {
			for selector in [None, Some(OsStr::new("ios"))] {
				assert!(!explicitly_disabled(source, selector, true, false));
			}
		};
		for (before, after) in [
			("[codepush]", "[unrelated]"),
			("enabled = false", "enabled = true"),
			("enabled = false", "enabled = 'false'"),
			("allow_http = false", ""),
			("server = \"\"", "server = 'https://example.invalid'"),
			("channel = \"production\"", "channel = 'internal'"),
			("mandatory = false", "mandatory = true"),
			("staging_dir = \"codepush\"", "staging_dir = 'other'"),
			("public_keys = []", "public_keys = ['key']"),
			("public_keys = []", "public_keys = []\nextra = true"),
			("[targets.ios]", "[targets.ios.misplaced]"),
			("[targets.ios]", "[targets.other]"),
			("platform = \"ios\"", ""),
			("platform = \"ios\"", "platform = ['ios']"),
			("platform = \"ios\"", "platform = 'android'"),
		] {
			let mutated = PUBLIC.replace(before, after);
			assert_ne!(mutated, PUBLIC, "fixture no longer contains {before}");
			both(&mutated);
		}
		for extra in [
			"[invalid",
			"[codepush]\nenabled = false",
			"[native.codepush]\nenabled = true",
			"[targets.ios.codepush]\nenabled = 'false'",
			"[targets.ios.codepush]\nenabled = true",
			"[targets.ios.codepush]\nenabled = false",
			"[targets.ios.native.codepush]\nenabled = true",
			"[[targets.ios.build]]\ncodepush.enabled = true",
		] {
			both(&format!("{PUBLIC}\n{extra}"));
		}
		let active = format!("{PUBLIC}\n[targets.android.codepush]\nenabled = true");
		assert!(!explicitly_disabled(&active, None, true, false));
		assert!(!explicitly_disabled(
			&active,
			Some(OsStr::new("android")),
			false,
			true
		));
	}

	#[test]
	fn explicit_override_must_be_equally_inert() {
		let manifest = PUBLIC.parse::<toml::Table>().unwrap();
		let policy = toml::to_string(&manifest["codepush"]).unwrap();
		let source = format!("{PUBLIC}\n[targets.ios.codepush]\n{policy}");
		let ios = Some(OsStr::new("ios"));
		assert!(explicitly_disabled(&source, ios, true, false));
		assert!(!explicitly_disabled(
			&format!("{source}\nnative_track.distribution='internal'"),
			ios,
			true,
			false
		));
	}
}
