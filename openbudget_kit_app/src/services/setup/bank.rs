//! Linking a bank on setup's money step, in place of typing an account.
//!
//! A link needs a budget to bring accounts into, so asking for one makes the
//! budget first; the rest of setup then carries on with it. The bank's page
//! is outside the app and comes back to the money step, where the link is
//! finished and the accounts it brought in are shown.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::PlaidConnection;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::SetupDraft;
use super::SetupMemory;
use super::lost;
use super::trip;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::sketch::SketchButton;
use crate::routes::Create;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::bank_link;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::tasks;

/// A bank linked during setup, and the accounts it brought in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LinkedBank {
	/// The server's id for the connection, so linking the same bank again
	/// updates it rather than listing it twice.
	pub(crate) connection: String,
	/// The bank's name, when the server knows it.
	pub(crate) name: Option<String>,
	pub(crate) accounts: Vec<LinkedAccount>,
}

/// An account a linked bank brought in, with its balance in its own
/// currency.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LinkedAccount {
	pub(crate) id: String,
	pub(crate) name: String,
	pub(crate) currency: String,
	pub(crate) balance_minor: i64,
}

/// What a link is waiting on. The step's other ways on wait with it, so one
/// budget is made and no account is typed over one being brought in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Busy {
	Opening,
	Finishing,
}

impl Busy {
	fn sentence(self) -> &'static str {
		match self {
			Self::Opening => En.setup_bank_opening(),
			Self::Finishing => En.setup_bank_finishing(),
		}
	}
}

/// Where linking stands, beside the answers. It is never written down: the
/// answers hold the banks already linked, and `bank_link` the link under way.
#[derive(Clone, Debug, Default)]
pub(crate) struct Linking {
	/// The country asked about, and whether its banks can be linked: `None`
	/// while the read is out and when it failed.
	offer: Option<(String, Option<bool>)>,
	busy: Option<Busy>,
	problem: Option<&'static str>,
	/// A bank that is connected but whose accounts did not come in. Trying
	/// again reads it, rather than connecting it twice.
	unread: Option<String>,
	/// Whether the return address is being taken off the page.
	arriving: bool,
}

impl Linking {
	pub(super) fn is_busy(&self) -> bool {
		self.busy.is_some()
	}

	/// Lets go of a request that a new sign-in left behind.
	pub(super) fn release(&mut self) {
		self.busy = None;
		self.arriving = false;
	}
}

impl SetupMemory {
	/// Why the step's other actions wait, while a link is under way.
	pub(crate) fn linking(&self) -> Option<&'static str> {
		self.link.get().busy.map(Busy::sentence)
	}

	/// Whether a link is under way, for an action about to run.
	pub(crate) fn is_linking(&self) -> bool {
		self.link.get_untracked().is_busy()
	}

	/// Starts one piece of linking, unless another or the rest of setup is
	/// already under way.
	fn claim(&self, busy: Busy) -> bool {
		if self.running.get_untracked() || self.is_linking() {
			return false;
		}
		self.link.update(|link| {
			link.busy = Some(busy);
			link.problem = None;
		});
		true
	}

	/// Runs a claimed piece of linking, then says what went wrong, if
	/// anything. Nothing is said to whoever signed in meanwhile.
	fn link(
		&self,
		session: &Session,
		work: impl Future<Output = Result<(), Option<&'static str>>> + 'static,
	) {
		let (memory, session) = (self.clone(), session.clone());
		let generation = session.generation();
		tasks::spawn(async move {
			let result = work.await;
			if session.generation() == generation {
				memory.link.update(|link| {
					link.busy = None;
					link.problem = result.err().flatten();
				});
			}
		});
	}
}

