//! Monthly plan for one entity.
use leptoskit::prelude::*;
use leptoskit_router::Route;
use openbudget_serverpod_client::BudgetMonth;

use crate::components::balances::BalanceList;
use crate::components::balances::BalanceState;
use crate::components::move_money;
use crate::routes::Accounts;
use crate::routes::Assistant;
use crate::routes::Home;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::session;
use crate::services::tasks;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Plan {
	pub entity_id: String,
}

fn load(
	session: session::Session,
	navigation: Navigation,
	entity_id: String,
	key: i32,
	month: RwSignal<String>,
	output: RwSignal<String>,
	busy: RwSignal<bool>,
	snapshot: RwSignal<Option<BudgetMonth>>,
) {
	if busy.get() {
		return;
	}
	if !(1..=12).contains(&(key % 100)) || !(1000..=9999).contains(&(key / 100)) {
		output.set("Enter a valid month as YYYYMM.".into());
		return;
	}
	snapshot.set(None);
	month.set(key.to_string());
	busy.set(true);
	output.set(String::new());
	tasks::spawn(async move {
		let expected_entity = entity_id.clone();
		let result = session
			.request(move |client, token| {
				let entity_id = entity_id.clone();
				async move { client.budget_month(&token, &entity_id, key).await }
			})
			.await;
		busy.set(false);
		if navigation.current()
			!= crate::routes::Route::Plan(Plan {
				entity_id: expected_entity.clone(),
			}) {
			return;
		}
		if month.get().parse::<i32>() != Ok(key) {
			return;
		}
		match result {
			Ok(plan) if plan.entity_id == expected_entity && plan.month == key => {
				snapshot.set(Some(plan.clone()));
				output.set(format_plan(&plan));
			}
			_ => output.set("Could not load this month. Try again.".into()),
		}
	});
}

pub(crate) fn format_plan(plan: &BudgetMonth) -> String {
	let mut lines = vec![format!(
		"Ready to Assign {}",
		openbudget_money::format_minor_for_code(
			plan.summary.ready_to_assign_minor,
			&plan.currency_code
		)
	)];
	for category in &plan.categories {
		lines.push(category.name.clone());
		for item in plan
			.envelopes
			.iter()
			.filter(|item| Some(&item.envelope.category_id) == category.id.as_ref())
		{
			lines.push(format!(
				"{} — Assigned {} · Activity {} · Available {}",
				item.envelope.name,
				openbudget_money::format_minor_for_code(item.allocated_minor, &plan.currency_code),
				openbudget_money::format_minor_for_code(item.activity_minor, &plan.currency_code),
				openbudget_money::format_minor_for_code(item.available_minor, &plan.currency_code)
			));
		}
	}
	if plan.categories.is_empty() {
		lines.push("No categories yet.".into());
	}
	lines.join("\n")
}

fn adjacent(key: i32, direction: i32) -> Option<i32> {
	let year = key / 100;
	let month = key % 100;
	if !(1000..=9999).contains(&year) || !(1..=12).contains(&month) {
		return None;
	}
	let index = year * 12 + month - 1 + direction;
	let next = (index / 12) * 100 + (index % 12) + 1;
	(100001..=999912).contains(&next).then_some(next)
}

