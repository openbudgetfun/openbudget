//! Moving money using the server's monthly snapshot.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_l10n::Translations;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::WiredButton;
use leptoskit_skribble::WiredRadio;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::components;
use openbudget_serverpod_client::BudgetMonth;

use crate::routes::Navigation;
use crate::routes::Plan;
use crate::routes::Route;
use crate::services::session;
use crate::services::tasks;
use crate::theme::DISPLAY;
use crate::theme::FIGURES;
use crate::theme::HAND;
use crate::theme::OPENBUDGET;

pub fn panel(
	session: session::Session,
	navigation: Navigation,
	entity: String,
	month: RwSignal<String>,
	busy: RwSignal<bool>,
	snapshot: RwSignal<Option<BudgetMonth>>,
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
			let selected = source.get() == id;
			let test_id = format!("source-{}", id.as_deref().unwrap_or("ready"));
			WiredRadio(
				name.clone(),
				selected,
				move || source.set(id.clone()),
				false,
				1,
				OPENBUDGET,
				Some("w-full".into()),
			)
			.test_id(test_id)
		})
		.collect();
	let destination_buttons: Vec<_> = choices
		.iter()
		.map(|(id, name)| {
			let id = id.clone();
			let selected = destination.get() == id;
			let test_id = format!("destination-{}", id.as_deref().unwrap_or("ready"));
			WiredRadio(
				name.clone(),
				selected,
				move || destination.set(id.clone()),
				false,
				2,
				OPENBUDGET,
				Some("w-full".into()),
			)
			.test_id(test_id)
		})
		.collect();
	let currency = plan.currency_code.clone();
	let key_month = plan.month;
	let feedback = message.get();
	let amount_ink = components::input(3, OPENBUDGET);

	View()
		.class("gap-4")
		.class(HAND)
		.child(Heading(2, messages.move_money_title()).class(DISPLAY))
		.child(Text(messages.move_money_from()))
		.child(
			View()
				.class("gap-2")
				.role(Role::RadioGroup)
				.aria_label(messages.move_money_from())
				.children(source_buttons),
		)
		.child(Text(messages.move_money_to()))
		.child(
			View()
				.class("gap-2")
				.role(Role::RadioGroup)
				.aria_label(messages.move_money_to())
				.children(destination_buttons),
		)
		.child(Text(format!("Amount ({currency})")))
		.child(
			View()
				.class("w-full px-4")
				.child(layer(&amount_ink.drawing()))
				.child(
					// Android's EditText retains its insets after the background is removed.
					TextInput()
						.class("min-h-11 w-full border-0 bg-[#00000000] py-3 text-base")
						.class(FIGURES)
						.class(tone_class("text", OPENBUDGET.ink()))
						.aria_label("Move amount")
						.value(amount.get())
						.on_change(move |value| amount.set(value.to_owned())),
				),
		)
		.children((!feedback.is_empty()).then(|| Text(feedback).role(Role::Status)))
		.child(
			WiredButton(
				if busy.get() {
					"Working…"
				} else {
					messages.move_money_button()
				}
				.into(),
				move || {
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
						message
							.set("Enter a positive amount with valid currency precision.".into());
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
								snapshot.set(Some(plan));
								amount.set(String::new());
								message.set(messages.move_money_success().to_string());
							}
							_ => message.set(messages.move_money_error().to_string()),
						}
					});
				},
				ButtonVariant::Primary,
				busy.get(),
				4,
				OPENBUDGET,
				Some("w-full".into()),
			)
			.test_id("submit-move"),
		)
}
