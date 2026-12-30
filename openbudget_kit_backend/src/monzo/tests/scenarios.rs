//! What happens to a person's Monzo and their budget.

use super::*;

/// `count` payments of £1, the oldest `count` hours before `ago` days ago.
fn many(count: usize, ago: i64) -> Vec<Value> {
	(0..count)
		.map(|n| {
			let at = leptoskit_db::now()
				- chrono::Duration::days(ago)
				- chrono::Duration::hours((count - n) as i64);
			with(
				paid(&format!("tx_{n:05}"), 0, -100, "Cafe"),
				json!({"created": fake::iso(at)}),
			)
		})
		.collect()
}

pub(super) async fn monzo_updates_the_account_the_person_named(h: Home) {
	// The owner's own case: an account they made and hold £1,000 in, a
	// payment they typed, and two years at Monzo.
	let account = h.account(100_000, 10).await;
	let day = (leptoskit_db::now() - chrono::Duration::days(4)).date_naive();
	h.does(
		"transaction",
		"create",
		json!({"input": {
			"accountId": account, "date": day.to_string(), "amountMinor": -1_250, "description": "Dinner", "lines": [],
		}}),
	)
	.await;
	h.monzo.set(|bank| {
		bank.says(paid("tx_old", 700, 101_000, "Employer"));
		bank.says(paid("tx_older_coffee", 400, -1_000, "Cafe"));
		bank.says(paid("tx_dinner", 4, -1_250, "Dishoom"));
		bank.says(paid("tx_bus", 1, -280, "TfL"));
	});
	let offer = h.ok("offer", json!({"entityId": h.entity})).await;
	assert_eq!(
		offer,
		json!({"available": true, "redirectUrl": format!("{ORIGIN}/banks/monzo")})
	);

	let id = h.link(Some(&account)).await;
	let shown = h.connections().await;
	assert_eq!(shown.len(), 1);
	assert_eq!(
		(&shown[0]["status"], &shown[0]["transactions"]),
		(&json!("linked"), &json!(4))
	);
	assert_eq!(
		(&shown[0]["mine"], &shown[0]["partial"]),
		(&json!(true), &json!(false))
	);
	let feed = h.feeds().await.remove(0);
	assert_eq!(
		(&feed["state"], &feed["accountId"]),
		(&json!("linked"), &json!(account))
	);
	assert_eq!(
		(&feed["provider"], &feed["name"]),
		(&json!("monzo"), &json!("Monzo"))
	);

	// What is from before the account was opened is history, the typed
	// payment is Monzo's own, and only the bus fare is new.
	assert_eq!(h.balance(&account).await, 100_000 - 1_250 - 280);
	let rows = h.rows(&account).await;
	assert_eq!(
		rows.iter()
			.filter(|t| t.kind == openbudget_db::HISTORY)
			.count(),
		2
	);
	assert_eq!(rows.len(), 5);
	assert_eq!(
		feed["balanceMinor"],
		h.balance(&account).await,
		"it is what Monzo shows"
	);
	assert_eq!(
		h.entry("tx_bus").await.unwrap().category.as_deref(),
		Some("eating_out")
	);

	// Reading it again changes nothing.
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.rows(&account).await.len(), 5);
	h.monzo
		.set(|bank| bank.says(paid("tx_lunch", 0, -700, "Pret")));
	let synced = h.ok("sync", json!({"connectionId": id})).await;
	assert_eq!(synced["transactions"], 5);
	assert_eq!(h.balance(&account).await, 100_000 - 1_250 - 280 - 700);
}

