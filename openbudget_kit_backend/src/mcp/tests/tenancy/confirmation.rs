//! A tool that deletes changes nothing until it is called again with the code
//! its first answer gave. A code works once, for one person, one connection,
//! one tool and one exact state of the records.

use openbudget_db::AgentAccessToken;
use openbudget_db::AgentProposal;
use openbudget_db::SpendingCutTarget;

use super::writers::called;
use super::writers::deleted;
use super::writers::envelope;
use super::writers::refused_without_writes;
use super::writers::snapshot;
use super::*;

const DAY: &str = "2026-03-10";

/// A payment of Alice's with nothing special about it.
async fn payment(w: &World, amount: i64) -> String {
	let made = ok(
		&w.api,
		&w.alice.session,
		"/transaction/create",
		json!({"input":{"accountId":w.alices.account,"date":DAY,"amountMinor":amount,"description":"Books"}}),
	)
	.await;
	made["transaction"]["id"].as_str().unwrap().to_owned()
}

async fn exists(w: &World, transaction: &str) -> bool {
	Transaction::query()
		.filter(|t| t.id.eq(uuid(transaction)))
		.first(&w.db)
		.await
		.unwrap()
		.is_some()
}

/// The first call for deleting `transaction`: what it answers.
async fn asked(w: &World, token: &str, transaction: &str) -> Value {
	called(
		w,
		token,
		"delete_transaction",
		json!({"transactionId":transaction}),
	)
	.await
}

/// Sends `code` for deleting `transaction` and requires that it deletes
/// nothing, says why and gives a new code. Answers the reason.
async fn code_refused(w: &World, token: &str, transaction: &str, code: &Value) -> String {
	let before = snapshot(&w.db).await;
	let args = json!({"transactionId":transaction,"confirmationCode":code});
	let out = called(w, token, "delete_transaction", args).await;
	assert_eq!(snapshot(&w.db).await, before, "a refused code wrote rows");
	assert_eq!(out["deleted"], false, "{out}");
	assert_eq!(out["confirmationNeeded"], true, "{out}");
	assert_eq!(
		out["willGo"]["transaction"]["transactionId"], *transaction,
		"{out}"
	);
	assert_ne!(out["confirmationCode"], *code, "{out}");
	out["codeRefused"].as_str().unwrap().to_owned()
}

/// Another access token of Alice's, as a second app of hers would have.
async fn second_connection(w: &World) -> String {
	ok(
		&w.api,
		&w.alice.session,
		"/agentToken/create",
		json!({"name":"Second","canPropose":true,"canWrite":true}),
	)
	.await["token"]
		.as_str()
		.unwrap()
		.to_owned()
}

async fn bob_joins(w: &World, role: &str) -> openbudget_db::EntityMember {
	NewEntityMember {
		entity_id: uuid(&w.alice.entity),
		user_id: uuid(&w.bob.user),
		role: role.into(),
		invited_by_id: None,
	}
	.insert(&w.db)
	.await
	.unwrap()
}

#[test]
fn a_delete_shows_what_would_go_and_waits_for_its_code() {
	big_stack(a_delete_shows_what_would_go_and_waits_for_its_code_body);
}

async fn a_delete_shows_what_would_go_and_waits_for_its_code_body() {
	let w = world().await;
	let before = snapshot(&w.db).await;
	let out = asked(&w, &w.alice.token, &w.alices.transaction).await;
	assert_eq!(snapshot(&w.db).await, before);
	assert_eq!(out["deleted"], false);
	let going = &out["willGo"]["transaction"];
	assert_eq!(going["description"], "Rent");
	assert_eq!(going["accountName"], "Current");
	assert_eq!(going["amountMinor"], -1200);
	assert_eq!(going["amountDisplay"], "-12.00 GBP");
	assert_eq!(going["lines"][0]["amountDisplay"], "-12.00 GBP");
	assert!(out["willGo"]["otherHalfOfTransfer"].is_null(), "{out}");
	assert!(out["codeRefused"].is_null(), "{out}");
	assert!(
		out["summaryText"]
			.as_str()
			.unwrap()
			.starts_with("Nothing has changed yet."),
		"{out}"
	);
	// Asking again and again never deletes.
	asked(&w, &w.alice.token, &w.alices.transaction).await;
	assert_eq!(snapshot(&w.db).await, before);
	deleted(
		&w,
		&w.alice.token,
		"delete_transaction",
		json!({"transactionId":w.alices.transaction}),
	)
	.await;
	assert!(!exists(&w, &w.alices.transaction).await);
}

