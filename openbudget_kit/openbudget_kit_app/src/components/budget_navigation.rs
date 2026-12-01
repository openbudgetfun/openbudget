//! Shared navigation for budget screens.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::WiredButton;

use crate::routes::Accounts;
use crate::routes::Assistant;
use crate::routes::Books;
use crate::routes::Home;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::routes::Recurring;
use crate::routes::Reflect;
use crate::routes::Route;
use crate::routes::Tax;
use crate::theme::OPENBUDGET;

pub(crate) fn budget_navigation(navigation: &Navigation, entity_id: &str) -> Element {
	let entity_id = entity_id.to_owned();
	let links: [(&str, Route); 8] = [
		("Entities", Home.into()),
		(
			"Plan",
			Plan {
				entity_id: entity_id.clone(),
			}
			.into(),
		),
		(
			"Reflect",
			Reflect {
				entity_id: entity_id.clone(),
			}
			.into(),
		),
		(
			"Accounts",
			Accounts {
				entity_id: entity_id.clone(),
				initial_account_id: None,
			}
			.into(),
		),
		(
			"Recurring",
			Recurring {
				entity_id: entity_id.clone(),
			}
			.into(),
		),
		(
			"Books",
			Books {
				entity_id: entity_id.clone(),
			}
			.into(),
		),
		(
			"Taxes",
			Tax {
				entity_id: entity_id.clone(),
			}
			.into(),
		),
		("Money Guide", Assistant { entity_id }.into()),
	];
	let current = navigation.current();

	View()
		.role(Role::Navigation)
		.aria_label("Budget navigation")
		.class("flex-row flex-wrap gap-2")
		.children(
			links
				.into_iter()
				.enumerate()
				.filter_map(|(index, (label, route))| {
					if route == current {
						return None;
					}

					let navigation = navigation.clone();
					Some(
						WiredButton::builder()
							.theme(OPENBUDGET)
							.label(label)
							.seed(31 + index as i64)
							.variant(ButtonVariant::Secondary)
							.class("min-h-11 px-3 py-2")
							.on_press(move || navigation.navigate(route.clone()))
							.build(),
					)
				}),
		)
}