pub(super) async fn the_server_waits_for_the_approval_by_itself(h: Home) {
	h.monzo.set(|bank| bank.says(paid("tx_a", 1, -500, "Cafe")));
	let started = h.does("monzo", "start", h.client()).await;
	let (state, code) = h.monzo.sign_in(started["url"].as_str().unwrap());
	let done = h
		.does("monzo", "complete", json!({"state": state, "code": code}))
		.await;
	assert_eq!(done["status"], "approving");
	// Nobody asks again: the person is in the Monzo app.
	tokio::time::sleep(std::time::Duration::from_millis(60)).await;
	assert_eq!(h.connections().await[0]["status"], "approving");
	h.monzo.set(|bank| bank.approved = true);
	tokio::time::timeout(std::time::Duration::from_secs(20), async {
		while h.connections().await[0]["status"] != "linked" {
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("the read never came");
	assert_eq!(h.connections().await[0]["transactions"], 1);
}

pub(super) async fn a_forged_reused_or_late_sign_in_is_refused(h: Home) {
	h.monzo.set(|bank| bank.approved = true);
	let started = h.ok("start", h.client()).await;
	let (state, code) = h.monzo.sign_in(started["url"].as_str().unwrap());
	let refused = async |state: &str, code: &str| {
		let error = h
			.ask("complete", json!({"state": state, "code": code}))
			.await
			.unwrap_err();
		assert_eq!(
			(error.code, error.message.as_str()),
			("ValidationException", SPENT)
		);
	};
	h.monzo.asked();
	refused(&random(), &code).await;
	refused("", &code).await;
	refused(&state, "").await;
	refused(&digest(&state), &code).await;
	assert!(
		h.monzo.asked().is_empty(),
		"Monzo is asked nothing for a sign-in that is not ours"
	);

	// Only its digest is kept.
	let id = parse_id::<MonzoConnection>(started["connectionId"].as_str().unwrap(), "id").unwrap();
	assert_eq!(h.row(id).await.unwrap().sign_in_hash, Some(digest(&state)));

	h.edit(id, |row| {
		row.sign_in_until = Some(leptoskit_db::now() - chrono::Duration::seconds(1))
	})
	.await;
	refused(&state, &code).await;
	h.edit(id, |row| {
		row.sign_in_until = Some(leptoskit_db::now() + chrono::Duration::minutes(1))
	})
	.await;
	h.ok("complete", json!({"state": state, "code": code}))
		.await;
	refused(&state, &code).await;

	// A new start makes the one before it useless.
	let first = h
		.ok("start", json!({"entityId": h.entity, "connectionId": id}))
		.await;
	let second = h
		.ok("start", json!({"entityId": h.entity, "connectionId": id}))
		.await;
	let (old, code) = h.monzo.sign_in(first["url"].as_str().unwrap());
	refused(&old, &code).await;
	let (new, code) = h.monzo.sign_in(second["url"].as_str().unwrap());
	h.ok("complete", json!({"state": new, "code": code})).await;

	// One sign-in is spent even when Monzo then refuses its code.
	let third = h
		.ok("start", json!({"entityId": h.entity, "connectionId": id}))
		.await;
	let (state, _) = h.monzo.sign_in(third["url"].as_str().unwrap());
	let error = h
		.ask("complete", json!({"state": state, "code": "made-up"}))
		.await
		.unwrap_err();
	assert!(
		error
			.message
			.starts_with("Monzo did not accept this sign-in."),
		"{}",
		error.message
	);
	refused(&state, "made-up").await;
}

pub(super) async fn nobody_else_can_use_a_connection(h: Home) {
	h.monzo.set(|bank| bank.says(paid("tx_a", 1, -500, "Cafe")));
	let started = h.ok("start", h.client()).await;
	let (state, code) = h.monzo.sign_in(started["url"].as_str().unwrap());
	let id = started["connectionId"].clone();
	let outsider = person(&h.state, &h.friend).await;
	let member = h.member("admin").await;

	// The server lets the outsider link a Monzo of their own, so only the
	// sign-in being this person's stops them here.
	let error = h
		.ask_as(&outsider, "complete", json!({"state": state, "code": code}))
		.await
		.unwrap_err();
	assert_eq!(error.message, SPENT);
	let done = h
		.ok("complete", json!({"state": state, "code": code}))
		.await;
	assert_eq!(done["status"], "approving", "their try did not spend it");
	h.monzo.set(|bank| bank.approved = true);
	h.ok("sync", json!({"connectionId": id})).await;

	for (method, args) in [
		("offer", json!({"entityId": h.entity})),
		("connections", json!({"entityId": h.entity})),
		("start", json!({"entityId": h.entity, "connectionId": id})),
		("sync", json!({"connectionId": id})),
		("disconnect", json!({"connectionId": id})),
	] {
		let error = h.ask_as(&outsider, method, args).await.unwrap_err();
		assert_eq!(error.code, "ForbiddenException", "{method}");
	}
	// Someone who shares the budget sees that it is there and can update it.
	let seen = h
		.ask_as(&member, "connections", json!({"entityId": h.entity}))
		.await
		.unwrap();
	assert_eq!((&seen[0]["id"], &seen[0]["mine"]), (&id, &json!(false)));
	h.ask_as(&member, "sync", json!({"connectionId": id}))
		.await
		.unwrap();
	let error = h
		.ask_as(&member, "disconnect", json!({"connectionId": id}))
		.await
		.unwrap_err();
	assert_eq!(error.code, "ForbiddenException");
	assert!(
		h.ask_as(
			&member,
			"start",
			json!({"entityId": h.entity, "connectionId": id})
		)
		.await
		.is_err()
	);
	let error = h
		.route(
			&Person {
				user: member.user,
				headers: HeaderMap::new(),
			},
			"monzo",
			"sync",
			json!({"connectionId": id}),
		)
		.await;
	assert_eq!(error.unwrap_err().code, "AuthenticationRequiredException");
}

pub(super) async fn only_people_the_server_names_can_link(h: Home) {
	let member = h.member("admin").await;
	let offer = h
		.ask_as(&member, "offer", json!({"entityId": h.entity}))
		.await
		.unwrap();
	assert_eq!(offer["available"], false);
	let error = h.ask_as(&member, "start", h.client()).await.unwrap_err();
	assert_eq!(error.message, UNAVAILABLE);
	assert!(h.connections().await.is_empty());

	// Without its settings the server offers it to nobody.
	for missing in ["MONZO_ALLOWED_EMAILS", "MONZO_TOKEN_ENCRYPTION_KEY"] {
		let lookup = move |name: &str| match name {
			name if name == missing => None,
			"MONZO_ALLOWED_EMAILS" => Some("someone@customer.example".to_owned()),
			"MONZO_TOKEN_ENCRYPTION_KEY" => Some(KEY.to_owned()),
			_ => None,
		};
		let off = BackendState::new_with_providers(
			h.state.db.clone(),
			ORIGIN,
			b"synthetic",
			None,
			lookup,
		)
		.unwrap();
		let offer = handle(&off, h.me.user, "offer", &json!({"entityId": h.entity}))
			.await
			.unwrap();
		assert_eq!(offer["available"], false, "{missing}");
		assert_eq!(
			handle(&off, h.me.user, "start", &h.client())
				.await
				.unwrap_err()
				.message,
			UNAVAILABLE
		);
	}

	// Taking a name off the list stops what that person linked, and putting
	// it back carries on.
	h.monzo.set(|bank| bank.says(paid("tx_a", 1, -500, "Cafe")));
	let id = h.link(None).await;
	let off = server(
		h.state.db.clone(),
		&h.monzo,
		"someone@customer.example".into(),
	);
	let error = handle(&off, h.me.user, "sync", &json!({"connectionId": id}))
		.await
		.unwrap_err();
	assert_eq!(error.message, UNAVAILABLE);
	h.monzo.asked();
	h.edit(id, |row| row.last_synced_at = None).await;
	upkeep(&off, leptoskit_db::now()).await.unwrap();
	assert!(h.monzo.asked().is_empty());
	assert_eq!(h.read(id).await, Read::Done);
}

pub(super) async fn an_approval_that_never_comes_ends_it(h: Home) {
	let id = h.sign_in(h.client()).await;
	assert_eq!(h.read(id).await, Read::Waiting);
	assert_eq!(h.read(id).await, Read::Waiting);
	assert!(h.row(id).await.unwrap().tokens_ciphertext.is_some());
	h.edit(id, |row| {
		row.approve_until = Some(leptoskit_db::now() - chrono::Duration::seconds(1))
	})
	.await;
	assert_eq!(h.read(id).await, Read::Ended);
	let row = h.row(id).await.unwrap();
	assert_eq!(
		(row.tokens_ciphertext, row.tokens_nonce, row.lease),
		(None, None, None)
	);
	assert_eq!(h.connections().await[0]["status"], "ended");
	assert_eq!(
		h.ask("sync", json!({"connectionId": id}))
			.await
			.unwrap_err()
			.message,
		RECONNECT
	);

	// Trying again needs only the sign-in.
	h.sign_in(json!({"entityId": h.entity, "connectionId": id}))
		.await;
	h.monzo.set(|bank| bank.approved = true);
	assert_eq!(h.read(id).await, Read::Done);
}

pub(super) async fn an_interrupted_first_read_goes_on_where_it_stopped(h: Home) {
	h.monzo.set(|bank| {
		bank.current().transactions = many(430, 200);
		bank.let_through = Some(2);
	});
	let id = h.sign_in(h.client()).await;
	h.monzo.set(|bank| bank.approved = true);
	assert_eq!(h.read(id).await, Read::Failed);
	let shown = &h.connections().await[0];
	assert_eq!(
		(&shown["status"], &shown["transactions"]),
		(&json!("reading"), &json!(200))
	);
	assert_eq!(shown["failing"], true);
	let brought = h.brought().await;
	assert_eq!(
		(brought.len(), brought[199].as_str()),
		(200, "tx_00199"),
		"the oldest came first"
	);

	h.monzo.asked();
	h.monzo.set(|bank| bank.let_through = None);
	assert_eq!(h.read(id).await, Read::Done);
	let pages = h
		.monzo
		.asked()
		.into_iter()
		.filter(|asked| asked.starts_with("GET /transactions"))
		.count();
	assert!(pages <= 5, "what was saved is not fetched again: {pages}");
	let brought = h.brought().await;
	assert_eq!(brought.len(), 430);
	assert_eq!(
		brought
			.iter()
			.collect::<std::collections::HashSet<_>>()
			.len(),
		430
	);
	let shown = &h.connections().await[0];
	assert_eq!(
		(&shown["status"], &shown["partial"], &shown["failing"]),
		(&json!("linked"), &json!(false), &json!(false))
	);

	// The next read asks only for the last days.
	assert_eq!(h.read(id).await, Read::Done);
	let since = h
		.monzo
		.asked()
		.into_iter()
		.filter(|asked| asked.starts_with("GET /transactions"))
		.collect::<Vec<_>>();
	let recent = fake::iso(leptoskit_db::now() - chrono::Duration::days(4));
	assert!(
		since
			.iter()
			.all(|asked| asked.as_str() > format!("GET /transactions since={recent}").as_str()),
		"{since:?}"
	);
}

pub(super) async fn a_first_read_cut_off_by_monzo_is_finished_by_connecting_again(h: Home) {
	h.monzo.set(|bank| {
		bank.current().transactions = many(250, 200);
		bank.says(paid("tx_recent", 5, -900, "Shop"));
		bank.let_through = Some(1);
	});
	let id = h.sign_in(h.client()).await;
	h.monzo.set(|bank| bank.approved = true);
	assert_eq!(h.read(id).await, Read::Failed);
	// The server comes back after Monzo's five minutes.
	h.monzo
		.set(|bank| (bank.let_through, bank.late) = (None, true));
	assert_eq!(h.read(id).await, Read::Done);
	let shown = &h.connections().await[0];
	assert_eq!(
		(&shown["status"], &shown["partial"]),
		(&json!("linked"), &json!(true))
	);
	assert_eq!(
		shown["transactions"], 101,
		"the first page and the last 90 days"
	);
	// It stays so, and the hourly reads stay small.
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.connections().await[0]["partial"], true);

	h.sign_in(json!({"entityId": h.entity, "connectionId": id}))
		.await;
	h.monzo.set(|bank| bank.approved = true);
	assert_eq!(h.read(id).await, Read::Done);
	let shown = &h.connections().await[0];
	assert_eq!(
		(&shown["partial"], &shown["transactions"]),
		(&json!(false), &json!(251))
	);
}

pub(super) async fn reads_at_once_spend_a_refresh_token_once(h: Home) {
	h.monzo.set(|bank| bank.says(paid("tx_a", 1, -500, "Cafe")));
	let id = h.link(None).await;
	let old = h.monzo.set(|bank| {
		bank.slow = std::time::Duration::from_millis(80);
		bank.says(paid("tx_b", 0, -600, "Shop"));
		bank.access.clone()
	});
	h.edit(id, |row| row.access_until = Some(leptoskit_db::now()))
		.await;
	h.monzo.asked();
	let sync = || h.ok("sync", json!({"connectionId": id}));
	let (one, two, three) = tokio::join!(sync(), sync(), sync());
	for shown in [one, two, three] {
		assert_eq!(
			(&shown["status"], &shown["transactions"]),
			(&json!("linked"), &json!(2))
		);
	}
	let refreshes = h
		.monzo
		.asked()
		.into_iter()
		.filter(|asked| asked == "POST /oauth2/token refresh_token")
		.count();
	assert_eq!(refreshes, 1);
	h.monzo.set(|bank| {
		assert_eq!(bank.spent_twice, 0);
		assert_ne!(bank.access, old);
		assert!(bank.logged_out.is_empty());
	});
	// What is saved is what Monzo gave last.
	let config = h.config();
	let row = h.row(id).await.unwrap();
	let kept = held::unseal(
		&row.tokens_ciphertext.unwrap(),
		&row.tokens_nonce.unwrap(),
		&config.key,
	)
	.unwrap();
	h.monzo.set(|bank| {
		assert_eq!(
			(Some(kept.0), Some(kept.1)),
			(bank.access.clone(), bank.refresh.clone())
		)
	});

	// A token Monzo ended early is replaced the same way.
	h.monzo
		.set(|bank| bank.access = Some("ended-elsewhere".into()));
	assert_eq!(h.read(id).await, Read::Done);
	// A reader that stopped without letting go is not waited for forever.
	h.edit(id, |row| {
		row.lease = Some(Uuid::new_v4());
		row.lease_until = Some(leptoskit_db::now() + chrono::Duration::minutes(1));
	})
	.await;
	assert_eq!(h.read(id).await, Read::Busy);
	h.edit(id, |row| {
		row.lease_until = Some(leptoskit_db::now() - chrono::Duration::seconds(1))
	})
	.await;
	assert_eq!(h.read(id).await, Read::Done);
}

pub(super) async fn a_token_given_to_a_connection_that_went_is_ended(h: Home) {
	h.monzo.set(|bank| bank.says(paid("tx_a", 1, -500, "Cafe")));
	let id = h.link(None).await;
	h.edit(id, |row| row.access_until = Some(leptoskit_db::now()))
		.await;
	h.monzo
		.set(|bank| bank.slow = std::time::Duration::from_millis(150));
	let leave = async {
		tokio::time::sleep(std::time::Duration::from_millis(50)).await;
		h.ok("disconnect", json!({"connectionId": id})).await;
	};
	let (read, ()) = tokio::join!(h.read(id), leave);
	assert_eq!(read, Read::Busy);
	assert!(h.row(id).await.is_none());
	h.monzo.set(|bank| {
		assert_eq!(
			(bank.access.clone(), bank.refresh.clone()),
			(None, None),
			"a token outlived it"
		)
	});
}

pub(super) async fn a_call_from_monzo_only_says_to_look(h: Home) {
	h.monzo.set(|bank| bank.says(paid("tx_a", 1, -500, "Cafe")));
	let id = h.link(None).await;
	let hooks = h.monzo.set(|bank| bank.hooks.clone());
	assert_eq!(hooks.len(), 1);
	let url = hooks[0].2.clone();
	let key = url
		.strip_prefix(&format!("{ORIGIN}/hooks/monzo/"))
		.unwrap()
		.to_owned();
	assert!(key.len() >= 43, "{} characters can be guessed", key.len());
	assert_eq!(h.row(id).await.unwrap().hook_hash, Some(digest(&key)));

	let call = async |path: String, body: &'static str| {
		use tower::ServiceExt as _;
		let request = axum::http::Request::post(path)
			.header(header::CONTENT_TYPE, "application/json")
			.body(axum::body::Body::from(body))
			.unwrap();
		router::<()>(h.state.clone())
			.oneshot(request)
			.await
			.unwrap()
			.status()
	};
	const FORGED: &str = r#"{"type":"transaction.created","data":{"id":"tx_forged","account_id":"acc_current","amount":-99999,"currency":"GBP"}}"#;
	h.monzo.asked();
	assert_eq!(
		call(format!("/hooks/monzo/{}", random()), FORGED).await,
		StatusCode::NOT_FOUND
	);
	assert_eq!(
		call(format!("/hooks/monzo/{}", digest(&key)), FORGED).await,
		StatusCode::NOT_FOUND
	);
	tokio::time::sleep(std::time::Duration::from_millis(60)).await;
	assert!(h.monzo.asked().is_empty());

	// With the right address the body is still nobody's word for anything.
	h.monzo.set(|bank| bank.says(paid("tx_b", 0, -600, "Shop")));
	h.edit(id, |row| row.asked_at = None).await;
	assert_eq!(
		call(format!("/hooks/monzo/{key}"), FORGED).await,
		StatusCode::OK
	);
	assert_eq!(
		call(format!("/hooks/monzo/{key}"), "not even json").await,
		StatusCode::OK
	);
	tokio::time::timeout(std::time::Duration::from_secs(20), async {
		while h.entry("tx_b").await.is_none() {
			tokio::time::sleep(std::time::Duration::from_millis(10)).await;
		}
	})
	.await
	.expect("the look never came");
	assert_eq!(h.brought().await, ["tx_a", "tx_b"]);
	h.quiet(id).await;

	// One that comes while Monzo is being read makes it look once more.
	h.monzo.asked();
	h.edit(id, |row| row.asked_at = None).await;
	let (state, noted_key) = (h.state.clone(), key.clone());
	let handle = tokio::runtime::Handle::current();
	h.monzo.set(|bank| {
		bank.meanwhile = Some((
			"/pots",
			Box::new(move |bank| {
				bank.says(paid("tx_c", 0, -50, "Kiosk"));
				handle.spawn(async move { noted(&state, &noted_key).await });
			}),
		));
	});
	assert_eq!(h.read(id).await, Read::Done);
	assert!(h.entry("tx_c").await.is_some());
	h.quiet(id).await;

	// Signing in again gives Monzo a new address, and the old one is dead.
	h.sign_in(json!({"entityId": h.entity, "connectionId": id}))
		.await;
	h.monzo.set(|bank| bank.approved = true);
	assert_eq!(h.read(id).await, Read::Done);
	let hooks = h.monzo.set(|bank| bank.hooks.clone());
	assert_eq!(hooks.len(), 1);
	assert_ne!(hooks[0].2, url);
	assert_eq!(noted(&h.state, &key).await.0, StatusCode::NOT_FOUND);
}

pub(super) async fn access_ends_and_comes_back_without_gaps_or_duplicates(h: Home) {
	let account = h.account(50_000, 100).await;
	h.monzo.set(|bank| {
		bank.says(paid("tx_start", 150, 50_000, "Employer"));
		bank.says(paid("tx_a", 40, -500, "Cafe"));
		bank.says(with(
			paid("tx_pending", 1, -5_000, "Hotel"),
			json!({"settled": ""}),
		));
	});
	let id = h.link(Some(&account)).await;
	assert_eq!(h.balance(&account).await, 50_000 - 500 - 5_000);

	// Monzo ends it, as when the person removes it in the app.
	h.monzo
		.set(|bank| (bank.access, bank.refresh) = (None, None));
	assert_eq!(h.read(id).await, Read::Ended);
	let shown = &h.connections().await[0];
	assert_eq!(
		(&shown["status"], &shown["transactions"]),
		(&json!("ended"), &json!(3))
	);
	assert_eq!(
		h.ask("sync", json!({"connectionId": id}))
			.await
			.unwrap_err()
			.message,
		RECONNECT
	);
	assert_eq!(
		h.balance(&account).await,
		50_000 - 500 - 5_000,
		"everything it brought stays"
	);
	h.monzo.asked();
	upkeep(&h.state, leptoskit_db::now()).await.unwrap();
	assert!(
		h.monzo.asked().is_empty(),
		"it is not tried until the person connects again"
	);

	// Meanwhile the hotel charged more, and life went on.
	h.monzo.set(|bank| {
		let hotel = bank.current().transactions.pop().unwrap();
		bank.says(with(
			hotel,
			json!({"amount": -5_600, "settled": fake::iso(leptoskit_db::now())}),
		));
		bank.says(paid("tx_b", 0, -700, "Shop"));
	});
	h.sign_in(json!({"entityId": h.entity, "connectionId": id}))
		.await;
	h.monzo.set(|bank| bank.approved = true);
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(
		h.brought().await,
		["tx_start", "tx_a", "tx_pending", "tx_b"]
	);
	assert_eq!(h.balance(&account).await, 50_000 - 500 - 5_600 - 700);
	assert_eq!(h.rows(&account).await.len(), 5);
	let feed = &h.feeds().await[0];
	assert_eq!(
		(&feed["balanceMinor"], &feed["state"]),
		(&json!(43_200), &json!("linked"))
	);
}

pub(super) async fn pots_declined_pending_and_foreign_payments(h: Home) {
	h.monzo.set(|bank| {
		bank.says(paid("tx_pay", 9, 200_000, "Employer"));
		bank.says(with(
			paid("tx_pot", 8, -80_000, "x"),
			json!({"scheme": "uk_retail_pot", "description": "pot_0000savings", "merchant": null, "metadata": {"pot_id": "pot_0000savings"}}),
		));
		bank.current().pots.push(json!({"id": "pot_0000savings", "name": "Savings", "balance": 80_000, "currency": "GBP", "deleted": false}));
		bank.current().pots.push(json!({"id": "pot_0000old", "name": "Old", "balance": 999, "currency": "GBP", "deleted": true}));
		bank.says(with(paid("tx_declined", 7, -9_999, "Shop"), json!({"decline_reason": "INSUFFICIENT_FUNDS", "settled": ""})));
		bank.says(with(paid("tx_card_check", 6, 0, "Netflix"), json!({"settled": ""})));
		bank.says(with(
			paid("tx_foreign", 5, -1_043, "Joe's Pizza"),
			json!({"local_amount": -1_350, "local_currency": "USD", "settled": ""}),
		));
		bank.says(with(paid("tx_friend", 4, 2_500, "x"), json!({"merchant": null, "description": "For the taxi", "counterparty": {"name": "Sam Example"}, "category": "general"})));
		bank.says(with(paid("tx_petrol", 0, -100, "Petrol"), json!({"settled": ""})));
		bank.says(json!({"id": "tx_odd", "amount": "not a number"}));
		bank.current().transactions.last_mut().unwrap()["created"] = json!(fake::iso(leptoskit_db::now()));
	});
	let id = h.link(None).await;
	let feed = h.feeds().await.remove(0);
	assert_eq!(feed["state"], "choose", "nobody said which account it is");
	// Monzo shows £1,213.57 in the account and £800 in the pot.
	let total = 200_000 - 1_043 + 2_500 - 100;
	assert_eq!(
		(&feed["balanceMinor"], &feed["asideMinor"]),
		(&json!(total), &json!(80_000))
	);
	assert_eq!(
		h.brought().await,
		["tx_pay", "tx_foreign", "tx_friend", "tx_petrol"]
	);

	let opened = h
		.does("bankFeed", "open", json!({"feedId": feed["id"]}))
		.await;
	let account = opened["accountId"].as_str().unwrap().to_owned();
	assert_eq!(
		h.balance(&account).await,
		total,
		"money in a pot is still theirs, and moving it is not spending"
	);
	let foreign = h.entry("tx_foreign").await.unwrap();
	assert_eq!(foreign.amount_minor, -1_043);
	assert_eq!(
		(
			foreign.original_amount_minor,
			foreign.original_currency_code.as_deref()
		),
		(Some(-1_350), Some("USD"))
	);
	let shown = h
		.does(
			"transaction",
			"get",
			json!({"transactionId": foreign.transaction_id}),
		)
		.await;
	assert_eq!(
		(
			&shown["originalAmountMinor"],
			&shown["originalCurrencyCode"]
		),
		(&json!(-1_350), &json!("USD"))
	);
	let friend = h.entry("tx_friend").await.unwrap();
	assert_eq!(
		(friend.merchant.as_deref(), friend.description.as_str()),
		(Some("Sam Example"), "For the taxi")
	);
	assert_eq!(friend.original_currency_code, None);
	let petrol = h.entry("tx_petrol").await.unwrap();
	assert!(petrol.pending && foreign.pending && !friend.pending);

	// The petrol settles for what was pumped, the pizza is refused after
	// all, and the pot is emptied.
	h.monzo.set(|bank| {
		let now = fake::iso(leptoskit_db::now());
		for t in &mut bank.current().transactions {
			match t["id"].as_str().unwrap() {
				"tx_petrol" => (t["amount"], t["settled"]) = (json!(-6_240), json!(now)),
				"tx_foreign" => t["decline_reason"] = json!("OTHER"),
				_ => {}
			}
		}
		bank.current().pots[0]["balance"] = json!(0);
		bank.says(with(
			paid("tx_back", 0, 80_000, "x"),
			json!({"scheme": "uk_retail_pot", "description": "pot_0000savings"}),
		));
	});
	// The pizza is further back than an ordinary read looks, but not than a
	// payment that is still pending.
	h.edit(id, |row| {
		row.last_synced_at = Some(leptoskit_db::now() - chrono::Duration::days(1))
	})
	.await;
	assert_eq!(h.read(id).await, Read::Done);
	let total = 200_000 + 2_500 - 6_240;
	assert_eq!(h.balance(&account).await, total);
	let feed = h.feeds().await.remove(0);
	assert_eq!(
		(&feed["balanceMinor"], &feed["asideMinor"]),
		(&json!(total), &json!(0))
	);
	let pizza = h
		.rows(&account)
		.await
		.into_iter()
		.find(|t| Some(t.id) == foreign.transaction_id)
		.unwrap();
	assert_eq!(pizza.amount_minor, 0, "it stays as a row of nothing");
}

pub(super) async fn each_account_counts_only_its_own_pots(h: Home) {
	h.monzo.set(|bank| {
		bank.says(paid("tx_a", 3, 10_000, "Employer"));
		bank.current().pots.push(
			json!({"id": "pot_1", "name": "Holiday", "balance": 1_000, "currency": "GBP", "deleted": false}),
		);
		bank.accounts.push((
			"acc_joint".into(),
			fake::Account {
				kind: "uk_retail_joint",
				transactions: vec![paid("tx_joint", 2, 7_000, "Sam Example")],
				pots: vec![
					json!({"id": "pot_2", "name": "Rent", "balance": 500, "currency": "GBP", "deleted": false}),
				],
			},
		));
		bank.accounts.push((
			"acc_flex".into(),
			fake::Account {
				kind: "uk_monzo_flex",
				..Default::default()
			},
		));
	});
	let account = h.account(0, 1).await;
	h.link(Some(&account)).await;
	let feeds = h.feeds().await;
	let mut seen = feeds
		.iter()
		.map(|f| {
			(
				f["name"].as_str().unwrap(),
				f["balanceMinor"].as_i64().unwrap(),
			)
		})
		.collect::<Vec<_>>();
	seen.sort_unstable();
	assert_eq!(seen, [("Monzo", 11_000), ("Monzo joint account", 7_500)]);
	// Either could be the account the person named, so they say which.
	assert!(feeds.iter().all(|f| f["state"] == "choose"));
	assert!(h.rows(&account).await.is_empty(), "nothing was added to it");
}

pub(super) async fn a_list_that_comes_newest_first_is_read_whole(h: Home) {
	h.monzo.set(|bank| {
		bank.current().transactions = many(330, 20);
		bank.newest_first = true;
		bank.let_through = Some(2);
	});
	let id = h.sign_in(h.client()).await;
	h.monzo.set(|bank| bank.approved = true);
	assert_eq!(h.read(id).await, Read::Failed);
	h.monzo.set(|bank| bank.let_through = None);
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.brought().await.len(), 330);
	assert_eq!(h.connections().await[0]["partial"], false);
}

