//! Entity list and sign-in entry point.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_serverpod_client::Entity;

use crate::routes::Create;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::routes::Register;
use crate::services::session;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Home;

fn load(
	session: session::Session,
	items: RwSignal<Vec<Entity>>,
	status: RwSignal<String>,
	busy: RwSignal<bool>,
) {
	if busy.get() {
		return;
	}
	busy.set(true);
	status.set("Loading entities…".into());
	tasks::spawn(async move {
		let result = session
			.request(|client, token| async move { client.list_entities(&token, None).await })
			.await;
		busy.set(false);
		match result {
			Ok(entities) => {
				status.set(if entities.is_empty() {
					"No entities yet.".into()
				} else {
					String::new()
				});
				items.set(entities);
			}
			Err(_) => status.set("Could not load entities. Try again.".into()),
		}
	});
}

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text("The server URL is invalid.");
	};
	if !session.is_signed_in() {
		let login = navigation.clone();
		let register = navigation.clone();
		return View()
			.class("gap-4 p-6")
			.child(Heading(1, "Give your money a job.").class("text-3xl font-bold"))
			.child(Button("Sign in").on_press(move || login.navigate(Login)))
			.child(Button("Create an account").on_press(move || register.navigate(Register)));
	}
	let items = remember(Vec::<Entity>::new);
	let status = remember(String::new);
	let busy = remember(|| false);
	let init_session = session.clone();
	let _started = remember(move || {
		load(init_session, items, status, busy);
		true
	});
	let mut list = View().class("gap-3");
	for entity in items.get() {
		if let Some(id) = entity.id {
			let navigation = navigation.clone();
			list = list.child(Button(entity.name).on_press(move || {
				navigation.navigate(Plan {
					entity_id: id.clone(),
				})
			}));
		}
	}
	let retry_session = session.clone();
	let logout_session = session;
	let create = navigation.clone();
	let logout = navigation.clone();
	View()
		.class("gap-4 p-6")
		.child(Heading(1, "Your entities"))
		.child(Text(status.get()))
		.child(list)
		.child(Button("Retry").on_press(move || load(retry_session.clone(), items, status, busy)))
		.child(Button("Create entity").on_press(move || create.navigate(Create)))
		.child(Button("Sign out").on_press(move || {
			let session = logout_session.clone();
			let navigation = logout.clone();
			tasks::spawn(async move {
				let _ = session.logout().await;
				navigation.replace(Login);
			});
		}))
}
