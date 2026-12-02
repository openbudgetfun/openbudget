//! Preview a pasted statement, then import it into one account.

use std::sync::Arc;

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_money::currency_for_code;
use openbudget_money::format_minor_for_code;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::ImportResult;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::routes::Accounts;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::import_csv;
use crate::services::import_csv::Preview;
use crate::services::session;
use crate::services::session::SessionError;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Import {
	pub entity_id: String,
}

#[derive(Clone)]
enum Choices {
	Loading,
	Unavailable,
	Ready(Vec<Account>),
}

#[derive(Clone, Default)]
enum Stage {
	#[default]
	Editing,
	Preview(Arc<Preview>),
	Submitting,
	Finished(Arc<Report>),
	Rejected,
	Unconfirmed,
}

impl Stage {
	fn editable(&self) -> bool {
		!matches!(self, Self::Submitting | Self::Unconfirmed)
	}
}

struct Report {
	inserted: usize,
	duplicates: usize,
	errors: Vec<String>,
	local_errors: Vec<String>,
}

impl Report {
	fn from_result(result: ImportResult, preview: &Preview) -> Option<Self> {
		let accounted_for = result
			.inserted_count
			.checked_add(result.skipped_duplicate_count)?
			.checked_add(result.errors.len())?;
		if accounted_for != preview.rows.len() {
			return None;
		}
		let mut previous = None;
		let mut errors = Vec::with_capacity(result.errors.len());
		for error in result.errors {
			let (index, reason) = error.split_once(": ")?;
			let index: usize = index.parse().ok()?;
			let row = preview.rows.get(index)?;
			if previous.is_some_and(|last| index <= last) {
				return None;
			}
			previous = Some(index);
			errors.push(format!("Row {}: {reason}", row.line));
		}
		Some(Self {
			inserted: result.inserted_count,
			duplicates: result.skipped_duplicate_count,
			errors,
			local_errors: preview.errors.clone(),
		})
	}
}

#[derive(Clone)]
struct Scope {
	route: Import,
	navigation: Navigation,
	session: session::Session,
	generation: u64,
	budget_accounts: BudgetAccounts,
}

impl Scope {
	fn active(&self) -> bool {
		self.navigation.current() == self.route.clone().into()
			&& self.session.generation() == self.generation
	}

	fn accepts<T>(&self, result: &Result<T, SessionError>) -> bool {
		if self.navigation.current() != self.route.clone().into() {
			return false;
		}
		if matches!(result, Err(SessionError::SignedOut)) && !self.session.is_signed_in() {
			self.navigation.replace(Login);
			return false;
		}
		self.active()
	}

	fn accounts(&self, initial_account_id: Option<String>) -> Accounts {
		Accounts {
			entity_id: self.route.entity_id.clone(),
			initial_account_id,
		}
	}

	fn load_accounts(&self, choices: RwSignal<Choices>) {
		choices.set(Choices::Loading);
		let scope = self.clone();
		tasks::spawn(async move {
			if !scope.active() || choices.try_get_untracked().is_none() {
				return;
			}
			let result = scope
				.session
				.request(|client, token| {
					let entity_id = scope.route.entity_id.clone();
					async move { client.list_accounts(&token, &entity_id).await }
				})
				.await;
			if choices.try_get_untracked().is_none() || !scope.accepts(&result) {
				return;
			}
			choices.set(match result {
				Ok(accounts) => {
					scope.budget_accounts.publish(accounts.clone());
					Choices::Ready(
						accounts
							.into_iter()
							.filter(|account| {
								account.entity_id == scope.route.entity_id
									&& account.id.is_some()
									&& account.closed_at.is_none()
									&& account.balance_source == "transactions"
									&& currency_for_code(&account.currency_code).is_some()
							})
							.collect(),
					)
				}
				Err(_) => Choices::Unavailable,
			});
		});
	}