pub(super) async fn a_payment_made_during_a_read_is_in_the_balance_or_waits(h: Home) {
	h.monzo.set(|bank| {
		bank.says(paid("tx_a", 3, 10_000, "Employer"));
		bank.meanwhile = Some((
			"/transactions",
			Box::new(|bank| bank.says(paid("tx_first", 0, -100, "Kiosk"))),
		));
	});
	let id = h.link(None).await;
	let feed = h.feeds().await.remove(0);
	h.does("bankFeed", "open", json!({"feedId": feed["id"]}))
		.await;
	let account = h.feeds().await[0]["accountId"].as_str().unwrap().to_owned();
	assert_eq!(h.balance(&account).await, 9_900);
	assert_eq!(h.feeds().await[0]["balanceMinor"], 9_900);
	// It comes just after the list that would have had it.
	h.monzo.set(|bank| {
		bank.meanwhile = Some((
			"/pots",
			Box::new(|bank| {
				bank.meanwhile = Some((
					"/balance",
					Box::new(|bank| bank.says(paid("tx_second", 0, -200, "Kiosk"))),
				));
			}),
		));
	});
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.feeds().await[0]["balanceMinor"], 9_700);
	assert_eq!(h.balance(&account).await, 9_700);
}

/// An account counts from the day its first balance was true. Were that
/// later than a payment the balance lacks, midnight could come between the
/// two, and the payment would be taken for one the balance already had.
pub(super) async fn a_balance_is_never_newer_than_a_payment_it_lacks(h: Home) {
	h.monzo.set(|bank| {
		bank.says(paid("tx_a", 3, 10_000, "Employer"));
		// The second time Monzo is asked for the pots, it has just said what
		// the account holds.
		bank.meanwhile = Some((
			"/pots",
			Box::new(|bank| {
				bank.meanwhile = Some((
					"/pots",
					Box::new(|bank| bank.says(paid("tx_b", 0, -200, "Kiosk"))),
				));
			}),
		));
	});
	let id = h.link(None).await;
	let feed = h.feeds().await.remove(0);
	assert_eq!(feed["balanceMinor"], 10_000);
	let moment = |at: &Value| at.as_str().unwrap().parse::<Day>().unwrap();
	let made = h
		.monzo
		.set(|bank| moment(&bank.current().transactions.last().unwrap()["created"]));
	assert!(moment(&feed["balanceAt"]) <= made);

	h.does("bankFeed", "open", json!({"feedId": feed["id"]}))
		.await;
	let account = h.feeds().await[0]["accountId"].as_str().unwrap().to_owned();
	assert_eq!(h.balance(&account).await, 10_000);
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.balance(&account).await, 9_800);
}

