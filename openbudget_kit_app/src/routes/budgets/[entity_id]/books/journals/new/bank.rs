//! Select an imported movement and review how it will appear in Books.
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_router::Route;
use openbudget_api::Account;
use openbudget_api::Error;
use openbudget_api::ServerException;
use openbudget_api::TransactionView;
use openbudget_api::ledger::BankJournalSelection;
use openbudget_api::ledger::Journal;
use openbudget_api::ledger::LedgerAccount;

use crate::components::calm;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::journal_editor::frame;
use crate::navigation::return_to;
use crate::routes::Accounts;
use crate::routes::Import;
use crate::routes::JournalDetail;
use crate::routes::JournalManual;
use crate::routes::JournalNew;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::session::{self};
use crate::services::tasks;
use crate::theme;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct JournalBank {
	pub entity_id: String,
}

#[derive(Clone)]
struct Review {
	row: TransactionView,
	categories: Vec<LedgerAccount>,
	category_id: Option<String>,
	journal: Option<Journal>,
	recorded: bool,
}

#[derive(Clone)]
struct Screen {
	route: JournalBank,
	navigation: Navigation,
	session: Session,
	generation: u64,
	budget_accounts: BudgetAccounts,
	accounts: RwSignal<Option<Vec<Account>>>,
	account: RwSignal<Option<Account>>,
	rows: RwSignal<Vec<TransactionView>>,
	cursor: RwSignal<Option<String>>,
	review: RwSignal<Option<Review>>,
	busy: RwSignal<bool>,
	status: RwSignal<Option<&'static str>>,
	/// What the bank holds beyond the books for the open account, read once
	/// its register turns out to have nothing waiting.
	gap: RwSignal<Option<i64>>,
}

impl Screen {
	fn is_current(&self) -> bool {
		self.busy.try_get_untracked().is_some()
			&& self.navigation.current() == self.route.clone().into()
	}

	fn begin(&self) -> bool {
		if !self.is_current()
			|| self.session.generation() != self.generation
			|| self.busy.get_untracked()
		{
			return false;
		}

		self.status.set(None);
		self.busy.set(true);
		true
	}

	fn finish(&self) -> bool {
		if !self.is_current() {
			return false;
		}

		if self.session.generation() != self.generation {
			if !self.session.is_signed_in() {
				crate::navigation::session_ended(&self.navigation, &self.session, Login);
			}
			return false;
		}

		self.busy.set(false);
		true
	}

