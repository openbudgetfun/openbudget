use leptoskit::prelude::*;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_kit_app::components::balances::BalanceList;
use openbudget_kit_app::components::balances::BalanceState;
use openbudget_kit_app::components::move_money;
use openbudget_kit_app::routes::Navigation;
use openbudget_kit_app::routes::Plan;
use openbudget_kit_app::routes::Route;
use openbudget_kit_app::services::session::Session;
use openbudget_serverpod_client::BudgetMonth;
use openbudget_serverpod_client::Client;
use openbudget_serverpod_client::Environment;

const PLAN: &str = r#"{"entityId":"entity","month":202611,"currencyCode":"JPY","summary":{"month":202611,"incomeMinor":100,"uncategorizedMinor":0,"fxDifferenceMinor":0,"allocatedMinor":50,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,"readyToAssignMinor":50,"availableMinor":50},"categories":[],"envelopes":[{"envelope":{"id":"food","entityId":"entity","categoryId":"cat","name":"Food","sortOrder":0,"isHidden":false,"createdAt":"2026-01-01","updatedAt":"2026-01-01"},"carryoverMinor":0,"allocatedMinor":50,"activityMinor":0,"availableMinor":50,"goalUnderfundedMinor":0}]}"#;

#[test]
fn move_form_rejects_invalid_precision_and_prevents_busy_submit() {
	let owner = reactive_graph::owner::Owner::new();
	owner.with(|| {
		let plan: BudgetMonth = serde_json::from_str(PLAN).unwrap();
		let session =
			Session::new(Client::new(Environment::Dev, Some("http://127.0.0.1:9")).unwrap());
		let navigation = Navigation::new(Route::Plan(Plan {
			entity_id: "entity".into(),
		}));
		let month = RwSignal::new("202611".to_string());
		let busy = RwSignal::new(false);
		let snapshot = RwSignal::new(Some(plan));
		let output = RwSignal::new(String::new());
		let state = leptoskit::native::remember::ScreenState::new();
		state.provide();
		let mut tester = WidgetTester::new(
			move || {
				state.build(|| {
					move_money::panel(
						session.clone(),
						navigation.clone(),
						"entity".into(),
						month,
						busy,
						snapshot,
						output,
					)
				})
			},
			390.0,
			1200.0,
		)
		.unwrap();
		tester.tap(&Finder::test_id("destination-food")).unwrap();
		tester
			.enter_text(&Finder::label("Move amount"), "1.5")
			.unwrap();
		tester.tap(&Finder::test_id("submit-move")).unwrap();
		tester
			.get_by_text("Enter a positive amount with valid currency precision.")
			.unwrap();
		busy.set(true);
		tester
			.enter_text(&Finder::label("Move amount"), "1")
			.unwrap();
		tester.tap(&Finder::test_id("submit-move")).unwrap();
		assert!(busy.get());
	});
}

#[tokio::test(flavor = "current_thread")]
async fn form_applies_successful_snapshot_and_reports_rejection() {
	use std::io::Read;
	use std::io::Write;
	use std::net::TcpListener;
	use std::sync::mpsc;
	for status in [200, 400] {
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let url = format!("http://{}", listener.local_addr().unwrap());
		let (tx, rx) = mpsc::channel();
		let worker = std::thread::spawn(move || {
			let (mut socket, _) = listener.accept().unwrap();
			let mut bytes = Vec::new();
			let mut buf = [0; 4096];
			loop {
				let n = socket.read(&mut buf).unwrap();
				bytes.extend_from_slice(&buf[..n]);
				if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
					let head = String::from_utf8_lossy(&bytes[..end]);
					let len: usize = head
						.lines()
						.find_map(|line| {
							line.to_lowercase()
								.strip_prefix("content-length:")
								.map(|v| v.trim().parse().unwrap())
						})
						.unwrap();
					if bytes.len() >= end + 4 + len {
						break;
					}
				}
			}
			tx.send(String::from_utf8(bytes).unwrap()).unwrap();
			std::thread::sleep(std::time::Duration::from_millis(50));
			let body = if status == 200 {
				PLAN.replace("\"readyToAssignMinor\":50", "\"readyToAssignMinor\":45")
					.replace(
						"\"availableMinor\":50,\"goalUnderfundedMinor\":0",
						"\"availableMinor\":55,\"goalUnderfundedMinor\":0",
					)
			} else {
				"{}".to_owned()
			};
			write!(
				socket,
				"HTTP/1.1 {status} reply\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
				body.len()
			)
			.unwrap();
		});
		tokio::task::LocalSet::new()
			.run_until(async {
				let owner = reactive_graph::owner::Owner::new();
				let (mut tester, busy, output, snapshot) = owner.with(|| {
					let session = Session::new(Client::new(Environment::Dev, Some(&url)).unwrap());
					session.sign_in(
						serde_json::from_str(
							r#"{"authStrategy":"jwt","token":"synthetic","authUserId":"user","scopeNames":[]}"#,
						)
						.unwrap(),
					);
					let navigation = Navigation::new(Route::Plan(Plan {
						entity_id: "entity".into(),
					}));
					let month = RwSignal::new("202611".to_string());
					let busy = RwSignal::new(false);
					let snapshot = RwSignal::new(Some(serde_json::from_str(PLAN).unwrap()));
					let output = RwSignal::new(String::new());
					let state = leptoskit::native::remember::ScreenState::new();
					state.provide();
					let tester = WidgetTester::new(
						move || {
							state.build(|| {
								View()
									.child(Text(output.get()))
									.child(snapshot.with(|plan| {
										match plan {
											Some(plan) => {
												BalanceList(BalanceState::Ready {
													month: plan,
													currency_code: &plan.currency_code,
												})
											}
											None => View(),
										}
									}))
									.child(move_money::panel(
										session.clone(),
										navigation.clone(),
										"entity".into(),
										month,
										busy,
										snapshot,
										output,
									))
							})
						},
						390.0,
						1200.0,
					)
					.unwrap();
					(tester, busy, output, snapshot)
				});
				owner.with(|| {
					tester.tap(&Finder::test_id("destination-food")).unwrap();
					tester
						.enter_text(&Finder::label("Move amount"), "5")
						.unwrap();
					tester.tap(&Finder::test_id("submit-move")).unwrap();
					assert!(busy.get());
					tester.tap(&Finder::test_id("submit-move")).unwrap();
				});
				for _ in 0..100 {
					tokio::time::sleep(std::time::Duration::from_millis(10)).await;
					if owner.with(|| !busy.get()) {
						break;
					}
				}
				owner.with(|| {
					tester.pump();
					assert!(!busy.get());
					if status == 200 {
						tester.get_by_text("Money moved between envelopes").unwrap();
						assert!(output.get().contains("45"));
						assert_eq!(snapshot.get().unwrap().envelopes[0].available_minor, 55);
						tester.get_by_text("¥55").unwrap();
					} else {
						tester
							.get_by_text("Could not move money. Please try again.")
							.unwrap();
						assert!(output.get().is_empty());
					}
				});
			})
			.await;
		let request = rx.recv().unwrap();
		assert!(request.contains("/budget/moveMoney"));
		assert!(request.contains("\"amountMinor\":5"));
		worker.join().unwrap();
	}
}
