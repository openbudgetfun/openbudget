//! The screens a widget's button or the Money guide can open.
//!
//! The names are fixed, so neither can open anything else: no address, and no
//! other budget.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_widgets::screen_named;
use serde_json::Value;

use super::Desk;
use crate::components::budget_navigation::last_navigation_row;
use crate::components::budget_navigation::navigation_row;
use crate::routes;
use crate::routes::Route;
use crate::theme::*;

/// The most a reply offers.
const MOST: usize = 4;

/// The screen called `name`, in this budget.
pub(super) fn route(name: &str, entity_id: &str) -> Option<Route> {
	let id = || entity_id.to_owned();
	Some(match name {
		"plan" => routes::Plan::new(entity_id).into(),
		"spending" => routes::Spending { entity_id: id() }.into(),
		"accounts" => routes::Accounts::new(entity_id).into(),
		"reflect" => routes::Reflect::new(entity_id).into(),
		"recurring" => routes::Recurring::new(entity_id).into(),
		"goals" => routes::Goals::new(entity_id).into(),
		"dashboards" => routes::Dashboards::new(entity_id).into(),
		"gallery" => routes::Gallery {
			entity_id: id(),
			item: None,
		}
		.into(),
		"cut_spending" => routes::CutSpending::new(id()).into(),
		"what_if" => routes::WhatIf {
			entity_id: id(),
			kind: None,
		}
		.into(),
		"imagine" => routes::Imagine::new(id()).into(),
		"fines" => routes::FinesAndFees { entity_id: id() }.into(),
		"payees" => routes::Payees::new(id()).into(),
		"rules" => routes::Rules::new(id()).into(),
		"taxes" => routes::Tax { entity_id: id() }.into(),
		"import" => routes::AppImport { entity_id: id() }.into(),
		"settings" => routes::More { entity_id: id() }.into(),
		_ => return None,
	})
}

/// What the app calls the screen.
fn label(name: &str) -> Option<&'static str> {
	Some(match name {
		"plan" => En.widgets_screen_plan(),
		"spending" => En.widgets_screen_spending(),
		"accounts" => En.widgets_screen_accounts(),
		"reflect" => En.widgets_screen_reflect(),
		"recurring" => En.widgets_screen_recurring(),
		"goals" => En.widgets_screen_goals(),
		"dashboards" => En.dashboards_title(),
		"gallery" => En.widgets_screen_gallery(),
		"cut_spending" => En.spending_cuts_title(),
		"what_if" => En.widgets_screen_what_if(),
		"imagine" => En.widgets_screen_imagine(),
		"fines" => En.notices_title(),
		"payees" => En.payees_title(),
		"rules" => En.rules_title(),
		"taxes" => En.widgets_screen_taxes(),
		"import" => En.data_import_title(),
		"settings" => En.widgets_screen_settings(),
		_ => return None,
	})
}

/// Screens the Money guide offers under a reply.
pub(crate) struct Offer {
	names: Vec<&'static str>,
}

impl Offer {
	/// Reads the offer out of a reply's view. One with a screen this app does
	/// not have is left out whole, and the reply's words stand on their own.
	pub(crate) fn read(view: &Value) -> Option<Self> {
		let names = view
			.get("screens")?
			.as_array()?
			.iter()
			.map(|name| Some(screen_named(name.as_str()?)?.name))
			.collect::<Option<Vec<_>>>()?;
		((1..=MOST).contains(&names.len())).then_some(Self { names })
	}
}

/// A row for each screen, as the app's own menu has them.
pub(crate) fn offer(desk: &Desk, offer: &Offer) -> Element {
	View()
		.test_id("guide-screens")
		.role(Role::Navigation)
		.aria_label(En.widgets_screens())
		.class("w-full max-w-md rounded-2xl border-2 px-4 py-1")
		.class(BORDER_RULE)
		.class(BG_PAPER)
		.children(offer.names.iter().enumerate().filter_map(|(at, name)| {
			let (label, route) = (label(name)?, route(name, &desk.entity_id)?);
			Some(if at + 1 == offer.names.len() {
				last_navigation_row(&desk.navigation, label, route)
			} else {
				navigation_row(&desk.navigation, label, route)
			})
		}))
}

#[cfg(test)]
mod tests {
	use openbudget_widgets::SCREENS;
	use serde_json::json;

	use super::*;

	/// The grammar and the app name the same screens.
	#[test]
	fn every_screen_opens_and_has_a_name() {
		for screen in SCREENS {
			assert!(route(screen.name, "home").is_some(), "{}", screen.name);
			assert!(label(screen.name).is_some(), "{}", screen.name);
		}
		assert!(route("https://example.com", "home").is_none());
	}

	#[test]
	fn an_offer_holds_screens_this_app_has() {
		let read =
			|screens: Value| Offer::read(&json!({ "screens": screens })).map(|offer| offer.names);
		assert_eq!(read(json!(["goals", "plan"])), Some(vec!["goals", "plan"]));
		assert_eq!(read(json!(["goals", "moon"])), None);
		assert_eq!(read(json!([])), None);
		assert_eq!(
			read(json!(["plan", "goals", "fines", "rules", "taxes"])),
			None
		);
	}
}