	fn load_accounts(&self) {
		if !self.begin() {
			return;
		}

		let screen = self.clone();
		let entity = self.route.entity_id.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let entity = entity.clone();
					async move { client.list_accounts(&token, &entity).await }
				})
				.await;

			if !screen.finish() {
				return;
			}

			match result {
				Ok(accounts) if accounts.iter().all(|account| account.entity_id == entity) => {
					screen.budget_accounts.publish(accounts.clone());
					let bank: Vec<Account> = accounts.into_iter().filter(bank_register).collect();
					// With one bank account there is nothing to choose: go
					// straight to its transactions.
					let only = (bank.len() == 1).then(|| bank[0].clone());
					screen.accounts.set(Some(bank));
					if let Some(only) = only {
						screen.select_account(only);
					}
				}
				_ => {
					screen
						.status
						.set(Some("Could not load bank accounts. Try again."))
				}
			}
		});
	}

	fn select_account(&self, account: Account) {
		if !self.is_current() || self.busy.get_untracked() {
			return;
		}

		self.account.set(Some(account));
		self.rows.set(Vec::new());
		self.cursor.set(None);
		self.load_rows(false);
	}

	fn load_rows(&self, more: bool) {
		let Some(account_id) = self.account.get_untracked().and_then(|account| account.id) else {
			return;
		};

		if !self.begin() {
			return;
		}

		let cursor = if more {
			self.cursor.get_untracked()
		} else {
			None
		};
		let screen = self.clone();
		let entity = self.route.entity_id.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let (entity, account_id, cursor) =
						(entity.clone(), account_id.clone(), cursor.clone());
					async move {
						client
							.bank_transactions(&token, &entity, &account_id, cursor.as_deref())
							.await
					}
				})
				.await;

			if !screen.finish() {
				return;
			}

			match result {
				Ok(page)
					if page.items.iter().all(|row| {
						row.transaction.id.is_some() && row.transaction.account_id == account_id
					}) && (cursor.is_none() || page.next_cursor != cursor) =>
				{
					let nothing = !more && page.items.is_empty() && page.next_cursor.is_none();
					if more {
						screen.rows.update(|rows| rows.extend(page.items));
					} else {
						screen.rows.set(page.items);
					}
					screen.cursor.set(page.next_cursor);
					if nothing {
						screen.load_gap();
					}
				}
				_ => {
					screen
						.status
						.set(Some("Could not load imported transactions. Try again."))
				}
			}
		});
	}

	/// Reads today's trial balance to say how much the bank holds that the
	/// books don't, so an empty register never contradicts the "to book"
	/// figure on Books.
	fn load_gap(&self) {
		let Some(account) = self.account.get_untracked() else {
			return;
		};
		let Some(ledger) = account.ledger_account_id.clone() else {
			return;
		};
		let entity = self.route.entity_id.clone();
		let zone = self
			.session
			.budget_entity(&entity)
			.map(|entity| entity.time_zone)
			.unwrap_or_else(|| "UTC".to_owned());
		let Some(today) = crate::services::entity_today(&zone) else {
			return;
		};
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let entity = entity.clone();
					async move {
						client
							.trial_balance(&token, &entity, &crate::services::books::wire_date(today))
							.await
					}
				})
				.await;
			if !screen.is_current() {
				return;
			}
			if let Ok(report) = result
				&& report.entity_id == screen.route.entity_id
				&& report.currency_code == account.currency_code
			{
				let booked = report
					.rows
					.iter()
					.find(|row| row.ledger_account_id == ledger)
					.map_or(0, |row| row.debit_minor - row.credit_minor);
				let _ = screen.gap.try_set(Some(account.balance_minor - booked));
			}
		});
	}

	fn resolve(&self, row: TransactionView, category_id: Option<String>) {
		let Some(transaction_id) = row.transaction.id.clone() else {
			return;
		};

		if !self.begin() {
			return;
		}

		let screen = self.clone();
		let entity = self.route.entity_id.clone();
		let account_id = row.transaction.account_id.clone();
		let revision = row.transaction.revision;
		let recording = category_id.is_some();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let (entity, account_id, transaction_id, category_id) = (
						entity.clone(),
						account_id.clone(),
						transaction_id.clone(),
						category_id.clone(),
					);
					async move {
						let selection = BankJournalSelection {
							entity_id: &entity,
							account_id: &account_id,
							transaction_id: &transaction_id,
							revision,
							category_id: category_id.as_deref(),
						};
						let journal = client.bank_journal(&token, &selection).await?;
						match &journal {
							Some(journal)
								if journal.entity_id != entity || journal.id.is_none() =>
							{
								return Err(Error::InvalidPayload);
							}
							None if recording => return Err(Error::InvalidPayload),
							_ => {}
						}
						let categories = if journal.is_none() {
							client.ledger_accounts(&token, &entity).await?
						} else {
							Vec::new()
						};
						Ok((journal, categories))
					}
				})
				.await;

			if !screen.finish() {
				return;
			}

			match result {
				Ok((journal, mut categories)) => {
					let current_coding = row
						.lines
						.first()
						.and_then(|line| line.ledger_account_id.as_ref());
					categories.retain(|category| {
						category.entity_id == entity
							&& category.id.is_some()
							&& category.system_role.is_none()
							&& matches!(category.account_type.as_str(), "expense" | "income")
							&& category
								.currency_code
								.as_ref()
								.is_none_or(|code| code == &row.account_currency_code)
							&& current_coding.is_none_or(|id| category.id.as_ref() == Some(id))
					});
					screen.review.set(Some(Review {
						row: row.clone(),
						categories,
						category_id: current_coding.cloned(),
						journal,
						recorded: recording,
					}));
				}
				Err(ref error) if crate::services::books::refusal(error).is_some() => {
					screen.status.set(crate::services::books::refusal(error))
				}
				Err(SessionError::Request(Error::Server {
					exception: Some(ServerException::Validation),
					..
				})) => {
					screen.status.set(Some("This transaction or category needs separate review. Check its currency, coding and book period."));
				}
				Err(SessionError::Request(Error::Server {
					exception: Some(ServerException::NotFound | ServerException::Forbidden),
					..
				})) => {
					screen.status.set(Some(
						"This transaction is no longer available in this register.",
					));
				}
				Err(_) => {
					screen.status.set(Some(if recording {
						"Could not confirm the book entry. Select Record again to check or retry."
					} else {
						"Could not check this transaction. Select it again to retry."
					}))
				}
			}
		});
	}
}

