//! One book entry: its lines as debits and credits, its receipts, and what
//! can be done with it under the ledger's rules.
//!
//! A draft can be edited or posted; a posted entry never changes, so it can
//! only be reversed by a new entry that swaps every debit and credit. A
//! date inside the locked period blocks both, and the entry says why. On a
//! wide window the entry sits beside the register it was chosen from; on a
//! phone it has the page to itself.
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use chrono::NaiveDate;
use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::services::live;
use crate::services::live::Area;
use crate::services::live::Update as LiveUpdate;
use openbudget_messages::En;
use openbudget_messages::Messages;
use crate::remember_keyed;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::Error;
use openbudget_api::ServerException;
use openbudget_api::ledger::Journal;
use openbudget_api::ledger::JournalLine;
use openbudget_api::ledger::LedgerAccount;
use openbudget_api::ledger::LedgerPeriodLock;
use openbudget_api::receipt::ReceiptSummary;

use crate::admission;
use crate::components::books_chrome;
use crate::components::books_chrome::Segment;
use crate::components::calm::Rule;
use crate::components::calm::{self};
use crate::components::calm_ledger;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout::{self};
use crate::components::sketch::HandButton;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::widths;
use crate::navigation;
use crate::routes::JournalEdit;
use crate::routes::JournalReceipt;
use crate::routes::Journals;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::budgets::entity_id::books::journals::index::JournalStatus;
use crate::routes::budgets::entity_id::books::journals::index::register;
use crate::routes::budgets::entity_id::books::journals::index::status_tag;
use crate::routes::budgets::entity_id::books::journals::index::tools;
use crate::services::books::find_journal_keeping;
use crate::services::books::stored_date;
use crate::services::books::wire_date;
use crate::services::entity_today;
use crate::services::session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::*;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct JournalDetail {
	pub entity_id: String,
	pub journal_id: String,
}

#[derive(Clone)]
pub struct DetailData {
	pub journal: Journal,
	pub lines: Vec<JournalLine>,
	pub accounts: Vec<LedgerAccount>,
	pub lock: Option<LedgerPeriodLock>,
	pub base_currency: String,
}

impl DetailData {
	fn lock_date(&self) -> Option<NaiveDate> {
		self.lock
			.as_ref()
			.and_then(|lock| stored_date(&lock.lock_date))
	}

	fn date(&self) -> Option<NaiveDate> {
		stored_date(&self.journal.date)
	}

	/// Whether the entry's own date is inside the locked period.
	fn locked(&self) -> bool {
		matches!((self.date(), self.lock_date()), (Some(date), Some(lock)) if date <= lock)
	}
}

#[derive(Clone)]
enum ReceiptLoad {
	Loading,
	Ready(Vec<ReceiptSummary>),
	Failed,
}

/// The account and budget that offered this confirmation. Access for a
/// non-owner is still decided by books::access when offering the action.
#[derive(Clone)]
struct Access {
	generation: u64,
	account: String,
	owner: Option<String>,
	// The task must remember a loss of access even after the view is disposed.
	invalidated: Arc<AtomicBool>,
}

impl Access {
	fn unchanged(&self, session: &session::Session, route: &JournalDetail) -> bool {
		// Deep links can have verified membership without a cached budget.
		// Always bind the owner from the entry load and reject conflicting
		// session metadata, including an archive while admission is pending.
		let Some(owner) = &self.owner else {
			return false;
		};
		!self.invalidated.load(Ordering::Relaxed)
			&& session.generation() == self.generation
			&& session.is_signed_in()
			&& session.is_account(&self.account)
			&& !owner.is_empty()
			&& session
				.budget_entity(&route.entity_id)
				.is_none_or(|entity| &entity.owner_id == owner && entity.archived_at.is_none())
	}
}

