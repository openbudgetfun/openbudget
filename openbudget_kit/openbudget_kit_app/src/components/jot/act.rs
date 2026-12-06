//! What Jot does: reading the budget's names, typing, and the note's acts.

use chrono::Datelike;
use leptoskit::prelude::*;
use openbudget_intake::sentence::Name;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_serverpod_client::BudgetMonth;
use openbudget_serverpod_client::NoticeDraft;

use super::Facts;
use super::Jot;
use super::Load;
use super::ModelRead;
use super::ReadState;
use super::Request;
use super::Toast;
use super::Undo;
use super::note::Act;
use super::note::amount_name;
use crate::components::account_register::HandOver;
use crate::components::account_register::hand_over_input;
use crate::components::intake;
use crate::components::plan_money::Change;
use crate::routes;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::budget_accounts::AccountsState;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::intake::Incoming;
use crate::services::reader;
use crate::services::reader::Material;
use crate::services::reader::Refusal;
use crate::services::reader::Step;
use crate::services::register;
use crate::services::session::Session;
use crate::services::tasks;

/// The budget's categories, the likeliest first: those spent from most
/// this month, then the Plan's order.
pub(super) fn categories(month: &BudgetMonth) -> Vec<Name> {
	let mut rows: Vec<_> = month
		.envelopes
		.iter()
		.filter(|row| !row.envelope.is_hidden)
		.enumerate()
		.filter_map(|(order, row)| {
			Some((
				row.activity_minor.min(0),
				order,
				row.envelope.id.clone()?,
				row,
			))
		})
		.collect();
	rows.sort_by_key(|(spent, order, ..)| (*spent, *order));
	rows.into_iter()
		.map(|(_, _, id, row)| Name::new(id, row.envelope.name.clone()))
		.collect()
}

/// Reads the budget's names and this month's figures, once per budget, or
/// again after a failure.
pub(super) fn ensure_facts(session: &Session, entity_id: &str) {
	let generation = session.generation();
	let fresh = session.jot.facts.with_untracked(|facts| {
		facts.as_ref().is_some_and(|facts| {
			facts.generation == generation
				&& facts.entity_id == entity_id
				&& facts.load != Load::Failed
		})
	});
	if !fresh {
		reload_facts(session, entity_id);
	}
}

/// Reads the budget's names and figures again, keeping what was read
/// before on screen until they arrive.
pub(super) fn reload_facts(session: &Session, entity_id: &str) {
	let jot = session.jot.clone();
	let generation = session.generation();
	let previous = jot.facts.with_untracked(|facts| {
		facts
			.clone()
			.filter(|facts| facts.generation == generation && facts.entity_id == entity_id)
	});
	jot.facts.set(Some(Facts {
		generation,
		entity_id: entity_id.to_owned(),
		load: if previous
			.as_ref()
			.is_some_and(|facts| facts.load == Load::Ready)
		{
			Load::Ready
		} else {
			Load::Loading
		},
		month: previous.as_ref().and_then(|facts| facts.month.clone()),
		payees: previous.map(|facts| facts.payees).unwrap_or_default(),
	}));
	let Some(today) = session
		.budget_entity(entity_id)
		.and_then(|entity| crate::services::entity_today(&entity.time_zone))
		.or_else(|| crate::services::entity_today("UTC"))
	else {
		return;
	};
	let key = today.year() * 100 + today.month() as i32;
	let session = session.clone();
	let entity = entity_id.to_owned();
	tasks::spawn(async move {
		let month = {
			let entity = entity.clone();
			session
				.request(move |client, token| {
					let entity = entity.clone();
					async move { client.budget_month(&token, &entity, key).await }
				})
				.await
		};
		let payees = {
			let entity = entity.clone();
			session
				.request(move |client, token| {
					let entity = entity.clone();
					async move { client.list_payees(&token, &entity).await }
				})
				.await
		};
		if session.generation() != generation {
			return;
		}
		jot.facts.try_update(|facts| {
			let Some(facts) = facts
				.as_mut()
				.filter(|facts| facts.generation == generation && facts.entity_id == entity)
			else {
				return;
			};
			match month {
				Ok(month) if month.entity_id == entity => {
					facts.month = Some(month);
					facts.load = Load::Ready;
				}
				_ if facts.month.is_some() => facts.load = Load::Ready,
				_ => facts.load = Load::Failed,
			}
			if let Ok(payees) = payees {
				facts.payees = payees
					.into_iter()
					.filter_map(|payee| Some(Name::new(payee.id?, payee.name)))
					.collect();
			}
		});
	});
}

