//! Choose the source for a book entry.
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::ledger::Journal;
use openbudget_api::ledger::TrialBalance;

use crate::components::calm;
use crate::components::ledger_icons::Icon;
use crate::routes::JournalBank;
use crate::routes::JournalManual;
use crate::routes::JournalReceipt;
use crate::routes::Journals;
use crate::routes::Navigation;
use crate::services::books::wire_date;
use crate::services::budget_accounts::AccountsState;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::session;
use crate::services::tasks;
use crate::theme::FIGURES;
use crate::theme::Hue;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct JournalNew {
	pub entity_id: String,
}

#[cfg(test)]
thread_local! {
	/// Whether a test answers the reads behind the live figures on the
	/// cards. Off by default, so the many tests that pass through this
	/// screen need not reply to them.
	pub(crate) static READS_COUNTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn reads_counts() -> bool {
	#[cfg(test)]
	return READS_COUNTS.get();
	#[cfg(not(test))]
	true
}

/// What each card says about the books right now, so choosing a source
/// starts from what is waiting.
#[derive(Clone, Debug, Default)]
struct Waiting {
	/// The bank's money not in the books yet, and its currency.
	bank: Option<(i64, String)>,
	/// Posted entries read so far that have no receipt.
	receipts: usize,
	/// Drafts read so far, newest first.
	drafts: Vec<Journal>,
}

impl Waiting {
	fn bank_line(&self) -> Option<(String, String)> {
		let (gap, currency) = self.bank.as_ref()?;
		let figure = crate::components::balances::budget_amount(gap.abs(), currency);
		Some(match gap {
			0 => (figure, "Every bank line is in the books".to_owned()),
			gap if *gap > 0 => (figure, "at the bank, not booked yet".to_owned()),
			_ => (figure, "booked beyond the bank".to_owned()),
		})
	}

	fn receipt_line(&self) -> Option<(String, String)> {
		(self.receipts > 0).then(|| {
			let words = if self.receipts == 1 {
				"posted entry has no receipt yet"
			} else {
				"posted entries have no receipt yet"
			};
			(self.receipts.to_string(), words.to_owned())
		})
	}

	fn draft_line(&self) -> Option<(String, String)> {
		let count = self.drafts.len();
		(count > 0).then(|| {
			let words = if count == 1 {
				"draft to finish"
			} else {
				"drafts to finish"
			};
			(count.to_string(), words.to_owned())
		})
	}
}

/// A phone's card has room for the figure only, so a count takes its noun
/// with it: "1 draft", "3 missing". Money stands alone.
fn short(figure: &str, words: &str) -> String {
	if figure.parse::<usize>().is_err() {
		return figure.to_owned();
	}
	let noun = if words.contains("draft") {
		if figure == "1" { "draft" } else { "drafts" }
	} else {
		"missing"
	};
	format!("{figure} {noun}")
}

/// What the cards can say from what the app has read: the bank accounts the
/// sidebar shares, today's trial balance, and the entries Book entries kept.
fn waiting(
	bank: &AccountsState,
	report: Option<&TrialBalance>,
	journals: &[Journal],
	receipts: &std::collections::BTreeMap<
		String,
		Vec<openbudget_api::receipt::ReceiptSummary>,
	>,
) -> Waiting {
	let bank = match (bank, report) {
		(AccountsState::Ready(accounts), Some(report))
			if accounts.iter().any(|account| account.ledger_account_id.is_some()) =>
		{
			Some((
				crate::routes::budgets::entity_id::books::index::unbooked(accounts, report),
				report.currency_code.clone(),
			))
		}
		_ => None,
	};
	let receipts = journals
		.iter()
		.filter(|journal| journal.status == "posted" && journal.reversal_of_journal_id.is_none())
		.filter(|journal| {
			journal
				.id
				.as_ref()
				.and_then(|id| receipts.get(id))
				.is_some_and(Vec::is_empty)
		})
		.count();
	let drafts = journals
		.iter()
		.filter(|journal| journal.status == "draft")
		.cloned()
		.collect();
	Waiting {
		bank,
		receipts,
		drafts,
	}
}

/// Read what the cards need and the app does not have yet: the bank
/// accounts, today's trial balance and the first page of entries.
fn read_waiting(
	session: &session::Session,
	navigation: &Navigation,
	entity_id: &str,
	today: Option<chrono::NaiveDate>,
	report: RwSignal<Option<TrialBalance>>,
) {
	BudgetAccounts::for_budget(session, entity_id).ensure(session, navigation, entity_id);
	let state_signal = session.books_memory().for_budget(entity_id);
	let snapshot = state_signal.get_untracked();
	let read_entries = !snapshot.loaded;
	let has_unchecked_receipts = snapshot.journals.iter().any(|j| {
		j.status == "posted"
			&& j.reversal_of_journal_id.is_none()
			&& j.source != "opening"
			&& j.id.as_ref().is_some_and(|id| !snapshot.receipts.contains_key(id))
	});
	if today.is_none() && !read_entries && !has_unchecked_receipts {
		return;
	}
	let session = session.clone();
	let entity = entity_id.to_owned();
	tasks::spawn(async move {
		let result = session
			.request(|client, token| {
				let entity = entity.clone();
				async move {
					// Today's balance needs the budget's own day, known once
					// the budget is.
					let balance = match today {
						Some(today) => client
							.trial_balance(&token, &entity, &wire_date(today))
							.await
							.ok(),
						None => None,
					};
					let entries = if read_entries {
						client.journals(&token, &entity, None).await.ok()
					} else {
						None
					};
					Ok((balance, entries))
				}
			})
			.await;
		if let Ok((balance, entries)) = result {
			if let Some(balance) = balance
				&& balance.entity_id == entity
			{
				let _ = report.try_set(Some(balance));
			}
			if let Some(page) = entries
				&& page.iter().all(|journal| journal.entity_id == entity)
			{
				session.books_memory().offer(&entity, &page);
			}
			// Check receipts for posted entries that haven't been scanned yet so the
			// "Add a receipt" card immediately shows how many posted entries lack one.
			let state_signal = session.books_memory().for_budget(&entity);
			let to_check: Vec<String> = state_signal.with_untracked(|state| {
				state
					.journals
					.iter()
					.filter(|j| {
						j.status == "posted"
							&& j.reversal_of_journal_id.is_none()
							&& j.source != "opening"
					})
					.filter_map(|j| j.id.clone())
					.filter(|id| !state.receipts.contains_key(id))
					.take(10)
					.collect()
			});
			for journal_id in to_check {
				let (entity_copy, jid) = (entity.clone(), journal_id.clone());
				if let Ok(list) = session
					.request(move |client, token| {
						let (entity_copy, jid) = (entity_copy.clone(), jid.clone());
						async move { client.journal_receipts(&token, &entity_copy, &jid).await }
					})
					.await
				{
					state_signal.update(|state| {
						state.receipts.insert(journal_id, list);
					});
				}
			}
		}
	});
}

/// One source on a desk: a tall sticker with its icon, what it does, and
/// the figure of what is waiting for it, so the row answers "where do I
/// start" before anyone reads.
fn source_card(
	hue: Hue,
	icon: Icon,
	name: &str,
	detail: &str,
	live: Option<(String, String)>,
	press: impl Fn() + Send + Sync + 'static,
) -> Element {
	let figure = match live {
		Some((figure, words)) => View()
			.class("gap-0.5")
			.test_id("journal-new-waiting")
			.child(Text(figure).class(FIGURES).class("text-2xl").class(tone_class("text", hue.pen)))
			.child(Text(words).class("text-sm").class(crate::theme::TEXT_INK_2)),
		None => View().class("gap-0.5").child(
			Text("Ready when you are")
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		),
	};
	let face = Pressable(name.to_owned())
		.on_press(press)
		.class("relative h-full min-h-56 w-full justify-between gap-4 p-4")
		.child(
			View()
				.class("gap-3")
				.child(
					View()
						.class("size-12 items-center justify-center rounded-lg border-2")
						.class(crate::theme::BG_PAPER)
						.class(tone_class("border", hue.pen))
						.aria_hidden(true)
						.child(icon.draw("size-6", hue.pen).test_id("plan-button-icon")),
				)
				.child(Text(name.to_owned()).class("text-lg font-semibold").class(crate::theme::LEADING))
				.child(
					Text(detail.to_owned())
						.class("text-sm")
						.class(crate::theme::LEADING)
						.class(crate::theme::TEXT_INK_2),
				),
		)
		.child(
			View()
				.class("flex-row items-end justify-between gap-3")
				.child(figure)
				.child(Icon::Right.draw("size-5 shrink-0", hue.pen).test_id("plan-button-icon")),
		);
	View()
		.class("min-w-0 flex-1")
		.child(crate::components::sketch::tall_sticker(hue, 53 + name.len() as i64, face))
}

#[component]
pub fn Page(route: &JournalNew, navigation: &Navigation) -> Element {
	if let Err(reason) = crate::services::books::access(&route.entity_id) {
		return Text(reason).class("p-4");
	}
	let bank = JournalBank {
		entity_id: route.entity_id.clone(),
	};
	let manual = JournalManual {
		entity_id: route.entity_id.clone(),
	};
	let receipt = JournalReceipt {
		entity_id: route.entity_id.clone(),
		journal_id: None,
	};
	let journals = Journals {
		entity_id: route.entity_id.clone(),
	};
	let open_bank = navigation.clone();
	let open_manual = navigation.clone();
	let open_receipt = navigation.clone();
	let wide = crate::navigation::table_width();

	let session = session::current();
	let report = remember_keyed(&(route.entity_id.clone(), "journal-new-report"), || None);
	let now = match &session {
		Some(session) if reads_counts() => {
			let today = session
				.budget_entity(&route.entity_id)
				.and_then(|entity| crate::services::entity_today(&entity.time_zone));
			// Read once per budget, and again once the budget's own day is
			// known, for today's balance.
			let key = (route.entity_id.clone(), session.generation(), today.is_some(), "journal-new");
			let _started = {
				let session = session.clone();
				let navigation = navigation.clone();
				let entity = route.entity_id.clone();
				remember_keyed(&key, move || {
					read_waiting(&session, &navigation, &entity, today, report);
					true
				})
			};
			let bank = BudgetAccounts::for_budget(session, &route.entity_id).state();
			let state = session.books_memory().for_budget(&route.entity_id).get();
			waiting(&bank, report.get().as_ref(), &state.journals, &state.receipts)
		}
		_ => Waiting::default(),
	};

	let sources = [
		(
			crate::theme::SKY,
			Icon::Accounts,
			"Choose a bank transaction",
			"Book a bank line.",
			now.bank_line(),
		),
		(
			crate::theme::MINT,
			Icon::Camera,
			"Add a receipt",
			"A photo or PDF, read for you.",
			now.receipt_line(),
		),
		(
			crate::theme::GRAPE,
			Icon::Pen,
			"Enter manually",
			"Write each line yourself.",
			now.draft_line(),
		),
	];
	let presses: [Box<dyn Fn() + Send + Sync>; 3] = [
		Box::new(move || open_bank.navigate(bank.clone())),
		Box::new(move || open_receipt.navigate(receipt.clone())),
		Box::new(move || open_manual.navigate(manual.clone())),
	];

	let mut body = View().class("w-full gap-4");
	let mut row = View().class(if wide {
		"w-full flex-row items-stretch gap-4"
	} else {
		"w-full gap-2"
	});
	for ((hue, icon, name, detail, live), press) in sources.into_iter().zip(presses) {
		row = row.child(if wide {
			source_card(hue, icon, name, detail, live, press)
		} else {
			// A phone keeps the short row, with the figure on the right.
			calm::choice_card_in(
				hue,
				icon,
				name,
				detail,
				live.map(|(figure, words)| short(&figure, &words)),
				true,
				press,
			)
		});
	}
	body = body.child(row);

	if !now.drafts.is_empty() {
		body = body.child(
			View()
				.class("w-full gap-2 pt-2")
				.test_id("journal-new-drafts")
				.child(calm::section_heading("Drafts to finish"))
				.child(
					crate::routes::budgets::entity_id::books::journals::index::JournalList(
						now.drafts.iter().take(4).cloned().collect(),
						navigation.clone(),
						route.entity_id.clone(),
					),
				),
		);
	}

	ScrollView().class("min-h-0 h-full w-full flex-1").child(
		calm::column("max-w-[72rem]")
			.class("gap-5")
			.child(calm::page_head(
				Some(calm::back(navigation, "Entries", journals)),
				calm::title_in("New entry", crate::theme::TEAL),
			))
			.child(body),
	)
}

#[cfg(test)]
mod tests {
	use std::collections::BTreeMap;

	use super::*;

	fn journal(id: &str, status: &str) -> Journal {
		serde_json::from_value(serde_json::json!({
			"id": id, "entityId": "e", "date": "2026-12-01T00:00:00.000Z", "reference": "",
			"status": status, "source": "manual",
		}))
		.unwrap()
	}

	#[test]
	fn the_cards_count_what_is_waiting_for_each_source() {
		let journals = vec![
			journal("a", "draft"),
			journal("b", "posted"),
			journal("c", "posted"),
			journal("d", "draft"),
		];
		let mut receipts = BTreeMap::new();
		receipts.insert("b".to_owned(), Vec::new());
		let now = waiting(&AccountsState::Initial, None, &journals, &receipts);
		assert_eq!(now.bank_line(), None, "no figure before the bank is read");
		assert_eq!(
			now.receipt_line(),
			Some(("1".to_owned(), "posted entry has no receipt yet".to_owned())),
			"only entries whose receipts were read and found empty"
		);
		assert_eq!(
			now.draft_line(),
			Some(("2".to_owned(), "drafts to finish".to_owned()))
		);
		assert_eq!(short("2", "drafts to finish"), "2 drafts");
		assert_eq!(short("1", "draft to finish"), "1 draft");
		assert_eq!(short("3", "posted entries have no receipt yet"), "3 missing");
		assert_eq!(short("£835.00", "at the bank, not booked yet"), "£835.00");
		let none = waiting(&AccountsState::Initial, None, &[], &BTreeMap::new());
		assert_eq!((none.receipt_line(), none.draft_line()), (None, None));
	}
}
