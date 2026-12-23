//! Widgets a person describes and an AI writes, and what each may read, show
//! and change.
//!
//! A widget is a [`WidgetSpec`]: an Agent UI document, the [`Query`]s that
//! fill it with the person's own figures, and the [`Setting`]s they choose,
//! such as which envelope it follows. It holds no figures, names or ids of
//! its own, so the same widget works in anyone's budget.
//!
//! This crate is the grammar both ends share. The server uses it to tell an
//! AI what it can write ([`guide`](server::guide)), to check what came back
//! ([`check`](server::check)) and to read what a pressed button asks for
//! ([`Edit::read`]). The app uses the same definitions to draw the widget
//! ([`WidgetView`]) and tells the server which of them it can draw
//! ([`capabilities`]).
//!
//! A widget cannot do anything by itself. A button names one of the actions
//! in [`actions`]; the server says in its own words what would change, and
//! only the person's confirmation, on a sheet the app draws, makes it happen.

mod action;
mod data;
#[cfg(feature = "server")]
pub mod server;
mod spec;
mod view;
mod wire;

pub use action::Edit;
pub use action::EditError;
pub use action::GoalKind;
pub use action::MONTHS_AHEAD;
pub use action::Press;
pub use action::SCREENS;
pub use action::Screen;
pub use action::actions;
pub use action::is_edit;
pub use action::minor_units;
pub use action::screen_named;
/// The colours and the kinds of control a [`WidgetView`] is drawn with.
pub use leptoskit_agent_ui::{Props, Theme, Widgets};

pub use data::Field;
pub use data::FieldKind;
pub use data::MovementKind;
pub use data::MovementOrder;
pub use data::Query;
pub use data::SOURCES;
pub use data::Source;
pub use data::SpendingBy;
pub use data::WhichAccounts;
pub use data::WhichEnvelopes;
pub use spec::Setting;
pub use spec::SettingKind;
pub use spec::WITH_GOAL;
pub use spec::WidgetSpec;
pub use spec::limits;
pub use view::Drawn;
pub use view::WidgetView;
pub use view::capabilities;
pub use view::value_from_json;
pub use wire::*;
