//! The navigation and viewport shared by signed-in budget routes.

use leptoskit::prelude::*;
use crate::services::live;
use crate::services::live::Area;
use crate::services::live::Update as LiveUpdate;

use crate::components::budget_shell::Shell;
use crate::navigation::entity_id;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::session;
use crate::services::tasks;

thread_local! {
	/// The budgets whose header has asked for them, per session generation,
	/// so one that cannot be read is not asked for on every build.
	static ASKED: std::cell::RefCell<std::collections::HashSet<(u64, String)>> =
		std::cell::RefCell::new(std::collections::HashSet::new());
}

#[component]
pub fn Layout(route: &Route, navigation: &Navigation, children: Children) -> Element {
	let Some(session) = session::current().filter(session::Session::is_signed_in) else {
		return View().children(children);
	};
	let entity_id = entity_id(route).expect("a budget layout has an entity parameter");
	let nav = navigation.clone();
	live::watch(&session, navigation, &entity_id, move || {
		nav.replace(crate::routes::Budgets::new())
	});
	let entity = session.budget_entity(&entity_id);
	if live::observe(&entity_id, &session.generation(), Area::Header, false) == LiveUpdate::Refresh
	{
		ASKED.with_borrow_mut(|asked| asked.remove(&(session.generation(), entity_id.clone())));
		read_entity(&session, &entity_id);
	}
	if entity.is_none() && reads_entity_for_header() {
		// Every screen's header names its budget. Plan reads the budget with
		// its month, but a screen opened directly, or after a reload, reads
		// nothing else that names it, and the header would say "Budget".
		read_entity(&session, &entity_id);
	}
	let accounts = BudgetAccounts::for_budget(&session, &entity_id);

	let reads_accounts = matches!(
		route,
		Route::Accounts(_)
			| Route::Spending(_)
			| Route::Transfer(_)
			| Route::Import(_)
			| Route::Recurring(_)
			| Route::RecurringCalendar(_)
			| Route::JournalBank(_)
	);
	if !reads_accounts
		&& crate::navigation::full_sidebar_width()
		&& !session.sidebar_collapsed.get()
	{
		accounts.ensure(&session, navigation, &entity_id);
		if live::observe(
			&entity_id,
			&session.generation(),
			Area::Accounts,
			accounts.is_loading(),
		) == LiveUpdate::Refresh
		{
			accounts.refresh(&session, &entity_id);
		}
	}

	Shell {
		navigation,
		route,
		entity_id: &entity_id,
		entity: entity.as_ref(),
		accounts: accounts.state(),
		session: &session,
	}
	.render(children)
}

/// Whether the header reads a budget that no screen has read. Tests answer
/// each request their screen makes in turn, so only the tests of the header
/// itself ask for this read.
fn reads_entity_for_header() -> bool {
	#[cfg(test)]
	{
		READS_ENTITY.with(std::cell::Cell::get)
	}
	#[cfg(not(test))]
	{
		true
	}
}

#[cfg(test)]
thread_local! {
	pub(crate) static READS_ENTITY: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Reads the budget `entity_id` once in this session, for the header.
fn read_entity(session: &session::Session, entity_id: &str) {
	let generation = session.generation();
	let first = ASKED.with_borrow_mut(|asked| asked.insert((generation, entity_id.to_owned())));
	if !first {
		return;
	}
	let session = session.clone();
	let id = entity_id.to_owned();
	tasks::spawn(async move {
		let result = session
			.request(move |client, token| {
				let id = id.clone();
				async move { client.entity(&token, &id).await }
			})
			.await;
		if session.generation() == generation
			&& let Ok(entity) = result
		{
			session.remember_entities([entity]);
		}
	});
}