#[component]
pub fn Page(route: &Plan, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if !session.is_signed_in() {
		let navigation = navigation.clone();
		return View()
			.class("gap-4 p-6")
			.child(Text("Sign in to see your plan."))
			.child(Button("Sign in").on_press(move || navigation.replace(Login)));
	}
	let month = remember_keyed(&route.entity_id, String::new);
	let output = remember_keyed(&route.entity_id, String::new);
	let busy = remember_keyed(&route.entity_id, || false);
	let snapshot = remember_keyed(&route.entity_id, || None::<BudgetMonth>);
	let entity_id = route.entity_id.clone();
	let initial_session = session.clone();
	let initial_navigation = navigation.clone();
	let initial_entity = entity_id.clone();
	let _started = remember_keyed(&route.entity_id, move || {
		busy.set(true);
		output.set("Loading month…".into());
		tasks::spawn(async move {
			let result = initial_session
				.request(|client, token| async move { client.list_entity_summaries(&token).await })
				.await;
			if initial_navigation.current()
				!= crate::routes::Route::Plan(Plan {
					entity_id: initial_entity.clone(),
				}) {
				return;
			}
			busy.set(false);
			match result {
				Ok(summaries) => {
					match summaries.into_iter().find(|summary| {
						summary.entity.id.as_deref() == Some(initial_entity.as_str())
					}) {
						Some(summary) => {
							load(
								initial_session,
								initial_navigation,
								initial_entity,
								summary.month,
								month,
								output,
								busy,
								snapshot,
							)
						}
						None => output.set("This entity is unavailable.".into()),
					}
				}
				Err(_) => {
					output.set("Could not load the current month. Enter a month to retry.".into())
				}
			}
		});
		true
	});
	let account_entity = entity_id.clone();
	let account_nav = navigation.clone();
	let home = navigation.clone();
	let assistant = navigation.clone();
	let assistant_entity = entity_id.clone();
	let tax_nav = navigation.clone();
	let tax_id = route.entity_id.clone();
	let load_nav = navigation.clone();
	let load_session = session.clone();
	let load_entity = entity_id.clone();
	let previous_nav = navigation.clone();
	let previous_session = session.clone();
	let previous_entity = entity_id.clone();
	let next_nav = navigation.clone();
	let move_session = session.clone();
	let move_nav = navigation.clone();
	let move_entity = entity_id.clone();
	ScrollView()
		.class("gap-4 p-6")
		.child(Heading(1, "Monthly plan"))
		.child(Text("Enter a month as YYYYMM."))
		.child(
			TextInput()
				.placeholder("YYYYMM")
				.aria_label("Month")
				.value(month.get())
				.on_change(move |value| {
					month.set(value.to_owned());
					snapshot.set(None);
				}),
		)
		.child(
			Button(if busy.get() {
				"Loading…"
			} else {
				"Load month"
			})
			.on_press(move || {
				let Ok(key) = month.get().parse::<i32>() else {
					output.set("Enter a month as YYYYMM.".into());
					return;
				};
				load(
					load_session.clone(),
					load_nav.clone(),
					load_entity.clone(),
					key,
					month,
					output,
					busy,
					snapshot,
				);
			}),
		)
		.child(Button("Previous month").on_press(move || {
			if let Some(key) = month
				.get()
				.parse::<i32>()
				.ok()
				.and_then(|key| adjacent(key, -1))
			{
				load(
					previous_session.clone(),
					previous_nav.clone(),
					previous_entity.clone(),
					key,
					month,
					output,
					busy,
					snapshot,
				);
			}
		}))
		.child(Button("Next month").on_press(move || {
			if let Some(key) = month
				.get()
				.parse::<i32>()
				.ok()
				.and_then(|key| adjacent(key, 1))
			{
				load(
					session.clone(),
					next_nav.clone(),
					entity_id.clone(),
					key,
					month,
					output,
					busy,
					snapshot,
				);
			}
		}))
		.child(Text(output.get()))
		.child(snapshot.with(|month| {
			match month {
				Some(month) => {
					BalanceList(BalanceState::Ready {
						month,
						currency_code: &month.currency_code,
					})
				}
				None if busy.get() => BalanceList(BalanceState::Loading),
				None => View(),
			}
		}))
		.child(Button("Money Guide").on_press(move || {
			assistant.navigate(Assistant {
				entity_id: assistant_entity.clone(),
			})
		}))
		.child(Button("Accounts").on_press(move || {
			account_nav.navigate(Accounts {
				entity_id: account_entity.clone(),
			})
		}))
		.child(move_money::panel(
			move_session,
			move_nav,
			move_entity,
			month,
			busy,
			snapshot,
			output,
		))
		.child(Button("Taxes").on_press(move || {
			tax_nav.navigate(crate::routes::Tax {
				entity_id: tax_id.clone(),
			})
		}))
		.child(Button("Entities").on_press(move || home.navigate(Home)))
}

#[cfg(test)]
mod tests {
	use std::io::Read;
	use std::io::Write;
	use std::net::TcpListener;
	use std::time::Duration;

	use leptoskit::remember::ScreenState;
	use leptoskit_testing::Finder;
	use leptoskit_testing::Queries;
	use leptoskit_testing::WidgetTester;
	use openbudget_serverpod_client::Client;
	use openbudget_serverpod_client::Environment;
	use reactive_graph::owner::Owner;

	use super::*;

