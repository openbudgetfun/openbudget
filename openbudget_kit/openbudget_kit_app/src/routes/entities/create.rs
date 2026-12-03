//! Create a budgeting entity.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::WiredButton;
use openbudget_serverpod_client::CreateEntity;
use openbudget_serverpod_client::EntityKind;

use crate::components::sketch::labeled_editor;
use crate::routes::Home;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::tasks;
use crate::theme::DISPLAY;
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
			.class("w-full max-w-md self-center gap-5 px-6 py-8")
			.child(Text("Sign in to create an entity."))
			.child(
				WiredButton::builder()
					.label("Sign in")
					.theme(OPENBUDGET)
					.on_press(move || navigation.replace(Login))
					.build(),
			);
	}

	let name = remember(String::new);
	let country = remember(|| "GB".to_owned());
	let currency = remember(|| "GBP".to_owned());
	let zone = remember(|| "Europe/London".to_owned());
	let busy = remember(|| false);
	let error = remember(String::new);
	let navigation = navigation.clone();
	let pending = busy.get();
	let message = error.get();
	let fields = [
		("Name", name, 2),
		("Country code", country, 3),
		("Currency code", currency, 4),
		("Time zone", zone, 5),
	]
	.into_iter()
	.map(|(label, value, seed)| {
		labeled_editor(
			label,
			TextInput()
				.value(value.get())
				.on_change(move |v| value.set(v.to_owned())),
			seed,
		)
	});
	let submit = WiredButton::builder()
		.label(if pending { "Creating…" } else { "Create" })
		.theme(OPENBUDGET)
		.disabled(pending)
		.class("w-full")
		.on_press(move || {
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
				busy.set(false);
				match result {
					Ok(_) => navigation.replace(Home),
					Err(_) => error.set("Could not create the entity. Try again.".into()),
				}
			});
		})
		.build();

	ScrollView().class("h-screen w-full shrink-0").child(
		View()
			.class("w-full max-w-md self-center gap-5 px-6 py-8")
			.child(Heading(1, "Create entity").class(format!("text-4xl {DISPLAY}")))
			.children(fields.collect::<Fragment>())
			.children((!message.is_empty()).then(|| Alert(message)))
			.child(submit),
	)
}