#[derive(Clone)]
enum Act {
	Idle,
	ConfirmPost(Access),
	ConfirmDelete,
	Deleting,
	ConfirmReverse(Access),
	Checking(Access),
	Posting(Access),
	Reversing(Access),
	Failed(&'static str),
	Recovery(&'static str),
	AccessChanged,
}

impl Act {
	fn access(&self) -> Option<&Access> {
		match self {
			Self::ConfirmPost(access)
			| Self::ConfirmReverse(access)
			| Self::Checking(access)
			| Self::Posting(access)
			| Self::Reversing(access) => Some(access),
			_ => None,
		}
	}
}

fn detail_row(label: &str, value: &str, figures: bool) -> Element {
	let text = Text(value.to_owned()).class("text-base");
	calm::spoken(
		View()
			.role(Role::Group)
			.class("relative min-h-11 flex-row flex-wrap items-center justify-between gap-x-3 py-2")
			.child(calm::row_rule(Rule::Light))
			.child(
				Text(label.to_owned())
					.class("text-sm")
					.class(crate::theme::TEXT_INK_2),
			)
			.child(if figures { text.class(FIGURES) } else { text }),
		format!("{label}: {value}"),
	)
}

/// The entry's facts and its lines as a debit and credit table with totals.
#[component]
pub fn Detail(data: DetailData) -> Element {
	let date = data.journal.date.get(..10).unwrap_or(&data.journal.date);
	let reference = data.journal.reference.trim();
	let note = data.journal.narration.as_deref().map(str::trim);
	let locked = data.locked();
	let mut view = View()
		.class("gap-4")
		.child(
			View()
				.class("gap-0")
				.child(detail_row(
					"Date",
					&crate::components::calm_forms::display_date(date),
					true,
				))
				.child(detail_row(
					"Note",
					note.filter(|note| !note.is_empty()).unwrap_or("No note"),
					false,
				))
				.children(
					(!reference.is_empty()).then(|| detail_row("Reference", reference, false)),
				),
		)
		.children(data.lock.as_ref().filter(|_| locked).map(|lock| {
			View()
				.class("flex-row items-start gap-1.5")
				.child(Icon::Lock.draw("size-4 shrink-0", INK_2))
				.child(
					Text(format!(
						"Period locked through {} · This entry date is locked",
						crate::components::calm_forms::display_date(&lock.lock_date)
					))
					.class("min-w-0 shrink text-sm"),
				)
		}))
		.child(calm::section_heading("Accounts"))
		.child(calm_ledger::line_header());
	if data.lines.is_empty() {
		view = view.child(Text("No account lines in this entry."));
	}
	let total_debit: i128 = data
		.lines
		.iter()
		.map(|line| i128::from(line.base_debit_minor))
		.sum();
	let total_credit: i128 = data
		.lines
		.iter()
		.map(|line| i128::from(line.base_credit_minor))
		.sum();
	let mut lines = data.lines.clone();
	lines.sort_by_key(|line| line.line_number);
	let mut table = View().role(Role::Table).aria_label("Lines").class("gap-0");
	let mut totals = std::collections::BTreeMap::<String, (i128, i128)>::new();
	for line in lines {
		let pair = totals.entry(line.currency_code.clone()).or_default();
		pair.0 += i128::from(line.debit_minor);
		pair.1 += i128::from(line.credit_minor);
		let account = data
			.accounts
			.iter()
			.find(|a| a.id.as_deref() == Some(&line.ledger_account_id));
		let label = account
			.map(|a| a.name.clone())
			.unwrap_or_else(|| "Unknown account".into());
		let code = account.map(|a| a.code.as_str());
		let amount = |value| {
			if value == 0 {
				String::new()
			} else {
				openbudget_money::format_minor_for_code(value, &line.currency_code)
			}
		};
		let note = line
			.description
			.as_deref()
			.filter(|value| !value.is_empty())
			.map(|value| {
				Text(value.to_owned())
					.class("text-sm italic")
					.class(crate::theme::TEXT_INK_2)
			});
		let mut entry = View().class("gap-0").child(calm_ledger::line_row(
			label,
			code,
			note,
			amount(line.debit_minor),
			amount(line.credit_minor),
			false,
		));
		if line.currency_code != data.base_currency {
			let base_amount = |value| {
				if value == 0 {
					String::new()
				} else {
					openbudget_money::format_minor_for_code(value, &data.base_currency)
				}
			};
			entry = entry
				.child(calm_ledger::line_row(
					format!("Base {}", data.base_currency),
					None,
					None,
					base_amount(line.base_debit_minor),
					base_amount(line.base_credit_minor),
					false,
				))
				.child(calm::data_row("Exchange rate", None, &line.fx_rate));
		}
		table = table.child(entry);
	}
	if totals.keys().any(|code| code != &data.base_currency) {
		for (code, (debit, credit)) in totals {
			table = table.child(calm_ledger::line_row(
				code.clone(),
				None,
				None,
				openbudget_money::format_minor_total_for_code(debit, &code),
				openbudget_money::format_minor_total_for_code(credit, &code),
				true,
			));
		}
	}
	view.child(table).child(calm_ledger::line_row(
		"Totals".into(),
		None,
		None,
		openbudget_money::format_minor_total_for_code(total_debit, &data.base_currency),
		openbudget_money::format_minor_total_for_code(total_credit, &data.base_currency),
		true,
	))
}

/// The signals one open entry keeps while it is on screen.
#[derive(Clone, Copy)]
struct Entry {
	incomplete: RwSignal<bool>,
	calendar: crate::components::calendar::DatePicker,
	data: RwSignal<Option<DetailData>>,
	loaded_owner: RwSignal<Option<String>>,
	receipts: RwSignal<ReceiptLoad>,
	status: RwSignal<String>,
	loading: RwSignal<Option<Arc<()>>>,
	/// The budget's today, for dating a reversal.
	today: RwSignal<Option<NaiveDate>>,
	act: RwSignal<Arc<Act>>,
	/// Whether this entry was posted from this page, so focus can follow
	/// the confirmation it replaces instead of falling to the page.
	posted_here: RwSignal<bool>,
}

impl Entry {
	// A delayed event may still name the same button on a different
	// confirmation. Only the exact action which rendered it can advance.
	fn current(self, expected: &Arc<Act>) -> bool {
		self.act
			.try_get_untracked()
			.is_some_and(|act| Arc::ptr_eq(&act, expected))
	}

	fn active(
		self,
		expected: &Arc<Act>,
		session: &session::Session,
		navigation: &Navigation,
		route: &JournalDetail,
	) -> bool {
		let Some(access) = expected.access() else {
			return false;
		};
		if !self.current(expected)
			|| navigation.current() != crate::routes::Route::JournalDetail(route.clone())
			|| session.generation() != access.generation
			|| !session.is_signed_in()
		{
			return false;
		}
		if !access.unchanged(session, route) {
			self.act.set(Arc::new(Act::AccessChanged));
			return false;
		}
		true
	}

	fn transition(self, from: &Arc<Act>, to: Act) -> impl Fn() + Send + Sync + 'static {
		let from = from.clone();
		move || {
			if self.current(&from) {
				self.act.set(Arc::new(to.clone()));
			}
		}
	}
}

fn load(
	session: session::Session,
	navigation: Navigation,
	route: JournalDetail,
	entry: Entry,
	quiet: bool,
) {
	let Entry {
		data,
		receipts,
		status,
		loading,
		today,
		act,
		..
	} = entry;
	if loading.get_untracked().is_some() {
		return;
	}
	// A post can supersede a quiet read, including its pending receipt read.
	let request = Arc::new(());
	loading.set(Some(request.clone()));
	let owns_read = move || {
		loading
			.try_get_untracked()
			.flatten()
			.is_some_and(|id| Arc::ptr_eq(&id, &request))
	};
	if !quiet || data.get_untracked().is_none() {
		data.set(None);
		act.set(Arc::new(Act::Idle));
		receipts.set(ReceiptLoad::Loading);
		status.set("Loading book entry…".into());
	}
	let initial = act.get_untracked();
	let generation = session.generation();
	let memory = session.books_memory();
	tasks::spawn(async move {
		let expected = route.clone();
		let keep = |page: &[Journal]| {
			if owns_read()
				&& entry.current(&initial)
				&& session.generation() == generation
				&& navigation.current() == crate::routes::Route::JournalDetail(expected.clone())
			{
				memory.offer(&expected.entity_id, page);
			}
		};
		let result = session
			.request(|client, token| {
				let route = route.clone();
				let keep = &keep;
				async move {
					// Locate the journal in this entity before requesting its lines.
					let Some(journal) = find_journal_keeping(
						&client,
						&token,
						&route.entity_id,
						&route.journal_id,
						keep,
					)
					.await?
					else {
						return Ok(None);
					};
					let accounts = client
						.ledger_accounts_including_archived(&token, &route.entity_id)
						.await;
					let lock = client.ledger_lock(&token, &route.entity_id).await;
					let incomplete = accounts.is_err() || lock.is_err();
					let accounts = accounts.unwrap_or_default();
					let lock = lock.unwrap_or_default();
					let entities = client.list_entities(&token, Some(true)).await?;
					let Some(entity) = entities
						.into_iter()
						.find(|e| e.id.as_deref() == Some(&route.entity_id))
					else {
						return Err(Error::InvalidPayload);
					};
					if accounts.iter().any(|a| a.entity_id != route.entity_id)
						|| lock
							.as_ref()
							.is_some_and(|l| l.entity_id != route.entity_id)
					{
						return Err(Error::InvalidPayload);
					}
					let lines = client.journal_lines(&token, &route.journal_id).await?;
					if lines.iter().any(|line| line.journal_id != route.journal_id) {
						return Err(Error::InvalidPayload);
					}
					Ok(Some((
						DetailData {
							journal,
							lines,
							accounts,
							lock,
							base_currency: entity.base_currency_code,
						},
						entity_today(&entity.time_zone),
						incomplete,
						entity.archived_at.is_none().then_some(entity.owner_id),
					)))
				}
			})
			.await;
		if !owns_read()
			|| navigation.current() != crate::routes::Route::JournalDetail(expected.clone())
		{
			return;
		}
		if session.generation() != generation {
			if !session.is_signed_in() {
				crate::navigation::session_ended(&navigation, &session, Login);
			}
			return;
		}
		// An action may have started (and even been cancelled) during the read.
		// Never replace the entry or reversal date under that confirmation.
		if quiet && !entry.current(&initial) {
			loading.set(None);
			return;
		}
		if quiet && result.is_ok() {
			// Callbacks from the previous entry must not open a confirmation
			// against newly displayed data.
			act.set(Arc::new(Act::Idle));
		}
		match result {
			Ok(Some((value, day, incomplete, owner))) => {
				entry.incomplete.set(incomplete);
				entry.loaded_owner.set(owner);
				data.set(Some(value));
				if matches!(act.get_untracked().as_ref(), Act::Idle) {
					today.set(day);
				}
				status.set(String::new());
			}
			Ok(None) | Err(_) => {
				if result.is_ok() {
					data.set(None);
				}
				status.set(if result.is_ok() {
					"Journal not found in this entity.".into()
				} else {
					"Could not load book entry.".into()
				});
				loading.set(None);
				return;
			}
		}
		let JournalDetail {
			entity_id,
			journal_id,
		} = expected.clone();
		let result = session
			.request(move |client, token| {
				let (entity_id, journal_id) = (entity_id.clone(), journal_id.clone());
				async move {
					client
						.journal_receipts(&token, &entity_id, &journal_id)
						.await
				}
			})
			.await;
		if owns_read()
			&& session.generation() == generation
			&& navigation.current() == crate::routes::Route::JournalDetail(expected.clone())
		{
			loading.set(None);
			if let Ok(list) = &result {
				session
					.books_memory()
					.for_budget(&expected.entity_id)
					.update(|state| {
						state
							.receipts
							.insert(expected.journal_id.clone(), list.clone());
					});
			}
			receipts.set(result.map_or(ReceiptLoad::Failed, ReceiptLoad::Ready));
		}
	});
}

enum Change {
	Post(Arc<crate::journal_editor::Reviewed>),
	Reverse(NaiveDate),
}

impl Change {
	fn sending(&self, access: &Access) -> Act {
		match self {
			Self::Post(_) => Act::Posting(access.clone()),
			Self::Reverse(_) => Act::Reversing(access.clone()),
		}
	}

