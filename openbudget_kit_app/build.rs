#[path = "src/admission/rollout_config.rs"]
mod rollout_config;

fn main() -> Result<(), leptoskit_build::Error> {
	println!("cargo::rustc-check-cfg=cfg(phone_rollout)");
	println!("cargo::rerun-if-changed=../leptoskit.toml");
	println!("cargo::rerun-if-env-changed=LEPTOSKIT_APP_TARGET");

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