#[test]
fn both_halves_of_a_transfer_are_shown() {
	big_stack(both_halves_of_a_transfer_are_shown_body);
}

async fn both_halves_of_a_transfer_are_shown_body() {
	let w = world().await;
	let savings = ok(
		&w.api,
		&w.alice.session,
		"/account/create",
		json!({"entityId":w.alice.entity,"name":"Savings","kind":"savings","currencyCode":"GBP","onBudget":true}),
	)
	.await;
	let legs = ok(
		&w.api,
		&w.alice.session,
		"/transaction/createTransfer",
		json!({"input":{"fromAccountId":w.alices.account,"toAccountId":savings["id"],"date":DAY,"fromAmountMinor":700}}),
	)
	.await;
	let out = asked(
		&w,
		&w.alice.token,
		legs[0]["transaction"]["id"].as_str().unwrap(),
	)
	.await;
	assert_eq!(
		out["willGo"]["transaction"]["amountDisplay"], "-7.00 GBP",
		"{out}"
	);
	assert_eq!(
		out["willGo"]["otherHalfOfTransfer"]["amountDisplay"], "7.00 GBP",
		"{out}"
	);
	assert_eq!(
		out["willGo"]["otherHalfOfTransfer"]["accountName"], "Savings",
		"{out}"
	);
}

#[test]
fn an_envelope_goal_and_schedule_are_shown_before_they_go() {
	big_stack(an_envelope_goal_and_schedule_are_shown_before_they_go_body);
}

async fn an_envelope_goal_and_schedule_are_shown_before_they_go_body() {
	let w = world().await;
	let token = &w.alice.token;
	let spare = envelope(&w, "Spare").await;
	let goal = called(
		&w,
		token,
		"set_envelope_goal",
		json!({"envelopeId":w.alices.envelope,"kind":"targetBalance","amountMinor":5000}),
	)
	.await;
	let schedule = called(
		&w,
		token,
		"create_recurring",
		json!({"accountId":w.alices.account,"description":"Gym","amountMinor":-2500,"frequency":"monthly","nextDate":"2027-01-01","envelopeId":w.alices.envelope}),
	)
	.await;
	called(
		&w,
		token,
		"assign_money",
		json!({"entityId":w.alice.entity,"month":202603,"allocations":[{"envelopeId":w.alices.envelope,"assignedMinor":30000}]}),
	)
	.await;
	let before = snapshot(&w.db).await;

	let args = json!({"envelopeId":w.alices.envelope,"reassignToEnvelopeId":spare});
	let out = called(&w, token, "delete_envelope", args.clone()).await;
	let going = &out["willGo"];
	assert_eq!(going["envelope"]["name"], "Rent", "{out}");
	assert_eq!(going["moveEverythingTo"]["name"], "Spare", "{out}");
	assert_eq!(going["transactionLines"], 1, "{out}");
	assert_eq!(
		going["assignedMonths"][0]["assignedDisplay"], "300.00 GBP",
		"{out}"
	);
	assert_eq!(going["goal"]["amountDisplay"], "50.00 GBP", "{out}");
	assert_eq!(going["scheduledTransactions"], 1, "{out}");

	let asked = called(
		&w,
		token,
		"delete_envelope_goal",
		json!({"goalId":goal["id"]}),
	)
	.await;
	assert_eq!(
		asked["willGo"]["goal"]["amountDisplay"], "50.00 GBP",
		"{asked}"
	);
	assert_eq!(asked["willGo"]["envelopeName"], "Rent", "{asked}");
	let asked = called(
		&w,
		token,
		"delete_recurring",
		json!({"recurringId":schedule["id"]}),
	)
	.await;
	assert_eq!(
		asked["willGo"]["schedule"]["amountDisplay"], "-25.00 GBP",
		"{asked}"
	);
	assert_eq!(
		asked["willGo"]["schedule"]["accountName"], "Current",
		"{asked}"
	);
	assert_eq!(snapshot(&w.db).await, before);

	// Naming another destination is another change: the code does not carry over.
	let mut elsewhere =
		json!({"envelopeId":w.alices.envelope,"reassignToEnvelopeId":envelope(&w, "Other").await});
	elsewhere["confirmationCode"] = out["confirmationCode"].clone();
	let refused = called(&w, token, "delete_envelope", elsewhere).await;
	assert!(refused["codeRefused"].is_string(), "{refused}");
	assert_eq!(refused["deleted"], false, "{refused}");

	for (name, args) in [
		("delete_recurring", json!({"recurringId":schedule["id"]})),
		(
			"delete_envelope_goal",
			json!({"envelopeId":w.alices.envelope}),
		),
		("delete_envelope", args),
	] {
		deleted(&w, token, name, args).await;
	}
}