fn bank_register(account: &Account) -> bool {
	account.id.is_some()
		&& account.balance_source == "transactions"
		&& matches!(account.kind.as_str(), "checking" | "savings" | "creditCard")
}

fn title(row: &TransactionView) -> &str {
	row.payee_name
		.as_deref()
		.filter(|name| !name.is_empty())
		.or_else(|| {
			row.transaction
				.description
				.as_deref()
				.filter(|name| !name.is_empty())
		})
		.unwrap_or("Bank transaction")
}

fn date(row: &TransactionView) -> String {
	crate::components::calm_forms::display_date(&row.transaction.date)
}

fn amount(row: &TransactionView) -> String {
	openbudget_money::format_minor_for_code(
		row.transaction.amount_minor,
		&row.account_currency_code,
	)
}

/// How many lines wait, how many look booked by hand and how many are
/// booked, in words.
fn waiting_words(waiting: usize, likely: usize, booked: usize) -> String {
	let lines = |count: usize| if count == 1 { "1 line".to_owned() } else { format!("{count} lines") };
	let mut parts = Vec::new();
	if waiting > 0 {
		parts.push(format!("{} to book", lines(waiting)));
	}
	if likely > 0 {
		parts.push(format!("{likely} probably booked by hand"));
	}
	if booked > 0 {
		parts.push(format!("{booked} already in the books"));
	}
	if waiting == 0 && likely == 0 {
		return format!("Every line here is in the books ({})", lines(booked));
	}
	parts.join(", ")
}

/// What a bank line's tag says, in the hue it wears.
#[derive(Clone, Copy, PartialEq)]
enum Standing {
	Waiting,
	Likely,
	Booked,
}

/// One bank line: who and when on the left, then the money with a sign for
/// money in (never a minus), and a tag saying whether it still needs booking.
fn bank_line(screen: &Screen, row: TransactionView, standing: Standing, busy: bool) -> Element {
	use leptoskit_skribble::ink::tone_class;
	let label = title(&row).to_owned();
	let money_in = row.transaction.amount_minor > 0;
	let raw = openbudget_money::format_minor_for_code(
		row.transaction.amount_minor.saturating_abs(),
		&row.account_currency_code,
	);
	let figure = if money_in {
		format!("+{raw}")
	} else if row.transaction.amount_minor < 0 {
		format!("−{raw}")
	} else {
		raw
	};
	let (hue, tag) = match standing {
		Standing::Booked => (theme::MINT, "✓ Booked".to_owned()),
		Standing::Likely => (
			theme::SKY,
			format!("≈ {}", row.suggested_journal_reference.as_deref().unwrap_or("an entry")),
		),
		Standing::Waiting => (theme::TEAL, "Book →".to_owned()),
	};
	// A line that waits reads as the action it is: a drawn button in the
	// Books hue. The others are tags that say where the line stands.
	let (fill, edge) = match standing {
		Standing::Waiting => (theme::BG_PAPER.to_owned(), "border-2"),
		_ => (tone_class("bg", hue.wash), "border"),
	};
	let action = screen.clone();
	Pressable(label.clone())
		.aria_description(format!(
			"{}, {}, {}",
			if money_in { format!("{figure} in") } else { format!("{figure} out") },
			date(&row),
			match standing {
				Standing::Booked => "already in the books".to_owned(),
				Standing::Likely => format!(
					"probably booked by hand as {}",
					row.suggested_journal_reference.as_deref().unwrap_or("another entry")
				),
				Standing::Waiting => "waiting to book".to_owned(),
			}
		))
		.class("relative min-h-12 flex-row items-center gap-3 rounded-lg px-2 py-2")
		.class(crate::theme::HOVER_BG_MIST)
		.child(crate::components::calm::row_rule(crate::components::calm::Rule::Light))
		.child(
			View()
				.class("min-w-0 flex-1 gap-0.5")
				// A description wraps rather than lose its end on a phone.
				.child(Text(label).class("text-base font-semibold"))
				.child(
					Text(date(&row))
						.class("text-sm tabular-nums")
						.class(crate::theme::TEXT_INK_2),
				),
		)
		.child(
			View().class("shrink-0 items-end pr-1 min-[600px]:w-28").child(
				Text(figure)
					.class(theme::FIGURES)
					.class("text-base")
					.class(tone_class("text", if money_in { theme::FUNDED_PEN } else { theme::INK })),
			),
		)
		.child(
			View()
				.class("min-w-[4.5rem] shrink-0 items-center justify-center rounded-md px-2 py-1 min-[600px]:min-w-[5.75rem]")
				.class(edge)
				.class(fill)
				.class(tone_class("border", hue.pen))
				.aria_hidden(true)
				.child(
					Text(tag)
						.class("text-[0.8125rem] font-bold")
						.class(tone_class(
							"text",
							match standing {
								Standing::Booked => theme::MINT.pen,
								Standing::Likely => theme::SKY.pen,
								Standing::Waiting => theme::TEAL.pen,
							},
						)),
				),
		)
		.enabled(!busy)
		.on_press(move || action.resolve(row.clone(), None))
}