/// The line changed: the note reads it afresh, and the corrections made on
/// the last one no longer apply.
pub(super) fn type_text(jot: &Jot, text: &str) {
	let mut typed = 0;
	jot.change(|pad| {
		if pad.text == text
			|| pad
				.receipt
				.as_ref()
				.is_some_and(|receipt| receipt.in_progress())
		{
			return;
		}
		pad.text = text.to_owned();
		pad.edits = Default::default();
		// Writing again goes back to the line's own note; a read by the
		// model goes on, and says when it is done.
		pad.reading = false;
		pad.choosing = None;
		pad.highlight = 0;
		pad.error = None;
		pad.typed += 1;
		typed = pad.typed;
	});
	if typed > 0 {
		settle(jot.clone(), typed);
	}
}

/// Tells a screen reader the note once typing pauses for 300 ms, rather
/// than on every keystroke. Hosts without a timer tell it at once.
fn settle(jot: Jot, typed: u64) {
	let announce = move || {
		jot.pad.try_update(|pad| {
			if let Some(pad) = pad.as_mut().filter(|pad| pad.typed == typed) {
				pad.settled = typed;
			}
		});
	};
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	{
		use wasm_bindgen::JsCast;
		use wasm_bindgen::closure::Closure;
		let callback = Closure::once_into_js(announce);
		if let Some(window) = web_sys::window() {
			let _ = window.set_timeout_with_callback_and_timeout_and_arguments_0(
				callback.unchecked_ref(),
				300,
			);
		}
	}
	#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
	announce();
}

/// Does what a note's button, answer or row says.
pub(super) fn run(session: &Session, navigation: &Navigation, accounts: BudgetAccounts, act: Act) {
	let jot = session.jot.clone();
	match act {
		Act::Add(entry) => add(session, navigation, accounts, entry),
		Act::Form(entry) => form(session, navigation, entry),
		Act::Go { to, said, other } => {
			jot.pad.set(None);
			jot.focus.set(None);
			navigation.navigate(to);
			// Going is the one reading allowed to choose, so the toast
			// offers the other.
			if other.is_some() {
				jot.toast.set(Some(Toast {
					message: En.jot_went_to(&said),
					undo: None,
					show: None,
					other,
					check: None,
				}));
			}
		}
		Act::Guide => {
			let entity = jot
				.pad
				.with_untracked(|pad| pad.as_ref().map(|pad| pad.entity_id.clone()));
			jot.pad.set(None);
			jot.focus.set(None);
			if let Some(entity_id) = entity {
				navigation.navigate(routes::Assistant { entity_id });
			}
		}
		Act::Category(id) => {
			jot.change(|pad| {
				pad.edits.category = Some(id);
				pad.edits.inflow = Some(false);
				pad.choosing = None;
				pad.focus_input = true;
			});
		}
		Act::MoneyIn => {
			jot.change(|pad| {
				pad.edits.inflow = Some(true);
				pad.choosing = None;
				pad.focus_input = true;
			});
		}
		Act::Choose(field) => jot.change(|pad| pad.choosing = Some(field)),
		Act::Date(day) => {
			jot.change(|pad| {
				pad.edits.date = Some(day);
				pad.focus_input = true;
			});
		}
		Act::File => {
			let opener = take_opener(&jot);
			intake::pick(session, navigation, intake::Source::File, opener);
		}
		Act::Photo => {
			let opener = take_opener(&jot);
			intake::pick(session, navigation, intake::Source::Camera, opener);
		}
		Act::CaptureReceipt { camera } => super::receipt::pick(session, navigation, camera),
		Act::RetryReceipt => super::receipt::retry(session, navigation),
		Act::Wallet(text) => {
			let opener = take_opener(&jot);
			intake::arrive(session, navigation, Incoming::Text(text), 0, opener);
		}
		Act::WatchWallet => {
			let opener = take_opener(&jot);
			intake::watch_wallet(session, navigation, opener);
		}
		Act::Move {
			month,
			label,
			moves,
		} => make_move(session, navigation, month, Change { label, moves }),
		Act::Tick(id) => {
			jot.change(|pad| {
				if !pad.edits.skipped.remove(&id) {
					pad.edits.skipped.insert(id);
				}
			});
		}
		Act::Close => jot.close(),
		Act::Read => {
			let text = jot
				.pad
				.with_untracked(|pad| pad.as_ref().map(|pad| pad.text.trim().to_owned()))
				.filter(|text| !text.is_empty());
			if let Some(text) = text {
				begin_read(session, accounts, Material::Text(text));
			}
		}
		Act::Consent => {
			let serial = jot.read.with_untracked(|read| {
				read.as_ref()
					.filter(|read| {
						read.state == ReadState::Asking && read.generation == session.generation()
					})
					.map(|read| read.serial)
			});
			if let Some(serial) = serial {
				let session = session.clone();
				tasks::spawn(async move {
					reader::remember_consent().await;
					send(&session, accounts, Some(serial));
				});
			}
		}
		Act::ReadAgain => send(session, accounts, None),
		Act::StopRead => {
			jot.read.set(None);
			jot.change(|pad| {
				pad.reading = false;
				pad.edits = Default::default();
				pad.focus_input = true;
			});
		}
		Act::Review { csv, currency } => {
			let opener = take_opener(&jot);
			jot.read.set(None);
			intake::review_statement(session, navigation, csv, currency, opener);
		}
		Act::TrackNotice(draft) => track_notice(session, *draft),
		Act::AddBack => add_back(session, accounts),
	}
}

