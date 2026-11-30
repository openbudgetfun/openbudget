# OpenBudget messages

This crate generates its typed English catalog at build time from
`openbudget_app/lib/l10n/app_en.arb`, the Flutter app's canonical source. Add or
change messages there. The build fails on unsupported placeholder formatting
instead of ignoring it. The generator and runtime are pinned to the same
LeptosKit revision.

Use `Messages` through `L10n`, or use `AppTranslations` with LeptosKit's
`Translations` trait. `transaction_date_full_label` accepts a `chrono::NaiveDate`
and applies Flutter intl's English `yMMMd` pattern. The generated method of the
same name accepts an already formatted string: LeptosKit's generator does not
support ARB `DateTime` placeholders yet. Pass the local calendar date, as
Flutter formats the supplied `DateTime` without converting its time zone.

For a CLI consistency check after a build, find this crate's build output
(the directory containing `leptoskit.toml` under the Cargo build directory),
then run `lk l10n --check` from that directory. Both its compatible `en.arb`
and generated module are derived artifacts; do not edit them.