	// A stale draft is a proved refusal, but requires a fresh read.
	fn refusal(&self, error: &SessionError) -> Option<Act> {
		if matches!(self, Self::Post(_))
			&& matches!(
				error,
				SessionError::Request(Error::Server {
					status: 400 | 409,
					exception: Some(ServerException::JournalDraftChanged),
				})
			) {
			return Some(Act::Recovery(
				"This draft changed since it was opened. Reload it to review the latest version.",
			));
		}
		if crate::journal_editor::refused(error) {
			return Some(Act::Failed(
				crate::services::books::refusal(error).unwrap_or(match self {
					Self::Post(_) => {
						"The server refused to post this entry. Review it and try again."
					}
					Self::Reverse(_) => {
						"The server refused to reverse this entry. Review it and try again."
					}
				}),
			));
		}
		None
	}

	fn uncertain(&self) -> Act {
		Act::Recovery(match self {
			Self::Post(_) => {
				"Posting could not be confirmed. Return to Entries and check the journal’s status."
			}
			Self::Reverse(_) => {
				"Reversal could not be confirmed. Return to Entries and check for a reversal."
			}
		})
	}

	async fn send(
		&self,
		client: openbudget_api::Client,
		token: String,
		route: &JournalDetail,
	) -> Result<Journal, Error> {
		let id = &route.journal_id;
		let journal = match self {
			Self::Post(reviewed) => {
				client
					.post_reviewed_journal(&token, id, &reviewed.confirmation())
					.await?
			}
			Self::Reverse(day) => client.reverse_journal(&token, id, &wire_date(*day)).await?,
		};
		let Some(actual) = journal.id.as_ref().filter(|id| !id.trim().is_empty()) else {
			return Err(Error::InvalidPayload);
		};
		let matches = match self {
			Self::Post(_) => actual == id,
			Self::Reverse(day) => {
				actual != id
					&& journal.reversal_of_journal_id.as_ref() == Some(id)
					&& stored_date(&journal.date) == Some(*day)
			}
		};
		if matches && journal.entity_id == route.entity_id && journal.status == "posted" {
			Ok(journal)
		} else {
			Err(Error::InvalidPayload)
		}
	}
}

fn submit(
	session: &session::Session,
	navigation: &Navigation,
	route: &JournalDetail,
	entry: Entry,
	confirmation: &Arc<Act>,
	change: Change,
) {
	let access = match (confirmation.as_ref(), &change) {
		(Act::ConfirmPost(access), Change::Post(_))
		| (Act::ConfirmReverse(access), Change::Reverse(_)) => access.clone(),
		_ => return,
	};
	if !entry.active(confirmation, session, navigation, route) {
		return;
	}
	let (session, navigation, route) = (session.clone(), navigation.clone(), route.clone());
	let check = admission::check();
	let mut active = Arc::new(if check.is_some() {
		Act::Checking(access.clone())
	} else {
		change.sending(&access)
	});
	entry.act.set(active.clone());
	tasks::spawn(async move {
		if !entry.active(&active, &session, &navigation, &route) {
			return;
		}
		let permit = if let Some(check) = check {
			let answer = check.await;
			if !entry.active(&active, &session, &navigation, &route) {
				if let Ok(unused) = answer {
					unused.settle().await;
				}
				return;
			}
			let permit = match answer {
				Ok(permit) => permit,
				Err(message) => {
					let message = match change {
						Change::Post(_) => message,
						Change::Reverse(_) => {
							"Reversal paused. Nothing was sent. Check for an app update before trying again."
						}
					};
					entry.act.set(Arc::new(Act::Failed(message)));
					return;
				}
			};
			active = Arc::new(change.sending(&access));
			entry.act.set(active.clone());
			permit
		} else {
			admission::Permit::disabled()
		};

		let mut dispatched = false;
		let result = session
			.request_once(access.generation, |client, token| {
				dispatched = true;
				change.send(client, token, &route)
			})
			.await;
		if !dispatched {
			permit.settle().await;
			return;
		}
		if !entry.active(&active, &session, &navigation, &route) {
			// Leaving can dispose the screen without invalidating a proven
			// outcome. A replaced action or lost access still requires recovery.
			let unchanged = entry
				.act
				.try_get_untracked()
				.is_none_or(|act| Arc::ptr_eq(&act, &active));
			let known = match &result {
				Ok(_) => true,
				Err(error) => change.refusal(error).is_some(),
			};
			if unchanged && known && access.unchanged(&session, &route) {
				permit.settle().await;
			}
			return;
		}
		match result {
			Ok(journal) => {
				let memory = session.books_memory().for_budget(&route.entity_id);
				match change {
					Change::Post(_) => {
						memory.update(|state| {
							for kept in &mut state.journals {
								if kept.id == journal.id {
									*kept = journal.clone();
								}
							}
						});
						entry.loading.set(None);
						entry.posted_here.set(true);
						load(session, navigation, route, entry, false);
					}
					Change::Reverse(_) => {
						let Some(reversal) = journal.id.clone() else {
							return;
						};
						memory.update(|state| {
							if let Some(old) = state
								.journals
								.iter_mut()
								.find(|j| j.id.as_ref() == Some(&route.journal_id))
							{
								old.status = "reversed".into();
							}
							state.journals.insert(0, journal)
						});
						navigation.replace(JournalDetail {
							entity_id: route.entity_id,
							journal_id: reversal,
						});
					}
				}
			}
			Err(error) => {
				let Some(refusal) = change.refusal(&error) else {
					entry.act.set(Arc::new(change.uncertain()));
					return;
				};
				entry.act.set(Arc::new(refusal));
			}
		}
		permit.settle().await;
	});
}

/// The reversal of `id` among the entries read, if there is one.
fn reversed_by(session: &session::Session, entity_id: &str, id: &str) -> Option<Journal> {
	session
		.books_memory()
		.for_budget(entity_id)
		.with_untracked(|state| {
			state
				.journals
				.iter()
				.find(|journal| journal.reversal_of_journal_id.as_deref() == Some(id))
				.cloned()
		})
}

/// What can be done with the entry, each blocked action with its reason.
fn delete_draft(
	session: &session::Session,
	navigation: &Navigation,
	route: &JournalDetail,
	entry: Entry,
) {
	if !matches!(entry.act.get_untracked().as_ref(), Act::ConfirmDelete) {
		return;
	}
	entry.act.set(Arc::new(Act::Deleting));
	let (session, navigation, route) = (session.clone(), navigation.clone(), route.clone());
	let generation = session.generation();
	tasks::spawn(async move {
		let id = route.journal_id.clone();
		let result = session
			.request_once(generation, |client, token| async move {
				client.delete_draft_journal(&token, &id).await
			})
			.await;
		if entry.act.try_get_untracked().is_none()
			|| session.generation() != generation
			|| navigation.current() != crate::routes::Route::JournalDetail(route.clone())
		{
			return;
		}
		match result {
			Ok(()) => {
				session
					.books_memory()
					.for_budget(&route.entity_id)
					.update(|state| {
						state
							.journals
							.retain(|j| j.id.as_ref() != Some(&route.journal_id));
						state.receipts.remove(&route.journal_id);
					});
				navigation.replace(Journals::new(route.entity_id));
			}
			Err(error) => entry.act.set(Arc::new(Act::Failed(
				crate::services::books::refusal(&error).unwrap_or(En.books_remove_failed()),
			))),
		}
	});
}

fn actions(
	session: &session::Session,
	navigation: &Navigation,
	route: &JournalDetail,
	entry: Entry,
	data: &DetailData,
) -> Element {
	if data.journal.status == "reversed"
		&& let Some(mirror) = reversed_by(session, &route.entity_id, &route.journal_id)
	{
		let navigation = navigation.clone();
		let target = JournalDetail {
			entity_id: route.entity_id.clone(),
			journal_id: mirror.id.unwrap_or_default(),
		};
		return SketchButton(format!("{} {}", En.books_reversed_by(), mirror.reference))
			.on_press(move || navigation.replace(target.clone()));
	}
	if entry.incomplete.get() {
		return View();
	}
	let act = entry.act.get();
	let mut view = View().class("gap-3").test_id("journal-actions");
	match act.as_ref() {
		Act::Checking(_) => {
			return view
				.child(Status("Checking whether this entry can be submitted…"))
				.child(SketchButton("Cancel").on_press(entry.transition(&act, Act::Idle)));
		}
		Act::Posting(_) => return view.child(Status("Posting…")),
		Act::Reversing(_) => return view.child(Status("Reversing…")),
		Act::Recovery(message) => return view.child(Alert(*message)),
		_ => {}
	}
	if let Err(reason) = crate::services::books::access(&route.entity_id) {
		return calm::status(reason);
	}
	let Some(account) = session.account_id() else {
		return View();
	};
	let access = Access {
		generation: session.generation(),
		account,
		owner: entry.loaded_owner.get(),
		invalidated: Arc::default(),
	};
	let journal = &data.journal;
	let lock = data.lock_date();
	let lock_words = |lock: NaiveDate| lock.format("%-d %b %Y").to_string();
	if journal.status == "draft" {
		let reviewed = crate::journal_editor::review_draft(
			journal,
			&data.lines,
			&data.accounts,
			lock,
			&data.base_currency,
		);
		match act.as_ref() {
			Act::ConfirmDelete | Act::Deleting => {
				let (session, navigation, route) =
					(session.clone(), navigation.clone(), route.clone());
				return view.child(confirmation(
					En.books_delete_title(),
					En.books_delete_warning(),
					En.books_confirm_delete(),
					matches!(act.as_ref(), Act::Deleting),
					move || delete_draft(&session, &navigation, &route, entry),
					entry.transition(&act, Act::Idle),
				));
			}
			Act::ConfirmPost(_) => {
				let Ok(reviewed) = reviewed else {
					entry.act.set(Arc::new(Act::Idle));
					return view;
				};
				let reviewed = Arc::new(reviewed);
				let confirm = {
					let act = act.clone();
					let (session, navigation, route) =
						(session.clone(), navigation.clone(), route.clone());
					move || {
						submit(
							&session,
							&navigation,
							&route,
							entry,
							&act,
							Change::Post(reviewed.clone()),
						)
					}
				};
				return view.child(confirmation(
					"Post this entry?",
					"Posting locks it. You can reverse it later, never edit it.",
					"Confirm post",
					false,
					confirm,
					entry.transition(&act, Act::Idle),
				));
			}
			_ => {}
		}
		let edit = {
			let navigation = navigation.clone();
			let target = JournalEdit {
				entity_id: route.entity_id.clone(),
				journal_id: route.journal_id.clone(),
			};
			SketchButton("Edit entry").on_press(move || navigation.navigate(target.clone()))
		};
		let post =
			SketchPrimary("Post entry").on_press(entry.transition(&act, Act::ConfirmPost(access)));
		let reason = reviewed.err().map(|reason| {
			if reason.starts_with("The period is locked") {
				format!("{reason} Edit the draft to move it out of the locked period.")
			} else {
				reason
			}
		});
		view = view
			.child(calm::primary_with_reason(post, reason))
			.child(edit)
			.children((!data.locked()).then(|| {
				calm::action(En.books_delete_draft())
					.on_press(entry.transition(&act, Act::ConfirmDelete))
			}));
	} else if journal.status == "posted" {
		if let Some(original) = &journal.reversal_of_journal_id {
			let navigation = navigation.clone();
			let target = JournalDetail {
				entity_id: route.entity_id.clone(),
				journal_id: original.clone(),
			};
			view = view.child(
				View()
					.class("gap-1")
					.child(
						Text("This entry reverses an earlier one, so the two cancel out.")
							.class("text-sm"),
					)
					.child(
						ledger_layout::quiet_action("Open the original entry", Icon::Right)
							.on_press(move || navigation.replace(target.clone())),
					),
			);
		} else if let Some(reversal) = reversed_by(session, &route.entity_id, &route.journal_id) {
			let navigation = navigation.clone();
			let target = JournalDetail {
				entity_id: route.entity_id.clone(),
				journal_id: reversal.id.clone().unwrap_or_default(),
			};
			view = view.child(
				View()
					.class("gap-1")
					.child(
						Text(format!(
							"Reversed by the entry dated {}.",
							crate::components::calm_forms::display_date(&reversal.date)
						))
						.class("text-sm"),
					)
					.child(
						ledger_layout::quiet_action("Open the reversal", Icon::Right)
							.on_press(move || navigation.replace(target.clone())),
					),
			);
		} else {
			let today = entry.today.get();
			if matches!(act.as_ref(), Act::ConfirmReverse(_))
				&& let Some(day) = today
			{
				let confirm = {
					let act = act.clone();
					let (session, navigation, route) =
						(session.clone(), navigation.clone(), route.clone());
					move || {
						submit(
							&session,
							&navigation,
							&route,
							entry,
							&act,
							Change::Reverse(day),
						)
					}
				};
				let choose_day = {
					let act = act.clone();
					move || {
						if entry.current(&act) {
							// Invalidate the old date's confirmation even if the picker is dismissed.
							entry.act.set(Arc::new((*act).clone()));
							entry.calendar.open(day);
						}
					}
				};
				let view = view.child(
					SketchButton(format!(
						"{} · {}",
						En.books_reversal_day(),
						day.format("%-d %b %Y")
					))
					.on_press(choose_day),
				);
				if lock.is_some_and(|lock| day <= lock) {
					return view.child(Alert(En.books_issue_locked())).child(
						SketchButton(En.books_cancel_action())
							.on_press(entry.transition(&act, Act::Idle)),
					);
				}
				return view.child(Text(En.books_mirror())).child(confirmation(
					"Reverse this entry?",
					&format!(
						"A new posted entry dated {} swaps every debit and credit, so the two cancel out. This entry stays as it is.",
						day.format("%-d %b %Y")
					),
					"Confirm reversal",
					false,
					confirm,
					entry.transition(&act, Act::Idle),
				));
			}
			let reason = match (today, lock) {
				(None, _) => {
					Some(
						"The budget’s date could not be read, so a reversal cannot be dated."
							.to_owned(),
					)
				}
				(Some(day), Some(lock)) if day <= lock => {
					Some(format!(
						"The period is locked through {}, so a reversal cannot be dated {}.",
						lock_words(lock),
						day.format("%-d %b %Y")
					))
				}
				_ => None,
			};
			let mut button = SketchButton("Reverse entry")
				.class("self-start")
				.on_press(entry.transition(&act, Act::ConfirmReverse(access)));
			if let Some(reason) = &reason
				&& today.is_none()
			{
				button = button.enabled(false).aria_description(reason.clone());
			}
			let note = Text(
				"Posted entries never change. To correct one, reverse it and record the right entry.",
			)
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2);
			// Just posted here: the confirmation that held focus has gone, so
			// focus moves to what posting means, with Reverse entry next.
			let note = if entry.posted_here.get() {
				calm::arrives(note)
			} else {
				note
			};
			view = view
				.child(note)
				.child(button)
				.children(reason.map(calm::disabled_reason));
		}
	}
	if let Act::Failed(message) = act.as_ref() {
		view = view.child(Alert(*message).class("text-sm"));
	}
	view
}

