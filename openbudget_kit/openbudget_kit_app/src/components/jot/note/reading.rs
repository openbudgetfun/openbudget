//! The notes for a read by the model: the first-time disclosure, the
//! reading, what was found, and each reason it could not be read.
//!
//! What the model sends back is data. It reaches the screen only through
//! these fixed shapes: its amounts and dates as the add note's blanks, its
//! names as plain words in them, its rows as a CSV for the import review.
//! Its proposed actions are a closed set, each matched here; nothing it
//! writes becomes markup, a link or an action of its own.

use openbudget_intake::Change;
use openbudget_intake::Direction;
use openbudget_intake::Kind as Found;
use openbudget_intake::PartyRole;
use openbudget_intake::RowStatus;
use openbudget_intake::TransactionSource;
use openbudget_intake::sentence::Entry;
use openbudget_intake::sentence::Flow;
use openbudget_intake::sentence::Payee;
use openbudget_intake::sentence::Unsure;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::currency_for_code;

use super::Act;
use super::Budget;
use super::Button;
use super::Edits;
use super::Kind;
use super::Note;
use crate::components::account_register;
use crate::components::account_register::AccountHandOver;
use crate::components::jot::ReadState;
use crate::services::reader::Intake;
use crate::services::reader::Material;
use crate::services::reader::MediaType;
use crate::services::reader::Refusal;

/// The longest name from a read that is shown, in characters.
const MAX_NAME: usize = 60;

/// The note for a read of `material` that stands at `state`.
pub(crate) fn note(
	material: &Material,
	state: &ReadState,
	edits: &Edits,
	budget: &Budget<'_>,
) -> Note {
	match state {
		ReadState::Checking | ReadState::Reading => reading(material),
		ReadState::Asking => disclosure(),
		ReadState::Read(intake) => read(material, intake, edits, budget),
		ReadState::Refused(refusal) => refused(*refusal),
	}
}

fn disclosure() -> Note {
	Note::new(Kind::Consent, En.jot_label_disclosure())
		.words(En.jot_disclosure())
		.line(En.jot_disclosure_model())
		.line(En.jot_disclosure_typed())
		.primary(Button::new(En.jot_read_it(), Act::Consent))
		.quiet(Button::new(En.jot_add_it_by_hand(), Act::Form(None)))
		.quiet(Button::new(En.jot_not_now(), Act::StopRead))
}

fn reading(material: &Material) -> Note {
	let (words, wait) = match material {
		Material::Text(_) => (En.jot_reading_text(), En.jot_reading_wait()),
		Material::File {
			mime: MediaType::Pdf,
			..
		} => (En.jot_reading_pdf(), En.jot_reading_wait_long()),
		Material::File { .. } => (En.jot_reading_photo(), En.jot_reading_wait()),
	};
	Note::new(Kind::Working, En.jot_label_reading())
		.words(words)
		.line(wait)
		.primary(Button::new(En.jot_carry_on(), Act::Close))
		.quiet(Button::new(En.jot_stop(), Act::StopRead))
}

fn refused(refusal: Refusal) -> Note {
	let note = Note::new(Kind::Cant, En.jot_label_not_read());
	let by_hand = Button::new(En.jot_add_it_by_hand(), Act::Form(None));
	let again = Button::new(En.jot_try_again(), Act::ReadAgain);
	match refusal {
		Refusal::NotOn => {
			note.words(En.jot_refused_not_on())
				.line(En.jot_refused_local_still_works())
				.quiet(by_hand)
		}
		Refusal::NoPlan => {
			note.words(En.jot_refused_no_plan())
				.line(En.jot_refused_local_still_works())
				.quiet(by_hand)
		}
		Refusal::OwnKey => {
			note.words(En.jot_refused_own_key())
				.line(En.jot_refused_local_still_works())
				.quiet(by_hand)
		}
		Refusal::UsedUp => {
			note.words(En.jot_refused_used_up())
				.line(En.jot_refused_used_up_then())
				.quiet(by_hand)
		}
		Refusal::TooLarge => {
			note.words(En.jot_refused_too_large())
				.line(En.jot_refused_too_large_then())
				.quiet(by_hand)
		}
		Refusal::CantRead => {
			note.words(En.jot_refused_cant_read())
				.line(En.jot_refused_cant_read_then())
				.quiet(by_hand)
		}
		Refusal::Busy => {
			note.words(En.jot_refused_busy())
				.line(En.jot_refused_try_later())
				.quiet(again)
				.quiet(by_hand)
		}
		Refusal::Expired => {
			note.words(En.jot_refused_expired())
				.line(En.jot_refused_expired_then())
				.quiet(again)
				.quiet(by_hand)
		}
		Refusal::SignedOut => note.words(En.jot_refused_signed_out()).quiet(by_hand),
		Refusal::Failed => {
			note.words(En.jot_refused_failed())
				.line(En.jot_refused_try_later())
				.quiet(again)
				.quiet(by_hand)
		}
	}
}

