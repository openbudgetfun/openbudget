//! Moving money using the server's monthly snapshot.
use leptoskit::prelude::*;
use leptoskit_l10n::Translations;
use openbudget_serverpod_client::BudgetMonth;

use crate::routes::Navigation;
use crate::routes::Plan;
use crate::routes::Route;
use crate::services::session;
use crate::services::tasks;

pub fn panel(
	session: session::Session,
	navigation: Navigation,
	entity: String,
	month: RwSignal<String>,
	busy: RwSignal<bool>,
	snapshot: RwSignal<Option<BudgetMonth>>,
	output: RwSignal<String>,
) -> Element {
	let Some(plan) = snapshot.get() else {
		return View();
	};
	if month.get().parse::<i32>() != Ok(plan.month) || plan.entity_id != entity {
		return View();
	}
	let key = format!("{}:{}", entity, plan.month);
	let source = remember_keyed(&key, || None::<String>);
	let destination = remember_keyed(&key, || None::<String>);
	let amount = remember_keyed(&key, String::new);
	let message = remember_keyed(&key, String::new);
	let messages =
		openbudget_messages::AppTranslations::messages(&leptoskit_l10n::__private::locale("en"));
	let mut choices = vec![(None, messages.budget_ready_to_assign().to_string())];
	choices.extend(plan.envelopes.iter().filter_map(|e| {
		e.envelope
			.id
			.as_ref()
			.map(|id| (Some(id.clone()), e.envelope.name.clone()))
	}));
	let source_buttons: Vec<_> = choices
		.iter()
		.map(|(id, name)| {
			let id = id.clone();
			let label = format!("{}{}", if source.get() == id { "✓ " } else { "" }, name);
			Button(label)
				.test_id(format!("source-{}", id.as_deref().unwrap_or("ready")))
				.on_press(move || source.set(id.clone()))
		})
		.collect();
	let destination_buttons: Vec<_> = choices
		.iter()
		.map(|(id, name)| {
			let id = id.clone();
			let label = format!(
				"{}{}",
				if destination.get() == id { "✓ " } else { "" },
				name
			);
			Button(label)
				.test_id(format!("destination-{}", id.as_deref().unwrap_or("ready")))
				.on_press(move || destination.set(id.clone()))
		})
		.collect();
	let currency = plan.currency_code.clone();
	let key_month = plan.month;
	View()
		.class("gap-4")
		.child(Heading(2, messages.move_money_title()))
		.child(Text(messages.move_money_from()))
		.children(source_buttons)
		.child(Text(messages.move_money_to()))
		.children(destination_buttons)
		.child(Text(format!("Amount ({currency})")))
		.child(
			TextInput()
				.aria_label("Move amount")
				.value(amount.get())
				.on_change(move |v| amount.set(v.to_owned())),
		)
		.child(Text(message.get()))
		.child(
			Button(if busy.get() {
				"Working…"
			} else {
				messages.move_money_button()
			})
			.test_id("submit-move")
			.on_press(move || {
				if busy.get() {
					return;
				}
				let from = source.get();
				let to = destination.get();
				if from == to {
					message.set(messages.move_money_same_error().to_string());
					return;
				}
				let decimals = openbudget_money::currency_decimals_for_code(&currency);
				let Some(value) = openbudget_money::parse_minor_units(&amount.get(), decimals)
					.filter(|n| *n > 0 && *n <= 9_007_199_254_740_991)
				else {
					message.set("Enter a positive amount with valid currency precision.".into());
					return;
				};
				if month.get().parse::<i32>() != Ok(key_month) {
					message.set("Load this month before moving money.".into());
					return;
				}
				busy.set(true);
				message.set(String::new());
				let session = session.clone();
				let navigation = navigation.clone();
				let entity = entity.clone();
				tasks::spawn(async move {
					let request_entity = entity.clone();
					let result = session
						.request(move |client, token| {
							let entity = request_entity.clone();
							let from = from.clone();
							let to = to.clone();
							async move {
								client
									.move_money(
										&token,
										&entity,
										key_month,
										from.as_deref(),
										to.as_deref(),
										value,
									)
									.await
							}
						})
						.await;
					busy.set(false);
					if navigation.current()
						!= Route::Plan(Plan {
							entity_id: entity.clone(),
						})
						|| month.get().parse::<i32>() != Ok(key_month)
					{
						return;
					}
					match result {
						Ok(plan) if plan.entity_id == entity && plan.month == key_month => {
							output.set(crate::routes::budgets::entity_id::plan::format_plan(&plan));
							snapshot.set(Some(plan));
							amount.set(String::new());
							message.set(messages.move_money_success().to_string());
						}
						_ => message.set(messages.move_money_error().to_string()),
					}
				});
			}),
		)
}
