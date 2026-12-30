//! The inbox and the choices: what is read and sent, where each
//! notification leads, and what is said when something does not go through.

use leptoskit::native::Tristate;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use super::*;
use crate::routes::Home;
use crate::test_api::*;

const TOKEN: Option<&str> = Some("test-token");

fn item(id: &str, topic: &str, budget: Option<&str>, about: Option<&str>, read: bool) -> Value {
	json!({
		"id": id, "topic": topic, "entityId": budget, "entityName": budget.map(|_| "Household"),
		"subjectId": about, "createdAt": "2026-12-02T10:00:00Z", "read": read,
	})
}

fn answer(items: Vec<Value>) -> Value {
	let unread = items
		.iter()
		.filter(|item| item["read"] == json!(false))
		.count();
	json!({"items": items, "unread": unread})
}

fn row(name: &str) -> Finder {
	link(name)
}

async fn opened(items: Vec<Value>) -> (Fixture, WidgetTester, Navigation) {
	let mut api = Fixture::new().await;
	let (tester, navigation) = mount(api.session.clone(), Inbox::default());
	api.expect("notification/list", TOKEN, json!({}))
		.await
		.reply(answer(items));
	(api, tester, navigation)
}

const BILL: &str = "New: A bill is due soon. on 2 Dec 2026";
const FINE: &str = "A fine or fee has a deadline coming up. on 2 Dec 2026";

#[tokio::test]
async fn the_inbox_says_what_is_new_and_a_press_reads_and_opens_it() {
	LocalSet::new()
		.run_until(async {
			let (mut api, mut tester, navigation) = opened(vec![
				item("n2", "billDue", Some("home"), Some("bill-1"), false),
				item("n1", "fineDeadline", Some("home"), Some("fine-1"), true),
			])
			.await;
			wait_for(&mut tester, "1 new notification").await;
			tester.find(&row(BILL)).unwrap();
			tester.find(&row(FINE)).unwrap();
			assert_eq!(
				tester.find_all(&Finder::test_id("notification-new")).len(),
				1
			);
			guard(&mut tester, "inbox");
			assert_accessible(&tester, "inbox");
			assert_words_fit(&mut tester, "inbox");
			assert_eq!(api.session.slot::<Unread>().get(), 1);

			press(&mut tester, &row(BILL)).await;
			let route: Route = Recurring {
				id: Some("bill-1".into()),
				..Recurring::new("home")
			}
			.into();
			assert_eq!(navigation.current(), route);
			api.expect("notification/markRead", TOKEN, json!({"id": "n2"}))
				.await
				.reply(json!(0));
			assert_eq!(api.session.slot::<Unread>().get(), 0);
		})
		.await;
}

#[test]
fn each_notification_opens_the_screen_it_is_about() {
	let leads = |topic: &str, budget: Option<&str>, about: Option<&str>| {
		let item = serde_json::from_value(item("n", topic, budget, about, false)).unwrap();
		opens(&item).map(|route| route.href().as_str().to_owned())
	};
	for (topic, with, without) in [
		(
			"billDue",
			"/budgets/home/more/recurring?id=x",
			"/budgets/home/more/recurring",
		),
		(
			"fineDeadline",
			"/budgets/home/more/fines",
			"/budgets/home/more/fines",
		),
		(
			"overBudget",
			"/budgets/home/plan?cat=x",
			"/budgets/home/plan",
		),
		("toSort", "/budgets/home/post", "/budgets/home/post"),
		(
			"bankStopped",
			"/budgets/home/accounts",
			"/budgets/home/accounts",
		),
		("joined", "/budgets/home/more", "/budgets/home/more"),
		("invited", "/budgets/home/plan", "/budgets/home/plan"),
		("weeklyReview", "/budgets/home/plan", "/budgets/home/plan"),
		("somethingLater", "/budgets/home/plan", "/budgets/home/plan"),
	] {
		assert_eq!(
			leads(topic, Some("home"), Some("x")).as_deref(),
			Some(with),
			"{topic}"
		);
		assert_eq!(
			leads(topic, Some("home"), None).as_deref(),
			Some(without),
			"{topic}, gone"
		);
	}
	assert_eq!(
		leads("invited", None, Some("i")).as_deref(),
		Some("/join?id=i")
	);
	assert_eq!(leads("invited", None, None), None);
}

