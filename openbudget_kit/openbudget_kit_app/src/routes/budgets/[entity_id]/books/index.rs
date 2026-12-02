//! Chart of accounts and trial balance for an entity.
use std::sync::Arc;

use chrono::NaiveDate;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_serverpod_client::Client;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::ledger::LedgerAccount;
use openbudget_serverpod_client::ledger::TrialBalance;

use crate::components::budget_navigation::books_available;
use crate::components::calendar::DatePicker;
use crate::components::calm;
use crate::components::calm_ledger;
use crate::components::sketch::SketchButton;
use crate::journal_editor::frame_with_back_label;
use crate::routes::Journals;
use crate::routes::Login;
use crate::routes::More;
use crate::routes::Navigation;
use crate::services::books::stored_date;
use crate::services::books::wire_date;
use crate::services::entity_today;
use crate::services::session;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Books {
	pub entity_id: String,
}

/// Render the same overview for live and synthetic data.
#[component]
pub fn Overview(accounts: Vec<LedgerAccount>, report: TrialBalance) -> Element {
	overview(&accounts, &report)
}

fn overview(accounts: &[LedgerAccount], report: &TrialBalance) -> Element {
	let mut content = View().class("gap-4").child(calm_ledger::table_header());
	if report.total_debit_minor != report.total_credit_minor {
		return content.child(Text("The trial balance is unbalanced. Please try again."));
	}
	if report.rows.is_empty() {
		content = content.child(Text("No posted balances for this period."));
	}
	for row in &report.rows {
		let amount = |minor| {
			if minor == 0 {
				String::new()
			} else {
				openbudget_money::format_minor_for_code(minor, &report.currency_code)
			}
		};
		content = content.child(calm_ledger::table_row(
			format!("{} {}", row.account_code, row.account_name),
			amount(row.debit_minor),
			amount(row.credit_minor),
			false,
		));
	}
	content = content
		.child(calm_ledger::table_row(
			"Totals".into(),
			openbudget_money::format_minor_for_code(
				report.total_debit_minor,
				&report.currency_code,
			),
			openbudget_money::format_minor_for_code(
				report.total_credit_minor,
				&report.currency_code,
			),
			true,
		))
		.child(calm::section_heading("Chart of accounts"));
	if accounts.is_empty() {
		content = content.child(Text("No accounts yet."));
	}
	for account in accounts {
		let secondary = match account
			.currency_code
			.as_deref()
			.filter(|code| *code != report.currency_code)
		{
			Some(currency) => {
				format!(
					"{} · {currency}",
					calm_ledger::display_kind(&account.account_type)
				)
			}
			None => calm_ledger::display_kind(&account.account_type).to_owned(),
		};
		content = content.child(calm::data_row(
			&format!("{} {}", account.code, account.name),
			Some(Text(secondary).class("text-sm")),
			"",
		));
	}
	content
}

struct Snapshot {
	accounts: Arc<[LedgerAccount]>,
	report: TrialBalance,
	date: NaiveDate,
}

#[derive(Clone, Copy)]
enum ReportRequest {
	Current,
	Loading,
	Failed(NaiveDate),
}

#[derive(Clone)]
enum State {
	Loading,
	Unavailable,
	Failed,
	Ready(Arc<Snapshot>, ReportRequest),
}

#[derive(Clone)]
struct Screen {
	route: Books,
	navigation: Navigation,
	session: session::Session,
	generation: u64,
	state: RwSignal<State>,
	calendar: DatePicker,
}

impl Screen {
	fn current(&self) -> bool {
		self.navigation.current() == self.route.clone().into()
			&& self.state.try_get_untracked().is_some()
	}

	fn active(&self) -> bool {
		self.current() && self.session.generation() == self.generation
	}

	fn load(&self, change: Option<(Arc<Snapshot>, NaiveDate)>) {
		if !self.active() {
			return;
		}
		self.state.set(match &change {
			Some((previous, _)) => State::Ready(previous.clone(), ReportRequest::Loading),
			None => State::Loading,
		});
		let screen = self.clone();
		tasks::spawn(async move {
			if !screen.active() {
				return;
			}
			let result = screen
				.session
				.request(|client, token| screen.read(client, token, change.as_ref()))
				.await;
			if screen.current() && !screen.session.is_signed_in() {
				screen.navigation.replace(screen.route.clone());
			} else if screen.active() {
				screen.state.set(match (result, change) {
					(Ok(state), _) => state,
					(Err(_), Some((previous, date))) => {
						State::Ready(previous, ReportRequest::Failed(date))
					}
					(Err(_), None) => State::Failed,
				});
			}
		});
	}

