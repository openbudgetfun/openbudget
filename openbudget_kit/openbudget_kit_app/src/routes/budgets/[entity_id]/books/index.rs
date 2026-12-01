//! Chart of accounts and trial balance for an entity.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_serverpod_client::ledger::LedgerAccount;
use openbudget_serverpod_client::ledger::TrialBalance;

use crate::components::budget_navigation::books_available;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::sketch_card;
use crate::components::sketch::sketch_input;
use crate::routes::Journals;
use crate::routes::Login;
use crate::routes::More;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Books {
	pub entity_id: String,
}

/// Render the same overview for live and synthetic data.
#[component]
pub fn Overview(accounts: Vec<LedgerAccount>, report: TrialBalance) -> Element {
	let mut content = View()
		.class("gap-4")
		.child(Heading(2, "Chart of accounts").class(crate::theme::DISPLAY));
	if accounts.is_empty() {
		content = content.child(Text("No accounts yet."));
	}
	for account in accounts {
		let currency = account.currency_code.as_deref().unwrap_or("base currency");
		content = content.child(sketch_card(Text(format!(
			"{} · {} · {} · {}",
			account.code, account.name, account.account_type, currency
		))));
	}
	content = content
		.child(Heading(2, "Trial balance").class(crate::theme::DISPLAY))
		.child(Text(format!(
			"Through {} · {}",
			report.as_of.get(..10).unwrap_or(&report.as_of),
			report.currency_code
		)));
	if report.total_debit_minor != report.total_credit_minor {
		return content.child(Text("The trial balance is unbalanced. Please try again."));
	}
	if report.rows.is_empty() {
		content = content.child(Text("No posted balances for this period."));
	}
	for row in report.rows {
		content = content.child(sketch_card(
			Text(format!(
				"{} · {} · Debit {} · Credit {}",
				row.account_code,
				row.account_name,
				openbudget_money::format_minor_for_code(row.debit_minor, &report.currency_code),
				openbudget_money::format_minor_for_code(row.credit_minor, &report.currency_code)
			))
			.class(crate::theme::FIGURES),
		));
	}
	content.child(sketch_card(
		Text(format!(
			"Totals · Debit {} · Credit {}",
			openbudget_money::format_minor_for_code(
				report.total_debit_minor,
				&report.currency_code
			),
			openbudget_money::format_minor_for_code(
				report.total_credit_minor,
				&report.currency_code
			)
		))
		.class(crate::theme::FIGURES),
	))
}

fn load(
	session: session::Session,
	navigation: Navigation,
	entity_id: String,
	date: String,
	accounts: RwSignal<Option<Vec<LedgerAccount>>>,
	report: RwSignal<Option<TrialBalance>>,
	status: RwSignal<String>,
	busy: RwSignal<bool>,
) {
	if busy.get_untracked() {
		return;
	}
	if chrono::NaiveDate::parse_from_str(&date, "%Y-%m-%d").is_err() {
		status.set("Enter a valid date as YYYY-MM-DD.".into());
		return;
	}
	busy.set(true);
	status.set("Loading books…".into());
	accounts.set(None);
	report.set(None);
	let generation = session.generation();
	tasks::spawn(async move {
		let expected = entity_id.clone();
		let wire_date = format!("{date}T00:00:00.000Z");
		let result = session
			.request(move |client, token| {
				let entity_id = entity_id.clone();
				let wire_date = wire_date.clone();
				async move {
					let accounts = client.ledger_accounts(&token, &entity_id).await?;
					let report = client.trial_balance(&token, &entity_id, &wire_date).await?;
					Ok((accounts, report))
				}
			})
			.await;
		let route = Books {
			entity_id: expected.clone(),
		};
		if navigation.current() != route.clone().into() || busy.try_get_untracked().is_none() {
			return;
		}
		if !session.is_signed_in() {
			navigation.replace(route);
			return;
		}
		if session.generation() != generation {
			return;
		}
		busy.set(false);
		match result {
			Ok((chart, balance))
				if balance.entity_id == expected
					&& chart.iter().all(|account| account.entity_id == expected) =>
			{
				accounts.set(Some(chart));
				report.set(Some(balance));
				status.set(String::new());
			}
			_ => status.set("Could not load books. Try again.".into()),
		}
	});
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
	let scope = (session.generation(), &route.entity_id);
	let access = remember_keyed(&scope, || None::<Result<bool, ()>>);
	let access_session = session.clone();
	let access_nav = navigation.clone();
	let expected = route.clone();
	let _access_started = remember_keyed(&scope, move || {
		let generation = access_session.generation();

		tasks::spawn(async move {
			let entity_id = expected.entity_id.clone();
			let result = access_session
				.request(move |client, token| {
					let entity_id = entity_id.clone();
					async move { client.entity(&token, &entity_id).await }
				})
				.await;

			if access_nav.current() != expected.clone().into()
				|| access.try_get_untracked().is_none()
			{
				return;
			}
			if !access_session.is_signed_in() {
				access_nav.replace(expected);
				return;
			}
			if access_session.generation() == generation {
				access.set(Some(
					result
						.map(|entity| books_available(&entity))
						.map_err(|_| ()),
				));
			}
		});
		true
	});

	let more = || {
		let navigation = navigation.clone();
		let parent = More {
			entity_id: route.entity_id.clone(),
		};
		SketchButton("Back to more")
			.on_press(move || crate::navigation::return_to(&navigation, parent.clone()))
	};
	match access.get() {
		None => return Status("Loading…").class("p-6"),
		Some(Ok(false)) => {
			return View()
				.class("gap-4 p-6")
				.child(Text("Books are unavailable for this budget."))
				.child(more());
		}
		Some(Err(())) => {
			return View()
				.class("gap-4 p-6")
				.child(Alert("Could not open Books."))
				.child(more());
		}
		Some(Ok(true)) => {}
	}

	let date = remember_keyed(&scope, crate::services::initial_date);
	let accounts = remember_keyed(&scope, || None::<Vec<LedgerAccount>>);
	let report = remember_keyed(&scope, || None::<TrialBalance>);
	let status = remember_keyed(&scope, String::new);
	let busy = remember_keyed(&scope, || false);
	let initial_session = session.clone();
	let initial_nav = navigation.clone();
	let initial_entity = route.entity_id.clone();
	let _started = remember_keyed(&scope, move || {
		load(
			initial_session,
			initial_nav,
			initial_entity,
			date.get(),
			accounts,
			report,
			status,
			busy,
		);
		true
	});
	let nav = navigation.clone();
	let entity = route.entity_id.clone();
	let journals = navigation.clone();
	let journal_entity = route.entity_id.clone();
	let mut content = ScrollView()
		.class("gap-4 p-6")
		.child(
			Heading(1, "Books")
				.class("text-3xl")
				.class(crate::theme::DISPLAY),
		)
		.child(SketchButton("Book entries").on_press(move || {
			journals.navigate(Journals {
				entity_id: journal_entity.clone(),
			})
		}))
		.child(Text("Trial balance through (YYYY-MM-DD)"))
		.child(sketch_input(
			TextInput()
				.aria_label("Trial balance date")
				.value(date.get())
				.on_change(move |value| date.set(value.to_owned())),
		))
		.child(SketchPrimary("Load books").on_press(move || {
			load(
				session.clone(),
				nav.clone(),
				entity.clone(),
				date.get(),
				accounts,
				report,
				status,
				busy,
			)
		}))
		.child(Text(status.get()));
	if let (Some(chart), Some(balance)) = (accounts.get(), report.get()) {
		content = content.child(Overview(chart, balance));
	}
	content.child(more())
}