/// Asks once for each country whether its banks can be linked. A failed
/// read leaves the step as it is without linking.
fn ask(session: &Session, memory: &SetupMemory, draft: &SetupDraft) {
	let country = draft.country.trim().to_ascii_uppercase();
	let asked = memory
		.link
		.get_untracked()
		.offer
		.is_some_and(|(asked, _)| asked == country);
	if asked {
		return;
	}
	memory
		.link
		.update(|link| link.offer = Some((country.clone(), None)));
	let (session, memory) = (session.clone(), memory.clone());
	tasks::spawn(async move {
		let asked = country.clone();
		let offered = session
			.request(move |client, token| {
				let country = asked.clone();
				async move { client.plaid_configured_for_country(&token, &country).await }
			})
			.await;
		if let Ok(offered) = offered {
			memory.link.update(|link| {
				if let Some((current, answer)) = &mut link.offer
					&& *current == country
				{
					*answer = Some(offered);
				}
			});
		}
	});
}

/// A problem to show, or nothing when the session ended: the sign-in sheet
/// is then already open.
fn or_quiet(error: &SessionError, problem: &'static str) -> Option<&'static str> {
	matches!(error, SessionError::Request(_)).then_some(problem)
}

/// Makes the budget when it is not made yet, then opens the bank's page.
pub(crate) fn start(session: &Session, memory: &SetupMemory) {
	if !memory.claim(Busy::Opening) {
		return;
	}
	let (of, to) = (session.clone(), memory.clone());
	memory.link(session, async move { open(&of, &to).await });
}

async fn open(session: &Session, memory: &SetupMemory) -> Result<(), Option<&'static str>> {
	let entity = super::make_budget(session, memory)
		.await
		.map_err(|error| or_quiet(&error, En.setup_bank_no_budget()))?;
	let budget = entity.clone();
	let link = session
		.request(move |client, token| {
			let entity = budget.clone();
			async move { client.plaid_create_setup_link_token(&token, &entity).await }
		})
		.await
		.map_err(|error| or_quiet(&error, En.setup_bank_not_opened()))?;
	// Kept before leaving: on the web the bank's page replaces this one.
	let kept = bank_link::persist(session, &entity, Some(&link.continuation))
		&& memory
			.draft_untracked()
			.is_some_and(|draft| trip::save(session, &draft));
	if kept && bank_link::open_page(&link.hosted_link_url).await.is_ok() {
		return Ok(());
	}
	bank_link::persist(session, &entity, None);
	trip::forget();
	Err(Some(En.setup_bank_not_opened()))
}

/// Finishes the link under way. `returned` when the bank's page sent the
/// person back, so it is over: a refusal then means nothing was linked.
fn finish(session: &Session, memory: &SetupMemory, returned: bool) {
	// This page is open, so the answers are in memory and any trip is over.
	trip::forget();
	let entity = memory
		.draft_untracked()
		.and_then(|draft| draft.progress.entity_id);
	let link = entity.and_then(|entity| {
		let ticket = bank_link::continuation(session, &entity)?;
		Some((entity, ticket))
	});
	let Some((entity, ticket)) = link else {
		// Started in another tab or app, which still holds the link.
		memory
			.link
			.update(|link| link.problem = Some(En.plaid_missing()));
		return;
	};
	if !memory.claim(Busy::Finishing) {
		return;
	}
	let (of, to) = (session.clone(), memory.clone());
	memory.link(session, async move {
		complete(&of, &to, entity, ticket, returned).await
	});
}

