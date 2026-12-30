//! Reading what was told: only what the person may know now, and an
//! invitation opened by its id.

use super::*;

async fn list(state: &BackendState, token: &str) -> Json {
	let answer = support::ok(state, token, "/notification/list", json!({})).await;
	let unread = support::ok(state, token, "/notification/getUnread", json!({})).await;
	assert_eq!(answer["unread"], unread, "the count and the list agree");
	answer
}

/// The topics listed, newest first, unread ones marked.
fn seen(answer: &Json) -> Vec<String> {
	answer["items"]
		.as_array()
		.unwrap()
		.iter()
		.map(|item| {
			let mark = if item["read"] == json!(false) {
				"*"
			} else {
				""
			};
			format!("{}{mark}", item["topic"].as_str().unwrap())
		})
		.collect()
}

async fn tell_all(state: &BackendState, budget: &Entity, by: User) {
	let bank = account(state, budget, "GBP").await;
	bill(state, &bank, "monthly", "2027-03-13").await;
	arrived(state, &bank, "2027-03-09", "2027-03-10T04:00:00Z").await;
	monzo(state, budget, by, "ended", Some("2027-03-10T06:00:00Z")).await;
	sweep(state, "2027-03-10T09:00:00Z").await;
}

#[tokio::test]
async fn the_inbox_holds_ids_and_is_marked_read_one_by_one_and_all_at_once() {
	let state = state().await;
	let (owner, ada) = support::person(&state, "ada@example.com").await;
	let (_, bola) = support::person(&state, "bola@example.com").await;
	assert_eq!(list(&state, &ada).await, json!({"items": [], "unread": 0}));
	let home = budget(&state, owner, "Europe/London", 0).await;
	tell_all(&state, &home, owner).await;

	let inbox = list(&state, &ada).await;
	assert_eq!(inbox["unread"], 3);
	let bill = &inbox["items"]
		.as_array()
		.unwrap()
		.iter()
		.find(|i| i["topic"] == "billDue")
		.unwrap()
		.clone();
	let mut keys: Vec<_> = bill
		.as_object()
		.unwrap()
		.keys()
		.map(String::as_str)
		.collect();
	keys.sort_unstable();
	assert_eq!(
		keys,
		[
			"createdAt",
			"entityId",
			"entityName",
			"id",
			"read",
			"subjectId",
			"topic"
		]
	);
	assert_eq!(bill["entityId"], home.id.to_string());
	let words = inbox.to_string().replace(&home.name, "");
	assert!(
		!words.contains("Synthetic"),
		"only the budget is named: {inbox}"
	);
	assert_eq!(
		list(&state, &bola).await["items"],
		json!([]),
		"it is hers alone"
	);

	// Someone else's mark does nothing, and says nothing.
	let args = json!({"id": bill["id"]});
	assert_eq!(
		support::ok(&state, &bola, "/notification/markRead", args.clone()).await,
		0
	);
	assert_eq!(
		support::ok(&state, &bola, "/notification/markAllRead", args.clone()).await,
		0
	);
	assert_eq!(list(&state, &ada).await["unread"], 3);

	for _ in 0..2 {
		assert_eq!(
			support::ok(&state, &ada, "/notification/markRead", args.clone()).await,
			2
		);
	}
	// Told after the list was read: marking all of the list leaves it.
	let newest = json!({"id": list(&state, &ada).await["items"][0]["id"]});
	let bank = account(&state, &home, "GBP").await;
	super::bill(&state, &bank, "monthly", "2027-03-14").await;
	sweep(&state, "2027-03-11T09:00:00Z").await;
	assert_eq!(
		support::ok(&state, &ada, "/notification/markAllRead", newest).await,
		1
	);
	let after = seen(&list(&state, &ada).await);
	assert_eq!(after[0], "billDue*");
	assert_eq!(after.iter().filter(|topic| topic.ends_with('*')).count(), 1);

	let (status, _) = support::call(&state, &ada, "/notification/markRead", json!({})).await;
	assert_eq!(status.as_u16(), 400);
	let (status, _) = support::call(&state, "not-a-session", "/notification/list", json!({})).await;
	assert_eq!(status.as_u16(), 401);
}