/// What the read means here, by the one action it proposes that the app
/// can take. The match over [`Change`] is the closed set.
fn read(material: &Material, intake: &Intake, edits: &Edits, budget: &Budget<'_>) -> Note {
	let mut also = Vec::new();
	let mut rows = false;
	let mut total = None;
	for action in &intake.actions {
		match &action.change {
			Change::AddTransactions {
				source: TransactionSource::PostedRows,
				..
			} => rows = true,
			Change::AddTransactions {
				source: TransactionSource::DocumentTotal,
				..
			} => total = total.or(Some(Flow::Out)),
			Change::AddTransactions {
				source: TransactionSource::RefundTotal,
				..
			} => total = Some(Flow::In),
			Change::CreateRecurringBill { .. } => also.push(En.jot_read_bill()),
			Change::AddTaxDeadlineReminder { .. } => also.push(En.jot_read_reminder()),
			Change::AddAccountOrWallet { .. }
			| Change::SetUpAccount { .. }
			| Change::UpdateAccount { .. }
			| Change::AddCharge { .. } => also.push(En.jot_read_account()),
			Change::Nothing {} => {}
		}
	}
	also.dedup();
	if (rows || intake.kind.has_statement_rows())
		&& let Some(statement) = statement(intake)
	{
		return review(statement);
	}
	if let Some(mut note) = account(material, intake, budget) {
		note.label = label(material).into();
		return note;
	}
	if let Some(entry) = spending(intake, total, budget) {
		let mut note = super::entry(&entry, edits, budget);
		if matches!(note.kind, Kind::Add | Kind::Question) {
			note.label = label(material).into();
		}
		return note;
	}
	let mut note = Note::new(Kind::Cant, En.jot_label_read_nothing()).words(
		if intake.kind == Found::NotFinancial {
			En.jot_read_not_financial()
		} else {
			En.jot_read_no_amount()
		},
	);
	for line in also.into_iter().take(1) {
		note = note.line(line);
	}
	note.quiet(Button::new(En.jot_add_it_by_hand(), Act::Form(None)))
}

fn label(material: &Material) -> &'static str {
	match material {
		Material::Text(_) => En.jot_label_read_text(),
		Material::File {
			mime: MediaType::Pdf | MediaType::Text,
			..
		} => En.jot_label_read_file(),
		Material::File { .. } => En.jot_label_read_photo(),
	}
}