#[test]
fn a_code_works_once_and_only_for_what_it_was_given_for() {
	big_stack(a_code_works_once_and_only_for_what_it_was_given_for_body);
}

async fn a_code_works_once_and_only_for_what_it_was_given_for_body() {
	let w = world().await;
	let token = &w.alice.token;
	let (first, second) = (payment(&w, -10).await, payment(&w, -10).await);
	let code = asked(&w, token, &first).await["confirmationCode"].clone();

	// Swapped: the code for one payment deletes no other, even one that
	// looks the same, and another tool does not take it.
	code_refused(&w, token, &second, &code).await;
	let spare = envelope(&w, "Spare").await;
	let other = called(
		&w,
		token,
		"delete_envelope",
		json!({"envelopeId":spare,"confirmationCode":code}),
	)
	.await;
	assert_eq!(other["deleted"], false, "{other}");
	assert!(other["codeRefused"].is_string(), "{other}");

	for made_up in [json!("yes"), json!(""), json!(true), json!("1-2-3")] {
		code_refused(&w, token, &first, &made_up).await;
	}

	let args = json!({"transactionId":first,"confirmationCode":code});
	assert_eq!(
		called(&w, token, "delete_transaction", args.clone()).await["deleted"],
		true
	);
	assert!(!exists(&w, &first).await);
	// Reused: there is nothing left for it to delete.
	refused_without_writes(&w, token, "delete_transaction", args).await;
	code_refused(&w, token, &second, &code).await;
	assert!(exists(&w, &second).await);
}

#[test]
fn an_expired_code_is_refused() {
	big_stack(an_expired_code_is_refused_body);
}

async fn an_expired_code_is_refused_body() {
	let w = world().await;
	let code = asked(&w, &w.alice.token, &w.alices.transaction).await["confirmationCode"].clone();
	let connection = AgentAccessToken::query()
		.filter(|t| t.user_id.eq(uuid(&w.alice.user)))
		.one(&w.db)
		.await
		.unwrap()
		.id
		.to_string();
	let expired = crate::mcp::native::expired_code(
		&w.state,
		uuid(&w.alice.user),
		&connection,
		"delete_transaction",
		code.as_str().unwrap(),
	);
	let why = code_refused(&w, &w.alice.token, &w.alices.transaction, &json!(expired)).await;
	assert_eq!(why, "That confirmation code has expired.");
}

#[test]
fn a_code_is_one_persons_and_one_connections() {
	big_stack(a_code_is_one_persons_and_one_connections_body);
}

async fn a_code_is_one_persons_and_one_connections_body() {
	let w = world().await;
	bob_joins(&w, "editor").await;
	let target = &w.alices.transaction;
	let alices = asked(&w, &w.alice.token, target).await["confirmationCode"].clone();
	let bobs = asked(&w, &w.bob.token, target).await["confirmationCode"].clone();
	code_refused(&w, &w.bob.token, target, &alices).await;
	code_refused(&w, &w.alice.token, target, &bobs).await;

	// Another app of the same person cannot use it either.
	let second = second_connection(&w).await;
	code_refused(&w, &second, target, &alices).await;
	let done = called(
		&w,
		&w.alice.token,
		"delete_transaction",
		json!({"transactionId":target,"confirmationCode":alices}),
	)
	.await;
	assert_eq!(done["deleted"], true, "{done}");
}

#[test]
fn a_payment_that_changed_is_shown_again() {
	big_stack(a_payment_that_changed_is_shown_again_body);
}

async fn a_payment_that_changed_is_shown_again_body() {
	let w = world().await;
	let token = &w.alice.token;
	let target = payment(&w, -10).await;
	let code = asked(&w, token, &target).await["confirmationCode"].clone();
	called(
		&w,
		token,
		"update_transaction",
		json!({"transactionId":target,"amountMinor":-99_000}),
	)
	.await;
	let why = code_refused(&w, token, &target, &code).await;
	assert!(why.contains("changed"), "{why}");
	let shown = asked(&w, token, &target).await;
	assert_eq!(
		shown["willGo"]["transaction"]["amountDisplay"], "-990.00 GBP",
		"{shown}"
	);
	deleted(
		&w,
		token,
		"delete_transaction",
		json!({"transactionId":target}),
	)
	.await;
}

#[test]
fn a_viewer_is_refused_with_or_without_a_code() {
	big_stack(a_viewer_is_refused_with_or_without_a_code_body);
}