	async fn read(
		&self,
		client: Client,
		token: String,
		change: Option<&(Arc<Snapshot>, NaiveDate)>,
	) -> Result<State, Error> {
		let id = &self.route.entity_id;
		let (accounts, date) = if let Some((previous, date)) = change {
			(previous.accounts.clone(), *date)
		} else {
			let entity = client.entity(&token, id).await?;
			if entity.id.as_ref() != Some(id) {
				return Err(Error::InvalidPayload);
			}
			if !books_available(&entity) {
				return Ok(State::Unavailable);
			}
			let accounts = client.ledger_accounts(&token, id).await?;
			if accounts.iter().any(|account| &account.entity_id != id) {
				return Err(Error::InvalidPayload);
			}
			let date = entity_today(&entity.time_zone).ok_or(Error::InvalidPayload)?;
			(accounts.into(), date)
		};
		let report = client.trial_balance(&token, id, &wire_date(date)).await?;
		if &report.entity_id != id || stored_date(&report.as_of) != Some(date) {
			return Err(Error::InvalidPayload);
		}
		Ok(State::Ready(
			Arc::new(Snapshot {
				accounts,
				report,
				date,
			}),
			ReportRequest::Current,
		))
	}

	fn change_date(&self, date: NaiveDate) {
		if let Some(State::Ready(previous, request)) = self.state.try_get_untracked()
			&& !matches!(request, ReportRequest::Loading)
			&& previous.date != date
		{
			self.load(Some((previous, date)));
		}
	}

	fn ready(&self, snapshot: &Snapshot, request: ReportRequest) -> Element {
		let change = self.clone();
		if let Some(calendar) =
			self.calendar
				.render_calm("Choose trial balance date", snapshot.date, move |date| {
					change.change_date(date)
				}) {
			return calendar;
		}
		let mut body = View()
			.class("gap-4")
			.child(calm::section_heading("Trial balance"))
			.child(
				crate::components::calm_forms::date_picker(self.calendar, "As of", snapshot.date)
					.enabled(!matches!(request, ReportRequest::Loading)),
			);
		match request {
			ReportRequest::Current => {}
			ReportRequest::Loading => {
				body = body.child(Text("Loading trial balance…").role(Role::Status))
			}
			ReportRequest::Failed(date) => {
				let retry = self.clone();
				body = body
					.child(
						Text("Could not load the trial balance for that date.").role(Role::Status),
					)
					.child(
						SketchButton("Retry trial balance")
							.on_press(move || retry.change_date(date)),
					);
			}
		}
		body.child(overview(&snapshot.accounts, &snapshot.report))
	}
}

#[component]
pub fn Page(route: &Books, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text("The server URL is invalid.");
	};
	if !session.is_signed_in() {
		let nav = navigation.clone();
		return View()
			.child(Text("Sign in to see your books."))
			.child(SketchButton("Sign in").on_press(move || nav.replace(Login)));
	}
	let generation = session.generation();
	let key = (&route.entity_id, generation);
	let screen = Screen {
		route: route.clone(),
		navigation: navigation.clone(),
		session,
		generation,
		state: remember_keyed(&key, || State::Loading),
		calendar: DatePicker::new(&key),
	};
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load(None));
	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	{
		let back = screen.clone();
		crate::navigation::on_system_back(move || back.active() && back.calendar.dismiss());
	}
	let body = match screen.state.get() {
		State::Loading => Text("Loading books…").role(Role::Status),
		State::Unavailable => Text("Books are unavailable for this budget."),
		State::Failed => {
			let retry = screen.clone();
			View()
				.class("gap-3")
				.child(Text("Could not load books. Try again.").role(Role::Status))
				.child(SketchButton("Retry").on_press(move || {
					if matches!(retry.state.try_get_untracked(), Some(State::Failed)) {
						retry.load(None);
					}
				}))
		}
		State::Ready(snapshot, request) => {
			let body = screen.ready(&snapshot, request);
			if screen.calendar.is_open() {
				body
			} else {
				let journals = navigation.clone();
				let entity_id = route.entity_id.clone();
				View()
					.class("gap-4")
					.child(calm::navigation_row("Book entries").on_press(move || {
						journals.navigate(Journals {
							entity_id: entity_id.clone(),
						});
					}))
					.child(body)
			}
		}
	};
	let parent = More {
		entity_id: route.entity_id.clone(),
	};
	let label = if screen.calendar.is_open() {
		"‹ Close calendar"
	} else {
		"‹ More"
	};
	frame_with_back_label("Books", body, label, true, move || {
		if !screen.calendar.dismiss() {
			crate::navigation::return_to(&screen.navigation, parent.clone());
		}
	})
}
