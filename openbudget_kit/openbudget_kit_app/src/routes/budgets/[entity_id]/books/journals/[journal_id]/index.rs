//! Read-only journal detail.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_serverpod_client::ledger::Journal;
use openbudget_serverpod_client::ledger::JournalLine;
use openbudget_serverpod_client::ledger::LedgerAccount;
use openbudget_serverpod_client::ledger::LedgerPeriodLock;
use openbudget_serverpod_client::receipt::ReceiptSummary;

use crate::components::sketch::SketchButton;
use crate::components::sketch::sketch_card;
use crate::routes::JournalEdit;
use crate::routes::JournalReceipt;
use crate::routes::Journals;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::budgets::entity_id::books::journals::index::JournalStatus;
use crate::services::books::find_journal;
use crate::services::session;
use crate::services::tasks;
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

#[derive(Clone)]
enum ReceiptLoad {
	Loading,
	Ready(Vec<ReceiptSummary>),
	Failed,
}
#[component]
pub fn Detail(data: DetailData) -> Element {
	let date = data.journal.date.get(..10).unwrap_or(&data.journal.date);
	let lock = data
		.lock
		.as_ref()
		.map(|l| l.lock_date.get(..10).unwrap_or(&l.lock_date));
	let reference = data.journal.reference.trim();
	let note = data.journal.narration.as_deref().map(str::trim);
	let mut view = View()
		.class("gap-4")
		.child(Text(format!(
			"Date: {date} · Status: {}",
			data.journal.status
		)))
		.children((!reference.is_empty()).then(|| Text(format!("Reference: {reference}"))))
		.children(
			note.filter(|note| !note.is_empty())
				.map(|note| Text(format!("Note: {note}"))),
		)
		.child(Text(match lock {
			Some(lock_date) if date <= lock_date => {
				format!("Period locked through {lock_date} · This entry date is locked")
			}
			Some(lock_date) => {
				format!("Period locked through {lock_date} · This entry date is open")
			}
			None => "No period lock".into(),
		}))
		.child(Heading(2, "Accounts").class(crate::theme::DISPLAY));
	if data.lines.is_empty() {
		view = view.child(Text("No account lines in this entry."));
	}
	for line in data.lines {
		let account = data
			.accounts
			.iter()
			.find(|a| a.id.as_deref() == Some(&line.ledger_account_id));
		let label = account
			.map(|a| format!("{} · {}", a.code, a.name))
			.unwrap_or_else(|| "Unknown account".into());
		let mut entry = View().class("gap-2").child(
			Text(format!(
				"{} · {} · Debit {} · Credit {} ({})",
				label,
				line.description.as_deref().unwrap_or(""),
				openbudget_money::format_minor_for_code(line.debit_minor, &line.currency_code),
				openbudget_money::format_minor_for_code(line.credit_minor, &line.currency_code),
				line.currency_code
			))
			.class(crate::theme::FIGURES),
		);
		if line.currency_code != data.base_currency {
			entry = entry.child(
				Text(format!(
					"Base {} · Debit {} · Credit {} · Rate {}",
					data.base_currency,
					openbudget_money::format_minor_for_code(
						line.base_debit_minor,
						&data.base_currency
					),
					openbudget_money::format_minor_for_code(
						line.base_credit_minor,
						&data.base_currency
					),
					line.fx_rate
				))
				.class(crate::theme::FIGURES),
			);
		}
		view = view.child(sketch_card(entry));
	}
	view
}
fn load(
	session: session::Session,
	navigation: Navigation,
	route: JournalDetail,
	data: RwSignal<Option<DetailData>>,
	receipts: RwSignal<ReceiptLoad>,
	status: RwSignal<String>,
	busy: RwSignal<bool>,
) {
	if busy.get_untracked() {
		return;
	}
	busy.set(true);
	data.set(None);
	receipts.set(ReceiptLoad::Loading);
	status.set("Loading book entry…".into());
	let generation = session.generation();
	tasks::spawn(async move {
		let expected = route.clone();
		let result = session
			.request(move |client, token| {
				let route = route.clone();
				async move {
					// Locate the journal in this entity before requesting its lines.
					let Some(journal) =
						find_journal(&client, &token, &route.entity_id, &route.journal_id).await?
					else {
						return Ok(None);
					};
					let accounts = client
						.ledger_accounts_including_archived(&token, &route.entity_id)
						.await?;
					let lock = client.ledger_lock(&token, &route.entity_id).await?;
					let entities = client.list_entities(&token, Some(true)).await?;
					let Some(entity) = entities
						.into_iter()
						.find(|e| e.id.as_deref() == Some(&route.entity_id))
					else {
						return Err(openbudget_serverpod_client::Error::InvalidPayload);
					};
					if accounts.iter().any(|a| a.entity_id != route.entity_id)
						|| lock
							.as_ref()
							.is_some_and(|l| l.entity_id != route.entity_id)
					{
						return Err(openbudget_serverpod_client::Error::InvalidPayload);
					}
					let lines = client.journal_lines(&token, &route.journal_id).await?;
					if lines.iter().any(|line| line.journal_id != route.journal_id) {
						return Err(openbudget_serverpod_client::Error::InvalidPayload);
					}
					Ok(Some(DetailData {
						journal,
						lines,
						accounts,
						lock,
						base_currency: entity.base_currency_code,
					}))
				}
			})
			.await;
		if busy.try_get_untracked().is_none()
			|| navigation.current() != crate::routes::Route::JournalDetail(expected.clone())
		{
			return;
		}
		if session.generation() != generation {
			if !session.is_signed_in() {
				navigation.replace(Login);
			}
			return;
		}
		match result {
			Ok(Some(value)) => {
				data.set(Some(value));
				status.set(String::new());
			}
			Ok(None) | Err(_) => {
				status.set(if result.is_ok() {
					"Journal not found in this entity.".into()
				} else {
					"Could not load journal. Try again.".into()
				});
				busy.set(false);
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
		if busy.try_get_untracked().is_some()
			&& session.generation() == generation
			&& navigation.current() == crate::routes::Route::JournalDetail(expected)
		{
			busy.set(false);
			receipts.set(result.map_or(ReceiptLoad::Failed, ReceiptLoad::Ready));
		}
	});
}
#[component]
pub fn Page(route: &JournalDetail, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text("The server URL is invalid.");
	};
	if !session.is_signed_in() {
		let nav = navigation.clone();
		return View()
			.child(Text("Sign in to see this book entry."))
			.child(SketchButton("Sign in").on_press(move || nav.replace(Login)));
	}
	let key = (&route.entity_id, &route.journal_id, session.generation());
	let data = remember_keyed(&key, || None::<DetailData>);
	let receipts = remember_keyed(&key, || ReceiptLoad::Loading);
	let status = remember_keyed(&key, String::new);
	let busy = remember_keyed(&key, || false);
	let init_session = session.clone();
	let init_nav = navigation.clone();
	let init_route = route.clone();
	let _started = remember_keyed(&key, move || {
		load(
			init_session,
			init_nav,
			init_route,
			data,
			receipts,
			status,
			busy,
		);
		true
	});
	let retry = navigation.clone();
	let retry_route = route.clone();
	let back = navigation.clone();
	let entity = route.entity_id.clone();
	let mut view = View()
		.class("gap-4 p-6")
		.child(
			Heading(1, "Book entry")
				.class("text-3xl")
				.class(crate::theme::DISPLAY),
		)
		.child(JournalStatus(status.get()));
	if let Some(value) = data.get() {
		view = view.child(receipt_section(
			route,
			navigation,
			&session,
			&receipts.get(),
			status,
		));
		if value.journal.status == "draft" {
			let navigation = navigation.clone();
			let edit = JournalEdit {
				entity_id: route.entity_id.clone(),
				journal_id: route.journal_id.clone(),
			};
			view = view.child(
				SketchButton("Edit book entry").on_press(move || navigation.navigate(edit.clone())),
			);
		}
		view = view.child(Detail(value));
	}
	view = view
		.child(SketchButton("Retry").on_press(move || {
			load(
				session.clone(),
				retry.clone(),
				retry_route.clone(),
				data,
				receipts,
				status,
				busy,
			)
		}))
		.child(SketchButton("Book entries").on_press(move || {
			crate::navigation::return_to(
				&back,
				Journals {
					entity_id: entity.clone(),
				},
			)
		}));
	ScrollView().class("flex-1 min-h-0").child(view)
}

fn receipt_section(
	route: &JournalDetail,
	navigation: &Navigation,
	session: &session::Session,
	receipts: &ReceiptLoad,
	status: RwSignal<String>,
) -> Element {
	let attach = JournalReceipt {
		entity_id: route.entity_id.clone(),
		journal_id: Some(route.journal_id.clone()),
	};
	let nav = navigation.clone();
	let mut view = View()
		.class("gap-2")
		.child(Heading(2, "Receipts").class(crate::theme::DISPLAY))
		.child(SketchButton("Attach a receipt").on_press(move || nav.navigate(attach.clone())));
	let receipts = match receipts {
		ReceiptLoad::Loading => return view.child(Text("Loading receipts…")),
		ReceiptLoad::Failed => return view.child(Text("Could not load attachments. Try again.")),
		ReceiptLoad::Ready(receipts) => receipts,
	};
	for receipt in receipts {
		let route = route.clone();
		let receipt_id = receipt.id.clone();
		let session = session.clone();
		let nav = navigation.clone();
		view = view.child(
			SketchButton(format!("Download {}", receipt.file_name)).on_press(move || {
				let (route, receipt_id, session, nav) = (
					route.clone(),
					receipt_id.clone(),
					session.clone(),
					nav.clone(),
				);
				status.set("Opening original…".into());
				tasks::spawn(async move {
					let entity_id = route.entity_id.clone();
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
					if status.try_get_untracked().is_none()
						|| nav.current() != crate::routes::Route::JournalDetail(route)
					{
						return;
					}
					let opened = match result {
						Ok(url) => crate::receipt_entry::open_download(&url).await.is_ok(),
						Err(_) => false,
					};
					if status.try_get_untracked().is_some() {
						status.set(if opened {
							String::new()
						} else {
							"Could not open the original. Try again.".into()
						});
					}
				});
			}),
		);
	}
	view
}
