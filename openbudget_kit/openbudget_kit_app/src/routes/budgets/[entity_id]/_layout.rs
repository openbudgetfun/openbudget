//! The navigation and viewport shared by signed-in budget routes.

use leptoskit::prelude::*;

use crate::components::budget_shell::Shell;
use crate::navigation::entity_id;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::session;

#[component]
pub fn Layout(route: &Route, navigation: &Navigation, children: Children) -> Element {
	let Some(session) = session::current().filter(session::Session::is_signed_in) else {
		return View().children(children);
	};
	let entity_id = entity_id(route).expect("a budget layout has an entity parameter");
	let entity = session.budget_entity(&entity_id);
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