async fn complete(
	session: &Session,
	memory: &SetupMemory,
	entity: String,
	ticket: String,
	returned: bool,
) -> Result<(), Option<&'static str>> {
	let budget = entity.clone();
	let error = match session
		.request(move |client, token| {
			let (entity, ticket) = (budget.clone(), ticket.clone());
			async move { client.plaid_complete_link(&token, &entity, &ticket).await }
		})
		.await
	{
		Ok(row) => return linked(session, memory, &entity, row).await,
		Err(error @ SessionError::Request(_)) => error,
		Err(_) => return Err(None),
	};
	// The bank may be connected even so: its reply was lost, or its accounts
	// could not be read. Look before saying it was not, or linking it twice.
	let budget = entity.clone();
	let rows = session
		.request(move |client, token| {
			let entity = budget.clone();
			async move { client.plaid_list_connections(&token, &entity).await }
		})
		.await
		.map_err(|error| or_quiet(&error, En.setup_bank_unknown()))?;
	let known = memory
		.draft_untracked()
		.map(|draft| draft.banks)
		.unwrap_or_default();
	let new = rows
		.into_iter()
		.find(|row| known.iter().all(|bank| bank.connection != row.id));
	match new {
		Some(row) if row.sync_status == "synced" => linked(session, memory, &entity, row).await,
		Some(row) => {
			bank_link::persist(session, &entity, None);
			memory.link.update(|link| link.unread = Some(row.id));
			Err(Some(En.setup_bank_unread()))
		}
		None if returned && !lost(&error) => {
			bank_link::persist(session, &entity, None);
			Err(Some(En.setup_bank_not_linked()))
		}
		None => Err(Some(En.setup_bank_unfinished())),
	}
}

/// Brings in the accounts of a bank already connected.
fn read_again(session: &Session, memory: &SetupMemory, connection: String) {
	let entity = memory
		.draft_untracked()
		.and_then(|draft| draft.progress.entity_id);
	let Some(entity) = entity.filter(|_| memory.claim(Busy::Finishing)) else {
		return;
	};
	let (of, to) = (session.clone(), memory.clone());
	memory.link(session, async move {
		let row = of
			.request(move |client, token| {
				let connection = connection.clone();
				async move { client.plaid_sync_connection(&token, &connection).await }
			})
			.await
			.map_err(|error| or_quiet(&error, En.setup_bank_unread()))?;
		linked(&of, &to, &entity, row).await
	});
}

/// Records a linked bank with the accounts it brought in: the budget is
/// new, so any account not shown yet is this bank's.
async fn linked(
	session: &Session,
	memory: &SetupMemory,
	entity: &str,
	row: PlaidConnection,
) -> Result<(), Option<&'static str>> {
	bank_link::persist(session, entity, None);
	memory.link.update(|link| link.unread = None);
	let budget = entity.to_owned();
	let read = session
		.request(move |client, token| {
			let entity = budget.clone();
			async move { client.list_accounts(&token, &entity).await }
		})
		.await;
	let (accounts, outcome) = match read {
		Ok(accounts) => (accounts, Ok(())),
		Err(error) => (Vec::new(), Err(or_quiet(&error, En.setup_bank_unlisted()))),
	};
	let accounts = accounts.into_iter().filter_map(|account| {
		Some(LinkedAccount {
			id: account.id?,
			name: account.name,
			currency: account.currency_code,
			balance_minor: account.balance_minor,
		})
	});
	memory.draft.update(|draft| {
		if let Some(draft) = draft {
			record(&mut draft.banks, row, accounts);
		}
	});
	outcome
}

fn record(
	banks: &mut Vec<LinkedBank>,
	row: PlaidConnection,
	accounts: impl Iterator<Item = LinkedAccount>,
) {
	let bank = banks
		.iter()
		.position(|bank| bank.connection == row.id)
		.unwrap_or_else(|| {
			banks.push(LinkedBank {
				connection: row.id,
				name: None,
				accounts: Vec::new(),
			});
			banks.len() - 1
		});
	banks[bank].name = row.institution_name;
	for account in accounts {
		let shown = banks
			.iter_mut()
			.flat_map(|bank| &mut bank.accounts)
			.find(|shown| shown.id == account.id);
		if let Some(shown) = shown {
			*shown = account;
		} else {
			banks[bank].accounts.push(account);
		}
	}
}