fn category_label(category: &LedgerAccount, money_in: bool) -> &'static str {
	match (category.account_type.as_str(), money_in) {
		("expense", true) => "Expense refund",
		("expense", false) => "Expense",
		(_, true) => "Income",
		(_, false) => "Income refund",
	}
}

fn review_view(screen: &Screen, review: Review, busy: bool) -> Element {
	let row = review.row;
	let money_in = row.transaction.amount_minor > 0;
	let mut body = View().class("gap-3").child(
		View()
			.class("gap-2")
			.child(calm::section_heading(title(&row)))
			.child(Text(row.account_name.clone()))
			.child(Text(date(&row)))
			.child(
				Text(format!("{} {}", amount(&row), row.account_currency_code))
					.class(theme::FIGURES),
			),
	);

	if let Some(journal) = review.journal {
		let Some(journal_id) = journal.id else {
			return body;
		};
		let detail = JournalDetail {
			entity_id: screen.route.entity_id.clone(),
			journal_id,
		};
		let navigation = screen.navigation.clone();
		let status = if journal.status == "reversed" {
			"The book entry for this transaction was reversed."
		} else if review.recorded {
			"Book entry recorded."
		} else {
			"This transaction already has a book entry."
		};
		let action = if review.recorded {
			"View book entry"
		} else {
			"View existing book entry"
		};
		return body.child(Text(status)).child(
			calm::navigation_row(action).on_press(move || navigation.navigate(detail.clone())),
		);
	}

	if let (Some(journal_id), Some(reference)) =
		(row.suggested_journal_id.clone(), row.suggested_journal_reference.clone())
	{
		let navigation = screen.navigation.clone();
		let detail = JournalDetail {
			entity_id: screen.route.entity_id.clone(),
			journal_id,
		};
		body = body
			.child(
				Text(format!(
					"{reference} was booked by hand with the same amount on this account. If it is this line, booking it again counts the money twice."
				))
				.test_id("bank-likely-booked")
				.class("text-sm"),
			)
			.child(
				calm::navigation_row(format!("Open {reference}"))
					.on_press(move || navigation.navigate(detail.clone())),
			);
	}

	if review.categories.is_empty() {
		return body.child(Text(
			"There is no available income or expense category for this transaction.",
		));
	}

	body = body
		.child(calm::section_heading("How should this appear in Books?"))
		.child(Text(
			"Record income, expenses and refunds here. Transfers need separate review.",
		));
	for category in &review.categories {
		let id = category.id.clone();
		let selected = id == review.category_id;
		let treatment = category_label(category, money_in);
		let label = format!("{treatment} · {}", category.name);
		let label = if selected {
			format!("Selected · {label}")
		} else {
			label
		};
		let state = screen.review;
		body = body.child(
			calm::navigation_row(label)
				.enabled(!busy)
				.on_press(move || {
					state.update(|review| {
						if let Some(review) = review {
							review.category_id.clone_from(&id);
						}
					});
				}),
		);
	}

	if let Some(category) = review
		.categories
		.iter()
		.find(|category| category.id == review.category_id)
	{
		let direction = if money_in { "Money in" } else { "Money out" };
		let action = screen.clone();
		let category_id = category.id.clone();
		body = body
			.child(Text(format!(
				"{direction} from the register will appear under {}. The register balance stays the same.",
				category.name
			)))
			.child(
				SketchPrimary("Record in Books")
					.enabled(!busy)
					.on_press(move || {
						action.resolve(row.clone(), category_id.clone());
					}),
			);
	}

	body
}