/// A new account, an account's details or a fee, as the sheet that saves
/// it, filled in: the person checks it there. An account the budget does
/// not have, or none named while no account is open, is not guessed.
fn account(material: &Material, intake: &Intake, budget: &Budget<'_>) -> Option<Note> {
	// A read agreement or contract goes with the details, for the sheet to
	// keep with the account once they are saved.
	let original = match material {
		Material::File { name, mime, bytes } => {
			let mime = match mime {
				MediaType::Pdf => Some("application/pdf"),
				MediaType::Png => Some("image/png"),
				MediaType::Jpeg => Some("image/jpeg"),
				MediaType::Text => None,
			};
			mime.map(|mime| account_register::Original {
				name: plain(name, MAX_NAME),
				mime,
				bytes: bytes.clone(),
			})
		}
		Material::Text(_) => None,
	};
	let change = intake.actions.iter().find_map(|action| {
		matches!(
			action.change,
			Change::SetUpAccount { .. } | Change::UpdateAccount { .. } | Change::AddCharge { .. }
		)
		.then_some(&action.change)
	})?;
	let named = |hint: &Option<String>| {
		match hint {
			Some(hint) => budget.accounts.iter().find(|account| &account.name == hint),
			None => {
				budget.default_account.and_then(|id| {
					budget
						.accounts
						.iter()
						.find(|account| account.id.as_deref() == Some(id))
				})
			}
		}
		.and_then(|account| account.id.clone().map(|id| (id, account)))
	};
	let which = || {
		Note::new(Kind::Cant, En.jot_label_read_nothing())
			.words(En.jot_account_which())
			.line(En.jot_account_which_then())
			.primary(Button::new(
				En.jot_open_accounts(),
				Act::Go {
					to: crate::routes::Accounts::new(budget.entity_id).into(),
					said: En.jot_open_accounts().into(),
					other: None,
				},
			))
			.quiet(Button::new(En.jot_not_now(), Act::StopRead))
	};
	let note = match change {
		Change::SetUpAccount {
			label,
			product,
			terms,
		} => {
			let product = openbudget_debt::Product::from(*product);
			let name = plain(label, MAX_NAME);
			let currency = terms
				.money()
				.next()
				.map(|money| money.currency.as_str().to_owned());
			let code = currency.as_deref().unwrap_or(budget.currency);
			let balance = terms.balance.map_or_else(String::new, |money| {
				openbudget_money::format_minor_units(
					money.minor.abs(),
					openbudget_money::currency_decimals_for_code(code),
				)
			});
			Note::new(Kind::Review, En.jot_label_read_text())
				.words(En.jot_account_new(&name, &account_register::product_name(product).to_lowercase()))
				.line(En.jot_account_check())
				.primary(Button::new(
					En.jot_set_it_up(),
					Act::Account {
						hand_over: Box::new(AccountHandOver::SetUp {
							name,
							product,
							balance,
							currency,
							terms: account_register::terms_from_intake(terms, budget.today),
							original: original.clone(),
						}),
						to: crate::routes::Accounts::new(budget.entity_id)
							.with_sheet("new-account")
							.into(),
					},
				))
				.quiet(Button::new(En.jot_not_now(), Act::StopRead))
		}
		Change::UpdateAccount {
			account_hint,
			product,
			terms,
		} => {
			let Some((id, account)) = named(account_hint) else {
				return Some(which());
			};
			Note::new(Kind::Review, En.jot_label_read_text())
				.words(En.jot_account_details(&plain(&account.name, MAX_NAME)))
				.line(En.jot_account_check())
				.primary(Button::new(
					En.jot_check_and_save(),
					Act::Account {
						hand_over: Box::new(AccountHandOver::Terms {
							product: product.map(openbudget_debt::Product::from),
							terms: account_register::terms_from_intake(terms, budget.today),
							original: original.clone(),
						}),
						to: crate::routes::Accounts::for_account(budget.entity_id, Some(id))
							.with_sheet("terms")
							.into(),
					},
				))
				.quiet(Button::new(En.jot_not_now(), Act::StopRead))
		}
		Change::AddCharge {
			account_hint,
			charge,
			amount,
			date,
		} => {
			let Some((id, account)) = named(account_hint) else {
				return Some(which());
			};
			let charge = openbudget_debt::Charge::from(*charge);
			let code = amount.currency.as_str();
			Note::new(Kind::Review, En.jot_label_read_text())
				.words(En.jot_account_fee(
					account_register::charge_name(charge),
					&openbudget_money::format_minor_for_code(amount.minor, code),
					&plain(&account.name, MAX_NAME),
				))
				.line(En.jot_account_check())
				.primary(Button::new(
					En.jot_check_and_add(),
					Act::Account {
						hand_over: Box::new(AccountHandOver::Fee {
							charge,
							amount: openbudget_money::format_minor_units(
								amount.minor,
								openbudget_money::currency_decimals_for_code(&account.currency_code),
							),
							day: date.map(|date| date.naive()),
						}),
						to: crate::routes::Accounts::for_account(budget.entity_id, Some(id))
							.with_sheet("fee")
							.into(),
					},
				))
				.quiet(Button::new(En.jot_not_now(), Act::StopRead))
		}
		_ => return None,
	};
	Some(note)
}

