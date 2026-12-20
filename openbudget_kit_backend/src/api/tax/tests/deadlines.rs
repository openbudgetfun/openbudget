//! Port of `tax_deadlines_test.dart`.

use openbudget_core::tax::model::EntityKind;
use serde_json::Value;
use serde_json::json;

use super::Book;
use super::Spec;
use super::at;
use super::code;
use super::day;
use super::fake_pack::FakeTaxPack;

async fn deadlines(book: &Book, entity: &openbudget_db::Entity) -> Vec<Value> {
	book.call("listDeadlines", json!({"entityId": entity.id.to_string()}))
		.await
		.unwrap()
		.as_array()
		.unwrap()
		.clone()
}

fn find<'a>(list: &'a [Value], id: &str) -> &'a Value {
	list.iter()
		.find(|d| d["id"] == id)
		.unwrap_or_else(|| panic!("no deadline {id}"))
}

async fn profiled() -> Book {
	let book = Book::new().await;
	book.save_profile(&book.entity).await.unwrap();
	book
}

#[tokio::test]
async fn only_dates_from_today_to_a_year_ahead_come_back_soonest_first() {
	let book = profiled().await;
	let list = deadlines(&book, &book.entity).await;
	assert!(!list.is_empty());
	let mut previous = String::new();
	for deadline in &list {
		let due = deadline["dueDate"].as_str().unwrap().to_owned();
		assert!(
			due >= day(2026, 11, 11),
			"{} is in the past",
			deadline["id"]
		);
		assert!(
			due <= day(2027, 11, 12),
			"{} is beyond a year",
			deadline["id"]
		);
		assert!(previous <= due);
		previous = due;
	}
}

#[tokio::test]
async fn each_deadline_carries_its_date_days_left_and_source() {
	let book = profiled().await;
	let list = deadlines(&book, &book.entity).await;
	let online = find(&list, "gb.sa.online-return");
	assert_eq!(online["dueDate"], json!(day(2027, 1, 31)));
	assert_eq!(online["daysLeft"], 81);
	assert_eq!(online["kind"], "filing");
	assert_eq!(online["periodLabel"], "2025/26");
	assert_eq!(online["grade"], "primary");
	assert_eq!(online["dependsOnProfile"], false);
	assert!(
		online["source"]
			.as_str()
			.unwrap()
			.starts_with("https://www.gov.uk/")
	);
	assert!(!online["citation"].as_str().unwrap().is_empty());
	assert!(list.iter().any(|d| d["id"] == "gb.sa.balancing-payment"));
}

#[tokio::test]
async fn a_date_that_has_passed_is_left_out() {
	let book = profiled().await;
	let list = deadlines(&book, &book.entity).await;
	let labels = list
		.iter()
		.filter(|d| d["id"] == "gb.sa.notify" || d["id"] == "gb.sa.paper-return")
		.map(|d| d["periodLabel"].as_str().unwrap().to_owned())
		.collect::<std::collections::BTreeSet<_>>();
	assert_eq!(labels, ["2026/27".to_owned()].into());
}

#[tokio::test]
async fn a_december_year_end_moves_the_corporation_tax_return() {
	let book = profiled().await;
	let company = book
		.add_entity(Spec {
			name: "December company",
			year_end: (12, 31),
			..Spec::kind(EntityKind::Company)
		})
		.await;
	book.save_profile(&company).await.unwrap();
	let list = deadlines(&book, &company).await;
	let ct = find(&list, "gb.ct.return");
	assert_eq!(ct["dueDate"], json!(day(2026, 12, 31)));
	assert_eq!(ct["periodLabel"], "year to 31 December 2025");
	assert_eq!(ct["dependsOnProfile"], true);
}

#[tokio::test]
async fn an_entity_with_no_saved_profile_gets_the_default_dates() {
	let book = Book::new().await;
	let company = book
		.add_entity(Spec {
			name: "No profile yet",
			year_end: (3, 31),
			..Spec::kind(EntityKind::Company)
		})
		.await;
	let list = deadlines(&book, &company).await;
	let ct = find(&list, "gb.ct.return");
	assert_eq!(ct["dueDate"], json!(day(2027, 3, 31)));
	assert_eq!(ct["dependsOnProfile"], true);
}

#[tokio::test]
async fn each_supported_year_contributes_the_dates_inside_the_window() {
	let book = profiled().await;
	book.use_pack(FakeTaxPack::default());
	let list = deadlines(&book, &book.entity).await;
	let pairs = list
		.iter()
		.map(|d| {
			format!(
				"{} {}",
				d["id"].as_str().unwrap(),
				d["dueDate"].as_str().unwrap()
			)
		})
		.collect::<Vec<_>>();
	assert_eq!(
		pairs,
		[
			format!("gb.test.amend {}", day(2027, 1, 31)),
			format!("gb.test.return {}", day(2027, 1, 31)),
		],
		"2025 amends and 2026 returns in January 2027; 2028 is beyond a year"
	);
}

#[tokio::test]
async fn a_date_due_today_is_included_with_zero_days_left() {
	let book = profiled().await;
	book.use_pack(FakeTaxPack::default());
	book.set_clock(at(2027, 1, 31) + chrono::Duration::hours(9));
	let list = deadlines(&book, &book.entity).await;
	assert_eq!(list[0]["dueDate"], json!(day(2027, 1, 31)));
	assert_eq!(list[0]["daysLeft"], 0);
}

#[tokio::test]
async fn a_date_due_yesterday_is_left_out() {
	let book = profiled().await;
	book.use_pack(FakeTaxPack::default());
	book.set_clock(at(2027, 2, 1) + chrono::Duration::hours(9));
	let list = deadlines(&book, &book.entity).await;
	assert!(!list.iter().any(|d| d["dueDate"] == json!(day(2027, 1, 31))));
}

#[tokio::test]
async fn a_pack_that_knows_no_years_gives_an_empty_list() {
	let book = profiled().await;
	book.use_pack(FakeTaxPack { years: vec![] });
	assert!(deadlines(&book, &book.entity).await.is_empty());
}

#[tokio::test]
async fn an_entity_without_a_rule_pack_gets_an_empty_list() {
	let book = Book::new().await;
	let kenya = book.add_entity(Spec::kenya()).await;
	assert!(deadlines(&book, &kenya).await.is_empty());
}

#[tokio::test]
async fn another_users_entity_is_forbidden() {
	let book = Book::new().await;
	let (_, theirs) = book.stranger(Spec::default()).await;
	let result = book
		.call("listDeadlines", json!({"entityId": theirs.id.to_string()}))
		.await;
	assert_eq!(code(result), "ForbiddenException");
}

#[tokio::test]
async fn an_unknown_entity_is_not_found() {
	let book = Book::new().await;
	let result = book
		.call(
			"listDeadlines",
			json!({"entityId": uuid::Uuid::new_v4().to_string()}),
		)
		.await;
	assert_eq!(code(result), "NotFoundException");
}

#[tokio::test]
async fn an_anonymous_session_is_rejected() {
	let book = Book::new().await;
	let status = super::anonymous(
		&book,
		"listDeadlines",
		json!({"entityId": book.entity.id.to_string()}),
	)
	.await;
	assert_eq!(status, "AuthenticationRequiredException");
}