/// Finishes the link when the address says the bank's page sent the person
/// back, then takes that off the address, so a reload does not do it again.
fn arrive(session: &Session, memory: &SetupMemory, navigation: &Navigation) {
	if memory.link.get_untracked().arriving {
		return;
	}
	memory.link.update(|link| link.arriving = true);
	finish(session, memory, true);
	let (memory, navigation) = (memory.clone(), navigation.clone());
	tasks::spawn(async move {
		if navigation.current() == Route::Create(Create::bank_return()) {
			navigation.replace(Create::at(super::Step::Money));
		}
		memory.link.update(|link| link.arriving = false);
	});
}

fn alert(text: &'static str) -> Element {
	Text(text)
		.role(Role::Alert)
		.class("text-base")
		.class(crate::theme::TEXT_OVERSPENT_PEN)
}

/// The money step's bank linking: the offer, a link under way, or the banks
/// already linked. `None` when it is not offered here, and the step is then
/// the account typed by hand alone. `start` checks the answers first.
pub(crate) fn section(
	session: &Session,
	memory: &SetupMemory,
	navigation: &Navigation,
	draft: &SetupDraft,
	returned: bool,
	start: impl Fn() + Send + Sync + 'static,
) -> Option<Element> {
	if returned {
		arrive(session, memory, navigation);
	}
	ask(session, memory, draft);
	let link = memory.link.get();
	let offered = matches!(link.offer, Some((_, Some(true))));
	let busy = link.busy.map(Busy::sentence);
	let waiting = busy.is_none()
		&& draft
			.progress
			.entity_id
			.as_deref()
			.is_some_and(|entity| bank_link::continuation(session, entity).is_some());
	if draft.banks.is_empty()
		&& !offered
		&& !waiting
		&& busy.is_none()
		&& link.problem.is_none()
		&& link.unread.is_none()
	{
		return None;
	}

	let mut section = View().class("gap-2").test_id("setup-bank");
	for bank in &draft.banks {
		section = section.child(linked_bank(bank));
	}
	if let Some(connection) = link.unread {
		let (of, to) = (session.clone(), memory.clone());
		section = section.child(
			SketchButton(En.setup_bank_read_again())
				.unavailable(busy)
				.on_press(move || read_again(&of, &to, connection.clone())),
		);
	} else if offered && draft.banks.is_empty() {
		section = section
			.child(
				SketchButton(En.setup_bank_link())
					.unavailable(busy)
					.on_press(start),
			)
			.child(
				Text(En.setup_bank_about())
					.class("text-sm")
					.class(crate::theme::TEXT_INK_2),
			);
	} else if offered {
		section = section.child(
			calm::action(En.setup_bank_another())
				.unavailable(busy)
				.on_press(start)
				.class("self-start"),
		);
	}
	section = section
		.children(busy.map(calm::status))
		.children(link.problem.map(alert));
	if waiting {
		let (of, to) = (session.clone(), memory.clone());
		section = section
			.children(
				link.problem
					.is_none()
					.then(|| Text(En.setup_bank_waiting()).class("text-base")),
			)
			.child(
				calm::action(En.plaid_finish())
					.on_press(move || finish(&of, &to, false))
					.class("self-start"),
			);
	}
	Some(section)
}

/// One linked bank and its accounts, each balance in its own currency.
fn linked_bank(bank: &LinkedBank) -> Element {
	let name = bank.name.as_deref().unwrap_or(En.plaid_bank());
	let accounts = bank.accounts.iter().map(|account| {
		calm::data_row(
			&account.name,
			None,
			&openbudget_money::format_minor_for_code(account.balance_minor, &account.currency),
		)
	});
	View()
		.class("gap-1")
		.child(Text(name.to_owned()).class("text-base font-semibold"))
		.child(if bank.accounts.is_empty() {
			Text(En.setup_bank_no_accounts()).class("text-base")
		} else {
			View()
				.role(Role::List)
				.aria_label(En.setup_bank_accounts(name))
				.children(accounts)
		})
}

#[cfg(test)]
mod tests;