fn register_view(screen: &Screen, account: &Account, busy: bool) -> Element {
	use leptoskit_skribble::ink::tone_class;
	let rows = screen.rows.get();
	let empty = rows.is_empty();
	let wide = crate::navigation::table_width();
	let balance = openbudget_money::format_minor_for_code(account.balance_minor, &account.currency_code);
	let lead = if empty {
		format!("{balance} at the bank.")
	} else {
		format!("{balance} at the bank. Pick a line waiting to book to put it in the books.")
	};
	let (booked, rest): (Vec<_>, Vec<_>) =
		rows.into_iter().partition(|row| row.booked_journal_id.is_some());
	let (likely, waiting): (Vec<_>, Vec<_>) =
		rest.into_iter().partition(|row| row.suggested_journal_id.is_some());
	let mut body = View().class("gap-3");
	if let Some(accounts) = screen.accounts.get()
		&& accounts.len() > 1
	{
		body = body.child(
			View()
				.role(Role::Group)
				.aria_label("Bank accounts")
				.class("flex-row flex-wrap items-center gap-2")
				.children(accounts.into_iter().map(|item| {
					let selected = item.id == account.id;
					let switcher = screen.clone();
					let balance_short = openbudget_money::format_minor_for_code(
						item.balance_minor,
						&item.currency_code,
					);
					let label = format!("{} · {balance_short}", item.name);
					crate::components::ledger_layout::chip(
						&label,
						format!("{}, {balance_short}", item.name),
						selected,
						None,
					)
					.on_press(move || {
						if !selected && !busy {
							switcher.select_account(item.clone());
						}
					})
				})),
		);
	}
	if !waiting.is_empty() || !likely.is_empty() || !booked.is_empty() {
		body = body.child(
			View()
				.class("w-full gap-1.5 rounded-lg border-2 px-4 py-3")
				.class(tone_class("border", theme::TEAL.pen))
				.class(tone_class("bg", theme::TEAL.wash))
				.child(
					View()
						.class("flex-row flex-wrap items-center justify-between gap-x-4 gap-y-1")
						.child(calm::section_heading(&account.name))
						.child(
							Text(waiting_words(waiting.len(), likely.len(), booked.len()))
								.test_id("bank-lines-count")
								.class("text-sm font-bold")
								.class(tone_class("text", theme::TEAL.pen)),
						),
				)
				.child(
					Text(lead)
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2),
				),
		);
	} else {
		body = body
			.child(calm::section_heading(&account.name))
			.child(
				Text(lead)
					.class("text-base")
					.class(crate::theme::TEXT_INK_2),
			);
	}

	if empty && !busy && screen.status.get().is_none() {
		let importer = screen.navigation.clone();
		let import = Import {
			entity_id: screen.route.entity_id.clone(),
		};
		let writer = screen.navigation.clone();
		let manual = JournalManual {
			entity_id: screen.route.entity_id.clone(),
		};
		let money = |minor: i64| openbudget_money::format_minor_for_code(minor, &account.currency_code);
		let (headline, words) = match screen.gap.get() {
			Some(gap) if gap != 0 => (
				if gap > 0 {
					format!("{} at the bank isn't in the books yet", money(gap))
				} else {
					format!("The books show {} more than the bank", money(-gap))
				},
				"Import the statement to book each line, or enter the difference by hand.".to_owned(),
			),
			Some(_) => (
				"The books match the bank".to_owned(),
				"Nothing is waiting to be booked. New lines you import from this account's statement show up here.".to_owned(),
			),
			None => (
				"Nothing from the bank is waiting".to_owned(),
				"Lines you import from this account's statement show up here, ready to book. If the bank shows money the books don't, import the statement or enter it by hand.".to_owned(),
			),
		};
		// The sum behind the gap, laid out as one: bank less books.
		let sum = screen.gap.get().filter(|gap| *gap != 0).map(|gap| {
			let figure = |label: &str, minor: i64, strong: bool| {
				View()
					.class("min-w-[7rem] gap-0.5")
					.child(
						Text(label.to_owned())
							.class("text-[0.8125rem] font-bold tracking-wider")
							.class(crate::theme::TEXT_INK_2),
					)
					.child(
						Text(money(minor))
							.class(theme::FIGURES)
							.class(if strong { "text-xl font-bold" } else { "text-xl" }),
					)
			};
			let sign = |symbol: &str| {
				Text(symbol.to_owned())
					.aria_hidden(true)
					// A phone stacks the three figures, so the signs step aside.
					.class("pb-0.5 text-xl max-[599px]:hidden")
					.class(crate::theme::TEXT_INK_3)
			};
			View()
				.test_id("bank-gap-sum")
				.aria_label(format!(
					"The bank holds {}, the books show {}, so {} {}.",
					money(account.balance_minor),
					money(account.balance_minor - gap),
					money(gap.abs()),
					if gap > 0 { "is still to book" } else { "is booked beyond the bank" }
				))
				.class("gap-2 min-[600px]:flex-row min-[600px]:flex-wrap min-[600px]:items-end min-[600px]:gap-x-4")
				.child(figure("AT THE BANK", account.balance_minor, false).aria_hidden(true))
				.child(sign("−"))
				.child(figure("IN THE BOOKS", account.balance_minor - gap, false).aria_hidden(true))
				.child(sign("="))
				.child(
					figure(if gap > 0 { "TO BOOK" } else { "OVER THE BANK" }, gap.abs(), true)
						.aria_hidden(true),
				)
		});
		let card = View()
			.class("gap-3 px-5 py-4")
			.child(Text(headline).class("text-lg font-semibold"))
			.children(sum)
			.child(Text(words).class("text-base"))
			.child(
				View()
					.class("flex-row flex-wrap gap-3")
					.child(
						SketchPrimary("Import a bank CSV")
							.class("min-w-[12rem] flex-1")
							.on_press(move || importer.navigate(import.clone())),
					)
					.child(
						SketchButton("Enter it by hand")
							.class("min-w-[12rem] flex-1")
							.on_press(move || writer.navigate(manual.clone())),
					),
			);
		body = body.child(
			View().class("w-full max-w-[44rem]").child(
				crate::components::sketch::sticker(theme::hue_for(&account.name), 211, card)
					.test_id("bank-nothing-waiting"),
			),
		);
	}

	// The lines still to book come first; those already in the books follow,
	// quieter, each still opening its entry.
	// Lines that match an entry booked by hand sit apart, so nobody books
	// the same money twice without looking.
	for (heading, note, group, standing) in [
		("Waiting to book", None, waiting, Standing::Waiting),
		(
			"Looks already booked",
			Some("Same amount on this account within a week. Check it before booking the line."),
			likely,
			Standing::Likely,
		),
		("Already in the books", None, booked, Standing::Booked),
	] {
		if group.is_empty() {
			continue;
		}
		let header = wide.then(|| {
			View()
				.role(Role::Row)
				.aria_hidden(true)
				.class("relative min-h-9 flex-row items-center gap-3 rounded-md px-2")
				.class(crate::theme::BG_MIST)
				.child(crate::components::ledger_layout::column(
					"Description",
					"min-w-0 flex-1",
					false,
				))
				.child(crate::components::ledger_layout::column(
					"Amount",
					"w-28 shrink-0",
					true,
				))
				.child(crate::components::ledger_layout::column(
					"Action",
					"w-[5.75rem] shrink-0 items-center",
					false,
				))
		});
		let mut list = View()
			.role(Role::List)
			.aria_label(heading)
			.class("w-full gap-1 pt-3")
			.child(calm::section_heading(heading))
			.children(note.map(|note| {
				Text(note)
					.class("pb-1 text-sm")
					.class(crate::theme::TEXT_INK_2)
			}))
			.children(header);
		for row in group {
			list = list.child(View().role(Role::ListItem).child(bank_line(screen, row, standing, busy)));
		}
		body = body.child(list);
	}

	if screen.cursor.get().is_some() {
		let action = screen.clone();
		body = body.child(
			calm::action("Load more")
				.enabled(!busy)
				.on_press(move || action.load_rows(true)),
		);
	} else if empty && screen.status.get().is_some() {
		let action = screen.clone();
		body = body.child(
			SketchButton("Reload transactions")
				.enabled(!busy)
				.on_press(move || action.load_rows(false)),
		);
	}

	body
}