/// Rows from a statement, written as a CSV for the import review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Statement {
	pub(crate) csv: String,
	pub(crate) count: usize,
	/// Pending rows, and rows whose direction or amount was unclear.
	pub(crate) skipped: usize,
	pub(crate) first: Option<chrono::NaiveDate>,
	pub(crate) last: Option<chrono::NaiveDate>,
}

/// The statement's posted rows with an amount and a direction, as a CSV the
/// import review reads like any bank's: a date, words, a signed amount.
pub(crate) fn statement(intake: &Intake) -> Option<Statement> {
	let mut csv = String::from("Date,Description,Amount\n");
	let mut count = 0;
	let mut skipped = 0;
	let mut dates = Vec::new();
	for row in &intake.rows {
		let (Some(date), Some(amount)) = (row.date, row.amount) else {
			skipped += 1;
			continue;
		};
		let sign = match row.direction {
			Direction::Inflow => "",
			Direction::Outflow => "-",
			Direction::Unknown => {
				skipped += 1;
				continue;
			}
		};
		if row.status == RowStatus::Pending {
			skipped += 1;
			continue;
		}
		let Some(currency) = currency_for_code(amount.currency.as_str()) else {
			skipped += 1;
			continue;
		};
		let figure = decimal(amount.minor.unsigned_abs(), currency.decimals);
		csv.push_str(&format!(
			"{},{},{sign}{figure}\n",
			date.naive(),
			quoted(&plain(&row.description, 120)),
		));
		dates.push(date.naive());
		count += 1;
	}
	(count > 0).then(|| {
		Statement {
			csv,
			count,
			skipped,
			first: dates.iter().min().copied(),
			last: dates.iter().max().copied(),
		}
	})
}

fn review(statement: Statement) -> Note {
	let count = statement.count as i64;
	let words = match (statement.first, statement.last) {
		(Some(first), Some(last)) => {
			En.jot_statement_rows(
				count,
				&first.format("%-d %B %Y").to_string(),
				&last.format("%-d %B %Y").to_string(),
			)
		}
		_ => En.jot_statement_rows_undated(count),
	};
	let mut note = Note::new(Kind::Review, En.jot_label_read_file()).words(words);
	if statement.skipped > 0 {
		note = note.line(En.jot_statement_skipped(statement.skipped as i64));
	}
	note.line(En.jot_statement_check())
		.primary(Button::new(
			En.jot_check_rows(count),
			Act::Review(statement.csv),
		))
		.quiet(Button::new(En.jot_not_now(), Act::StopRead))
}

