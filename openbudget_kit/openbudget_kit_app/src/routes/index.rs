//! Entity list and sign-in entry point.
use std::sync::LazyLock;

use leptoskit::native::vector::Drawing;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_serverpod_client::Entity;

use crate::routes::Books;
use crate::routes::Create;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::routes::Register;
use crate::services::session;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Home;

static MARK: LazyLock<Drawing> = LazyLock::new(|| {
	Drawing::parse_svg(include_str!("../../../../brand/mark.svg"))
		.expect("the OpenBudget mark is a supported SVG")
});

fn load(
	session: session::Session,
	items: RwSignal<Vec<Entity>>,
	status: RwSignal<String>,
	busy: RwSignal<bool>,
) {
	// The first load starts during rendering. Tracking this guard would make
	// setting busy ask the guest's eager task runner to re-enter that render.
	if busy.get_untracked() {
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
		return Text(session::unavailable_message());
	};
	if !session.is_signed_in() {
		let login = navigation.clone();
		let register = navigation.clone();
		return View()
			.class("flex-1 justify-center gap-6 bg-[#FFF4DE] p-6")
			.child(
				Vector(MARK.view_box())
					.drawing(MARK.clone())
					.class("size-16")
					.aria_hidden(true)
					.test_id("brand-mark"),
			)
			.child(Text("OPENBUDGET").class("text-sm font-semibold text-[#B8005A]"))
			.child(Heading(1, "Give your money a job.").class("text-4xl font-bold text-[#1A1233]"))
			.child(
				Text("A calmer way to plan, spend, and see where your money goes.")
					.class("text-base text-[#5B4F7A]"),
			)
			.child(Button(En.login_button()).on_press(move || login.navigate(Login)))
			.child(
				Button(En.login_create_account()).on_press(move || register.navigate(Register)),
			);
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
			let books_navigation = navigation.clone();
			let books_id = id.clone();
			list = list
				.child(Button(entity.name).on_press(move || {
					navigation.navigate(Plan {
						entity_id: id.clone(),
					})
				}))
				.child(Button("Books").on_press(move || {
					books_navigation.navigate(Books {
						entity_id: books_id.clone(),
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