/// Tracks the notice read from a letter. The server fills in the dates the
/// letter leaves out and sends the reminders.
fn track_notice(session: &Session, draft: NoticeDraft) {
	let jot = session.jot.clone();
	let Some(pad) = jot.pad.get_untracked() else {
		return;
	};
	if pad.busy {
		return;
	}
	jot.change(|pad| {
		pad.busy = true;
		pad.error = None;
	});
	let session = session.clone();
	let generation = pad.generation;
	let entity_id = pad.entity_id.clone();
	let today = session
		.budget_entity(&entity_id)
		.and_then(|entity| crate::services::entity_today(&entity.time_zone))
		.or_else(|| crate::services::entity_today("UTC"))
		.unwrap_or_default();
	tasks::spawn(async move {
		let tracked = session
			.request(|client, token| {
				let (entity_id, draft) = (entity_id.clone(), draft.clone());
				async move { client.create_notice(&token, &entity_id, &draft).await }
			})
			.await;
		if session.generation() != generation {
			return;
		}
		let jot = session.jot.clone();
		match tracked {
			Ok(notice) => {
				jot.read.set(None);
				jot.close();
				jot.toast.set(Some(Toast {
					message: tracked_message(&notice, today),
					undo: notice.id.map(|notice| Undo::Tracked { notice }),
					show: Some(
						routes::FinesAndFees {
							entity_id: entity_id.clone(),
						}
						.into(),
					),
					other: None,
					check: None,
				}));
				session.jot.notices_revision.update(|revision| *revision += 1);
			}
			Err(_) => {
				jot.change(|pad| {
					pad.busy = false;
					pad.error = Some(En.jot_notice_track_failed().into());
				});
			}
		}
	});
}

/// What tracking a notice says: the price to pay by its last day, else the
/// next dated action, as the server worked them out.
fn tracked_message(
	notice: &openbudget_serverpod_client::Notice,
	today: chrono::NaiveDate,
) -> String {
	use crate::services::notices;
	let outlook = notices::outlook(notice, today);
	if let (Some(amount), Some(until)) = (outlook.due_now, outlook.holds_until)
		&& amount > 0
	{
		return En.jot_notice_tracked_due(
			&amount_name(amount, &notice.currency_code),
			&notices::due_name(until, today),
		);
	}
	match &outlook.next_deadline {
		Some((deadline, day)) => {
			En.jot_notice_tracked_act(
				notices::action_label(deadline.action),
				&notices::due_name(*day, today),
			)
		}
		None => En.jot_notice_tracked().into(),
	}
}

/// Takes a photo of the letter's back and reads both pages again. The
/// camera opens before this returns, as a browser requires.
fn add_back(session: &Session, accounts: BudgetAccounts) {
	let jot = session.jot.clone();
	let Some(front) = jot.read.with_untracked(|read| {
		read.as_ref()
			.filter(|read| read.generation == session.generation() && read.material.takes_back())
			.map(|read| read.material.clone())
	}) else {
		return;
	};
	let picked = intake::pick_source(intake::Source::Camera);
	let session = session.clone();
	let generation = session.generation();
	tasks::spawn(async move {
		let picked = picked.await;
		if session.generation() != generation {
			return;
		}
		let back = match picked {
			// Cancelling leaves the front's note as it was.
			Ok(None) => return,
			Ok(Some(Incoming::File(file))) => file.bytes.and_then(reader::photo),
			Ok(Some(Incoming::Text(_))) | Err(_) => None,
		};
		match back.and_then(|back| front.with_back(back)) {
			Some(letter) => begin_read(&session, accounts, letter),
			None => {
				session
					.jot
					.change(|pad| pad.error = Some(En.jot_notice_back_failed().into()));
			}
		}
	});
}