/// Opens a Monzo account in a budget that keeps the days of `zone`, as if all
/// of this happened around `at`, and pays for something before and after.
/// Each payment counts once, whichever day it is where.
async fn pays_around(h: &Home, zone: &str, at: Day) {
	Entity::update()
		.filter(|e| e.id.eq(h.entity))
		.set(|e| e.time_zone, zone.to_owned())
		.run(&h.state.db)
		.await
		.unwrap();
	let pays = |id: &str, minor: i64, at: Day| {
		let payment = with(
			paid(id, 0, minor, "Kiosk"),
			json!({"created": fake::iso(at)}),
		);
		h.monzo.set(|bank| bank.says(payment));
	};
	let minutes = chrono::Duration::minutes;
	pays("tx_pay", 10_000, at - chrono::Duration::days(3));
	pays("tx_before", -200, at - minutes(10));
	let id = h.link(None).await;
	h.was_read_at(at).await;
	let feed = json!({"feedId": h.feeds().await[0]["id"]});
	h.does("bankFeed", "open", feed.clone()).await;
	let account = h.feeds().await[0]["accountId"].as_str().unwrap().to_owned();
	assert_eq!(h.balance(&account).await, 9_800);

	pays("tx_after", -300, at + minutes(10));
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.feeds().await[0]["balanceMinor"], 9_500);
	assert_eq!(h.balance(&account).await, 9_500);
	let check = h.does("bankFeed", "reconcile", feed).await;
	assert_eq!(check["agrees"], true, "{check}");
	let entry = h.entry("tx_after").await.unwrap();
	assert_eq!(
		entry.date.date_naive(),
		day_in_london(at),
		"it is dated as Monzo shows it"
	);
}

