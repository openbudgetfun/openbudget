//! Entity list and sign-in entry point.
use std::sync::LazyLock;

use leptoskit::native::vector::Drawing;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::WiredButton;
use leptoskit_skribble::WiredCard;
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
use crate::theme::DISPLAY;
use crate::theme::OPENBUDGET;

#[cfg(test)]
#[path = "../../tests/entry/flows.rs"]
mod tests;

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

/// Keeps both destinations beside the entity they belong to.
fn entity_card(navigation: &Navigation, name: String, id: String) -> Element {
	let plan = navigation.clone();
	let books = navigation.clone();
	let books_id = id.clone();
	let plan_label = format!("Plan for {name}");
	let books_label = format!("Books for {name}");

	WiredCard::builder()
		.theme(OPENBUDGET)
		.children(
			Fragment::new()
				.with(Heading(2, name).class(format!("text-2xl {DISPLAY}")))
				.with(
					View()
						.class("flex-row flex-wrap gap-3")
						.child(
							WiredButton::builder()
								.label("Plan")
								.theme(OPENBUDGET)
								.variant(ButtonVariant::Secondary)
								.seed(2)
								.on_press(move || {
									plan.navigate(Plan {
										entity_id: id.clone(),
									})
								})
								.build()
								.aria_label(plan_label),
						)
						.child(
							WiredButton::builder()
								.label("Books")
								.theme(OPENBUDGET)
								.variant(ButtonVariant::Secondary)
								.seed(3)
								.on_press(move || {
									books.navigate(Books {
										entity_id: books_id.clone(),
									})
								})
								.build()
								.aria_label(books_label),
						),
				),
		)
		.build()
}

#[component]
pub fn Page(navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};

	if !session.is_signed_in() {
		let login = navigation.clone();
		let register = navigation.clone();

		return ScrollView().class("h-screen w-full shrink-0").child(
			View()
				.class("w-full max-w-md self-center gap-8 px-6 py-12")
				.child(
					View()
						.class("flex-row items-center gap-3")
						.child(
							Vector(MARK.view_box())
								.drawing(MARK.clone())
								.class("size-12")
								.aria_hidden(true)
								.test_id("brand-mark"),
						)
						.child(Text("OPENBUDGET").class("text-sm font-bold")),
				)
				.child(
					View()
						.class("gap-3")
						.child(
							Heading(1, "Give your money a job.")
								.class(format!("text-5xl {DISPLAY}")),
						)
						.child(
							Text("A calmer way to plan, spend, and see where your money goes.")
								.class("text-lg"),
						),
				)
				.child(
					View()
						.class("gap-3")
						.child(
							WiredButton::builder()
								.label(En.login_button())
								.theme(OPENBUDGET)
								.class("w-full")
								.on_press(move || login.navigate(Login))
								.build(),
						)
						.child(
							WiredButton::builder()
								.label(En.login_create_account())
								.theme(OPENBUDGET)
								.variant(ButtonVariant::Secondary)
								.seed(2)
								.class("w-full")
								.on_press(move || register.navigate(Register))
								.build(),
						),
				),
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
	let cards = items
		.get()
		.into_iter()
		.filter_map(|entity| entity.id.map(|id| entity_card(navigation, entity.name, id)));
	let retry_session = session.clone();
	let logout_session = session;
	let create = navigation.clone();
	let logout = navigation.clone();
	let message = status.get();

	ScrollView().class("h-screen w-full shrink-0").child(
		View()
			.class("w-full max-w-md self-center gap-5 px-6 py-8")
			.child(Heading(1, "Your entities").class(format!("text-4xl {DISPLAY}")))
			.child(
				WiredButton::builder()
					.label("Create entity")
					.theme(OPENBUDGET)
					.on_press(move || create.navigate(Create))
					.build(),
			)
			.children((!message.is_empty()).then(|| Status(message)))
			.children(cards.collect::<Fragment>())
			.child(
				View()
					.class("flex-row flex-wrap gap-3")
					.child(
						WiredButton::builder()
							.label("Retry")
							.theme(OPENBUDGET)
							.variant(ButtonVariant::Secondary)
							.disabled(busy.get_untracked())
							.seed(4)
							.on_press(move || load(retry_session.clone(), items, status, busy))
							.build(),
					)
					.child(
						WiredButton::builder()
							.label("Sign out")
							.theme(OPENBUDGET)
							.variant(ButtonVariant::Secondary)
							.seed(5)
							.on_press(move || {
								let session = logout_session.clone();
								let navigation = logout.clone();
								tasks::spawn(async move {
									let _ = session.logout().await;
									navigation.replace(Login);
								});
							})
							.build(),
					),
			),
	)
}