	#[tokio::test(flavor = "current_thread")]
	async fn current_and_adjacent_months_populate_balances() {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let url = format!("http://{}/", listener.local_addr().unwrap());
		let server = std::thread::spawn(move || {
			let mut requests = Vec::new();
			for index in 0..3 {
				let (mut stream, _) = listener.accept().unwrap();
				stream
					.set_read_timeout(Some(Duration::from_secs(5)))
					.unwrap();
				let mut bytes = Vec::new();
				let header_end = loop {
					let mut buffer = [0; 4096];
					let count = stream.read(&mut buffer).unwrap();
					assert!(count > 0);
					bytes.extend_from_slice(&buffer[..count]);
					if let Some(offset) = bytes.windows(4).position(|part| part == b"\r\n\r\n") {
						break offset + 4;
					}
				};
				let headers = String::from_utf8_lossy(&bytes[..header_end]);
				let length: usize = headers
					.lines()
					.find_map(|line| {
						let (name, value) = line.split_once(':')?;
						name.eq_ignore_ascii_case("content-length")
							.then(|| value.trim().parse().unwrap())
					})
					.unwrap();
				while bytes.len() < header_end + length {
					let mut buffer = [0; 4096];
					let count = stream.read(&mut buffer).unwrap();
					assert!(count > 0);
					bytes.extend_from_slice(&buffer[..count]);
				}
				requests.push(
					serde_json::from_slice::<serde_json::Value>(
						&bytes[header_end..header_end + length],
					)
					.unwrap(),
				);
				let response = if index == 0 {
					serde_json::json!([{"entity":{"id":"id","ownerId":"owner","name":"Home","kind":"individual","countryCode":"GB","baseCurrencyCode":"GBP","timeZone":"Europe/London","accountingMode":"envelope","fiscalYearEndMonth":12,"fiscalYearEndDay":31,"includeInNetWorth":true,"sortOrder":0,"createdAt":"2026-01-01T00:00:00.000Z","updatedAt":"2026-01-01T00:00:00.000Z"},"month":202612}])
				} else {
					let (month, name, available) = if index == 1 { (202612, "Current food", 1234) } else { (202611, "Previous food", 5678) };
					serde_json::json!({"entityId":"id","month":month,"currencyCode":"GBP","categories":[],"summary":{"month":month,"incomeMinor":0,"uncategorizedMinor":0,"fxDifferenceMinor":0,"allocatedMinor":0,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,"readyToAssignMinor":0,"availableMinor":0},"envelopes":[{"envelope":{"id":"food","entityId":"id","categoryId":"c","name":name,"sortOrder":0,"isHidden":false,"createdAt":"now","updatedAt":"now"},"carryoverMinor":0,"allocatedMinor":0,"activityMinor":0,"availableMinor":available,"goalUnderfundedMinor":0}]})
				}.to_string();
				write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", response.len(), response).unwrap();
			}
			requests
		});
		tokio::task::LocalSet::new()
			.run_until(async move {
				let session =
					session::Session::new(Client::new(Environment::Dev, Some(&url)).unwrap());
				session.sign_in(
					serde_json::from_value(
						serde_json::json!({"authStrategy":"jwt","token":"token","authUserId":"user","scopeNames":[]}),
					)
					.unwrap(),
				);
				let owner = Owner::new();
				let state = owner.with(ScreenState::new);
				let route = Plan {
					entity_id: "id".into(),
				};
				let navigation = Navigation::new(crate::routes::Route::Plan(route.clone()));
				let mut tester = WidgetTester::new(
					move || {
						owner.with(|| {
							state.provide();
							session::install(Ok(session.clone()));
							state.build(|| Page(&route, &navigation))
						})
					},
					390.0,
					844.0,
				)
				.unwrap();
				for _ in 0..200 {
					tokio::time::sleep(Duration::from_millis(10)).await;
					tester.pump();
					if tester.query_by_text("£12.34").unwrap().is_some() {
						break;
					}
				}
				assert_eq!(tester.query_all_by_text("Current food").len(), 3);
				tester.get_by_text("£12.34").unwrap();
				assert!(tester.query_all_by_text("Previous food").is_empty());
				tester.tap(&Finder::text("Previous month")).unwrap();
				for _ in 0..200 {
					tokio::time::sleep(Duration::from_millis(10)).await;
					tester.pump();
					if tester.query_by_text("£56.78").unwrap().is_some() {
						break;
					}
				}
				assert_eq!(tester.query_all_by_text("Previous food").len(), 3);
				tester.get_by_text("£56.78").unwrap();
				assert!(tester.query_all_by_text("Current food").is_empty());
				assert!(tester.query_by_text("£12.34").unwrap().is_none());
			})
			.await;
		let requests = server.join().unwrap();
		assert_eq!(requests[1]["month"], 202612);
		assert_eq!(requests[2]["month"], 202611);
	}
}