/// Reads `material` with the model in the open pad's budget, after the
/// person's yes on this device. The pad shows the read until something is
/// typed; closing it leaves the read going.
pub(super) fn begin_read(session: &Session, accounts: BudgetAccounts, material: Material) {
	let jot = session.jot.clone();
	let Some(entity_id) = jot
		.pad
		.with_untracked(|pad| pad.as_ref().map(|pad| pad.entity_id.clone()))
	else {
		return;
	};
	let serial = jot.read_serial.with_untracked(|serial| serial + 1);
	jot.read_serial.set(serial);
	let has_receipt_codes = material.has_receipt_codes();
	jot.read.set(Some(ModelRead {
		generation: session.generation(),
		entity_id,
		serial,
		material,
		state: if has_receipt_codes {
			ReadState::Asking
		} else {
			ReadState::Checking
		},
	}));
	jot.change(|pad| {
		pad.reading = true;
		pad.edits = Default::default();
		pad.choosing = None;
	});
	if has_receipt_codes {
		return;
	}
	let session = session.clone();
	tasks::spawn(async move {
		// Nothing is sent before the person said yes on this device.
		if reader::consented().await {
			send(&session, accounts, Some(serial));
		} else {
			settle_read(&session, serial, ReadState::Asking);
		}
	});
}

/// Sends the current read, and asks how it goes until it is done. With
/// `serial`, only that read is sent.
fn send(session: &Session, accounts: BudgetAccounts, serial: Option<u64>) {
	let jot = session.jot.clone();
	let generation = session.generation();
	let Some(read) = jot.read.with_untracked(|read| {
		read.as_ref()
			.filter(|read| {
				read.generation == generation
					&& match serial {
						Some(serial) => {
							read.serial == serial
								&& matches!(read.state, ReadState::Checking | ReadState::Asking)
						}
						None => matches!(read.state, ReadState::Refused(_)),
					}
			})
			.cloned()
	}) else {
		return;
	};
	let serial = read.serial;
	settle_read(session, serial, ReadState::Reading);
	jot.change(|pad| pad.edits = Default::default());
	let context = read_context(session, &read.entity_id, accounts);
	let session = session.clone();
	tasks::spawn(async move {
		if !current_read(&session, serial) {
			return;
		}
		let Some((currency, today, account_names, category_names)) = context else {
			settle_read(&session, serial, ReadState::Refused(Refusal::Failed));
			return;
		};
		let facts = reader::Facts {
			currency: &currency,
			today,
			accounts: account_names
				.iter()
				.map(|(id, name)| (id.as_str(), name.as_str()))
				.collect(),
			categories: category_names
				.iter()
				.map(|(id, name)| (id.as_str(), name.as_str()))
				.collect(),
		};
		let mut step = reader::submit(&session, &read.entity_id, &read.material, &facts).await;
		loop {
			match step {
				Step::Reading(job) => {
					reader::wait(reader::POLL_MS).await;
					if !current_read(&session, serial) {
						return;
					}
					step = reader::poll(&session, &read.entity_id, job).await;
				}
				Step::Read(intake) => {
					return finish_read(&session, serial, ReadState::Read(intake));
				}
				Step::Refused(refusal) => {
					return finish_read(&session, serial, ReadState::Refused(refusal));
				}
			}
		}
	});
}

/// What the reader is told about the budget: its currency and today, and
/// the names of its accounts and categories.
type ReadContext = (
	String,
	chrono::NaiveDate,
	Vec<(String, String)>,
	Vec<(String, String)>,
);

fn read_context(
	session: &Session,
	entity_id: &str,
	accounts: BudgetAccounts,
) -> Option<ReadContext> {
	let entity = session.budget_entity(entity_id)?;
	let today = crate::services::entity_today(&entity.time_zone)
		.or_else(|| crate::services::entity_today("UTC"))?;
	let account_names = match accounts.state() {
		AccountsState::Ready(list) => {
			list.into_iter()
				.filter(|account| register::is_writable(account, entity_id))
				.filter_map(|account| Some((account.id?, account.name)))
				.collect()
		}
		_ => Vec::new(),
	};
	let category_names = session
		.jot
		.facts
		.with_untracked(|facts| {
			facts
				.as_ref()
				.filter(|facts| facts.entity_id == entity_id)
				.and_then(|facts| facts.month.as_ref().map(categories))
		})
		.unwrap_or_default()
		.into_iter()
		.map(|name| (name.id, name.name))
		.collect();
	Some((
		entity.base_currency_code,
		today,
		account_names,
		category_names,
	))
}

