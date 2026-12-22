//! Chart and period controls. Each optional read has its own retry.
use super::calendar::DatePicker;
use super::calm;
use super::calm::Unavailable;
use super::calm_forms;
use super::sketch::labeled_editor;
use crate::remember_keyed;
use crate::services::books;
use crate::services::session::Session;
use crate::services::tasks;
use chrono::NaiveDate;
use leptoskit::prelude::*;
use crate::services::live;
use crate::services::live::Area;
use crate::services::live::Update as LiveUpdate;
use openbudget_api::Error;
use openbudget_api::ledger::AuditEvent;
use openbudget_api::ledger::CreateLedgerAccount;
use openbudget_api::ledger::LedgerAccount;
use openbudget_messages::En;
use openbudget_messages::Messages;

#[derive(Default, Clone)]
struct History {
	events: Vec<AuditEvent>,
	more: bool,
	loading: bool,
	failed: bool,
}

#[derive(Clone)]
struct Panel {
	session: Session,
	id: String,
	generation: u64,
	lock: RwSignal<Option<Result<Option<NaiveDate>, ()>>>,
	history: RwSignal<Option<History>>,
	busy: RwSignal<bool>,
	error: RwSignal<Option<(Field, &'static str)>>,
}

impl Panel {
	fn read_lock(&self) {
		let panel = self.clone();
		if !matches!(panel.lock.get_untracked(), Some(Ok(_))) {
			panel.lock.set(None);
		}
		tasks::spawn(async move {
			let result = panel
				.session
				.request(|client, token| {
					let id = panel.id.clone();
					async move {
						client
							.ledger_lock(&token, &id)
							.await?
							.map(|lock| {
								if lock.entity_id != id {
									return Err(Error::InvalidPayload);
								}
								books::stored_date(&lock.lock_date).ok_or(Error::InvalidPayload)
							})
							.transpose()
					}
				})
				.await;
			// A lock date already shown stays when a re-read fails.
			if result.is_err() && matches!(panel.lock.try_get_untracked(), Some(Some(Ok(_)))) {
				return;
			}
			let _ = panel.lock.try_set(Some(result.map_err(|_| ())));
		});
	}

	fn history_page(&self) {
		let mut history = self.history.get_untracked().unwrap_or_default();
		if history.loading {
			return;
		}
		history.loading = true;
		history.failed = false;
		let before = history.events.last().map(|e| e.created_at.clone());
		self.history.set(Some(history));
		let panel = self.clone();
		tasks::spawn(async move {
			let events = panel
				.session
				.request(|client, token| {
					let (id, before) = (panel.id.clone(), before.clone());
					async move {
						client
							.list_audit_events(&token, &id, before.as_deref(), Some(100))
							.await
					}
				})
				.await;
			let _ = panel.history.try_update(|current| {
				let Some(h) = current else { return };
				h.loading = false;
				match events {
					Ok(page) if page.iter().all(|e| e.entity_id == panel.id) => {
						h.more = page.len() == 100;
						h.events.extend(page);
					}
					_ => h.failed = true,
				}
			});
		});
	}

	fn audit(&self) -> Element {
		let open = self.clone();
		let Some(history) = self.history.get() else {
			return calm::action(En.books_audit()).on_press(move || open.history_page());
		};
		let close = self.history;
		let mut view = View().class("gap-3").child(
			calm::action(En.books_history_close())
				.unavailable(history.loading.then(|| En.books_audit_loading().to_owned()))
				.on_press(move || close.set(None)),
		);
		for event in history.events {
			let action = match event.action.as_str() {
				"ledgerEnabled" => En.books_enabled_event(),
				"ledgerAccountCreated" => En.books_account_created_event(),
				"ledgerAccountArchived" => En.books_account_archived_event(),
				"lockSet" => En.books_lock_event(),
				"journalDraftDeleted" => En.books_deleted_event(),
				"journalPosted" => En.books_posted_event(),
				"journalReversed" => En.books_reversed_event(),
				_ => En.books_unknown_event(),
			};
			view = view.child(
				View()
					.class("gap-1")
					.child(Text(action).class("font-bold"))
					.child(Text(event.created_at))
					.child(
						Text(format!("{} · {}", En.books_audit_actor(), event.actor_id))
							.class("text-sm"),
					)
					.children(event.subject_id.map(|id| {
						Text(format!("{} · {}", En.books_audit_subject(), id)).class("text-sm")
					})),
			);
		}
		if history.loading {
			view.child(calm::status(En.books_audit_loading()))
		} else if history.failed {
			view.child(calm::error_retry(En.books_audit_failed(), move || {
				open.history_page()
			}))
		} else if history.more {
			view.child(calm::action(En.books_earlier()).on_press(move || open.history_page()))
		} else if self
			.history
			.with(|h| h.as_ref().is_some_and(|h| h.events.is_empty()))
		{
			view.child(Text(En.books_no_events()))
		} else {
			view
		}
	}