	fn submit(&self, account_id: String, preview: Arc<Preview>, stage: RwSignal<Stage>) {
		let scope = self.clone();
		let rows: Arc<[_]> = preview.rows.iter().map(|row| row.input.clone()).collect();
		stage.set(Stage::Submitting);
		tasks::spawn(async move {
			if !scope.active() || stage.try_get_untracked().is_none() {
				return;
			}
			let result = scope
				.session
				.request(|client, token| {
					let (account_id, rows) = (account_id.clone(), rows.clone());
					async move { client.import_rows(&token, &account_id, &rows).await }
				})
				.await;
			if stage.try_get_untracked().is_none() || !scope.accepts(&result) {
				return;
			}
			stage.set(match result {
				Ok(result) => {
					Report::from_result(result, &preview).map_or(Stage::Unconfirmed, |report| {
						Stage::Finished(Arc::new(report))
					})
				}
				Err(SessionError::Request(Error::Server {
					status: 400 | 403 | 404 | 422,
					..
				})) => Stage::Rejected,
				// A response can be lost after the server commits part or all of the batch.
				Err(_) => Stage::Unconfirmed,
			});
		});
	}
}

fn preview_card(preview: &Preview, account: &Account) -> Element {
	let mut body = View()
		.class("gap-2")
		.child(calm::section_heading(&format!(
			"Preview for {}",
			account.name
		)))
		.child(Text(format!("{} ready", preview.rows.len())))
		.child(Text(format!("{} skipped locally", preview.errors.len())));
	for row in preview.rows.iter().take(20) {
		body = body.child(calm::data_row(
			if row.input.description.trim().is_empty() {
				"No description"
			} else {
				&row.input.description
			},
			Some(Text(row.date.format("%-d %b %Y").to_string())),
			&format_minor_for_code(row.input.amount_minor, &account.currency_code),
		));
	}
	if preview.rows.len() > 20 {
		body = body.child(Text(format!("{} more rows", preview.rows.len() - 20)));
	}
	for error in &preview.errors {
		body = body.child(Text(error.clone()));
	}
	if preview.rows.len() > import_csv::MAX_ROWS {
		body = body.child(
			Text(format!(
				"A single import accepts up to {} rows.",
				import_csv::MAX_ROWS
			))
			.role(Role::Alert),
		);
	}
	body
}

fn report_card(report: &Report) -> Element {
	View()
		.class("gap-2")
		.child(calm::section_heading("Import results"))
		.child(Text(format!("{} imported", report.inserted)).role(Role::Status))
		.child(Text(format!("{} duplicates skipped", report.duplicates)))
		.child(Text(format!("{} rejected", report.errors.len())))
		.children(report.errors.iter().cloned().map(Text))
		.children((!report.local_errors.is_empty()).then(|| {
			View()
				.class("gap-2")
				.child(calm::section_heading("Skipped locally"))
				.children(report.local_errors.iter().cloned().map(Text))
		}))
}

