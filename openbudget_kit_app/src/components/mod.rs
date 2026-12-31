//! Reusable application components shared by all platforms.

pub(crate) mod account_deletion;
pub(crate) mod account_register;
pub(crate) mod account_security;
pub(crate) mod access_tokens;
pub(crate) mod amount_pad;
mod assistant_document;
pub mod assistant_view;
pub mod balances;
pub(crate) mod books_admin;
pub(crate) mod books_chrome;
pub(crate) mod budget_delete;
pub(crate) mod budget_navigation;
pub(crate) mod budget_picker;
pub(crate) mod budget_shell;
pub(crate) mod calendar;
pub(crate) mod calm;
pub(crate) mod calm_forms;
pub(crate) mod calm_ledger;
pub(crate) mod charts;
pub(crate) mod country_finder;
pub(crate) mod crypto_breakdown;
pub(crate) mod entry_form;
pub(crate) mod guide;
pub(crate) mod envelope_demo;
pub(crate) mod intake;
pub(crate) mod jot;
pub(crate) mod ledger_icons;
pub(crate) mod ledger_layout;
pub(crate) mod linked_documents;
pub(crate) mod nest;
pub(crate) mod notifications;
pub(crate) mod number_field;
pub(crate) mod passkeys;
pub(crate) mod people;
pub(crate) mod plans;
pub(crate) mod private_mode;

pub mod move_money;
pub(crate) mod plan_coach;
pub(crate) mod plan_depth;
#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
pub(crate) mod plan_drag;
pub(crate) mod plan_inspector;
pub(crate) mod plan_money;
pub(crate) mod plan_structure;
pub(crate) mod plan_table;
pub(crate) mod plan_upcoming;
pub(crate) mod planning;
pub(crate) mod post;
pub(crate) mod reflect_worth;

pub(crate) mod sketch;
pub(crate) mod styled_text;
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(crate) mod view_host;
pub(crate) mod widgets;
pub(crate) mod widths;
pub(crate) mod tax;
pub(crate) mod terminal_command;
pub(crate) mod welcome_word;
pub(crate) mod your_ai;