fn current_read(session: &Session, serial: u64) -> bool {
	session.jot.read.with_untracked(|read| {
		read.as_ref()
			.is_some_and(|read| read.serial == serial && read.generation == session.generation())
	})
}

fn settle_read(session: &Session, serial: u64, state: ReadState) {
	if !current_read(session, serial) {
		return;
	}
	session.jot.read.update(|read| {
		if let Some(read) = read {
			read.state = state;
		}
	});
}

/// Shows what the read found, or why it could not, and says so when Jot
/// was closed or moved on while it read.
fn finish_read(session: &Session, serial: u64, state: ReadState) {
	if !current_read(session, serial) {
		return;
	}
	let read = matches!(state, ReadState::Read(_));
	settle_read(session, serial, state);
	let watching = session
		.jot
		.pad
		.with_untracked(|pad| pad.as_ref().is_some_and(|pad| pad.reading));
	if !watching {
		session.jot.toast.set(Some(Toast {
			message: if read {
				En.jot_read_ready()
			} else {
				En.jot_read_refused()
			}
			.into(),
			undo: None,
			show: None,
			other: None,
			check: Some(if read {
				En.jot_check_it()
			} else {
				En.jot_see_why()
			}),
		}));
	}
}

/// Hands a move to the Plan, which makes it with its own calls and says so
/// with its own notice and Undo. The Plan for that month opens when it is
/// not on screen.
fn make_move(session: &Session, navigation: &Navigation, month: i32, change: Change) {
	let jot = session.jot.clone();
	let Some(entity_id) = jot
		.pad
		.with_untracked(|pad| pad.as_ref().map(|pad| pad.entity_id.clone()))
	else {
		return;
	};
	let key = crate::routes::budgets::entity_id::plan::month_date(month)
		.map(|month| month.format("%Y-%m").to_string());
	let on_plan = matches!(
		navigation.current(),
		Route::Plan(plan) if plan.entity_id == entity_id && (plan.m.is_none() || plan.m == key)
	);
	jot.request.set(Some(Request {
		generation: session.generation(),
		entity_id: entity_id.clone(),
		month,
		change,
	}));
	jot.close();
	if !on_plan {
		navigation.navigate(routes::Plan {
			m: key,
			..routes::Plan::new(entity_id)
		});
	}
}

/// Closes the pad without giving focus back, for something that opens over
/// it and gives focus back itself.
fn take_opener(jot: &Jot) -> Option<leptoskit::native::FocusRequest> {
	let opener = jot
		.pad
		.with_untracked(|pad| pad.as_ref().and_then(|pad| pad.opener));
	jot.pad.set(None);
	jot.focus.set(None);
	opener
}

/// Opens the transaction form, filled from `entry` when there is one.
fn form(session: &Session, navigation: &Navigation, entry: Option<HandOver>) {
	let jot = session.jot.clone();
	let Some(entity_id) = jot
		.pad
		.with_untracked(|pad| pad.as_ref().map(|pad| pad.entity_id.clone()))
		.or_else(|| crate::navigation::entity_id(&navigation.current()))
	else {
		return;
	};
	jot.pad.set(None);
	jot.focus.set(None);
	let target = match (&entry, navigation.current()) {
		(Some(entry), _) => {
			session.register_memory.hand_over_entry(&entity_id, entry);
			routes::Accounts::for_account(entity_id, Some(entry.account.clone()))
		}
		(None, Route::Accounts(active)) if active.entity_id == entity_id => active,
		(None, _) => routes::Accounts::new(entity_id),
	};
	navigation.navigate(target.with_sheet("add"));
}

