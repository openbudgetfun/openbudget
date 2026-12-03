//! Create a budgeting entity.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_serverpod_client::CreateEntity;
use openbudget_serverpod_client::EntityKind;

use crate::routes::Home;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Create;

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if !session.is_signed_in() {
		let navigation = navigation.clone();
		return View()
			.child(Text("Sign in to create an entity."))
			.child(Button("Sign in").on_press(move || navigation.replace(Login)));
	}
	let name = remember(String::new);
	let country = remember(|| "GB".to_owned());
	let currency = remember(|| "GBP".to_owned());
	let zone = remember(|| "Europe/London".to_owned());
	let busy = remember(|| false);
	let error = remember(String::new);
	let navigation = navigation.clone();
	View()
		.class("gap-4 p-6")
		.child(Heading(1, "Create entity"))
		.child(
			TextInput()
				.placeholder("Name")
				.aria_label("Name")
				.value(name.get())
				.on_change(move |v| name.set(v.to_owned())),
		)
		.child(
			TextInput()
				.placeholder("Country code")
				.aria_label("Country code")
				.value(country.get())
				.on_change(move |v| country.set(v.to_owned())),
		)
		.child(
			TextInput()
				.placeholder("Currency code")
				.aria_label("Currency code")
				.value(currency.get())
				.on_change(move |v| currency.set(v.to_owned())),
		)
		.child(
			TextInput()
				.placeholder("Time zone")
				.aria_label("Time zone")
				.value(zone.get())
				.on_change(move |v| zone.set(v.to_owned())),
		)
		.child(Text(error.get()))
		.child(
			Button(if busy.get() { "Creating…" } else { "Create" }).on_press(move || {
				if busy.get() {
					return;
				}
				let (name, country, currency, zone) =
					(name.get(), country.get(), currency.get(), zone.get());
				if name.trim().is_empty() {
					error.set("Enter a name.".into());
					return;
				}
				let session = session.clone();
				let navigation = navigation.clone();
				busy.set(true);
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
					busy.set(false);
					match result {
						Ok(_) => navigation.replace(Home),
						Err(_) => error.set("Could not create the entity. Try again.".into()),
					}
				});
			}),
		)
}
