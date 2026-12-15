use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
	let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
	let canonical = manifest.join("catalog/app_en.arb");
	println!("cargo:rerun-if-changed={}", canonical.display());
	let arb: serde_json::Value =
		serde_json::from_slice(&fs::read(canonical).expect("read English message catalog"))
			.expect("parse English message catalog");
	for (key, metadata) in arb.as_object().expect("catalog object") {
		if let Some(placeholders) = metadata.get("placeholders").and_then(|v| v.as_object()) {
			for (name, spec) in placeholders {
				let spec = spec.as_object().expect("placeholder metadata object");
				assert!(
					!spec.contains_key("optionalParameters"),
					"unsupported formatting options for {key}.{name}"
				);
				assert!(
					!spec.contains_key("format"),
					"unsupported placeholder format for {key}.{name}"
				);
			}
		}
	}

	let out = PathBuf::from(env::var_os("OUT_DIR").expect("output directory"));
	let locales = out.join("locales");
	fs::create_dir_all(&locales).expect("create derived locales directory");
	fs::write(
		locales.join("en.arb"),
		serde_json::to_vec_pretty(&arb).expect("serialize catalog"),
	)
	.expect("write derived catalog");
	let generated =
		leptoskit_l10n_codegen::generate(&locales, "en").expect("generate translations");
	fs::write(out.join("l10n.rs"), generated.source).expect("write translations");
	fs::write(out.join("leptoskit.toml"), "schema_version = 0\n[app]\nname = \"openbudget_messages\"\n[l10n]\ndir = \"locales\"\noutput = \"l10n.rs\"\ntemplate = \"en\"\n").expect("write CLI check configuration");
}