fn accounts_view(screen: &Screen, busy: bool) -> Element {
	let Some(accounts) = screen.accounts.get() else {
		if busy {
			return View();
		}
		let retry = screen.clone();
		return SketchButton("Reload accounts")
			.enabled(!busy)
			.on_press(move || retry.load_accounts());
	};
	let mut body = View().class("gap-3");

	if accounts.is_empty() {
		let navigation = screen.navigation.clone();
		let route = Accounts::for_account(screen.route.entity_id.clone(), None);
		return body
			.child(Text(
				"Add a checking, savings or credit card account before importing bank transactions.",
			))
			.child(
				calm::navigation_row("Go to accounts")
					.on_press(move || navigation.navigate(route.clone())),
			);
	}

	body = body
		.child(calm::section_heading("Choose a bank account"))
		.child(
			Text("Pick the account the money moved in. Its transactions that aren't in the books yet come next.")
				.class("text-base")
				.class(crate::theme::TEXT_INK_2),
		);
	for account in accounts {
		let action = screen.clone();
		let detail = format!(
			"{} · {}",
			calm::account_kind_name(&account.kind),
			account.currency_code
		);
		let figure = openbudget_money::format_minor_for_code(account.balance_minor, &account.currency_code);
		let name = account.name.clone();
		body = body.child(
			calm::choice_card(
				crate::components::ledger_icons::Icon::Accounts,
				&name,
				&detail,
				Some(figure),
				!busy,
				move || action.select_account(account.clone()),
			),
		);
	}

	body
}