/// A change spelled out before it is made, with the way to make it and the
/// way back.
fn confirmation(
	question: &str,
	consequence: &str,
	confirm_label: &str,
	busy: bool,
	confirm: impl Fn() + Send + Sync + 'static,
	cancel: impl Fn() + Send + Sync + 'static,
) -> Element {
	View()
		.role(Role::Group)
		.aria_label(question.to_owned())
		.class("gap-3 rounded-xl border p-3")
		.class(crate::theme::BORDER_BALLPOINT)
		.class(tone_class("bg", BALLPOINT_MIST))
		.child(calm::arrives(
			Heading(3, question).class("text-base font-bold"),
		))
		.child(Text(consequence.to_owned()).class("text-sm"))
		.child(
			View()
				.class("gap-2")
				.child(
					SketchPrimary(confirm_label)
						.enabled(!busy)
						.on_press(confirm),
				)
				.child(SketchButton("Cancel").enabled(!busy).on_press(cancel)),
		)
}

fn receipt_section(
	route: &JournalDetail,
	navigation: &Navigation,
	session: &session::Session,
	receipts: &ReceiptLoad,
	status: RwSignal<String>,
	retry: impl Fn() + Send + Sync + 'static,
) -> Element {
	let attach = JournalReceipt {
		entity_id: route.entity_id.clone(),
		journal_id: Some(route.journal_id.clone()),
	};
	let nav = navigation.clone();
	let mut view = View().class("gap-2").child(
		View()
			.class("flex-row flex-wrap items-center justify-between gap-x-3")
			.child(calm::section_heading("Receipts"))
			.children(
				crate::services::books::access(&route.entity_id)
					.is_ok()
					.then(|| {
						ledger_layout::quiet_action("Attach a receipt", Icon::Add)
							.on_press(move || nav.navigate(attach.clone()))
					}),
			),
	);
	let receipts = match receipts {
		ReceiptLoad::Loading => return view.child(calm::status("Loading receipts…")),
		ReceiptLoad::Failed => {
			return view.child(calm::error_retry("Could not load receipts.", retry));
		}
		ReceiptLoad::Ready(receipts) => receipts,
	};
	if receipts.is_empty() {
		view = view.child(
			Text("No receipt attached.")
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		);
	}
	for receipt in receipts {
		view = view.child(
			View()
				.class("relative min-h-11 flex-row items-center justify-between gap-3")
				.child(calm::row_rule(Rule::Light))
				.child(
					calm::one_line(receipt.file_name.clone(), calm::Line::Body, "").class("flex-1"),
				)
				.child(download(
					session,
					navigation,
					&route.entity_id,
					receipt,
					status,
					crate::routes::Route::JournalDetail(route.clone()),
				)),
		);
	}
	view
}

