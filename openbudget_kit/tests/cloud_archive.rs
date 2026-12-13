//! Offline counterpart of the CLI source upload and the worker unpack step.
use leptoskit_cloud::archive::{Limits, PackOptions, pack_with_app_ignore, unpack};
use std::path::Path;

#[test]
fn cloud_source_is_self_contained() {
	let root = Path::new(env!("CARGO_MANIFEST_DIR"));
	let packed = pack_with_app_ignore(root, None, &PackOptions::default()).unwrap();
	let dir = tempfile::tempdir().unwrap();
	unpack(&packed.bytes[..], dir.path(), &Limits::default()).unwrap();
	for path in [
		"Cargo.lock",
		"src/main.rs",
		"leptoskit.toml",
		"migrations/registry.txt",
		"migrations/20261213T141704_financial_reference/migration.sql",
		"migrations/20261213T141704_financial_reference/schema.json",
		"migrations/20261213T141704_financial_reference/down.sql",
		"openbudget_kit_backend/src/api/rates.rs",
		"openbudget_kit_backend/src/api/archive.rs",
		"migrations/20261213T133420_kept_files/migration.sql",
		"migrations/20261213T133420_kept_files/schema.json",
		"migrations/20261213T133420_kept_files/down.sql",
		"openbudget_kit_backend/src/api/evidence.rs",
		"openbudget_kit_backend/src/api/business.rs",
		"brand/mark.svg",
		".opencode/skills/money-intake/SKILL.md",
		"src/pages/privacy.html",
		"crates/money/iso4217.json",
		"openbudget_kit_backend/src/api/charts.json",
		"openbudget_kit_app/src/routes.rs",
	] {
		assert!(dir.path().join(path).is_file(), "{path}");
	}
	assert!(
		packed.files.iter().all(|s| !s.starts_with("target/")
			&& !s.starts_with("dist/")
			&& !s.starts_with(".env"))
	);
	let output = std::process::Command::new(env!("CARGO"))
		.args([
			"metadata",
			"--locked",
			"--offline",
			"--no-deps",
			"--format-version",
			"1",
		])
		.current_dir(dir.path())
		.output()
		.unwrap();
	assert!(
		output.status.success(),
		"{}",
		String::from_utf8_lossy(&output.stderr)
	);
	println!(
		"{} files, {} bytes, {}",
		packed.files.len(),
		packed.bytes.len(),
		packed.digest.as_str()
	);
}