fn form(
	scope: &Scope,
	accounts: &[Account],
	selected: RwSignal<Option<String>>,
	csv: RwSignal<String>,
	stage: RwSignal<Stage>,
	chooser: RwSignal<bool>,
) -> Element {
	if accounts.is_empty() {
		return Text("There are no open transaction accounts for this entity.");
	}
	let current = stage.get();
	let editable = current.editable();
	let selected_id = selected.get();
	let account = accounts.iter().find(|account| account.id == selected_id);
	let currency = account.and_then(|account| currency_for_code(&account.currency_code));
	let choices = accounts.iter().map(|account| {
		let id = account.id.clone();
		let checked = id == selected_id;
		let scope = scope.clone();
		calm_forms::choice_detail(&account.name, &account.currency_code, checked)
			.enabled(editable)
			.on_press(move || {
				if scope.active() && stage.get().editable() && selected.get() != id {
					selected.set(id.clone());
					stage.set(Stage::Editing);
				}
				chooser.set(false);
			})
	});
	let draft = csv.get();
	let can_preview = editable && currency.is_some() && !draft.trim().is_empty();
	let edit_scope = scope.clone();
	let preview_scope = scope.clone();
	let mut body = View()
		.class("gap-4")
		.child(calm_forms::picker_row("Target account", account.map_or("Choose account", |account| account.name.as_str()))
			.aria_expanded(chooser.get()).enabled(editable).on_press(move || chooser.set(!chooser.get())))
		.children(chooser.get().then(||
			crate::components::calm_forms::radio_group(
"Target account",
"gap-0",
choices),
		))
		.child(
			View()
				.class("gap-3")
				.child(Text("Paste a header and rows with Date, Description and Amount. You can use Inflow, Outflow or both in place of Amount. Include an External ID column if your export has one."))
				.child(Text("Ambiguous slash dates use month/day/year. For example, 03/04/2026 is March 4."))
				.child(labeled_editor(
					"CSV data",
					TextArea()
						.class("h-36")
						.placeholder("Date,Description,Amount\n2026-01-15,Grocery store,-45.50")
						.value(draft)
						.read_only(!editable)
						.autocorrect(false)
						.on_change(move |value| {
							if edit_scope.active() && stage.get().editable() {
								csv.set(value.to_owned());
								stage.set(Stage::Editing);
							}
						}),
					1,
				))
				.child((if matches!(current, Stage::Editing) { SketchPrimary("Preview rows") } else { calm::action("Preview rows") }).enabled(can_preview).on_press(move || {
					if preview_scope.active()
						&& stage.get().editable()
						&& selected.get() == selected_id
						&& let Some(currency) = currency
					{
						stage.set(Stage::Preview(Arc::new(import_csv::parse(&csv.get(), currency))));
					}
				})),
		);
	match (current, account) {
		(Stage::Preview(preview), Some(account)) => {
			body = body.child(preview_card(&preview, account));
			let count = preview.rows.len();
			if count > 0
				&& count <= import_csv::MAX_ROWS
				&& let Some(account_id) = account.id.clone()
			{
				let scope = scope.clone();
				let label = if count == 1 {
					"Import 1 transaction".into()
				} else {
					format!("Import {count} transactions")
				};
				body = body.child(SketchPrimary(label).on_press(move || {
					if scope.active()
						&& selected.get().as_ref() == Some(&account_id)
						&& let Stage::Preview(current) = stage.get()
						&& Arc::ptr_eq(&current, &preview)
					{
						scope.submit(account_id.clone(), current, stage);
					}
				}));
			}
		}
		(Stage::Submitting, _) => {
			body = body.child(Text("Importing transactions…").role(Role::Status));
		}
		(Stage::Finished(report), Some(account)) => {
			body = body
				.child(report_card(&report))
				.child(register_button(scope, account.id.clone()));
		}
		(Stage::Rejected, _) => {
			body = body.child(
				Text("The import was rejected. Check the target account and preview again.")
					.role(Role::Alert),
			);
		}
		(Stage::Unconfirmed, Some(account)) => {
			body = body
				.child(
					Text(
						"Could not confirm the import. Check the register before importing again.",
					)
					.role(Role::Alert),
				)
				.child(register_button(scope, account.id.clone()));
		}
		_ => {}
	}
	body
}

fn register_button(scope: &Scope, account_id: Option<String>) -> Element {
	let scope = scope.clone();
	SketchPrimary("View account register").on_press(move || {
		if scope.active() {
			scope.budget_accounts.invalidate();
			scope.navigation.replace(scope.accounts(account_id.clone()));
		}
	})
}

#[component]
pub fn Page(route: &Import, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if !session.is_signed_in() {
		let navigation = navigation.clone();
		return View()
			.child(Text("Sign in to import transactions."))
			.child(SketchPrimary("Sign in").on_press(move || navigation.replace(Login)));
	}

	let generation = session.generation();
	let key = (&route.entity_id, generation);
	let scope = Scope {
		route: route.clone(),
		navigation: navigation.clone(),
		budget_accounts: BudgetAccounts::for_budget(&session, &route.entity_id),
		session,
		generation,
	};
	let choices = remember_keyed(&key, || Choices::Loading);
	let selected = remember_keyed(&key, || None);
	let csv = remember_keyed(&key, String::new);
	let stage = remember_keyed(&key, Stage::default);
	let chooser = remember_keyed(&key, || false);
	remember_keyed(&key, || scope.load_accounts(choices));

	let form = match choices.get() {
		Choices::Loading => calm::status("Loading accounts…"),
		Choices::Unavailable => {
			let scope = scope.clone();
			calm::error_retry("Could not load accounts for this entity.", move || {
				if scope.active() && matches!(choices.get(), Choices::Unavailable) {
					scope.load_accounts(choices);
				}
			})
		}
		Choices::Ready(accounts) => form(&scope, &accounts, selected, csv, stage, chooser),
	};
	let back = calm::action("‹ Accounts")
		.aria_label("Back to accounts")
		.enabled(!matches!(stage.get(), Stage::Submitting))
		.on_press(move || {
			if scope.active() && !matches!(stage.get(), Stage::Submitting) {
				crate::navigation::return_to(&scope.navigation, scope.accounts(None));
			}
		});
	calm::page(Some(back), None, "Import", form)
}