#[tokio::test]
async fn the_budget_is_named_only_when_there_are_several() {
	LocalSet::new()
		.run_until(async {
			let (_api, mut tester, _) = opened(vec![
				item("n2", "toSort", Some("home"), None, true),
				item("n1", "toSort", Some("studio"), None, true),
			])
			.await;
			let name = "New transactions are ready to sort. Household · on 2 Dec 2026";
			wait_for_widget(&mut tester, &row(name)).await;
			absent(&tester, &button("Mark all as read"));
		})
		.await;
}

#[tokio::test]
async fn one_or_all_can_be_marked_and_a_failure_is_said() {
	LocalSet::new()
		.run_until(async {
			let items = vec![
				item("n3", "overBudget", Some("home"), Some("food"), false),
				item("n2", "billDue", Some("home"), Some("bill-1"), false),
				item("n1", "bankStopped", Some("home"), Some("bank-1"), false),
			];
			let (mut api, mut tester, navigation) = opened(items.clone()).await;
			let tick = button("Mark as read: A bill is due soon");
			wait_for_widget(&mut tester, &tick).await;
			press(&mut tester, &tick).await;
			wait_for(&mut tester, "2 new notifications").await;
			absent(&tester, &tick);
			api.expect("notification/markRead", TOKEN, json!({"id": "n2"}))
				.await
				.reply(json!(2));
			assert_eq!(
				navigation.current(),
				Inbox::default().into(),
				"marking opens nothing"
			);

			press(&mut tester, &button("Mark all as read")).await;
			absent(&tester, &Finder::test_id("notification-new"));
			api.expect("notification/markAllRead", TOKEN, json!({"id": "n3"}))
				.await
				.fail(503, json!({}));
			api.expect("notification/list", TOKEN, json!({}))
				.await
				.reply(answer(items));
			wait_for(&mut tester, En.inbox_mark_failed()).await;
			wait_for(&mut tester, "3 new notifications").await;
		})
		.await;
}

#[tokio::test]
async fn an_empty_inbox_and_one_that_cannot_be_read_say_so() {
	LocalSet::new()
		.run_until(async {
			let (_api, mut tester, navigation) = opened(vec![]).await;
			wait_for(&mut tester, "Nothing new").await;
			guard(&mut tester, "empty inbox");
			assert_accessible(&tester, "empty inbox");
			press(&mut tester, &link(En.inbox_choose())).await;
			assert_eq!(
				navigation.current().href().as_str(),
				"/notifications?view=choices"
			);

			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), Inbox::default());
			api.next().await.fail(503, json!({}));
			wait_for(&mut tester, En.inbox_load_failed()).await;
			press(&mut tester, &button("Retry")).await;
			api.expect("notification/list", TOKEN, json!({}))
				.await
				.reply(answer(vec![]));
			wait_for(&mut tester, "Nothing new").await;
		})
		.await;
}

fn choices(weekly: bool) -> Value {
	json!([
		{"kind": "dueSoon", "on": true, "chosen": false},
		{"kind": "overBudget", "on": true, "chosen": false},
		{"kind": "toSort", "on": false, "chosen": true},
		{"kind": "bankStopped", "on": true, "chosen": false},
		{"kind": "sharing", "on": true, "chosen": false},
		{"kind": "weeklyReview", "on": weekly, "chosen": weekly},
		{"kind": "somethingLater", "on": true, "chosen": false},
	])
}

fn is_on(tester: &WidgetTester, name: &str) -> bool {
	let switch = tester.find(&Finder::aria_role(Role::Switch, name)).unwrap();
	switch.props.aria.as_ref().unwrap().checked == Some(Tristate::True)
}