/// One spending or money in from a receipt, a bill or a payment, as the
/// sentence reader would have read it, so its facts are the add note's
/// blanks. `None` when there is no single amount in the budget's terms.
fn spending(intake: &Intake, total: Option<Flow>, budget: &Budget<'_>) -> Option<Entry> {
	let single = match intake.rows.as_slice() {
		[row] => Some(row),
		_ => None,
	};
	let money = intake.total.or_else(|| single.and_then(|row| row.amount))?;
	if money.minor == 0 {
		return None;
	}
	let flow = match (total, single.map(|row| row.direction), intake.kind) {
		(Some(flow), ..) => flow,
		(None, Some(Direction::Inflow), _) | (None, _, Found::Payslip) => Flow::In,
		_ => Flow::Out,
	};
	let payee = intake
		.receipt
		.as_ref()
		.map(|receipt| receipt.merchant.as_str())
		.or_else(|| {
			let role = if flow == Flow::In {
				[PartyRole::Payer, PartyRole::Employer]
			} else {
				[PartyRole::Merchant, PartyRole::Payee]
			};
			intake
				.parties
				.iter()
				.find(|party| role.contains(&party.role))
				.map(|party| party.name.as_str())
		})
		.or_else(|| single.map(|row| row.description.as_str()))
		.map(|name| plain(name, MAX_NAME))
		.filter(|name| !name.is_empty());
	let category = intake.category_hint.as_ref().and_then(|hint| {
		let mut named = budget
			.categories
			.iter()
			.filter(|category| &category.name == hint);
		let first = named.next()?;
		named.next().is_none().then(|| first.id.clone())
	});
	let date = intake.date.map(|date| date.naive());
	Some(Entry {
		minor: money.minor.abs(),
		currency: money.currency.as_str().to_owned(),
		flow,
		category,
		payee: payee.map(Payee::Text),
		account: None,
		date: date.unwrap_or(budget.today),
		dated: date.is_some(),
		unsure: (flow == Flow::Out && intake.category_hint.is_none()).then_some(Unsure::Purpose),
	})
}

/// A name from a read as plain words: no control characters, no line
/// breaks, at most `limit` characters.
fn plain(text: &str, limit: usize) -> String {
	text.chars()
		.map(|c| if c.is_control() { ' ' } else { c })
		.collect::<String>()
		.split_whitespace()
		.collect::<Vec<_>>()
		.join(" ")
		.chars()
		.take(limit)
		.collect()
}

fn quoted(text: &str) -> String {
	format!("\"{}\"", text.replace('"', "\"\""))
}

