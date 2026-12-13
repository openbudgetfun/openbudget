# OpenBudget messages

Add or change Rust app messages in `catalog/app_en.arb`. This is the canonical
source for the typed English messages the crate generates at build time. The
archived Flutter app keeps its own frozen copy. The build rejects unsupported
placeholder formatting. The generator and runtime use the same LeptosKit
revision.

Use `Messages` through `L10n`, or use `AppTranslations` with LeptosKit's
`Translations` trait.

For a CLI consistency check after a build, find this crate's build output
(the directory containing `leptoskit.toml` under the Cargo build directory),
then run `lk l10n --check` from that directory. Both its compatible `en.arb`
and generated module are derived artifacts; do not edit them.