#[tokio::test]
async fn each_kind_has_a_switch_that_is_saved_or_goes_back() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(
				api.session.clone(),
				Inbox {
					view: Some(CHOICES.into()),
				},
			);
			api.expect("notification/getChoices", TOKEN, json!({}))
				.await
				.reply(choices(false));
			let weekly = Finder::aria_role(Role::Switch, "Weekly review");
			wait_for_widget(&mut tester, &weekly).await;
			for (name, on) in [
				("Bills and deadlines", true),
				("Over budget", true),
				("Transactions to sort", false),
				("Bank connections", true),
				("Sharing", true),
				("Weekly review", false),
			] {
				assert_eq!(is_on(&tester, name), on, "{name}");
			}
			assert!(
				tester.describe().contains(En.tell_where()),
				"says nothing is sent yet"
			);
			guard(&mut tester, "notification choices");
			assert_accessible(&tester, "notification choices");
			assert_words_fit(&mut tester, "notification choices");

			press(&mut tester, &weekly).await;
			tester.pump();
			assert!(is_on(&tester, "Weekly review"), "it shows at once");
			api.expect(
				"notification/setChoice",
				TOKEN,
				json!({"kind": "weeklyReview", "on": true}),
			)
			.await
			.reply(choices(true));

			let sharing = Finder::aria_role(Role::Switch, "Sharing");
			press(&mut tester, &sharing).await;
			api.expect(
				"notification/setChoice",
				TOKEN,
				json!({"kind": "sharing", "on": false}),
			)
			.await
			.fail(503, json!({}));
			wait_for(&mut tester, En.tell_save_failed()).await;
			assert!(is_on(&tester, "Sharing"));
			assert!(is_on(&tester, "Weekly review"));
		})
		.await;
}

#[tokio::test]
async fn the_bell_counts_what_is_new_in_every_frame() {
	LocalSet::new()
		.run_until(async {
			crate::services::unread::COUNTS.set(true);
			let mut api = Fixture::new().await;
			let route = Notifications::new("home");
			let (mut tester, _) = mount(api.session.clone(), route);
			resize(&mut tester, 390.0, 844.0);
			// The count and the list, in either order.
			for _ in 0..2 {
				let request = api.next().await;
				match request.path.as_str() {
					"notification/getUnread" => request.reply(json!(12)),
					"notification/list" => request.reply(answer(vec![])),
					other => panic!("{other}"),
				}
			}
			api.session.slot::<Unread>().set(12);
			wait_for_widget(&mut tester, &link("Notifications, 12 new")).await;
			tester.find(&Finder::text("9+")).unwrap();
			api.session.slot::<Unread>().set(0);
			wait_for_widget(&mut tester, &link("Notifications")).await;
			absent(&tester, &Finder::test_id("unread-badge"));
			crate::services::unread::COUNTS.set(false);
		})
		.await;
}

#[tokio::test]
async fn someone_with_no_budget_is_shown_what_waits_before_setup() {
	LocalSet::new()
		.run_until(async {
			crate::services::unread::COUNTS.set(true);
			for waiting in [1, 0] {
				let mut api = Fixture::new().await;
				let (mut tester, navigation) = mount(api.session.clone(), Home);
				let mut answered = 0;
				while answered < 3 {
					let request = api.next().await;
					match request.path.as_str() {
						"notification/getUnread" => request.reply(json!(waiting)),
						"entity/list" => request.reply(json!([])),
						other => panic!("{other}"),
					}
					answered += 1;
				}
				if waiting == 1 {
					let bell = link("Notifications, 1 new");
					wait_for_widget(&mut tester, &bell).await;
					wait_for(
						&mut tester,
						"No budgets yet. Start one and give your money a job.",
					)
					.await;
					press(&mut tester, &bell).await;
					assert_eq!(navigation.current(), Inbox::default().into());
				} else {
					for _ in 0..50 {
						tester.pump();
						if navigation
							.current()
							.href()
							.as_str()
							.starts_with("/entities/create")
						{
							break;
						}
						tokio::time::sleep(std::time::Duration::from_millis(20)).await;
					}
					assert!(
						navigation
							.current()
							.href()
							.as_str()
							.starts_with("/entities/create")
					);
				}
			}
			crate::services::unread::COUNTS.set(false);
		})
		.await;
}