/// Adds the note's entry, then says so with Undo.
fn add(session: &Session, navigation: &Navigation, accounts: BudgetAccounts, entry: HandOver) {
	let jot = session.jot.clone();
	let Some(pad) = jot.pad.get_untracked() else {
		return;
	};
	if pad.busy {
		return;
	}
	let AccountsState::Ready(list) = accounts.state() else {
		return;
	};
	let Some(account) = list
		.iter()
		.find(|account| account.id.as_deref() == Some(entry.account.as_str()))
		.cloned()
	else {
		return;
	};
	let (has_categories, category) = jot.facts.with_untracked(|facts| {
		let month = facts.as_ref().and_then(|facts| facts.month.as_ref());
		let category = month.and_then(|month| {
			let id = entry.category.as_deref()?;
			month
				.envelopes
				.iter()
				.find(|row| row.envelope.id.as_deref() == Some(id))
				.map(|row| row.envelope.name.clone())
		});
		(
			month.is_some_and(|month| !month.envelopes.is_empty()),
			category,
		)
	});
	let input = match hand_over_input(&entry, &account, has_categories) {
		Ok(input) => input,
		Err(reason) => {
			jot.change(|pad| pad.error = Some(reason));
			return;
		}
	};
	jot.change(|pad| {
		pad.busy = true;
		pad.error = None;
	});
	let session = session.clone();
	let navigation = navigation.clone();
	let generation = pad.generation;
	let entity_id = pad.entity_id.clone();
	tasks::spawn(async move {
		let saved = register::save(&session, generation, input).await;
		let jot = session.jot.clone();
		match saved {
			Ok(view) => {
				let amount = amount_name(entry.minor, &entry.currency);
				let message = match (&category, entry.inflow) {
					(_, true) if account.on_budget => En.jot_added_ready(&amount),
					(Some(category), false) => En.jot_added(&amount, category),
					_ => En.jot_added_plain(&amount),
				};
				let here = matches!(
					navigation.current(),
					Route::Accounts(active) if active.initial_account_id.as_deref() == Some(entry.account.as_str())
				);
				let show = view.transaction.id.clone().filter(|_| !here).map(|id| {
					routes::Accounts {
						txn: Some(id),
						..routes::Accounts::for_account(
							entity_id.clone(),
							Some(entry.account.clone()),
						)
					}
					.into()
				});
				let undo = view.transaction.id.clone().map(|transaction| {
					Undo::Added {
						entity_id: entity_id.clone(),
						transaction,
						amount: amount.clone(),
					}
				});
				// What the model read is added: it is done with.
				if jot
					.pad
					.with_untracked(|pad| pad.as_ref().is_some_and(|pad| pad.reading))
				{
					jot.read.set(None);
				}
				jot.close();
				jot.toast.set(Some(Toast {
					message,
					undo,
					show,
					other: None,
					check: None,
				}));
				changed(&session, &entity_id, accounts);
			}
			Err(_) => {
				jot.change(|pad| {
					pad.busy = false;
					pad.error = Some(En.jot_add_failed().into());
				});
			}
		}
	});
}

/// Takes back what Jot did.
pub(super) fn undo(
	session: &Session,
	navigation: &Navigation,
	accounts: BudgetAccounts,
	undo: Undo,
) {
	let _ = navigation;
	let jot = session.jot.clone();
	jot.toast.set(None);
	let session = session.clone();
	match undo {
		Undo::Tracked { notice } => {
			tasks::spawn(async move {
				let result = session
					.request(move |client, token| {
						let notice = notice.clone();
						async move { client.delete_notice(&token, &notice).await }
					})
					.await;
				let message = match result {
					Ok(_) => En.jot_notice_untracked().into(),
					Err(_) => En.jot_undo_failed().into(),
				};
				session.jot.notices_revision.update(|revision| *revision += 1);
				session.jot.toast.set(Some(Toast {
					message,
					undo: None,
					show: None,
					other: None,
					check: None,
				}));
			});
		}
		Undo::Added {
			entity_id,
			transaction,
			amount,
		} => {
			tasks::spawn(async move {
				let result = session
					.request(move |client, token| {
						let transaction = transaction.clone();
						async move { client.delete_transaction(&token, &transaction).await }
					})
					.await;
				let message = match result {
					Ok(()) => En.jot_undone(&amount),
					Err(_) => En.jot_undo_failed().into(),
				};
				session.jot.toast.set(Some(Toast {
					message,
					undo: None,
					show: None,
					other: None,
					check: None,
				}));
				changed(&session, &entity_id, accounts);
			});
		}
	}
}

/// Money changed: the screens that show it read it again, quietly.
fn changed(session: &Session, entity_id: &str, accounts: BudgetAccounts) {
	session.jot.revision.update(|revision| *revision += 1);
	reload_facts(session, entity_id);
	accounts.refresh(session, entity_id);
}
