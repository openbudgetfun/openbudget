//! Run serially in the dedicated rehearsal database by `recovery/rehearse.py`.
//! SQLite has one writer, so only a real database can show that two servers
//! tell a person once, and that someone being removed is not told.

use openbudget_db::Read;

use super::*;

async fn database() -> Db {
	// Sole database transport is the private Unix socket created by the harness.
	let folder = std::env::var("HISTORY_SOCKET").unwrap();
	assert!(folder.starts_with("/tmp/native-history-"));
	let name = std::env::var("HISTORY_DB").unwrap();
	assert!(name.starts_with("synthetic_history_"));
	let socket = folder.replace('/', "%2F");
	let url = format!("postgres://synthetic@{socket}:5432/{name}?sslmode=disable");
	openbudget_db::connect_and_migrate(&url, 8).await.unwrap()
}

async fn someone(db: &Db) -> User {
	let id = Uuid::new_v4();
	db.execute(Statement {
		sql: "INSERT INTO auth.accounts (id, created_at) VALUES ($1, $2)".into(),
		args: vec![Value::Uuid(id), Value::Timestamp(earlier())],
	})
	.await
	.unwrap();
	Id::from_uuid(id)
}

/// Waits until PostgreSQL itself says `count` sessions wait for a budget: a
/// timed delay cannot prove that they do.
async fn waiting(db: &Db, count: i64) {
	let sql = "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() \
		AND wait_event_type = 'Lock' AND query LIKE '%\"entity\"%FOR NO KEY UPDATE%'";
	tokio::time::timeout(std::time::Duration::from_secs(30), async {
		loop {
			let rows = db
				.fetch(Statement {
					sql: sql.into(),
					args: vec![],
				})
				.await
				.unwrap();
			if matches!(&rows[0][0], Value::Int(n) if *n == count) {
				break;
			}
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("nobody waited for the budget");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn two_servers_tell_one_person_once() {
	let db = database().await;
	let (left, right) = (server(&db), server(&db));
	let owner = someone(&db).await;
	let home = budget(&left, owner, "Europe/London", 0).await;
	let set = Envelopes::new(&left, &home).await;
	let food = set.add(&left).await;
	assign(&left, &food, 202_703, 100).await;
	sweep(&left, "2027-03-09T09:00:00Z").await;
	bill(&left, &set.account, "monthly", "2027-03-13").await;
	paid(&left, &set.account, Some(&food), "2027-03-09", (-900, -900)).await;
	arrived(&left, &set.account, "2027-03-09", "2027-03-10T04:00:00Z").await;

	let now = at("2027-03-10T09:00:00Z");
	let held = db.begin().await.unwrap();
	crate::api::budget::held_entity(&held, home.id).await.unwrap();
	let [a, b] = [left.clone(), right].map(|state| {
		tokio::spawn(async move { super::super::sweep::run(&state, now).await.unwrap() })
	});
	waiting(&db, 2).await;
	held.commit().await.unwrap();
	let (a, b) = (a.await.unwrap(), b.await.unwrap());
	assert_eq!((a.failed, b.failed), (0, 0));
	assert_eq!(a.done + b.done, 3);
	let mut topics = topics(&left, owner).await;
	topics.sort();
	assert_eq!(topics, ["billDue", "overBudget", "toSort"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn someone_removed_while_it_is_told_is_not_told() {
	let db = database().await;
	let state = server(&db);
	let (owner, member) = (someone(&db).await, someone(&db).await);
	let home = budget(&state, owner, "Europe/London", 0).await;
	let row = share(&state, &home, member, "viewer").await;
	bill(&state, &account(&state, &home, "GBP").await, "monthly", "2027-03-13").await;

	// What removing a member does, held just before it commits.
	let removal = db.begin().await.unwrap();
	crate::api::budget::held_entity(&removal, home.id).await.unwrap();
	row.destroy(&removal).await.unwrap();
	let told_meanwhile = {
		let state = state.clone();
		tokio::spawn(async move {
			super::super::sweep::run(&state, at("2027-03-10T09:00:00Z")).await.unwrap()
		})
	};
	waiting(&db, 1).await;
	removal.commit().await.unwrap();
	told_meanwhile.await.unwrap();
	assert!(told(&state, member).await.is_empty());
	assert_eq!(told(&state, owner).await.len(), 1);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
async fn a_switch_set_again_is_one_switch() {
	let db = database().await;
	let person = someone(&db).await;
	for on in [true, false] {
		choices::set(&db, person, Kind::WeeklyReview, on).await.unwrap();
	}
	let all = choices::all(&db, person).await.unwrap();
	assert_eq!((all[5].on, all[5].chosen), (false, true));
}