/// `hour` o'clock yesterday, by UTC.
fn yesterday_at(hour: u32) -> Day {
	(leptoskit_db::now() - chrono::Duration::days(1))
		.date_naive()
		.and_hms_opt(hour, 0, 0)
		.unwrap()
		.and_utc()
}

/// Two in the morning in Dubai is still the evening before in London.
pub(super) async fn a_payment_counts_once_where_the_day_is_ahead_of_london(h: Home) {
	pays_around(&h, "Asia/Dubai", yesterday_at(22)).await;
}

/// In the evening in New York it is already the next day in London.
pub(super) async fn a_payment_counts_once_where_the_day_is_behind_london(h: Home) {
	pays_around(&h, "America/New_York", yesterday_at(2)).await;
}

pub(super) async fn a_client_that_cannot_stay_connected_is_refused(h: Home) {
	h.monzo.set(|bank| bank.confidential = false);
	let started = h.ok("start", h.client()).await;
	let (state, code) = h.monzo.sign_in(started["url"].as_str().unwrap());
	let error = h
		.ask("complete", json!({"state": state, "code": code}))
		.await
		.unwrap_err();
	assert_eq!(error.message, NOT_CONFIDENTIAL);
	assert_eq!(h.connections().await[0]["status"], "new");
	h.monzo
		.set(|bank| assert_eq!(bank.logged_out.len(), 1, "the token it did give is ended"));

	// One never finished starts over, with a client made again.
	h.monzo.set(|bank| bank.confidential = true);
	h.sign_in(h.client()).await;
	assert_eq!(h.connections().await.len(), 1);
	// Then a second is not made beside it.
	let error = h.ask("start", h.client()).await.unwrap_err();
	assert!(
		error.message.starts_with("Monzo is already connected"),
		"{}",
		error.message
	);
	// Nor is its client used for another budget, where each would end the
	// other's sign-in.
	let other = budget(&h.state, h.me.user).await;
	let mut args = h.client();
	args["entityId"] = json!(other);
	let error = h.ask("start", args.clone()).await.unwrap_err();
	assert!(
		error
			.message
			.starts_with("This Monzo client already updates another"),
		"{}",
		error.message
	);
	args["clientId"] = json!("oauth2client_another");
	h.ok("start", args).await;

	for (client, secret) in [
		("", "x"),
		("x", ""),
		("two words", "x"),
		("x", "line\nbreak"),
	] {
		let mut args = h.client();
		(args["entityId"], args["clientId"], args["clientSecret"]) =
			(json!(other), json!(client), json!(secret));
		assert!(h.ask("start", args).await.is_err(), "{client:?} {secret:?}");
	}
}

pub(super) async fn connecting_anew_takes_up_the_same_account(h: Home) {
	let account = h.account(10_000, 30).await;
	h.monzo.set(|bank| {
		bank.says(paid("tx_pay", 60, 10_000, "Employer"));
		bank.says(paid("tx_a", 3, -500, "Cafe"));
	});
	let id = h.link(Some(&account)).await;
	h.ok("disconnect", json!({"connectionId": id})).await;
	assert_eq!(h.balance(&account).await, 9_500);
	let feed = &h.feeds().await[0];
	assert_eq!(
		(&feed["connectionId"], &feed["accountId"]),
		(&Value::Null, &json!(account))
	);

	h.monzo.set(|bank| bank.says(paid("tx_b", 1, -600, "Shop")));
	h.link(Some(&account)).await;
	let feeds = h.feeds().await;
	assert_eq!(feeds.len(), 1, "it is the same bank account");
	assert_eq!(
		(&feeds[0]["state"], &feeds[0]["accountId"]),
		(&json!("linked"), &json!(account))
	);
	assert_eq!(h.balance(&account).await, 8_900);
	assert_eq!(h.brought().await, ["tx_pay", "tx_a", "tx_b"]);
	assert_eq!(h.rows(&account).await.len(), 4);
}

/// Every secret the fake Monzo and the person used.
const SECRETS: [&str; 6] = [
	fake::CLIENT,
	fake::SECRET,
	"access-secret-",
	"refresh-secret-",
	"code-secret-",
	"secret-in-an-error",
];

fn clean(what: &str, text: &str) {
	for secret in SECRETS {
		assert!(!text.contains(secret), "{what} has {secret}");
	}
}

