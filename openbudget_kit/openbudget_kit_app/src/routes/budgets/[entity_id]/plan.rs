//! Monthly plan for one entity.
use leptoskit::prelude::*;
use leptoskit_router::Route;

use crate::routes::Home;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Plan {
	pub entity_id: String,
}

fn load(
	session: session::Session,
	navigation: Navigation,
	entity_id: String,
	key: i32,
	month: RwSignal<String>,
	output: RwSignal<String>,
	busy: RwSignal<bool>,
) {
	if busy.get() {
		return;
	}
	if !(1..=12).contains(&(key % 100)) || !(1000..=9999).contains(&(key / 100)) {
		output.set("Enter a valid month as YYYYMM.".into());
		return;
	}
	month.set(key.to_string());
	busy.set(true);
	output.set(String::new());
	tasks::spawn(async move {
		let expected_entity = entity_id.clone();
		let result = session
			.request(move |client, token| {
				let entity_id = entity_id.clone();
				async move { client.budget_month(&token, &entity_id, key).await }
			})
			.await;
		if navigation.current()
			!= crate::routes::Route::Plan(Plan {
				entity_id: expected_entity,
			}) {
			return;
		}
		busy.set(false);
		if month.get().parse::<i32>() != Ok(key) {
			return;
		}
		match result {
			Ok(plan) => {
				let mut lines = Vec::new();
				for category in &plan.categories {
					lines.push(category.name.clone());
					for item in plan
						.envelopes
						.iter()
						.filter(|item| Some(&item.envelope.category_id) == category.id.as_ref())
					{
						lines.push(format!(
							"{} — Assigned {} · Activity {} · Available {}",
							item.envelope.name,
							openbudget_money::format_minor_for_code(
								item.allocated_minor,
								&plan.currency_code
							),
							openbudget_money::format_minor_for_code(
								item.activity_minor,
								&plan.currency_code
							),
							openbudget_money::format_minor_for_code(
								item.available_minor,
								&plan.currency_code
							)
						));
					}
				}
				if lines.is_empty() {
					lines.push("No categories yet.".into());
				}
				output.set(lines.join("\n"));
			}
			Err(_) => output.set("Could not load this month. Try again.".into()),
		}
	});
}

fn adjacent(key: i32, direction: i32) -> Option<i32> {
	let year = key / 100;
	let month = key % 100;
	if !(1000..=9999).contains(&year) || !(1..=12).contains(&month) {
		return None;
	}
	let index = year * 12 + month - 1 + direction;
	let next = (index / 12) * 100 + (index % 12) + 1;
	(100001..=999912).contains(&next).then_some(next)
}

#[component]
pub fn Page(route: &Plan, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if !session.is_signed_in() {
		let navigation = navigation.clone();
		return View()
			.class("gap-4 p-6")
			.child(Text("Sign in to see your plan."))
			.child(Button("Sign in").on_press(move || navigation.replace(Login)));
	}
	let month = remember_keyed(&route.entity_id, String::new);
	let output = remember_keyed(&route.entity_id, String::new);
	let busy = remember_keyed(&route.entity_id, || false);
	let entity_id = route.entity_id.clone();
	let initial_session = session.clone();
	let initial_navigation = navigation.clone();
	let initial_entity = entity_id.clone();
	let _started = remember_keyed(&route.entity_id, move || {
		busy.set(true);
		output.set("Loading month…".into());
		tasks::spawn(async move {
			let result = initial_session
				.request(|client, token| async move { client.list_entity_summaries(&token).await })
				.await;
			if initial_navigation.current()
				!= crate::routes::Route::Plan(Plan {
					entity_id: initial_entity.clone(),
				}) {
				return;
			}
			busy.set(false);
			match result {
				Ok(summaries) => {
					match summaries.into_iter().find(|summary| {
						summary.entity.id.as_deref() == Some(initial_entity.as_str())
					}) {
						Some(summary) => {
							load(
								initial_session,
								initial_navigation,
								initial_entity,
								summary.month,
								month,
								output,
								busy,
							)
						}
						None => output.set("This entity is unavailable.".into()),
					}
				}
				Err(_) => {
					output.set("Could not load the current month. Enter a month to retry.".into())
				}
			}
		});
		true
	});
	let home = navigation.clone();
	let load_nav = navigation.clone();
	let load_session = session.clone();
	let load_entity = entity_id.clone();
	let previous_nav = navigation.clone();
	let previous_session = session.clone();
	let previous_entity = entity_id.clone();
	let next_nav = navigation.clone();
	View()
		.class("gap-4 p-6")
		.child(Heading(1, "Monthly plan"))
		.child(Text("Enter a month as YYYYMM."))
		.child(
			TextInput()
				.placeholder("YYYYMM")
				.aria_label("Month")
				.value(month.get())
				.on_change(move |value| month.set(value.to_owned())),
		)
		.child(
			Button(if busy.get() {
				"Loading…"
			} else {
				"Load month"
			})
			.on_press(move || {
				let Ok(key) = month.get().parse::<i32>() else {
					output.set("Enter a month as YYYYMM.".into());
					return;
				};
				load(
					load_session.clone(),
					load_nav.clone(),
					load_entity.clone(),
					key,
					month,
					output,
					busy,
				);
			}),
		)
		.child(Button("Previous month").on_press(move || {
			if let Some(key) = month
				.get()
				.parse::<i32>()
				.ok()
				.and_then(|key| adjacent(key, -1))
			{
				load(
					previous_session.clone(),
					previous_nav.clone(),
					previous_entity.clone(),
					key,
					month,
					output,
					busy,
				);
			}
		}))
		.child(Button("Next month").on_press(move || {
			if let Some(key) = month
				.get()
				.parse::<i32>()
				.ok()
				.and_then(|key| adjacent(key, 1))
			{
				load(
					session.clone(),
					next_nav.clone(),
					entity_id.clone(),
					key,
					month,
					output,
					busy,
				);
			}
		}))
		.child(Text(output.get()))
		.child(Button("Entities").on_press(move || home.navigate(Home)))
}
