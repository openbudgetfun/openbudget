use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
	let manifest = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").expect("manifest directory"));
	let canonical = manifest.join("../../../openbudget_app/lib/l10n/app_en.arb");
	println!("cargo:rerun-if-changed={}", canonical.display());
	let mut arb: serde_json::Value =
		serde_json::from_slice(&fs::read(canonical).expect("read Flutter catalog"))
			.expect("parse Flutter catalog");
	for (key, metadata) in arb.as_object().expect("catalog object") {
		if let Some(placeholders) = metadata.get("placeholders").and_then(|v| v.as_object()) {
			for (name, spec) in placeholders {
				let spec = spec.as_object().expect("placeholder metadata object");
				assert!(
					!spec.contains_key("optionalParameters"),
					"unsupported formatting options for {key}.{name}"
				);
				assert!(
					!spec.contains_key("format")
						|| (key == "@transactionDateFullLabel" && name == "date"),
					"unsupported placeholder format for {key}.{name}"
				);
			}
		}
	}
	let date = arb["@transactionDateFullLabel"]["placeholders"]["date"]
		.as_object_mut()
		.expect("date placeholder metadata");
	assert_eq!(date.get("type").and_then(|v| v.as_str()), Some("DateTime"));
	assert_eq!(date.get("format").and_then(|v| v.as_str()), Some("yMMMd"));
	date.insert("type".into(), "String".into());
	date.remove("format");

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