pub(super) async fn no_secret_is_answered_exported_or_left_behind(h: Home) {
	h.monzo.set(|bank| bank.says(paid("tx_a", 1, -500, "Cafe")));
	let started = h.ok("start", h.client()).await;
	// The address the person opens has to name the client, and only that.
	assert!(!started.to_string().contains(fake::SECRET));
	let (state, code) = h.monzo.sign_in(started["url"].as_str().unwrap());
	clean(
		"complete",
		&h.ok("complete", json!({"state": state, "code": code}))
			.await
			.to_string(),
	);
	h.monzo.set(|bank| bank.approved = true);
	let id = parse_id::<MonzoConnection>(started["connectionId"].as_str().unwrap(), "id").unwrap();
	clean(
		"sync",
		&h.ok("sync", json!({"connectionId": id})).await.to_string(),
	);
	clean("connections", &json!(h.connections().await).to_string());
	clean("the feeds", &json!(h.feeds().await).to_string());

	// Not in the database in the clear, whoever reads the row.
	let row = h.row(id).await.unwrap();
	let stored = format!(
		"{} {} {:?} {:?} {:?} {:?}",
		row.client_ciphertext,
		row.client_nonce,
		row.tokens_ciphertext,
		row.tokens_nonce,
		row.sign_in_hash,
		row.hook_hash
	);
	clean("the row", &stored);
	let link = h.does("settings", "createExportLink", json!({})).await;
	let export = h
		.get(link.as_str().unwrap().strip_prefix(ORIGIN).unwrap())
		.await;
	clean("the export", &export);
	assert!(
		!export.contains(&row.client_ciphertext)
			&& !export.contains(row.tokens_ciphertext.as_deref().unwrap())
	);
	assert!(
		export.contains("\"monzoConnections\""),
		"the export says it was linked"
	);

	// Monzo's own errors, which can repeat a token, are not passed on.
	h.monzo.set(|bank| bank.down = true);
	let error = h
		.ask("sync", json!({"connectionId": id}))
		.await
		.unwrap_err();
	clean("an error", &format!("{error:?}"));
	h.monzo.set(|bank| bank.down = false);
	h.ok("disconnect", json!({"connectionId": id})).await;
	assert!(h.row(id).await.is_none());
	let left = openbudget_db::ObjectBlob::query()
		.count(&h.state.db)
		.await
		.unwrap();
	assert_eq!(left, 0, "nothing is kept once Monzo has logged it out");
	h.monzo.set(|bank| {
		assert_eq!((bank.access.clone(), bank.refresh.clone()), (None, None));
		assert!(bank.hooks.is_empty(), "Monzo is told to stop calling");
	});
}

pub(super) async fn leaving_logs_out_even_when_monzo_is_down_at_first(h: Home) {
	h.monzo.set(|bank| bank.says(paid("tx_a", 1, -500, "Cafe")));
	let queued = async || {
		openbudget_db::ObjectBlob::query()
			.all(&h.state.db)
			.await
			.unwrap()
	};
	let ended = || {
		h.monzo
			.set(|bank| bank.access.is_none() && bank.refresh.is_none())
	};

	// Disconnected while Monzo is down, and hours later its access token
	// has run out too.
	let id = h.link(None).await;
	h.monzo.set(|bank| bank.down = true);
	h.ok("disconnect", json!({"connectionId": id})).await;
	assert!(h.connections().await.is_empty() && h.feeds().await.is_empty());
	let mut waiting = queued().await;
	assert_eq!(waiting.len(), 1);
	clean(
		"the queue",
		&String::from_utf8(waiting[0].bytes.clone()).unwrap(),
	);
	let mut leaving: Value = serde_json::from_slice(&waiting[0].bytes).unwrap();
	leaving["access_until"] = json!(leptoskit_db::now() - chrono::Duration::hours(1));
	waiting[0].bytes = leaving.to_string().into_bytes();
	waiting[0].save(&h.state.db).await.unwrap();
	upkeep(&h.state, leptoskit_db::now()).await.unwrap();
	assert_eq!(queued().await.len(), 1);
	h.monzo.set(|bank| bank.down = false);
	upkeep(&h.state, leptoskit_db::now()).await.unwrap();
	assert!(queued().await.is_empty() && ended());

	// Monzo stays down, and the server stops offering it: what is needed to
	// log out is still let go of after a week.
	let id = h.link(None).await;
	h.monzo.set(|bank| bank.down = true);
	h.ok("disconnect", json!({"connectionId": id})).await;
	let off =
		BackendState::new_with_providers(h.state.db.clone(), ORIGIN, b"synthetic", None, |_| None)
			.unwrap();
	let now = leptoskit_db::now();
	upkeep(&off, now + chrono::Duration::days(6)).await.unwrap();
	assert_eq!(queued().await.len(), 1);
	upkeep(&off, now + chrono::Duration::days(8)).await.unwrap();
	assert!(queued().await.is_empty());
	h.monzo.set(|bank| bank.down = false);

	// The budget is deleted.
	h.link(None).await;
	assert!(!ended());
	h.does(
		"entity",
		"delete",
		json!({"entityId": h.entity, "confirmName": "Household"}),
	)
	.await;
	assert!(queued().await.is_empty() && ended());
	assert_eq!(
		MonzoConnection::query()
			.filter(|c| c.entity_id.eq(h.entity))
			.count(&h.state.db)
			.await
			.unwrap(),
		0
	);
}

pub(super) async fn a_person_who_leaves_a_budget_takes_their_monzo(h: Home) {
	h.monzo.set(|bank| bank.says(paid("tx_a", 1, -500, "Cafe")));
	let host = person(&h.state, &h.friend).await;
	let shared = budget(&h.state, host.user).await;
	let join = async || {
		NewEntityMember {
			entity_id: shared,
			user_id: h.me.user,
			role: "editor".into(),
			invited_by_id: Some(host.user),
		}
		.insert(&h.state.db)
		.await
		.unwrap()
	};
	let link = async || {
		let mut args = h.client();
		args["entityId"] = json!(shared);
		let id = h.sign_in(args).await;
		h.monzo.set(|bank| bank.approved = true);
		assert_eq!(h.read(id).await, Read::Done);
		id
	};
	let feeds = async || {
		let feeds = h
			.route(&host, "bankFeed", "list", json!({"entityId": shared}))
			.await
			.unwrap();
		feeds.as_array().unwrap().clone()
	};
	let ended = || {
		h.monzo
			.set(|bank| bank.access.is_none() && bank.refresh.is_none())
	};
	let kept = async || {
		BankEntry::query()
			.filter(|b| b.entity_id.eq(shared))
			.count(&h.state.db)
			.await
			.unwrap()
	};

	// Someone else's budget, which they are then taken out of. What it
	// brought is that budget's.
	let membership = join().await;
	let id = link().await;
	h.route(
		&host,
		"bankFeed",
		"open",
		json!({"feedId": feeds().await[0]["id"]}),
	)
	.await
	.unwrap();
	membership.destroy(&h.state.db).await.unwrap();
	assert_eq!(h.read(id).await, Read::Ended);
	assert!(h.row(id).await.is_none() && ended());
	assert_eq!(
		(feeds().await[0]["connectionId"].clone(), kept().await),
		(Value::Null, 1)
	);

	// They delete their OpenBudget account while still in it.
	join().await;
	let id = link().await;
	assert_eq!(feeds().await.len(), 1);
	h.does("settings", "deleteAccount", json!({})).await;
	assert!(h.row(id).await.is_none() && ended());
	assert_eq!(
		(feeds().await[0]["connectionId"].clone(), kept().await),
		(Value::Null, 1)
	);
	assert_eq!(
		openbudget_db::ObjectBlob::query()
			.count(&h.state.db)
			.await
			.unwrap(),
		0
	);
}

pub(super) async fn deleting_an_account_ends_the_monzo_in_its_own_budget(h: Home) {
	h.monzo.set(|bank| bank.says(paid("tx_a", 1, -500, "Cafe")));
	let id = h.link(None).await;
	h.does("settings", "deleteAccount", json!({})).await;
	assert!(h.row(id).await.is_none());
	assert!(
		!Entity::query()
			.filter(|e| e.id.eq(h.entity))
			.exists(&h.state.db)
			.await
			.unwrap()
	);
	h.monzo.set(|bank| {
		assert_eq!((bank.access.clone(), bank.refresh.clone()), (None, None));
		assert_eq!(bank.logged_out.len(), 1);
	});
	assert_eq!(
		openbudget_db::ObjectBlob::query()
			.count(&h.state.db)
			.await
			.unwrap(),
		0
	);
}