async fn a_viewer_is_refused_with_or_without_a_code_body() {
	let w = world().await;
	let mut bob = bob_joins(&w, "editor").await;
	let target = &w.alices.transaction;
	let code = asked(&w, &w.bob.token, target).await["confirmationCode"].clone();
	bob.role = "viewer".into();
	bob.save(&w.db).await.unwrap();
	refused_without_writes(
		&w,
		&w.bob.token,
		"delete_transaction",
		json!({"transactionId":target}),
	)
	.await;
	let args = json!({"transactionId":target,"confirmationCode":code});
	refused_without_writes(&w, &w.bob.token, "delete_transaction", args).await;
}

#[test]
fn the_app_still_deletes_in_one_call() {
	big_stack(the_app_still_deletes_in_one_call_body);
}

async fn the_app_still_deletes_in_one_call_body() {
	let w = world().await;
	let spare = envelope(&w, "Spare").await;
	let goal = json!({"envelopeId":spare,"kind":"targetBalance","amountMinor":100});
	let goal = ok(&w.api, &w.alice.session, "/envelopeGoal/upsert", goal).await;
	let schedule = json!({"accountId":w.alices.account,"description":"Gym","amountMinor":-1,"frequency":"monthly","nextDate":"2027-01-01"});
	let schedule = ok(
		&w.api,
		&w.alice.session,
		"/recurringTransaction/create",
		schedule,
	)
	.await;
	for (path, args) in [
		(
			"/transaction/delete",
			json!({"transactionId":w.alices.transaction}),
		),
		("/envelopeGoal/delete", json!({"goalId":goal["id"]})),
		("/envelope/delete", json!({"envelopeId":spare})),
		(
			"/recurringTransaction/delete",
			json!({"recurringTransactionId":schedule["id"]}),
		),
	] {
		ok(&w.api, &w.alice.session, path, args).await;
	}
	let left = snapshot(&w.db).await;
	assert_eq!(
		(&left["goals"], &left["schedules"]),
		(&json!([]), &json!([]))
	);
	assert!(!exists(&w, &w.alices.transaction).await);
}

async fn baseline(w: &World) -> (i64, chrono::DateTime<chrono::Utc>) {
	let target = SpendingCutTarget::query().one(&w.db).await.unwrap();
	(target.baseline_monthly_spend_minor, target.baseline_set_at)
}

#[test]
fn a_new_starting_figure_for_savings_waits_for_its_code() {
	big_stack(a_new_starting_figure_for_savings_waits_for_its_code_body);
}

/// The earlier starting figure is not kept, so replacing it is asked about
/// whether the app sets it directly or applies a suggestion.
async fn a_new_starting_figure_for_savings_waits_for_its_code_body() {
	let w = world().await;
	let token = &w.alice.token;
	let plain = json!({"entityId":w.alice.entity,"monthlyTargetMinor":5000});
	let reset = json!({"entityId":w.alice.entity,"monthlyTargetMinor":5000,"resetBaseline":true});
	// There is none to lose yet, and a plain change keeps it.
	let first = called(&w, token, "set_spending_cut_target", reset.clone()).await;
	assert!(first["confirmationNeeded"].is_null(), "{first}");
	let before = baseline(&w).await;
	called(&w, token, "set_spending_cut_target", plain).await;
	assert_eq!(baseline(&w).await, before);

	let asked = called(&w, token, "set_spending_cut_target", reset.clone()).await;
	assert_eq!(asked["confirmationNeeded"], true, "{asked}");
	assert!(
		asked["willGo"]["startingFigure"]["baselineMonthlySpendDisplay"].is_string(),
		"{asked}"
	);
	assert_eq!(baseline(&w).await, before);
	let mut confirmed = reset.clone();
	confirmed["confirmationCode"] = asked["confirmationCode"].clone();
	let done = called(&w, token, "set_spending_cut_target", confirmed.clone()).await;
	assert!(done["confirmationNeeded"].is_null(), "{done}");
	let after = baseline(&w).await;
	assert_ne!(after.1, before.1);
	// The code named the figure that is gone.
	let again = called(&w, token, "set_spending_cut_target", confirmed).await;
	assert!(again["codeRefused"].is_string(), "{again}");
	assert_eq!(baseline(&w).await, after);

	let proposal =
		called(&w, token, "propose_set_spending_cut_target", reset).await["proposalId"].clone();
	let asked = called(&w, token, "apply_proposal", json!({"proposalId":proposal})).await;
	assert_eq!(asked["confirmationNeeded"], true, "{asked}");
	assert_eq!(baseline(&w).await, after);
	let stored = AgentProposal::query().one(&w.db).await.unwrap();
	assert_eq!(stored.status, "pending");
	let args = json!({"proposalId":proposal,"confirmationCode":asked["confirmationCode"]});
	let done = called(&w, token, "apply_proposal", args).await;
	assert_eq!(done["status"], "applied", "{done}");
	assert_ne!(baseline(&w).await.1, after.1);
}