#[tokio::test]
async fn a_row_outlives_the_bill_or_envelope_it_is_about() {
	let state = state().await;
	let (owner, ada) = support::person(&state, "ada@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	let set = Envelopes::new(&state, &home).await;
	let rent = bill(&state, &set.account, "monthly", "2027-03-13").await;
	let food = set.add(&state).await;
	let now = at("2027-03-10T09:00:00Z");
	let over = Event::OverBudget {
		envelope: food.id,
		month: 202_703,
	};
	tell(&state, home.id, over, For::Everyone, now)
		.await
		.unwrap();
	sweep(&state, "2027-03-10T09:00:00Z").await;
	let about = |inbox: &Json| -> Vec<Json> {
		inbox["items"]
			.as_array()
			.unwrap()
			.iter()
			.map(|item| item["subjectId"].clone())
			.collect()
	};
	let mut ids = about(&list(&state, &ada).await);
	ids.sort_by_key(ToString::to_string);
	let mut both = vec![json!(rent.id), json!(food.id)];
	both.sort_by_key(ToString::to_string);
	assert_eq!(ids, both);

	rent.destroy(&state.db).await.unwrap();
	food.destroy(&state.db).await.unwrap();
	let inbox = list(&state, &ada).await;
	assert_eq!(about(&inbox), [Json::Null, Json::Null]);
	assert_eq!(inbox["unread"], 2);
}

#[tokio::test]
async fn someone_removed_or_given_a_smaller_role_sees_only_what_they_may() {
	let state = state().await;
	let (owner, ada) = support::person(&state, "ada@example.com").await;
	let (member, bola) = support::person(&state, "bola@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	let theirs = budget(&state, member, "Europe/London", 1).await;
	share(&state, &home, member, "editor").await;
	// The bank is told of to whoever linked it: here, the member.
	tell_all(&state, &home, member).await;
	let bank = account(&state, &theirs, "GBP").await;
	bill(&state, &bank, "monthly", "2027-03-13").await;
	sweep(&state, "2027-03-10T10:00:00Z").await;
	assert_eq!(list(&state, &bola).await["unread"], 4);

	// A viewer cannot sort or connect a bank again.
	let args = json!({"entityId": home.id, "userId": member, "role": "viewer"});
	support::ok(&state, &ada, "/member/changeRole", args).await;
	assert_eq!(seen(&list(&state, &bola).await), ["billDue*", "billDue*"]);

	let args = json!({"entityId": home.id, "userId": member});
	support::ok(&state, &ada, "/member/remove", args).await;
	let inbox = list(&state, &bola).await;
	assert_eq!(seen(&inbox), ["billDue*"]);
	assert_eq!(inbox["items"][0]["entityId"], theirs.id.to_string());
	assert!(!inbox.to_string().contains(&home.id.to_string()));
	assert_eq!(
		list(&state, &ada).await["unread"],
		2,
		"the owner keeps theirs"
	);
}

#[tokio::test]
async fn an_archived_budgets_rows_wait_until_it_is_back() {
	let state = state().await;
	let (owner, ada) = support::person(&state, "ada@example.com").await;
	let home = budget(&state, owner, "Europe/London", 0).await;
	tell_all(&state, &home, owner).await;
	support::ok(
		&state,
		&ada,
		"/entity/archive",
		json!({"entityId": home.id}),
	)
	.await;
	assert_eq!(list(&state, &ada).await, json!({"items": [], "unread": 0}));
	support::ok(
		&state,
		&ada,
		"/entity/unarchive",
		json!({"entityId": home.id}),
	)
	.await;
	assert_eq!(list(&state, &ada).await["unread"], 3);
}

/// Everything that answers an invitation by id.
const BY_ID: [&str; 2] = ["/member/previewInvite", "/member/acceptInvite"];

struct Sharing {
	state: BackendState,
	home: Entity,
	ada: String,
	guest: User,
	bola: String,
}

impl Sharing {
	async fn new() -> Self {
		let state = state().await;
		let (owner, ada) = support::person(&state, "ada@example.com").await;
		let (guest, bola) = support::person(&state, "bola@example.com").await;
		let home = budget(&state, owner, "Europe/London", 0).await;
		Self {
			state,
			home,
			ada,
			guest,
			bola,
		}
	}

	/// The id of an invitation sent to `email`.
	async fn invite(&self, email: Json) -> Json {
		let args = json!({"entityId": self.home.id, "role": "viewer", "email": email});
		support::ok(&self.state, &self.ada, "/member/invite", args).await["invite"]["id"].clone()
	}

	/// Asserts that `who` cannot tell the invitation `id` from one that never
	/// was, and that nobody joined.
	async fn refused(&self, who: &str, id: &Json, why: &str) {
		for path in BY_ID {
			let never = json!({"inviteId": Uuid::now_v7()});
			let unknown = support::call(&self.state, who, path, never).await;
			assert_eq!(unknown.0.as_u16(), 404);
			let answer = support::call(&self.state, who, path, json!({"inviteId": id})).await;
			assert_eq!(answer, unknown, "{path}: {why}");
			assert!(!answer.1.to_string().contains("Synthetic"));
		}
		let args = json!({"entityId": self.home.id});
		let people = support::ok(&self.state, &self.ada, "/member/list", args).await;
		assert!(
			!people.to_string().contains(&self.guest.to_string()),
			"{why}: {people}"
		);
	}

	async fn change(&self, sql: &str, args: Vec<Value>) {
		self.state
			.db
			.execute(numbered(&self.state.db, sql, args))
			.await
			.unwrap();
	}
}

#[tokio::test]
async fn an_invitation_opens_by_its_id_for_the_person_it_was_sent_to() {
	let s = Sharing::new().await;
	let id = s.invite(json!("Bola@Example.com")).await;
	let inbox = list(&s.state, &s.bola).await;
	assert_eq!(seen(&inbox), ["invited*"]);
	assert_eq!(inbox["items"][0]["subjectId"], id);
	assert_eq!(inbox["items"][0]["entityId"], Json::Null, "not theirs yet");
	assert_eq!(inbox["items"][0]["entityName"], Json::Null);
	assert!(!inbox.to_string().contains(&s.home.id.to_string()));

	let args = json!({"inviteId": id});
	let preview = support::ok(&s.state, &s.bola, BY_ID[0], args.clone()).await;
	assert_eq!(preview["entityName"], s.home.name);
	assert_eq!(preview["invitedBy"], "ada@example.com");
	let joined = support::ok(&s.state, &s.bola, BY_ID[1], args.clone()).await;
	assert_eq!(joined["id"], s.home.id.to_string());

	// Answered, so read; and it leads to the budget from now on.
	let inbox = list(&s.state, &s.bola).await;
	assert_eq!(seen(&inbox), ["invited"]);
	assert_eq!(inbox["items"][0]["entityId"], s.home.id.to_string());
	assert_eq!(seen(&list(&s.state, &s.ada).await), ["joined*"]);
	for path in BY_ID {
		assert_eq!(
			support::call(&s.state, &s.bola, path, args.clone())
				.await
				.0
				.as_u16(),
			404,
			"used"
		);
	}

	let args = json!({"entityId": s.home.id, "userId": s.guest});
	support::ok(&s.state, &s.ada, "/member/remove", args).await;
	assert_eq!(list(&s.state, &s.bola).await["items"], json!([]));
}

#[tokio::test]
async fn an_invitation_that_is_over_is_refused_by_id_and_leaves_the_inbox() {
	for how in ["revoked", "expired", "archived", "unverified"] {
		let s = Sharing::new().await;
		let id = s.invite(json!("bola@example.com")).await;
		assert_eq!(list(&s.state, &s.bola).await["unread"], 1);
		let row = Value::Uuid(id.as_str().unwrap().parse().unwrap());
		match how {
			"revoked" => {
				support::ok(
					&s.state,
					&s.ada,
					"/member/revokeInvite",
					json!({"inviteId": id}),
				)
				.await;
			}
			"expired" => {
				let sql = "UPDATE entity_invite SET expires_at = $1 WHERE id = $2";
				s.change(sql, vec![Value::Timestamp(day("2026-01-01")), row])
					.await;
			}
			"archived" => {
				support::ok(
					&s.state,
					&s.ada,
					"/entity/archive",
					json!({"entityId": s.home.id}),
				)
				.await;
			}
			_ => {
				let sql = "UPDATE auth_emails SET verified_at = NULL WHERE account_id = $1";
				s.change(sql, vec![Value::Uuid(s.guest.uuid())]).await;
			}
		}
		s.refused(&s.bola, &id, how).await;
		assert_eq!(
			list(&s.state, &s.bola).await,
			json!({"items": [], "unread": 0}),
			"{how}"
		);
	}
}

#[tokio::test]
async fn an_invitation_for_someone_else_or_for_no_one_is_not_there_by_id() {
	let s = Sharing::new().await;
	let other = s.invite(json!("chi@example.com")).await;
	s.refused(&s.bola, &other, "someone else's").await;
	let open = s.invite(Json::Null).await;
	s.refused(&s.bola, &open, "a link without an email").await;
	// Belonging to the budget is no way round it either.
	for path in BY_ID {
		let answer = support::call(&s.state, &s.ada, path, json!({"inviteId": other})).await;
		assert_eq!(answer.0.as_u16(), 404);
	}
}

#[tokio::test]
async fn the_last_seat_is_counted_again_when_an_invitation_is_opened_by_id() {
	let s = Sharing::new().await;
	let id = s.invite(json!("bola@example.com")).await;
	for seat in 0..49 {
		let account = Uuid::now_v7();
		let sql = "INSERT INTO auth_accounts (id, created_at) VALUES ($1, $2)";
		s.change(sql, vec![Value::Uuid(account), Value::Timestamp(earlier())])
			.await;
		let role = if seat % 2 == 0 { "viewer" } else { "editor" };
		share(&s.state, &s.home, Id::from_uuid(account), role).await;
	}
	let (status, body) = support::call(&s.state, &s.bola, BY_ID[1], json!({"inviteId": id})).await;
	let unknown = support::call(
		&s.state,
		&s.bola,
		BY_ID[1],
		json!({"inviteId": Uuid::now_v7()}),
	)
	.await;
	assert_eq!((status, body), unknown);
	let args = json!({"entityId": s.home.id});
	assert_eq!(
		support::ok(&s.state, &s.ada, "/member/list", args)
			.await
			.as_array()
			.unwrap()
			.len(),
		50
	);
}