pub(super) async fn the_schedule_ends_a_monzo_exactly_when_its_person_cannot_edit(h: Home) {
	let host = person(&h.state, &h.friend).await;
	let shared = budget(&h.state, host.user).await;
	NewEntityMember {
		entity_id: shared,
		user_id: h.me.user,
		role: "editor".into(),
		invited_by_id: Some(host.user),
	}
	.insert(&h.state.db)
	.await
	.unwrap();
	let becomes = async |role: &str| {
		EntityMember::update()
			.filter(|m| m.entity_id.eq(shared))
			.set(|m| m.role, role.to_owned())
			.run(&h.state.db)
			.await
			.unwrap();
	};
	let mut args = h.client();
	args["entityId"] = json!(shared);

	// Only the budget itself names its owner: a member row that claims to be
	// the owner may do no more than look.
	for role in ["admin", "editor", "accountant", "viewer", "owner"] {
		becomes("editor").await;
		let id = h.sign_in(args.clone()).await;
		becomes(role).await;
		let edits = h
			.state
			.require_entity(h.me.user, shared, RoleLevel::Editor)
			.await
			.is_ok();
		assert_eq!(edits, matches!(role, "admin" | "editor"), "{role}");
		leave::sweep(&h.state).await.unwrap();
		assert_eq!(h.row(id).await.is_some(), edits, "{role}");
		// A client serves one connection, so the next role starts without one.
		MonzoConnection::query()
			.filter(|c| c.id.eq(id))
			.delete(&h.state.db)
			.await
			.unwrap();
	}

	let own = h.sign_in(h.client()).await;
	leave::sweep(&h.state).await.unwrap();
	assert!(h.row(own).await.is_some());
}

pub(super) async fn a_person_who_left_leaves_no_client_behind(h: Home) {
	let host = person(&h.state, &h.friend).await;
	// Without Monzo's settings nothing can be read, only let go of.
	let off =
		BackendState::new_with_providers(h.state.db.clone(), ORIGIN, b"synthetic", None, |_| None)
			.unwrap();
	let queued = async || {
		openbudget_db::ObjectBlob::query()
			.count(&h.state.db)
			.await
			.unwrap()
	};

	for (what, server) in [
		("ended", &h.state),
		("archived", &h.state),
		("not offered", &off),
	] {
		let shared = budget(&h.state, host.user).await;
		let membership = NewEntityMember {
			entity_id: shared,
			user_id: h.me.user,
			role: "editor".into(),
			invited_by_id: Some(host.user),
		}
		.insert(&h.state.db)
		.await
		.unwrap();
		let mut args = h.client();
		args["entityId"] = json!(shared);
		let id = h.sign_in(args).await;
		h.monzo.set(|bank| bank.approved = true);
		assert_eq!(h.read(id).await, Read::Done, "{what}");
		match what {
			"ended" => {
				h.monzo
					.set(|bank| (bank.access, bank.refresh) = (None, None));
				assert_eq!(h.read(id).await, Read::Ended);
			}
			"archived" => {
				h.route(&host, "entity", "archive", json!({"entityId": shared}))
					.await
					.unwrap();
			}
			_ => {}
		}
		// While they can still edit the budget it is theirs to keep there.
		upkeep(server, leptoskit_db::now()).await.unwrap();
		assert!(h.row(id).await.is_some(), "{what}");

		membership.destroy(&h.state.db).await.unwrap();
		upkeep(server, leptoskit_db::now()).await.unwrap();
		assert!(h.row(id).await.is_none(), "{what}");
		// The logout waits for the settings to come back.
		assert_eq!(queued().await, u64::from(what == "not offered"), "{what}");
		upkeep(&h.state, leptoskit_db::now()).await.unwrap();
		assert_eq!(queued().await, 0, "{what}");
		h.monzo
			.set(|bank| assert!(bank.access.is_none() && bank.refresh.is_none(), "{what}"));
	}
}

pub(super) async fn another_client_never_breaks_a_link_that_works(h: Home) {
	h.monzo.set(|bank| bank.says(paid("tx_a", 1, -500, "Cafe")));
	let id = h.link(None).await;
	let again = |client: &str, secret: &str| json!({"entityId": h.entity, "connectionId": id, "clientId": client, "clientSecret": secret});
	for (client, secret) in [
		("oauth2client_another", fake::SECRET),
		(fake::CLIENT, "mistyped"),
	] {
		let error = h.ask("start", again(client, secret)).await.unwrap_err();
		assert_eq!(error.message, ANOTHER);
	}
	// The link goes on, and can still renew its access.
	h.edit(id, |row| row.access_until = Some(leptoskit_db::now()))
		.await;
	h.monzo.set(|bank| bank.says(paid("tx_b", 0, -600, "Shop")));
	assert_eq!(h.read(id).await, Read::Done);
	assert_eq!(h.brought().await, ["tx_a", "tx_b"]);
	// The same client is no change.
	h.ok("start", again(fake::CLIENT, fake::SECRET)).await;

	// One that has ended has nothing to break, however often it is mistyped.
	h.monzo
		.set(|bank| (bank.access, bank.refresh) = (None, None));
	assert_eq!(h.read(id).await, Read::Ended);
	let started = h.ok("start", again(fake::CLIENT, "mistyped")).await;
	let (state, code) = h.monzo.sign_in(started["url"].as_str().unwrap());
	h.ask("complete", json!({"state": state, "code": code}))
		.await
		.unwrap_err();
	// Nor is one replaced while a sign-in is being finished with it.
	h.edit(id, |row| {
		row.lease = Some(Uuid::new_v4());
		row.lease_until = Some(leptoskit_db::now() + chrono::Duration::minutes(1));
	})
	.await;
	let error = h
		.ask("start", again(fake::CLIENT, fake::SECRET))
		.await
		.unwrap_err();
	assert_eq!(error.message, FINISHING);
	h.edit(id, |row| (row.lease, row.lease_until) = (None, None))
		.await;
	h.sign_in(again(fake::CLIENT, fake::SECRET)).await;
	h.monzo.set(|bank| bank.approved = true);
	assert_eq!(h.read(id).await, Read::Done);
}

pub(super) async fn a_server_with_the_wrong_key_rests_between_tries(h: Home) {
	h.monzo.set(|bank| bank.says(paid("tx_a", 1, -500, "Cafe")));
	let id = h.link(None).await;
	let monzo = h.monzo.address.clone();
	let allowed = crate::mail::reminders::recipient(&h.state.db, h.me.user)
		.await
		.unwrap();
	let wrong = BackendState::new_with_providers(
		h.state.db.clone(),
		ORIGIN,
		b"synthetic",
		None,
		move |name| match name {
			"MONZO_ALLOWED_EMAILS" => Some(allowed.clone()),
			"MONZO_TOKEN_ENCRYPTION_KEY" => {
				Some("AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=".into())
			}
			"MONZO_BASE_URL" | "MONZO_AUTH_URL" => Some(monzo.clone()),
			_ => None,
		},
	)
	.unwrap();
	h.edit(id, |row| row.asked_at = Some(leptoskit_db::now()))
		.await;
	h.monzo.asked();
	for failed in [1, 0] {
		let report = upkeep(&wrong, leptoskit_db::now()).await.unwrap();
		assert_eq!((report.done, report.failed), (0, failed));
	}
	assert!(h.monzo.asked().is_empty());
	assert!(h.row(id).await.unwrap().failing);
	// They are kept, and the right key still opens them.
	assert_eq!(h.read(id).await, Read::Done);
	assert!(!h.row(id).await.unwrap().failing);
}