fn decimal(minor: u64, decimals: u8) -> String {
	if decimals == 0 {
		return minor.to_string();
	}
	let scale = 10u64.pow(decimals.into());
	format!(
		"{}.{:0width$}",
		minor / scale,
		minor % scale,
		width = decimals.into()
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn intake(json: serde_json::Value) -> Intake {
		serde_json::from_value(json).unwrap()
	}

	fn golf() -> openbudget_serverpod_client::Account {
		serde_json::from_value(serde_json::json!({
			"id": "golf", "entityId": "home", "name": "Golf", "kind": "loan",
			"currencyCode": "GBP", "balanceSource": "transactions", "balanceMinor": -1_400_000,
			"onBudget": false
		}))
		.unwrap()
	}

	fn read_note(json: serde_json::Value, accounts: &[openbudget_serverpod_client::Account]) -> Note {
		read_note_from(&Material::Text("typed".into()), json, accounts)
	}

	fn read_note_from(
		material: &Material,
		json: serde_json::Value,
		accounts: &[openbudget_serverpod_client::Account],
	) -> Note {
		let budget = Budget {
			entity_id: "home",
			today: chrono::NaiveDate::from_ymd_opt(2026, 12, 4).unwrap(),
			currency: "GBP",
			month: None,
			categories: &[],
			accounts,
			payees: &[],
			default_account: None,
			books: false,
			ready: true,
			phone: false,
			plan: false,
		};
		note(
			material,
			&ReadState::Read(Box::new(intake(json))),
			&Edits::default(),
			&budget,
		)
	}

	#[test]
	fn a_fee_on_a_named_account_opens_its_fee_sheet_filled_in() {
		let note = read_note(
			serde_json::json!({
				"kind": "account_details", "confidence": "high", "rows": [],
				"actions": [{"summary": "A fee", "change": {"type": "add_charge",
					"account_hint": "Golf", "charge": "missed_payment",
					"amount": {"minor": 1200, "currency": "GBP"}, "date": "2026-10-14"
				}}]
			}),
			&[golf()],
		);
		assert_eq!(note.kind, Kind::Review);
		let primary = note.primary.unwrap();
		assert_eq!(primary.label, En.jot_check_and_add());
		assert_eq!(
			primary.act,
			Act::Account {
				hand_over: Box::new(AccountHandOver::Fee {
					charge: openbudget_debt::Charge::MissedPayment,
					amount: "12.00".into(),
					day: chrono::NaiveDate::from_ymd_opt(2026, 10, 14),
				}),
				to: crate::routes::Accounts::for_account("home", Some("golf".into()))
					.with_sheet("fee")
					.into(),
			}
		);
	}

	#[test]
	fn a_new_car_finance_agreement_opens_the_account_sheet_as_a_pcp() {
		let pdf = std::sync::Arc::new(b"%PDF-1.4 agreement %%EOF".to_vec());
		let note = read_note_from(
			&Material::File {
				name: "Golf agreement.pdf".into(),
				mime: MediaType::Pdf,
				bytes: pdf.clone(),
			},
			serde_json::json!({
				"kind": "account_details", "confidence": "high", "rows": [],
				"actions": [{"summary": "Car finance", "change": {"type": "set_up_account",
					"label": "Golf finance", "product": "pcp",
					"terms": {"balance": {"minor": 1_400_000, "currency": "GBP"}, "rate_bps": 990,
						"monthly_payment": {"minor": 28_900, "currency": "GBP"}}
				}}]
			}),
			&[],
		);
		let Some(Button {
			act: Act::Account { hand_over, to },
			..
		}) = note.primary
		else {
			panic!("{note:?}");
		};
		let AccountHandOver::SetUp {
			name,
			product,
			balance,
			currency,
			terms,
			original,
		} = *hand_over
		else {
			panic!("{hand_over:?}");
		};
		// The agreement it was read from goes along, to be kept with the
		// account once it is saved.
		let original = original.expect("the read file goes with the details");
		assert_eq!(
			(original.name.as_str(), original.mime),
			("Golf agreement.pdf", "application/pdf")
		);
		assert!(std::sync::Arc::ptr_eq(&original.bytes, &pdf));
		assert_eq!(name, "Golf finance");
		assert_eq!(product, openbudget_debt::Product::PersonalContractPurchase);
		assert_eq!((balance.as_str(), currency.as_deref()), ("14000.00", Some("GBP")));
		assert_eq!((terms.rate_bps, terms.scheduled_payment_minor), (Some(990), Some(28_900)));
		assert_eq!(
			to,
			crate::routes::Accounts::new("home").with_sheet("new-account").into()
		);
	}

	#[test]
	fn an_account_the_budget_does_not_have_is_not_guessed() {
		let note = read_note(
			serde_json::json!({
				"kind": "account_details", "confidence": "high", "rows": [],
				"actions": [{"summary": "A rate", "change": {"type": "update_account",
					"account_hint": null, "product": null, "terms": {"rate_bps": 2490}
				}}]
			}),
			&[golf()],
		);
		assert_eq!(note.kind, Kind::Cant);
		assert_eq!(note.lines, [En.jot_account_which_then()]);
	}

	#[test]
	fn statement_rows_become_a_csv_with_signed_amounts_and_quoted_words() {
		let read = intake(serde_json::json!({
			"kind": "bank_statement", "confidence": "high", "actions": [],
			"rows": [
				{"date": "2026-11-03", "description": "Hollow Oak \"Grocers\"", "direction": "outflow",
				 "status": "posted", "amount": {"minor": 2380, "currency": "GBP"},
				 "running_balance": null, "original_amount": null},
				{"date": "2026-11-04", "description": "Salary\n=cmd", "direction": "inflow",
				 "status": "posted", "amount": {"minor": 284000, "currency": "GBP"},
				 "running_balance": null, "original_amount": null},
				{"date": "2026-11-05", "description": "Card hold", "direction": "outflow",
				 "status": "pending", "amount": {"minor": 500, "currency": "GBP"},
				 "running_balance": null, "original_amount": null}
			]
		}));
		let statement = statement(&read).unwrap();
		assert_eq!(
			statement.csv,
			"Date,Description,Amount\n2026-11-03,\"Hollow Oak \"\"Grocers\"\"\",-23.80\n2026-11-04,\"Salary =cmd\",2840.00\n"
		);
		assert_eq!((statement.count, statement.skipped), (2, 1));
	}
}