/// Opens a receipt's original through the private storage capability the
/// server issues for that one receipt, saying "Opening scan…" while it is
/// fetched and so if it fails. `here` is the page the action is on: a result
/// that arrives after the reader has left is dropped.
pub(crate) fn download(
	session: &session::Session,
	navigation: &Navigation,
	entity_id: &str,
	receipt: &ReceiptSummary,
	status: RwSignal<String>,
	here: crate::routes::Route,
) -> Element {
	let (session, navigation, entity_id, receipt_id) = (
		session.clone(),
		navigation.clone(),
		entity_id.to_owned(),
		receipt.id.clone(),
	);
	use crate::components::calm::Unavailable;
	calm::action("Download")
		.aria_label(format!("Download {}", receipt.file_name))
		.unavailable(crate::services::display::originals_withheld())
		.on_press(move || {
			if let Some(reason) = crate::services::display::originals_withheld() {
				status.set(reason.into());
				return;
			}
			let (here, receipt_id, session, navigation, entity_id) = (
				here.clone(),
				receipt_id.clone(),
				session.clone(),
				navigation.clone(),
				entity_id.clone(),
			);
			status.set("Opening scan…".into());
			tasks::spawn(async move {
				let result = session
					.request(move |client, token| {
						let (entity_id, receipt_id) = (entity_id.clone(), receipt_id.clone());
						async move {
							client
								.receipt_download_url(&token, &entity_id, &receipt_id)
								.await
						}
					})
					.await;
				if status.try_get_untracked().is_none() || navigation.current() != here {
					return;
				}
				let opened = match result {
					Ok(url) => crate::receipt_entry::open_link(&url).await.is_ok(),
					Err(_) => false,
				};
				if status.try_get_untracked().is_some() {
					status.set(if opened {
						String::new()
					} else {
						"Could not open the scan. Try again.".into()
					});
				}
			});
		})
}