	fn submit(&self, change: Change, done: impl FnOnce() + 'static) {
		if self.busy.get_untracked() {
			return;
		}
		self.busy.set(true);
		self.error.set(None);
		let field = match &change {
			Change::Lock(_) => Field::Lock,
			Change::Create(..) => Field::New,
			Change::Archive(id) => Field::Archive(id.clone()),
		};
		let panel = self.clone();
		tasks::spawn(async move {
			let id = panel.id.clone();
			let result = panel
				.session
				.request_once(panel.generation, |client, token| async move {
					match change {
						Change::Lock(day) => {
							let lock = client
								.set_lock_date(&token, &id, &books::wire_date(day))
								.await?;
							if lock.entity_id != id
								|| books::stored_date(&lock.lock_date) != Some(day)
							{
								return Err(Error::InvalidPayload);
							}
						}
						Change::Create(code, name, kind) => {
							let account = client
								.create_ledger_account(
									&token,
									&CreateLedgerAccount {
										entity_id: &id,
										code: &code,
										name: &name,
										account_type: kind,
										currency_code: None,
										system_role: None,
										tax_category_code: None,
									},
								)
								.await?;
							if account.entity_id != id {
								return Err(Error::InvalidPayload);
							}
						}
						Change::Archive(key) => {
							let account = client.archive_ledger_account(&token, &key).await?;
							if account.entity_id != id
								|| account.id != Some(key)
								|| account.archived_at.is_none()
							{
								return Err(Error::InvalidPayload);
							}
						}
					}
					Ok(())
				})
				.await;
			if panel.busy.try_get_untracked().is_none()
				|| panel.session.generation() != panel.generation
			{
				return;
			}
			panel.busy.set(false);
			match result {
				Ok(()) => {
					panel.history.set(None);
					done()
				}
				Err(error) => panel.error.set(Some((
					field,
					books::refusal(&error).unwrap_or(En.books_change_failed()),
				))),
			}
		});
	}
}

#[derive(Clone, PartialEq)]
enum Field {
	Lock,
	New,
	Archive(String),
}

enum Change {
	Lock(NaiveDate),
	Create(String, String, &'static str),
	Archive(String),
}

/// A separate calendar avoids changing the trial date when locking a period.
pub(crate) fn controls(
	session: &Session,
	id: &str,
	today: NaiveDate,
	accounts: Option<&[LedgerAccount]>,
	refresh: impl Fn() + Clone + Send + Sync + 'static,
) -> Element {
	let key = ("books-admin", id, session.generation());
	let panel = Panel {
		session: session.clone(),
		id: id.to_owned(),
		generation: session.generation(),
		lock: remember_keyed(&("lock", key), || None),
		history: remember_keyed(&("audit", key), || None),
		busy: remember_keyed(&("busy", key), || false),
		error: remember_keyed(&("error", key), || None),
	};
	let initial = panel.clone();
	remember_keyed(&("read", key), move || initial.read_lock());
	if live::observe(
		id,
		&key,
		Area::Books,
		panel.busy.get() || panel.lock.get().is_none(),
	) == LiveUpdate::Refresh
	{
		panel.read_lock();
	}
	let problem = |field| {
		panel
			.error
			.get()
			.filter(|(at, _)| *at == field)
			.map(|(_, text)| Alert(text))
	};
	let write = books::access(id);
	let busy = panel.busy.get();
	let mut view = View().class("w-full gap-2");
	let calendar = DatePicker::new(&("lock-picker", key));
	let chosen = remember_keyed(&("chosen", key), || None::<NaiveDate>);
	if let Some(picker) = calendar.render_calm(
		En.books_lock_heading(),
		chosen.get().unwrap_or(today),
		move |date| chosen.set(Some(date)),
	) {
		return picker;
	}
	let mut row = View()
		.class("flex-row flex-wrap items-center gap-2")
		.child(Text(En.books_lock_heading()).class("font-bold"));
	match panel.lock.get() {
		None => row = row.child(Text("…")),
		Some(Err(())) => {
			let retry = panel.clone();
			row = row.child(calm::error_retry(En.books_lock_failed(), move || {
				retry.read_lock()
			}))
		}
		Some(Ok(current)) => {
			row = row.child(Text(current.map_or_else(
				|| En.books_no_lock().to_owned(),
				|d| d.format("%-d %b %Y").to_string(),
			)));
			if write.is_ok() {
				row = row.child(
					calm::action(En.books_lock_edit())
						.unavailable(busy.then(|| En.books_change_pending().to_owned()))
						.on_press(move || calendar.open(current.unwrap_or(today))),
				);
				if let Some(date) = chosen.get() {
					let save = panel.clone();
					row = row
						.child(Text(En.books_lock_info()))
						.child(
							calm::action(format!(
								"{} · {}",
								En.books_lock_save(),
								date.format("%-d %b %Y")
							))
							.unavailable(busy.then(|| En.books_change_pending().to_owned()))
							.on_press(move || {
								let saved = save.clone();
								save.submit(Change::Lock(date), move || {
									chosen.set(None);
									saved.read_lock()
								})
							}),
						)
						.child(
							calm::action(En.books_cancel_action())
								.unavailable(busy.then(|| En.books_change_pending().to_owned()))
								.on_press(move || chosen.set(None)),
						);
				}
				// The server can move the lock date but has no way to clear it.
				if current.is_some() {
					row = row.child(Text(En.books_cannot_clear()).class("text-sm"))
				}
			}
		}
	}
	// The lock date, the audit trail and managing accounts share one row of
	// links; whichever is opened unfolds below it.
	let mut bar = View()
		.class("w-full flex-row flex-wrap items-center gap-x-6 gap-y-2")
		.child(row);
	if panel.history.get().is_some() {
		view = view.children(problem(Field::Lock)).child(panel.audit());
	} else {
		bar = bar.child(panel.audit());
		view = view.children(problem(Field::Lock));
	}
	if let Err(reason) = write {
		view = view.child(calm::status(reason))
	}
	if let Some(accounts) = accounts
		&& write.is_ok()
	{
		let manage = remember_keyed(&("manage", key), || false);
		let code = remember_keyed(&("code", key), String::new);
		let name = remember_keyed(&("name", key), String::new);
		let kind = remember_keyed(&("kind", key), || "asset");
		let newer = live::observe(
			id,
			&key,
			Area::Books,
			!code.get().is_empty() || !name.get().is_empty(),
		);
		view = view.children(newer.notice());
		let archive = remember_keyed(&("archive", key), || None::<String>);
		let error = panel.error;
		bar = bar.child(
			calm::action(if manage.get() {
				En.books_hide_manage()
			} else {
				En.books_account_manage()
			})
			.unavailable(busy.then(|| En.books_change_pending().to_owned()))
			.on_press(move || {
				manage.update(|v| *v = !*v);
				archive.set(None);
				error.set(None)
			}),
		);
		if manage.get() {
			let create = panel.clone();
			let reload = refresh.clone();
			let types = [
				("asset", En.books_asset()),
				("liability", En.books_liability()),
				("equity", En.books_equity()),
				("income", En.books_income()),
				("expense", En.books_expense()),
			];
			view = view
				.child(calm::section_heading(En.books_account_new()))
				.child(labeled_editor(
					En.books_account_code(),
					TextInput()
						.value(code.get())
						.on_change(move |v| code.set(v.to_owned())),
					831,
				))
				.child(labeled_editor(
					En.books_account_name(),
					TextInput()
						.value(name.get())
						.on_change(move |v| name.set(v.to_owned())),
					832,
				))
				.child(calm_forms::choice_group(
					En.books_account_type(),
					types.into_iter().map(|(value, label)| {
						calm_forms::choice(label, kind.get() == value)
							.on_press(move || kind.set(value))
					}),
				))
				.child(
					calm::action(En.books_account_save())
						.unavailable(if busy {
							Some(En.books_change_pending().to_owned())
						} else if code.get().trim().is_empty() || name.get().trim().is_empty() {
							Some(En.books_code_and_name().to_owned())
						} else {
							None
						})
						.on_press(move || {
							let reload = reload.clone();
							create.submit(
								Change::Create(
									code.get_untracked().trim().into(),
									name.get_untracked().trim().into(),
									kind.get_untracked(),
								),
								move || {
									code.set(String::new());
									name.set(String::new());
									reload()
								},
							)
						}),
				);
			view = view
				.children(problem(Field::New))
				.child(Text(En.books_archive_warning()));
			for account in accounts.iter().filter(|a| a.archived_at.is_none()) {
				let Some(key) = account.id.clone() else {
					continue;
				};
				let failure = problem(Field::Archive(key.clone()));
				let button = if archive.get().as_ref() == Some(&key) {
					let save = panel.clone();
					let reload = refresh.clone();
					View()
						.class("gap-2")
						.child(
							calm::action(format!(
								"{} · {} {}",
								En.books_account_confirm(),
								account.code,
								account.name
							))
							.unavailable(busy.then(|| En.books_change_pending().to_owned()))
							.on_press(move || {
								let reload = reload.clone();
								save.submit(Change::Archive(key.clone()), move || {
									archive.set(None);
									reload()
								})
							}),
						)
						.child(
							calm::action(En.books_cancel_action())
								.unavailable(busy.then(|| En.books_change_pending().to_owned()))
								.on_press(move || archive.set(None)),
						)
				} else {
					calm::action(format!(
						"{} · {} {}",
						En.books_account_archive(),
						account.code,
						account.name
					))
					.unavailable(busy.then(|| En.books_change_pending().to_owned()))
					.on_press(move || archive.set(Some(key.clone())))
				};
				view = view.child(button).children(failure);
			}
		}
	}
	View().class("w-full gap-2").child(bar).child(view)
}