/// The same rules on PostgreSQL, where calls really run at once.
#[cfg(feature = "history-rehearsal")]
mod postgres {
	use super::*;

	async fn database() -> openbudget_db::Db {
		// The harness's private Unix socket is the only transport.
		let folder = std::env::var("HISTORY_SOCKET").unwrap();
		let token = folder.strip_prefix("/tmp/native-history-").unwrap();
		assert!(
			!token.is_empty()
				&& token
					.bytes()
					.all(|c| c.is_ascii_alphanumeric() || c == b'_')
		);
		let directory = std::path::Path::new(&folder);
		assert_eq!(directory.canonicalize().unwrap(), directory);
		let name = std::env::var("HISTORY_DB").unwrap();
		let suffix = name.strip_prefix("synthetic_history_").unwrap();
		assert!(suffix.len() == 32 && suffix.bytes().all(|c| c.is_ascii_hexdigit()));
		let socket = folder.replace('/', "%2F");
		let url = format!("postgres://synthetic@{socket}:5432/{name}?sslmode=disable");
		openbudget_db::connect_and_migrate(&url, 6).await.unwrap()
	}

	#[test]
	#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
	fn every_delete_waits_for_its_code() {
		big_stack(every_delete_waits_for_its_code_body);
	}

	async fn every_delete_waits_for_its_code_body() {
		let w = world_in(database().await).await;
		let token = &w.alice.token;
		let spare = envelope(&w, "Spare").await;
		let goal = json!({"envelopeId":spare,"kind":"targetBalance","amountMinor":100});
		let goal = called(&w, token, "set_envelope_goal", goal).await;
		let schedule = json!({"accountId":w.alices.account,"description":"Gym","amountMinor":-1,"frequency":"monthly","nextDate":"2027-01-01"});
		let schedule = called(&w, token, "create_recurring", schedule).await;

		let target = payment(&w, -10).await;
		let code = asked(&w, token, &target).await["confirmationCode"].clone();
		called(
			&w,
			token,
			"update_transaction",
			json!({"transactionId":target,"amountMinor":-20}),
		)
		.await;
		code_refused(&w, token, &target, &code).await;
		let second = second_connection(&w).await;
		let code = asked(&w, token, &target).await["confirmationCode"].clone();
		code_refused(&w, &second, &target, &code).await;

		for (name, args) in [
			("delete_transaction", json!({"transactionId":target})),
			("delete_envelope_goal", json!({"goalId":goal["id"]})),
			("delete_recurring", json!({"recurringId":schedule["id"]})),
			(
				"delete_envelope",
				json!({"envelopeId":w.alices.envelope,"reassignToEnvelopeId":spare}),
			),
		] {
			deleted(&w, token, name, args).await;
		}
	}

	#[test]
	#[ignore = "run by recovery/rehearse.py on disposable PostgreSQL"]
	fn a_code_sent_twice_at_once_deletes_once() {
		big_stack(a_code_sent_twice_at_once_deletes_once_body);
	}

	async fn a_code_sent_twice_at_once_deletes_once_body() {
		let w = world_in(database().await).await;
		let token = &w.alice.token;
		let target = payment(&w, -10).await;
		let code = asked(&w, token, &target).await["confirmationCode"].clone();
		let before = balance(&w).await;
		let args = json!({"transactionId":target,"confirmationCode":code});
		let send = || tool(&w.mcp, token, "delete_transaction", args.clone());
		let answers = tokio::join!(send(), send(), send());
		let done = [&answers.0, &answers.1, &answers.2]
			.iter()
			.filter(|res| accepted(res) && res["result"]["structuredContent"]["deleted"] == true)
			.count();
		assert_eq!(done, 1, "{answers:?}");
		assert!(!exists(&w, &target).await);
		assert_eq!(balance(&w).await, before + 10);
	}

	async fn balance(w: &World) -> i64 {
		openbudget_db::Account::query()
			.filter(|a| a.id.eq(uuid(&w.alices.account)))
			.one(&w.db)
			.await
			.unwrap()
			.balance_minor
	}
}