#[cfg(test)]
mod tests {
	use std::io::BufRead;
	use std::io::BufReader;
	use std::io::Read;
	use std::io::Write;
	use std::net::TcpListener;
	use std::time::Duration;

	use leptoskit::native::NativeKind;
	use leptoskit::remember::ScreenState;
	use leptoskit_router::Routable;
	use leptoskit_testing::Finder;
	use leptoskit_testing::Queries;
	use leptoskit_testing::WidgetTester;
	use openbudget_serverpod_client::Client;
	use openbudget_serverpod_client::Environment;
	use reactive_graph::owner::Owner;
	use serde_json::Value;
	use serde_json::json;

	use super::*;

	const CSV: &str = concat!(
		"Date,Description,Amount,External ID\n",
		"2026-01-15,\"Deli, \"\"Central\"\"\nbranch\",\"-1,200.05\",bank-1\n",
		"invalid,Skip me,9.00,\n",
		"2026-01-16,Pay,1500.00,\n",
		"2025-12-30,Locked,1.00,\n",
	);

	fn import_route() -> Import {
		Import {
			entity_id: "home".into(),
		}
	}

	fn account(id: &str, name: &str, currency: &str, balance: i64) -> Value {
		json!({
			"id": id, "entityId": "home", "name": name, "kind": "checking",
			"currencyCode": currency, "balanceSource": "transactions",
			"balanceMinor": balance, "onBudget": true
		})
	}