/// The entry's own header. Its date, note and reference are the first rows
/// under it, so they are not repeated here. `focus` takes keyboard and
/// screen-reader focus to it when the entry is reached.
fn heading(data: &DetailData, close: Option<Element>, focus: Option<FocusRequest>) -> Element {
	let mut title = Heading(2, "Entry").class(DISPLAY).class("text-xl");
	if let Some(focus) = focus {
		title = title.focus_on(focus);
	}
	View()
		.class("flex-row items-center justify-between gap-2")
		.child(
			View()
				.class("min-w-0 shrink flex-row flex-wrap items-center gap-x-3 gap-y-1")
				.child(title)
				.child(status_tag(&data.journal)),
		)
		.children(close)
}

#[component]
pub fn Page(route: &JournalDetail, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if !session.is_signed_in() {
		let navigation = navigation.clone();
		return View()
			.class("gap-3 p-4")
			.child(calm::title_in("Entry", crate::theme::TEAL))
			.child(Text("Sign in to see this book entry."))
			.child(
				HandButton::builder()
					.label("Sign in")
					.theme(OPENBUDGET)
					.variant(leptoskit_skribble::ButtonVariant::Primary)
					.class(format!("{BODY} min-h-11 px-3 py-2"))
					.on_press(move || navigation.replace(Login))
					.build(),
			);
	}
	let key = (&route.entity_id, &route.journal_id, session.generation());
	let entry = Entry {
		incomplete: remember_keyed(&("incomplete", key), || false),
		calendar: crate::components::calendar::DatePicker::new(&key),
		data: remember_keyed(&key, || None::<DetailData>),
		loaded_owner: remember_keyed(&key, || None),
		receipts: remember_keyed(&key, || ReceiptLoad::Loading),
		status: remember_keyed(&key, String::new),
		loading: remember_keyed(&key, || None),
		today: remember_keyed(&key, || None::<NaiveDate>),
		act: remember_keyed(&key, || Arc::new(Act::Idle)),
		posted_here: remember_keyed(&key, || false),
	};
	{
		let (session, navigation, route) = (session.clone(), navigation.clone(), route.clone());
		let _started = remember_keyed(&key, move || {
			load(session, navigation, route, entry, false);
			true
		});
	}
	let act = entry.act.get();
	let reload = {
		let (session, navigation, route) = (session.clone(), navigation.clone(), route.clone());
		let act = act.clone();
		move || {
			if entry.current(&act)
				&& entry.loading.get_untracked().is_none()
				&& matches!(act.as_ref(), Act::Idle | Act::Failed(_) | Act::Recovery(_))
			{
				load(
					session.clone(),
					navigation.clone(),
					route.clone(),
					entry,
					false,
				)
			}
		}
	};
	// A redraw can notice a lost budget before the waiting task resumes.
	// Invalidate the action once and show no data from the old budget.
	if let Some(access) = act.access()
		&& !access.unchanged(&session, route)
	{
		access.invalidated.store(true, Ordering::Relaxed);
		entry.act.set(Arc::new(Act::AccessChanged));
	}
	if matches!(entry.act.get_untracked().as_ref(), Act::AccessChanged) {
		return View()
			.class("gap-3 p-4")
			.child(calm::back(
				navigation,
				"Entries",
				Journals::new(route.entity_id.clone()),
			))
			.child(Alert(
				"Budget access changed. Return to Entries and check the journal’s status.",
			));
	}
	let update = live::observe(
		&route.entity_id,
		&key,
		Area::Books,
		entry.loading.get().is_some() || !matches!(act.as_ref(), Act::Idle),
	);
	if update == LiveUpdate::Refresh {
		load(
			session.clone(),
			navigation.clone(),
			route.clone(),
			entry,
			true,
		);
	}
	if let Some(day) = entry.today.get()
		&& let Some(picker) =
			entry
				.calendar
				.render_calm(En.books_reversal_day(), day, move |date| {
					if entry.current(&act) {
						entry.today.set(Some(date))
					}
				}) {
		return picker;
	}
	let message = entry.status.get();
	let data = entry.data.get();
	let wide = navigation::table_width();
	let close = || {
		let navigation = navigation.clone();
		let target = Journals::new(route.entity_id.clone());
		ledger_layout::icon_button("Close book entry", Icon::Close)
			.on_press(move || navigation.replace(target.clone()))
	};
	let header = data
		.as_ref()
		.map(|data| heading(data, wide.then(close), None));
	let mut body = View().class("gap-6").children(update.notice());
	if entry.loading.get().is_some() && !message.is_empty() {
		body = body.child(calm::status(message.clone()));
	} else if !message.is_empty() && data.is_some() {
		body = body.child(JournalStatus(message.clone()));
	}
	if let Some(value) = &data {
		body = body
			.children(
				entry
					.incomplete
					.get()
					.then(|| calm::error_retry(En.books_detail_incomplete(), reload.clone())),
			);
		// A draft leads with what finishes it. A posted entry leads with
		// what it says: reversing one is rare, so it comes last.
		let posted = value.journal.status == "posted";
		let doing = actions(&session, navigation, route, entry, value);
		if !posted {
			body = body.child(doing.clone());
		}
		body = body.child(Detail(value.clone()));
		body = body.child(receipt_section(
			route,
			navigation,
			&session,
			&entry.receipts.get(),
			entry.status,
			reload.clone(),
		));
		if posted {
			body = body.child(doing);
		}
	}
	if entry.loading.get().is_none() && !message.is_empty() && data.is_none() {
		body = body.child(calm::error_retry(message, reload.clone()));
	}

	if !wide {
		let back = calm::back(
			navigation,
			"Entries",
			Journals::new(route.entity_id.clone()),
		);
		let title = match &data {
			// On a phone the entry is the whole page: start there.
			Some(data) => {
				heading(
					data,
					None,
					Some(calm::on_arrival(
						&format!("Book entry {}", route.journal_id),
						FocusRequest::new(),
					)),
				)
			}
			None => Heading(2, "Entry").class(DISPLAY).class("text-xl"),
		};
		let content = View()
			.class("w-full gap-4 px-4 py-4 min-[600px]:px-5")
			.child(back)
			.child(title)
			.child(body);
		return View()
			.class(BODY)
			.class("relative h-full min-h-0 w-full")
			.class(crate::theme::BG_PAPER)
			.child(ScrollView().class("min-h-0 min-w-0 flex-1").child(content));
	}

	// Wide: the register stays, and the entry sits beside it, or over it in
	// a sheet where the window cannot spare the inspector's width.
	let state = session.books_memory().for_budget(&route.entity_id);
	let current = state.get();
	let register_view = if current.loaded {
		register(
			&current,
			navigation,
			&route.entity_id,
			Some(&route.journal_id),
			None,
		)
	} else {
		crate::routes::budgets::entity_id::books::journals::index::pencil()
	};
	let search = (current.loaded && !current.journals.is_empty()).then(|| tools(&state, true));
	// Where the entry docks beside the register, an entry reached from
	// outside Books (just saved in the editor, say) takes the focus, so
	// its actions are a Tab away rather than past every row. Opening one
	// from the register leaves focus there, as before.
	let docks = navigation::inspector_docks();
	let page_header = if docks {
		books_chrome::header_under_sheet(
			navigation,
			&route.entity_id,
			Some(Segment::Entries),
			search,
		)
	} else {
		books_chrome::header_beside_entry(
			navigation,
			&route.entity_id,
			Some(Segment::Entries),
			search,
		)
	};
	let header = header.unwrap_or_else(|| {
		View()
			.class("flex-row items-center justify-between gap-2")
			.child(Heading(2, "Entry").class(DISPLAY).class("text-xl"))
			.child(close())
	});
	let docked_header = match (&data, docks) {
		(Some(data), true) => {
			heading(
				data,
				Some(close()),
				Some(calm::on_arrival("Books", FocusRequest::new())),
			)
		}
		_ => header.clone(),
	};
	let docked = View()
		.role(Role::Complementary)
		.aria_label("Entry")
		.test_id("journal-inspector")
		.class(widths::DOCKED)
		.class("relative w-[30rem] shrink-0 min-[1600px]:w-[32rem]")
		.child(
			View()
				.aria_hidden(true)
				.class("absolute top-0 bottom-0 left-0 w-px")
				.class(crate::theme::BG_RULE),
		)
		.child(ledger_layout::docked_header(docked_header))
		.child(ledger_layout::pane(body.clone()).class("grow"));
	let sheet = (!navigation::inspector_docks()).then(|| {
		let navigation = navigation.clone();
		let target = Journals::new(route.entity_id.clone());
		ledger_layout::sheet(
			"Entry",
			"journal-sheet",
			ledger_layout::Form::Full,
			ledger_layout::Parts::new(ledger_layout::pane(body)).header(header),
			move || navigation.replace(target.clone()),
		)
		.class(widths::UNDOCKED)
	});
	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	{
		let navigation = navigation.clone();
		let target = Journals::new(route.entity_id.clone());
		crate::navigation::on_system_back(move || {
			if !navigation::table_width() {
				return false;
			}
			navigation.replace(target.clone());
			true
		});
	}
	crate::routes::budgets::entity_id::books::journals::index::page(
		navigation,
		&route.entity_id,
		Segment::Entries,
		page_header,
		register_view,
		Some(docked),
	)
	.children(sheet)
}