pub(super) async fn the_schedule_reads_what_is_due(h: Home) {
	h.monzo.set(|bank| bank.says(paid("tx_a", 1, -500, "Cafe")));
	let now = leptoskit_db::now();
	let ran = async |now| {
		h.monzo.asked();
		let report = upkeep(&h.state, now).await.unwrap();
		(report.done, report.failed, !h.monzo.asked().is_empty())
	};
	// It goes on with a first read the server was stopped in.
	let id = h.sign_in(h.client()).await;
	h.monzo.set(|bank| bank.approved = true);
	assert_eq!(ran(now).await, (1, 0, true));
	assert_eq!(ran(leptoskit_db::now()).await, (0, 0, false));
	assert_eq!(ran(now + chrono::Duration::hours(1)).await, (1, 0, true));
	// A call from Monzo it could not follow up.
	h.edit(id, |row| row.asked_at = Some(leptoskit_db::now()))
		.await;
	assert_eq!(ran(leptoskit_db::now()).await, (1, 0, true));
	h.monzo.set(|bank| bank.down = true);
	assert_eq!(ran(now + chrono::Duration::hours(1)).await, (0, 1, true));
	h.monzo.set(|bank| bank.down = false);
	assert_eq!(h.connections().await[0]["failing"], true);
	assert_eq!(ran(now + chrono::Duration::hours(1)).await, (1, 0, true));

	// Not an archived budget's.
	h.does("entity", "archive", json!({"entityId": h.entity}))
		.await;
	assert_eq!(ran(now + chrono::Duration::hours(1)).await, (0, 0, false));

	// A connection nobody finished does not keep the client's secret.
	let other = budget(&h.state, h.me.user).await;
	let mut args = h.client();
	(args["entityId"], args["clientId"]) = (json!(other), json!("oauth2client_another"));
	let unfinished = h.ok("start", args).await;
	let unfinished =
		parse_id::<MonzoConnection>(unfinished["connectionId"].as_str().unwrap(), "id").unwrap();
	ran(now).await;
	assert!(h.row(unfinished).await.is_some());
	ran(now + chrono::Duration::days(2)).await;
	assert!(h.row(unfinished).await.is_none() && h.row(id).await.is_some());
}

pub(super) async fn one_press_updates_from_monzo_and_reconciles(h: Home) {
	let listed = async |person: &Person| {
		let banks = h
			.route(person, "bankFeed", "banks", json!({"entityId": h.entity}))
			.await
			.unwrap();
		assert_eq!(banks["banks"][0]["name"], "Monzo");
		banks["banks"][0]["ways"].clone()
	};
	assert_eq!(listed(&h.me).await, json!(["monzo", "file"]));
	let member = h.member("editor").await;
	assert_eq!(
		listed(&member).await,
		json!(["file"]),
		"the server does not name them"
	);

	let account = h.account(100_000, 10).await;
	h.monzo.set(|bank| {
		bank.says(paid("tx_old", 700, 100_000, "Employer"));
		bank.says(paid("tx_bus", 1, -280, "TfL"));
	});
	let id = h.link(Some(&account)).await;
	let feed = h.feeds().await.remove(0);
	assert_eq!(
		(&feed["link"], &feed["mine"]),
		(&json!("working"), &json!(true))
	);
	assert!(feed["lastReadAt"].is_string());
	let feed = json!({"feedId": feed["id"]});
	let theirs = h
		.route(&member, "bankFeed", "list", json!({"entityId": h.entity}))
		.await
		.unwrap();
	assert_eq!(
		theirs[0]["mine"], false,
		"only the person who connected it can again"
	);

	// A payment made since is fetched by the same press, then all agree.
	h.monzo.set(|bank| {
		bank.says(paid("tx_lunch", 0, -700, "Pret"));
		bank.says(with(
			paid("tx_fuel", 0, -9_900, "Shell"),
			json!({"settled": ""}),
		));
	});
	h.does("bankFeed", "update", feed.clone()).await;
	let check = h.does("bankFeed", "reconcile", feed.clone()).await;
	assert_eq!(
		(&check["agrees"], &check["bankMinor"]),
		(&json!(true), &json!(100_000 - 280 - 700 - 9_900))
	);
	assert_eq!(
		(&check["reconciledCount"], &check["pendingMinor"]),
		(&json!(3), &json!(-9_900))
	);

	// An editor who cannot connect Monzo can still ask it for news.
	h.route(&member, "bankFeed", "update", feed.clone())
		.await
		.unwrap();
	let viewer = h.member("viewer").await;
	for method in ["update", "reconcile"] {
		assert_eq!(
			h.route(&viewer, "bankFeed", method, feed.clone())
				.await
				.unwrap_err()
				.code,
			"ForbiddenException"
		);
	}

	h.monzo
		.set(|bank| (bank.access, bank.refresh) = (None, None));
	assert_eq!(h.read(id).await, Read::Ended);
	assert_eq!(
		h.route(&h.me, "bankFeed", "update", feed.clone())
			.await
			.unwrap_err()
			.code,
		"ValidationException"
	);
	assert_eq!(h.feeds().await[0]["link"], "ended");
	// What the bank last said can still be compared with.
	assert_eq!(
		h.does("bankFeed", "reconcile", feed.clone()).await["agrees"],
		true
	);

	h.ok("disconnect", json!({"connectionId": id})).await;
	assert_eq!(h.feeds().await[0]["link"], Value::Null);
	assert_eq!(
		h.route(&h.me, "bankFeed", "update", feed)
			.await
			.unwrap_err()
			.code,
		"ValidationException"
	);
}

pub(super) async fn a_joint_account_two_people_see_is_added_once(h: Home) {
	let joint = |id: &str, transactions: Vec<Value>| {
		(
			id.to_owned(),
			fake::Account {
				kind: if id == "acc_joint" {
					"uk_retail_joint"
				} else {
					"uk_retail"
				},
				transactions,
				..Default::default()
			},
		)
	};
	let shared = vec![paid("tx_joint", 2, 7_000, "Sam Example")];
	h.monzo
		.set(|bank| bank.accounts = vec![joint("acc_joint", shared.clone())]);
	let mine = h.link(None).await;
	let feed = h.feeds().await.remove(0);
	let opened = h
		.does("bankFeed", "open", json!({"feedId": feed["id"]}))
		.await;
	assert_eq!(
		opened["alreadyUpdates"],
		Value::Null,
		"it is the one that does"
	);
	let account = opened["accountId"].as_str().unwrap().to_owned();
	assert_eq!(h.balance(&account).await, 7_000);
	let other = h.account(0, 1).await;
	let personal = h.account(0, 1).await;

	// The other person's Monzo has the same joint account, and one only
	// they see. They name an account for theirs while linking.
	let friend = person(&h.state, &h.friend).await;
	NewEntityMember {
		entity_id: h.entity,
		user_id: friend.user,
		role: "editor".into(),
		invited_by_id: Some(h.me.user),
	}
	.insert(&h.state.db)
	.await
	.unwrap();
	h.monzo.set(|bank| {
		bank.accounts = vec![
			joint("acc_joint", shared.clone()),
			joint("acc_friend", vec![paid("tx_own", 1, -400, "Cafe")]),
		];
	});
	let mut args = h.client();
	args["accountId"] = json!(personal);
	let started = h.ask_as(&friend, "start", args).await.unwrap();
	let (state, code) = h.monzo.sign_in(started["url"].as_str().unwrap());
	let done = h
		.ask_as(&friend, "complete", json!({"state": state, "code": code}))
		.await
		.unwrap();
	let theirs = parse_id::<MonzoConnection>(done["id"].as_str().unwrap(), "id").unwrap();
	h.monzo.set(|bank| bank.approved = true);
	assert_eq!(h.read(theirs).await, Read::Done);
	let feeds = h.feeds().await;
	let seen = |name: &str| {
		feeds
			.iter()
			.find(|f| f["connectionId"] == json!(theirs) && f["name"] == name)
			.unwrap()
			.clone()
	};
	assert_eq!(
		seen("Monzo")["accountId"],
		json!(personal),
		"only their own could be the one they named"
	);
	let again = seen("Monzo joint account");
	assert_eq!(
		(&again["state"], &again["alreadyUpdates"]),
		(&json!("choose"), &json!(account))
	);

	// Whatever an app asks for, it is not added twice.
	for (method, args) in [
		("open", json!({"feedId": again["id"]})),
		("attach", json!({"feedId": again["id"], "accountId": other})),
		(
			"attach",
			json!({"feedId": again["id"], "accountId": account}),
		),
	] {
		let error = h
			.route(&friend, "bankFeed", method, args)
			.await
			.unwrap_err();
		assert_eq!(error.code, "ValidationException", "{method}");
	}
	assert!(h.rows(&other).await.is_empty());
	assert_eq!(h.balance(&account).await, 7_000);

	// Once the first is disconnected, the other can take over from it.
	h.ok("disconnect", json!({"connectionId": mine})).await;
	assert!(
		h.feeds()
			.await
			.iter()
			.all(|f| f["alreadyUpdates"].is_null())
	);
	h.route(
		&friend,
		"bankFeed",
		"attach",
		json!({"feedId": again["id"], "accountId": account}),
	)
	.await
	.unwrap();
	assert_eq!(h.balance(&account).await, 7_000);
}
