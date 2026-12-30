//! What only this side can show: how many reads sorting takes, and the books'
//! history of it. The rest runs on both databases in `bank_feed::tests::sorting`.
use super::*;

const S: &str = "sorting";

/// `n` payments with no envelope to each of `payees`, on different days.
async fn unsorted(f: &Fixture, payees: &[Value], n: i64) {
	let (mut headers, mut lines) = (vec![], vec![]);
	for payee in payees {
		for i in 0..n {
			let t = NewTransaction {
				entity_id: f.k,
				account_id: f.a,
				date: dt(DATE) - Days::new(i as u64),
				amount_minor: -100,
				base_amount_minor: -100,
				fx_rate: "1".into(),
				fx_rate_date: dt(DATE),
				fx_rate_source: "identity".into(),
				kind: "standard".into(),
				status: "uncleared".into(),
				flag: None,
				payee_id: Some(parse_id(payee.as_str().unwrap(), "payeeId").unwrap()),
				description: "Shop".into(),
				memo: None,
				external_id: None,
				recurring_transaction_id: None,
				revision: 0,
			}
			.into_row();
			lines.push(super::super::writer::simple_line(&t, None).into_row());
			headers.push(t);
		}
	}
	openbudget_db::insert_many_fast(f.db(), headers)
		.await
		.unwrap();
	openbudget_db::insert_many_fast(f.db(), lines)
		.await
		.unwrap();
}

/// Runs `m` and answers with how many reads it took.
async fn counted(f: &Fixture, m: &str) -> (Value, usize) {
	let args = json!({"entityId":f.k});
	let mut r = Register::start(&f.state, f.user, S, m, &args)
		.await
		.unwrap();
	let answer = Box::pin(r.run(S, m, &args)).await.unwrap();
	let reads = r.view_reads.load(std::sync::atomic::Ordering::Relaxed);
	r.finish().await.unwrap();
	(answer, reads)
}

#[tokio::test]
async fn two_thousand_payments_take_as_many_reads_as_one() {
	let mut found = vec![];
	for n in [1, 200] {
		let f = Fixture::new().await;
		let mut payees = vec![];
		for name in [
			"Ash", "Beech", "Cedar", "Elm", "Fir", "Hazel", "Larch", "Oak", "Pine", "Yew",
		] {
			let payee = f.payee(name).await;
			for d in 1..4 {
				f.add(with(
					paid(f.a, &payee, -100),
					json!({"date":format!("2026-01-0{d}"),"lines":[coded(-100,f.env)]}),
				))
				.await;
			}
			payees.push(payee);
		}
		unsorted(&f, &payees, n).await;
		let (list, listed) = counted(&f, "list").await;
		assert_eq!(list["readyCount"], 10 * n);
		let (known, filed) = counted(&f, "fileKnown").await;
		assert_eq!(known["filedCount"], 10 * n);
		let (undone, taken) = counted(&f, "undo").await;
		assert_eq!(undone["undoneCount"], 10 * n);
		found.push((listed, filed, taken));
	}
	assert_eq!(found[0], found[1]);
	assert!(found[0].0 <= 8, "{found:?}");
}

#[tokio::test]
async fn a_budget_that_keeps_books_records_each_payment_it_files() {
	let f = Fixture::new().await;
	let p = f.payee("Shop").await;
	let shop = tid(&f
		.add(with(paid(f.a, &p, -100), json!({"status":"reconciled"})))
		.await);
	f.ledger().await;
	f.state.invalidate_entity(f.k);
	f.events();
	f.ok(
		S,
		"file",
		json!({"entityId":f.k,"payeeId":p,"envelopeId":f.env}),
	)
	.await;
	let audits = f.audits().await;
	assert_eq!(audits.len(), 1);
	assert_eq!(audits[0].action, "transactionEdited");
	assert_eq!(audits[0].subject_id, Some(shop.uuid()));
	assert!(audits[0].payload_json.contains("\"envelopeId\":null"));
	let row = f.get(shop).await;
	assert_eq!(row["transaction"]["revision"], 1);
	assert_eq!(row["transaction"]["status"], "reconciled");
	assert_eq!(row["lines"][0]["envelopeId"], json!(f.env));
	assert!(f.events().contains(&Change(f.k, Some(f.a), Some(202_603))));
	f.check().await;
}

#[tokio::test]
async fn sorting_needs_a_signed_in_person() {
	anonymous(
		S,
		&[
			"list",
			"count",
			"sorted",
			"file",
			"fileKnown",
			"undo",
			"restore",
		],
	)
	.await;
}
