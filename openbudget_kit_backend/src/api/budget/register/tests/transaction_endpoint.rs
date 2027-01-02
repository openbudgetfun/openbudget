use super::*;
#[tokio::test]
async fn create_get_update_and_delete_use_the_real_writer() {
	let f = Fixture::new().await;
	let a = f.a;
	let k = f.k;
	let env = f.env;
	let v = f
		.add(with(
			entry(a, -1250),
			json!({"description":"Groceries","lines":[{"amountMinor":-1250,"envelopeId":env}]}),
		))
		.await;
	let t = tid(&v);
	assert_eq!(v["accountCurrencyCode"], "GBP");
	assert_eq!(v["transaction"]["description"], "Groceries");
	assert_eq!(v["lines"][0]["envelopeId"], json!(env));
	f.balance(a, -1250).await;
	assert_eq!(f.events(), [Change(k, Some(a), Some(202603))]);
	assert_eq!(f.get(t).await, v);
	let updated = f
		.tx(
			"update",
			edit(
				t,
				with(
					entry(a, -1500),
					json!({"description":"Groceries and coffee","lines":[{"amountMinor":-1500,"envelopeId":env}]}),
				),
			),
		)
		.await;
	assert_eq!(
		updated["transaction"]["description"],
		"Groceries and coffee"
	);
	assert_eq!(updated["transaction"]["fxRate"], "1");
	f.balance(a, -1500).await;
	let page = f.page(json!({"accountId":a})).await;
	assert_eq!(page["items"], json!([updated]));
	assert!(page["nextCursor"].is_null());
	f.tx("delete", txid(t)).await;
	assert!(f.rows(a).await.is_empty());
	f.balance(a, 0).await;
	f.check().await;
}
#[tokio::test]
async fn createtransfer_and_updatetransfer_preserve_both_legs_and_link() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let pair = f
		.pair(with(movement(a, b, 5000), json!({"status":"cleared"})))
		.await;
	assert_eq!(pair[0]["transferPeer"]["accountId"], json!(b));
	f.balance(a, -5000).await;
	f.balance(b, 5000).await;
	let new = f
		.tx(
			"updateTransfer",
			change(
				&pair,
				with(movement(a, b, 3000), json!({"status":"cleared"})),
			),
		)
		.await;
	assert_eq!(transfer(&new), transfer(&pair));
	for i in 0..2 {
		assert_eq!(tid(&pair[i]), tid(&new[i]))
	}
	f.balance(a, -3000).await;
	f.balance(b, 3000).await;
	f.check().await;
}
#[tokio::test]
async fn setstatus_and_setflag_change_only_metadata() {
	let f = Fixture::new().await;
	let a = f.a;
	let ids = [
		tid(&f.add(entry(a, -700)).await),
		tid(&f.add(entry(a, -300)).await),
	];
	for (m, v) in [
		("setStatus", json!({"status":"cleared"})),
		("setFlag", json!({"flag":"red"})),
		("setFlag", json!({"flag":null})),
	] {
		assert_eq!(
			f.tx(m, with(v.clone(), json!({"transactionIds":ids})))
				.await,
			2
		);
		for t in f.rows(a).await {
			assert_eq!(t.status, "cleared");
			assert_eq!(json!(t.flag), v["flag"])
		}
		f.balance(a, -1000).await;
	}
	f.check().await;
}
#[tokio::test]
async fn findduplicates_returns_only_the_same_account_and_exact_amount() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	for (bank, n, d) in [(a, -900, "Near"), (a, -901, "Different"), (b, -900, "Other account")] {
		f.add(with(entry(bank, n), json!({"description":d}))).await;
	}
	let found = f.tx("findDuplicates", entry(a, -900)).await;
	assert_eq!(found.as_array().unwrap().len(), 1);
	assert_eq!(found[0]["transaction"]["description"], "Near");
	assert_eq!(found[0]["transaction"]["accountId"], json!(a));
	assert_eq!(found[0]["transaction"]["amountMinor"], -900);
	f.check().await;
}
#[tokio::test]
async fn every_endpoint_method_rejects_an_anonymous_session() {
	anonymous(
		T,
		&[
			"create",
			"get",
			"list",
			"update",
			"delete",
			"setStatus",
			"setFlag",
			"createTransfer",
			"updateTransfer",
			"reconcile",
			"findDuplicates",
			"reviewImport",
			"deleteMany",
			"importRows",
		],
	)
	.await;
}
#[tokio::test]
async fn every_endpoint_method_rejects_another_user_s_data() {
	let f = Fixture::new().await;
	let a = f.a;
	let b = f.b;
	let k = f.k;
	let u = owner(f.db()).await;
	let t = tid(&f.add(entry(a, 100)).await);
	let p = f.pair(movement(a, b, 250)).await;
	for (m, v) in [
		("create", entry(a, 1)),
		("get", txid(t)),
		("list", json!({"entityId":k})),
		("update", edit(t, entry(a, 1))),
		("delete", txid(t)),
		(
			"setStatus",
			json!({"transactionIds":[t],"status":"cleared"}),
		),
		("setFlag", json!({"transactionIds":[t],"flag":"blue"})),
		("deleteMany", json!({"transactionIds":[t]})),
		("createTransfer", movement(a, b, 100)),
		("updateTransfer", change(&p, movement(a, b, 100))),
		("reconcile", rec(a, 0, false)),
		("findDuplicates", entry(a, 100)),
		(
			"reviewImport",
			json!({"accountId":a,"rows":[row(100)],"payeeIds":[]}),
		),
		("importRows", import(a, json!([]))),
	] {
		assert_eq!(
			f.call_as(u, T, m, v).await.unwrap_err().code,
			if m.starts_with("set") || m == "deleteMany" {
				GONE
			} else {
				DENIED
			}
		);
	}
	f.check().await;
}