	struct Exchange(&'static str, Value, Option<Value>);

	fn fixture(exchanges: Vec<Exchange>) -> (session::Session, std::thread::JoinHandle<()>) {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		listener.set_nonblocking(true).unwrap();
		let client_url = format!("http://{}/api", listener.local_addr().unwrap());
		let session =
			session::Session::new(Client::new(Environment::Dev, Some(&client_url)).unwrap());
		session.sign_in(
			serde_json::from_value(json!({
				"authStrategy": "jwt", "token": "test-token", "authUserId": "test-user", "scopeNames": []
			}))
			.unwrap(),
		);

		let server = std::thread::spawn(move || {
			for Exchange(path, payload, response) in exchanges {
				let deadline = std::time::Instant::now() + Duration::from_secs(5);
				let mut socket = loop {
					match listener.accept() {
						Ok((socket, _)) => break socket,
						Err(error)
							if error.kind() == std::io::ErrorKind::WouldBlock
								&& std::time::Instant::now() < deadline =>
						{
							std::thread::sleep(Duration::from_millis(5));
						}
						Err(error) => panic!("expected {path}: {error}"),
					}
				};
				socket.set_nonblocking(false).unwrap();
				socket
					.set_read_timeout(Some(Duration::from_secs(5)))
					.unwrap();
				let mut reader = BufReader::new(&socket);
				let mut line = String::new();
				reader.read_line(&mut line).unwrap();
				assert_eq!(line.trim_end(), format!("POST /api/{path} HTTP/1.1"));
				let mut authorized = false;
				let mut length = None;
				loop {
					line.clear();
					assert_ne!(reader.read_line(&mut line).unwrap(), 0);
					if line == "\r\n" {
						break;
					}
					let (name, value) = line.split_once(':').unwrap();
					if name.eq_ignore_ascii_case("content-length") {
						length = Some(value.trim().parse().unwrap());
					}
					authorized |= name.eq_ignore_ascii_case("authorization")
						&& value.trim() == "Bearer test-token";
				}
				assert!(authorized);
				let mut body = vec![0; length.unwrap()];
				reader.read_exact(&mut body).unwrap();
				assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), payload);
				if let Some(response) = response {
					let response = response.to_string();
					write!(
						socket,
						"HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
						response.len(),
					)
					.unwrap();
				}
			}
			std::thread::sleep(Duration::from_millis(60));
			assert!(
				matches!(listener.accept(), Err(error) if error.kind() == std::io::ErrorKind::WouldBlock)
			);
		});
		(session, server)
	}

	fn mount(navigation: Navigation, session: session::Session) -> WidgetTester {
		let owner = Owner::new();
		let screen = owner.with(ScreenState::new);
		WidgetTester::new(
			move || {
				owner.with(|| {
					screen.provide();
					session::install(Ok(session.clone()));
					screen.build(|| navigation.render())
				})
			},
			390.0,
			1900.0,
		)
		.unwrap()
	}

	fn button(label: &str) -> Finder {
		Finder::aria_role(Role::Button, label)
	}

	fn radio(label: &str) -> Finder {
		Finder::aria_role(Role::Radio, label)
	}

	async fn wait_for(tester: &mut WidgetTester, text: &str) {
		tokio::time::timeout(Duration::from_secs(5), async {
			while tester.query_by_text(text).unwrap().is_none() {
				tokio::time::sleep(Duration::from_millis(10)).await;
				tester.pump();
			}
		})
		.await
		.unwrap_or_else(|_| panic!("{text} missing\n{}", tester.describe()));
	}

	#[test]
	fn routes_round_trip_the_entity_and_register_target() {
		for (route, path) in [
			(import_route().into(), "/budgets/home/import"),
			(
				Accounts {
					entity_id: "home".into(),
					initial_account_id: Some("bank".into()),
				}
				.into(),
				"/budgets/home/accounts?initial_account_id=bank",
			),
		] {
			assert_eq!(crate::routes::Route::parse(path).unwrap(), route);
			assert_eq!(route.href().as_str(), path);
		}
	}

	#[tokio::test(flavor = "current_thread")]
	async fn confirms_an_ordered_batch_reports_partial_and_repeat_results_and_refreshes_register() {
		let bank = account("bank", "Bank", "GBP", 0);
		let mut tracking = account("tracking", "Savings", "GBP", 0);
		tracking["onBudget"] = false.into();
		let yen = account("yen", "Yen", "JPY", 0);
		let mut other = account("other", "Other entity", "GBP", 0);
		other["entityId"] = "elsewhere".into();
		let mut closed = account("closed", "Closed", "GBP", 0);
		closed["closedAt"] = "2026-01-01".into();
		let mut valuation = account("valuation", "Valuation", "GBP", 0);
		valuation["balanceSource"] = "valuation".into();
		let accounts = json!([bank, tracking, yen, other, closed, valuation]);
		let account_request = json!({"entityId":"home"});
		let batch = json!({"accountId":"tracking","rows":[
			{"__className__":"ImportRow","date":"2026-01-15T00:00:00.000Z","description":"Deli, \"Central\"\nbranch","amountMinor":-120005,"externalId":"bank-1"},
			{"__className__":"ImportRow","date":"2026-01-16T00:00:00.000Z","description":"Pay","amountMinor":150000},
			{"__className__":"ImportRow","date":"2025-12-30T00:00:00.000Z","description":"Locked","amountMinor":100}
		]});
		let result = |inserted, duplicates| {
			json!({
				"__className__":"ImportResult", "insertedCount":inserted, "skippedDuplicateCount":duplicates,
				"errors":["2: The entity period lock rejects this date"]
			})
		};
		let mut updated = tracking;
		updated["balanceMinor"] = 29995.into();
		let (session, server) = fixture(vec![
			Exchange(
				"account/list",
				account_request.clone(),
				Some(accounts.clone()),
			),
			Exchange(
				"account/list",
				account_request.clone(),
				Some(accounts.clone()),
			),
			Exchange("transaction/importRows", batch.clone(), Some(result(2, 0))),
			Exchange("transaction/importRows", batch, Some(result(0, 2))),
			Exchange(
				"account/list",
				account_request,
				Some(json!([bank, yen, updated])),
			),
			Exchange(
				"transaction/list",
				json!({"query":{
					"__className__":"TransactionQuery", "entityId":"home", "accountId":"tracking",
					"uncategorizedOnly":false, "limit":50
				}}),
				Some(json!({"items":[{
					"transaction":{"id":"posting", "accountId":"tracking", "date":"2026-01-16T00:00:00.000Z",
						"amountMinor":150000,"description":"Pay"},
					"accountCurrencyCode":"GBP", "accountName":"Savings"
				}]})),
			),
		]);

		tokio::task::LocalSet::new()
			.run_until(async {
				let navigation = Navigation::new(Accounts {
					entity_id: "home".into(),
					initial_account_id: None,
				});
				let mut tester = mount(navigation.clone(), session);
				wait_for(&mut tester, "Bank").await;
				assert!(tester.query_by_text("Savings").unwrap().is_none());
				tester.tap(&button("Import transactions")).unwrap();
				wait_for(&mut tester, "Target account").await;
				tester
					.tap(&button("Target account: Choose account"))
					.unwrap();
				for label in ["Other entity", "Closed", "Valuation"] {
					assert!(tester.query(&radio(label)).unwrap().is_none());
				}

				let editor = Finder::label("CSV data");
				let preview = button("Preview rows");
				let confirm = button("Import 3 transactions");
				tester.enter_text(&editor, CSV).unwrap();
				let field = tester.get(&editor).unwrap();
				assert_eq!(field.kind, NativeKind::TextArea);
				assert_eq!(field.props.value.as_deref(), Some(CSV));
				assert!(tester.tap(&preview).is_err());

				tester.tap(&radio("Savings")).unwrap();
				tester.tap(&preview).unwrap();
				tester.get_by_text("3 ready").unwrap();
				tester.get_by_text("1 skipped locally").unwrap();
				tester.get_by_text("15 Jan 2026").unwrap();
				tester.get_by_text("Deli, \"Central\"\nbranch").unwrap();
				tester.get_by_text("-£1,200.05").unwrap();
				tester.enter_text(&editor, CSV.trim()).unwrap();
				assert!(tester.query(&confirm).unwrap().is_none());
				tester.tap(&preview).unwrap();
				tester.tap(&button("Target account: Savings")).unwrap();
				tester.tap(&radio("Yen")).unwrap();
				assert!(tester.query(&confirm).unwrap().is_none());
				tester.tap(&preview).unwrap();
				tester.get_by_text("0 ready").unwrap();
				tester.get_by_text("4 skipped locally").unwrap();

				tester.tap(&button("Target account: Yen")).unwrap();
				tester.tap(&radio("Savings")).unwrap();
				tester.tap(&preview).unwrap();
				tester.tap(&confirm).unwrap();
				tester.get_by_text("Importing transactions…").unwrap();
				assert!(tester.tap(&confirm).is_err());
				assert!(tester.tap(&preview).is_err());
				assert!(tester.tap(&button("Back to accounts")).is_err());
				wait_for(&mut tester, "2 imported").await;
				tester.get_by_text("0 duplicates skipped").unwrap();
				tester.get_by_text("1 rejected").unwrap();
				tester
					.get_by_text("Row 6: The entity period lock rejects this date")
					.unwrap();
				tester
					.get_by_text("Row 4: Enter a valid calendar date.")
					.unwrap();

				tester.tap(&preview).unwrap();
				tester.tap(&confirm).unwrap();
				wait_for(&mut tester, "0 imported").await;
				tester.get_by_text("2 duplicates skipped").unwrap();
				tester.get_by_text("1 rejected").unwrap();
				tester.tap(&button("View account register")).unwrap();
				wait_for(&mut tester, "16 Jan 2026").await;
				tester.get_by_text("Pay").unwrap();
				tester.get_by_text("£1,500.00").unwrap();
				tester.get_by_text("£299.95").unwrap();
				assert_eq!(
					navigation.current(),
					Accounts {
						entity_id: "home".into(),
						initial_account_id: Some("tracking".into())
					}
					.into()
				);
			})
			.await;
		server.join().unwrap();
	}

	#[tokio::test(flavor = "current_thread")]
	async fn dropping_the_response_freezes_the_preview_without_resending() {
		let (session, server) = fixture(vec![
			Exchange(
				"account/list",
				json!({"entityId":"home"}),
				Some(json!([account("bank", "Bank", "GBP", 0)])),
			),
			Exchange(
				"transaction/importRows",
				json!({"accountId":"bank","rows":[
					{"__className__":"ImportRow","date":"2026-01-15T00:00:00.000Z","description":"Deli","amountMinor":-123}
				]}),
				None,
			),
		]);

		tokio::task::LocalSet::new()
			.run_until(async {
				let mut tester = mount(Navigation::new(import_route()), session);
				wait_for(&mut tester, "Target account").await;
				tester
					.tap(&button("Target account: Choose account"))
					.unwrap();
				tester.tap(&radio("Bank")).unwrap();
				tester
					.enter_text(
						&Finder::label("CSV data"),
						"Date,Description,Amount\n2026-01-15,Deli,-1.23",
					)
					.unwrap();
				tester.tap(&button("Preview rows")).unwrap();
				tester.tap(&button("Import 1 transaction")).unwrap();
				wait_for(
					&mut tester,
					"Could not confirm the import. Check the register before importing again.",
				)
				.await;
				assert!(tester.tap(&button("Preview rows")).is_err());
				assert!(tester.tap(&button("Import 1 transaction")).is_err());
				tester.get(&button("View account register")).unwrap();
			})
			.await;
		server.join().unwrap();
	}
}