#[component]
pub fn Page(route: &JournalBank, navigation: &Navigation) -> Element {
	if let Err(reason) = crate::services::books::access(&route.entity_id) {
		return Text(reason).class("p-4");
	}
	let parent = JournalNew {
		entity_id: route.entity_id.clone(),
	};
	let fallback = |body| {
		let navigation = navigation.clone();
		let parent = parent.clone();
		frame("Bank lines", body, true, move || {
			return_to(&navigation, parent.clone())
		})
	};
	let Some(session) = session::current() else {
		return fallback(Text(session::unavailable_message()));
	};

	if !session.is_signed_in() {
		let navigation = navigation.clone();
		return fallback(
			View()
				.child(Text("Sign in to choose a bank transaction."))
				.child(SketchButton("Sign in").on_press(move || navigation.replace(Login))),
		);
	}

	let generation = session.generation();
	let key = (&route.entity_id, generation);
	let screen = Screen {
		route: route.clone(),
		navigation: navigation.clone(),
		budget_accounts: BudgetAccounts::for_budget(&session, &route.entity_id),
		session,
		generation,
		accounts: remember_keyed(&key, || None),
		account: remember_keyed(&key, || None),
		rows: remember_keyed(&key, Vec::new),
		cursor: remember_keyed(&key, || None),
		review: remember_keyed(&key, || None),
		busy: remember_keyed(&key, || false),
		status: remember_keyed(&key, || None),
		gap: remember_keyed(&key, || None),
	};
	let init = screen.clone();
	let _started = remember_keyed(&key, move || {
		init.load_accounts();
		true
	});
	let busy = screen.busy.get();
	let review = screen.review.get();
	let account = screen.account.get();
	let back = screen.clone();
	let body = match (review, account) {
		(Some(review), _) => review_view(&screen, review, busy),
		(None, Some(account)) => register_view(&screen, &account, busy),
		(None, None) => accounts_view(&screen, busy),
	};
	let mut content = View().class("gap-4");

	if busy {
		content = content.child(calm::status("Loading…"));
	}

	if let Some(message) = screen.status.get() {
		content = content.child(Text(message).role(Role::Status));
	}

	frame("Bank lines", content.child(body), !busy, move || {
		back.status.set(None);
		if back.review.get_untracked().is_some() {
			back.review.set(None);
		} else if back.account.get_untracked().is_some()
			&& back.accounts.get_untracked().is_some_and(|accounts| accounts.len() > 1)
		{
			back.account.set(None);
		} else {
			return_to(&back.navigation, parent.clone());
		}
	})
}

#[cfg(test)]
mod line_tests {
	use super::waiting_words;

	#[test]
	fn the_count_says_what_waits_and_what_is_booked() {
		assert_eq!(waiting_words(1, 0, 0), "1 line to book");
		assert_eq!(waiting_words(3, 0, 2), "3 lines to book, 2 already in the books");
		assert_eq!(
			waiting_words(4, 8, 1),
			"4 lines to book, 8 probably booked by hand, 1 already in the books"
		);
		assert_eq!(waiting_words(0, 2, 0), "2 probably booked by hand");
		assert_eq!(waiting_words(0, 0, 1), "Every line here is in the books (1 line)");
	}
}
