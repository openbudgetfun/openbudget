//! Create a personal budget with the existing entity service.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ButtonVariant;
use openbudget_serverpod_client::CreateEntity;
use openbudget_serverpod_client::EntityKind;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::HandButton;
use crate::components::sketch::labeled_editor;
use crate::routes::Budgets;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::services::session;
use crate::services::tasks;
use crate::theme::OPENBUDGET;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Create;

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};

	if !session.is_signed_in() {
		let navigation = navigation.clone();
		return View()
			.class("w-full max-w-md self-center gap-5 py-8")
			.class(crate::theme::GUTTER)
			.child(Text("Sign in to create a budget."))
			.child(
				HandButton::builder()
					.label("Sign in")
					.theme(OPENBUDGET)
					.class(crate::theme::HAND)
					.on_press(move || navigation.replace(Login))
					.build(),
			);
	}

	let name = remember(String::new);
	let regional = remember(|| false);
	let country = remember(|| "GB".to_owned());
	let currency = remember(|| "GBP".to_owned());
	let zone = remember(|| "Europe/London".to_owned());
	let busy = remember(|| false);
	let error = remember(String::new);
	let nav = navigation.clone();
	let pending = busy.get();
	let message = error.get();
	let regional_open = regional.get();
	let create_now = std::sync::Arc::new(move || {
		if busy.get() {
			return;
		}
		let (name, country, currency, zone) =
			(name.get(), country.get(), currency.get(), zone.get());
		if name.trim().is_empty() {
			error.set("Enter a name for your budget.".into());
			return;
		}
		let Some(currency) = openbudget_money::currency_for_code(&currency) else {
			error.set("Enter a supported currency code, such as GBP, USD or JPY.".into());
			return;
		};
		let currency = currency.code.to_owned();
		let name = name.trim().to_owned();
		let session = session.clone();
		let navigation = nav.clone();
		let generation = session.generation();
		let expected = navigation.current();
		busy.set(true);
		error.set(String::new());
		tasks::spawn(async move {
			let result = session
				.request(move |client, token| {
					let (name, country, currency, zone) = (
						name.clone(),
						country.clone(),
						currency.clone(),
						zone.clone(),
					);
					async move {
						client
							.create_entity(
								&token,
								&CreateEntity {
									name: &name,
									kind: EntityKind::Individual,
									country_code: &country,
									base_currency_code: &currency,
									time_zone: &zone,
									fiscal_year_end_month: None,
									fiscal_year_end_day: None,
									linked_personal_entity_id: None,
								},
							)
							.await
					}
				})
				.await;
			if navigation.current() != expected || busy.try_get_untracked().is_none() {
				return;
			}
			if !session.is_signed_in() {
				navigation.replace(Login);
				return;
			}
			if session.generation() != generation {
				return;
			}

			busy.set(false);
			match result.ok().and_then(|budget| budget.id) {
				Some(entity_id) => navigation.replace(Plan::new(entity_id)),
				None => error.set("Could not create your budget. Try again.".into()),
			}
		});
	});
	let fields = [("Country code", country, 3), ("Time zone", zone, 5)]
		.into_iter()
		.map(|(label, value, seed)| {
			let create_now = create_now.clone();
			labeled_editor(
				label,
				calm_forms::submits(
					TextInput()
						.value(value.get())
						.on_change(move |v| value.set(v.to_owned())),
					move || create_now(),
				),
				seed,
			)
		})
		.collect::<Vec<_>>();
	let submit = HandButton::builder()
		.label(if pending {
			"Creating…"
		} else {
			"Create budget"
		})
		.theme(OPENBUDGET)
		.disabled(pending)
		.class("w-full")
		.on_press({
			let create_now = create_now.clone();
			move || create_now()
		})
		.build();

	ScrollView().class("h-screen w-full shrink-0").child(
		View()
			.class("w-full max-w-md self-center gap-4 py-8")
			.class(crate::theme::GUTTER)
			.children((!pending).then(|| calm::back(navigation, "Budgets", Budgets)))
			.child(calm::title("Create a personal budget"))
			.child(labeled_editor(
				"Budget name",
				calm_forms::submits(
					TextInput()
						.value(name.get())
						.on_change(move |v| name.set(v.to_owned())),
					{
						let create_now = create_now.clone();
						move || create_now()
					},
				),
				2,
			))
			.child(labeled_editor(
				"Budget currency",
				calm_forms::submits(
					TextInput()
						.value(currency.get())
						.on_change(move |v| currency.set(v.to_owned())),
					{
						let create_now = create_now.clone();
						move || create_now()
					},
				),
				4,
			))
			.child(
				HandButton::builder()
					.label("Country and time zone")
					.theme(OPENBUDGET)
					.variant(ButtonVariant::Secondary)
					.class(crate::theme::HAND)
					.on_press(move || regional.set(!regional_open))
					.build()
					.aria_expanded(regional_open),
			)
			.children(regional_open.then(|| View().class("gap-3").children(fields)))
			.children((!message.is_empty()).then(|| Alert(message)))
			.child(submit),
	)
}
