//! Personal budget selection and access to business budgets.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::WiredButton;
use openbudget_serverpod_client::Entity;
use openbudget_serverpod_client::EntityKind;

use crate::components::budget_navigation::destination;
use crate::components::budget_navigation::navigation_row;
use crate::components::budget_navigation::sign_out;
use crate::components::calm;
use crate::routes::Create;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::services::session;
use crate::services::tasks;
use crate::theme::DISPLAY;
use crate::theme::OPENBUDGET;

#[derive(Clone)]
enum BudgetsState {
	Loading,
	Failed,
	Ready(Vec<Entity>),
}

fn load(
	session: session::Session,
	navigation: Navigation,
	state: RwSignal<BudgetsState>,
	open_single: bool,
) {
	let expected = navigation.current();
	let generation = session.generation();
	state.set(BudgetsState::Loading);

	tasks::spawn(async move {
		let result = session
			.request(|client, token| async move { client.list_entities(&token, None).await })
			.await;

		if navigation.current() != expected || state.try_get_untracked().is_none() {
			return;
		}

		if !session.is_signed_in() {
			navigation.replace(Login);
			return;
		}

		if session.generation() != generation {
			return;
		}

		let Ok(mut budgets) = result else {
			state.set(BudgetsState::Failed);
			return;
		};

		budgets.retain(|budget| budget.archived_at.is_none() && budget.id.is_some());

		if open_single {
			let mut personal = budgets
				.iter()
				.filter(|budget| budget.kind == EntityKind::Individual);

			if let (Some(budget), None) = (personal.next(), personal.next()) {
				navigation.replace(Plan {
					entity_id: budget.id.clone().expect("listed budgets have IDs"),
				});
				return;
			}
		}

		state.set(BudgetsState::Ready(budgets));
	});
}

pub(crate) fn page(
	session: session::Session,
	navigation: &Navigation,
	open_single: bool,
) -> Element {
	let generation = session.generation();
	let state = remember_keyed(&generation, || BudgetsState::Loading);
	let work = remember_keyed(&generation, || false);
	let initial = session.clone();
	let nav = navigation.clone();
	let _started = remember_keyed(&generation, move || {
		load(initial, nav, state, open_single);
		true
	});

	let showing_work = work.get();
	let mut content = View()
		.class("w-full max-w-md self-center gap-4 px-6 py-8")
		.child(
			Heading(
				1,
				if showing_work {
					"Business budgets"
				} else {
					"Your budgets"
				},
			)
			.class(DISPLAY)
			.class("text-4xl"),
		);

	match state.get() {
		BudgetsState::Loading => content = content.child(Status("Loading budgets…")),
		BudgetsState::Failed => {
			let retry = session.clone();
			let nav = navigation.clone();
			content = content.child(Alert("Could not load your budgets.")).child(
				WiredButton::builder()
					.label("Retry")
					.theme(OPENBUDGET)
					.on_press(move || load(retry.clone(), nav.clone(), state, open_single))
					.build(),
			);
		}
		BudgetsState::Ready(budgets) => {
			let has_business = budgets
				.iter()
				.any(|budget| budget.kind != EntityKind::Individual);
			let mut count = 0;
			let mut list = View().role(Role::Navigation).aria_label("Budgets");

			for budget in budgets
				.into_iter()
				.filter(|budget| (budget.kind != EntityKind::Individual) == showing_work)
			{
				let Some(entity_id) = budget.id else { continue };
				count += 1;
				list = list.child(navigation_row(navigation, budget.name, Plan { entity_id }));
			}
			content = content.child(list);

			if !showing_work {
				if count == 0 {
					content = content.child(Text("You don’t have a personal budget yet."));
				}

				content = content.child(destination(
					navigation,
					"Create a personal budget",
					Create,
					false,
				));
			}

			if has_business {
				content = content.child(
					calm::action(if showing_work {
						"Personal budgets"
					} else {
						"Business budgets"
					})
					.on_press(move || work.set(!showing_work)),
				);
			}
		}
	}

	ScrollView()
		.class("h-screen w-full shrink-0")
		.child(content.child(sign_out(navigation, session)))
}
