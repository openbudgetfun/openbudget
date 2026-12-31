#[path = "src/services/display/notes/bundle.rs"]
mod release_notes;
#[path = "src/admission/rollout_config.rs"]
mod rollout_config;

/// The release this build is: `[app].version` in leptoskit.toml, which
/// monochange keeps in step with the root package. Its notes go in with it,
/// and a build without them still works.
fn release() {
	let manifest: toml::Table = std::fs::read_to_string("../leptoskit.toml")
		.expect("read ../leptoskit.toml")
		.parse()
		.expect("parse ../leptoskit.toml");
	let version = manifest["app"]["version"]
		.as_str()
		.expect("leptoskit.toml [app].version");
	println!("cargo::rustc-env=OPENBUDGET_VERSION={version}");
	println!("cargo::rustc-check-cfg=cfg(native_passkeys)");
	let native = &manifest["native"];
	let android = std::env::var_os("CARGO_FEATURE_ANDROID").is_some();
	let configured = if android {
		native
			.get("android_certificates")
			.and_then(toml::Value::as_array)
			.is_some_and(|list| !list.is_empty())
	} else {
		native
			.get("apple_team_id")
			.and_then(toml::Value::as_str)
			.is_some_and(|id| !id.is_empty())
	};
	if configured {
		println!("cargo::rustc-cfg=native_passkeys");
	}
	println!("cargo::rerun-if-changed=../docs/release-notes");
	let notes = std::fs::read_to_string(format!("../docs/release-notes/{version}.json"))
		.ok()
		.and_then(|source| {
			release_notes::slim(&source).unwrap_or_else(|error| {
				println!("cargo::warning=docs/release-notes/{version}.json is left out: {error}");
				None
			})
		});
	let out = std::env::var_os("OUT_DIR").expect("OUT_DIR");
	std::fs::write(
		std::path::Path::new(&out).join("release_notes.json"),
		notes.unwrap_or_default(),
	)
	.expect("write the release notes");
}

fn main() -> Result<(), leptoskit_build::Error> {
	println!("cargo::rustc-check-cfg=cfg(phone_rollout)");
	println!("cargo::rerun-if-changed=../leptoskit.toml");
	println!("cargo::rerun-if-env-changed=LEPTOSKIT_APP_TARGET");
	release();

	let ios = std::env::var_os("CARGO_FEATURE_IOS").is_some();
	let android = std::env::var_os("CARGO_FEATURE_ANDROID").is_some();
	if std::env::var("CARGO_CFG_TARGET_ARCH").as_deref() == Ok("wasm32")
		&& (ios || android)
		&& std::env::var_os("CARGO_FEATURE_WEB").is_none()
	{
		let target = std::env::var_os("LEPTOSKIT_APP_TARGET");
		let disabled = std::fs::read_to_string("../leptoskit.toml").is_ok_and(|source| {
			rollout_config::explicitly_disabled(&source, target.as_deref(), ios, android)
		});
		if !disabled {
			println!("cargo::rustc-cfg=phone_rollout");
		}
	}
	leptoskit_build::platforms()
}
