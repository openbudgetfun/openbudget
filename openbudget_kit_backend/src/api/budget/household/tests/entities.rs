//! Ports of the earlier server's `test/entities` suites: the entity
//! endpoint, the entity lock contract and the entity summaries.
//!
//! `entity_time_zone_test` lives beside the clock it tests, in
//! `household/clock.rs`. `entity_stream_test` covered the realtime stream,
//! which has no native counterpart.

use openbudget_db::AgentProposal;
use openbudget_db::NewAgentProposal;
use openbudget_db::Transaction;
use serde_json::Value;
use serde_json::json;

use super::super::entities;
use super::*;

/// A signed-in person with no books yet, like the old `authedSession`.
struct Person {
	state: BackendState,
	user: Id<AuthAccount>,
}

impl Person {
	async fn new() -> Self {
		let state = new_state().await;
		let user = new_user(&state).await;
		Self { state, user }
	}

	async fn call(&self, endpoint: &str, method: &str, args: Value) -> Result<Value, ApiError> {
		call(&self.state, self.user, endpoint, method, args).await
	}

	async fn ok(&self, endpoint: &str, method: &str, args: Value) -> Value {
		match self.call(endpoint, method, args).await {
			Ok(value) => value,
			Err(error) => panic!("/{endpoint}/{method}: {} {}", error.code, error.message),
		}
	}

	async fn create_args(&self, name: &str, kind: &str, currency: &str) -> Result<Value, ApiError> {
		self.call(
			"entity",
			"create",
			json!({
				"name": name,
				"kind": kind,
				"countryCode": "GB",
				"baseCurrencyCode": currency,
				"timeZone": "Europe/London",
			}),
		)
		.await
	}

	async fn create_entity(&self, name: &str, currency: &str) -> Value {
		self.create_args(name, "individual", currency).await.expect("create")
	}

	async fn list(&self, include_archived: bool) -> Vec<Value> {
		self.ok("entity", "list", json!({"includeArchived": include_archived}))
			.await
			.as_array()
			.expect("list")
			.clone()
	}

	/// A second person on the same database, like the old `otherSession`.
	async fn other(&self) -> Self {
		Self {
			state: self.state.clone(),
			user: new_user(&self.state).await,
		}
	}
}

#[track_caller]
fn expect_unsupported(result: Result<Value, ApiError>, code: &str) {
	let error = expect_code(result, VALIDATION);
	assert!(error.message.contains(&format!("Unsupported currency: {code}")), "{}", error.message);
}

// ---- entity_endpoint_test ----

#[tokio::test]
async fn when_creating_an_entity_then_the_request_fields_are_stored_with_fiscal_defaults() {
	let person = Person::new().await;
	let entity = person.create_entity("Household", "GBP").await;
	assert_eq!(s(&entity, "name"), "Household");
	assert_eq!(s(&entity, "kind"), "individual");
	assert_eq!(s(&entity, "countryCode"), "GB");
	assert_eq!(s(&entity, "baseCurrencyCode"), "GBP");
	assert_eq!(s(&entity, "timeZone"), "Europe/London");
	assert_eq!(entity["includeInNetWorth"], json!(true));
}

#[tokio::test]
async fn when_creating_an_entity_then_an_unsupported_base_currency_is_rejected() {
	let person = Person::new().await;
	expect_unsupported(person.create_args("Bad Entity", "individual", "XYZ").await, "XYZ");
	assert!(person.list(false).await.is_empty());
}

#[tokio::test]
async fn when_creating_an_entity_then_a_lowercase_currency_code_is_normalised() {
	let person = Person::new().await;
	let entity = person.create_entity("Lowercase", " gbp ").await;
	assert_eq!(s(&entity, "baseCurrencyCode"), "GBP");
}

#[tokio::test]
async fn when_creating_an_entity_then_a_company_excludes_itself_from_net_worth_by_default() {
	let person = Person::new().await;
	let company = person.create_args("Ltd", "company", "GBP").await.expect("create");
	assert_eq!(company["includeInNetWorth"], json!(false));
}

#[tokio::test]
async fn when_updating_an_entity_then_an_unsupported_base_currency_is_rejected_and_keeps_the_old() {
	let person = Person::new().await;
	let entity = person.create_entity("Keep USD", "USD").await;
	let id = s(&entity, "id");
	expect_unsupported(
		person.call("entity", "update", json!({"entityId": id, "baseCurrencyCode": "XYZ"})).await,
		"XYZ",
	);
	let unchanged = person.ok("entity", "get", json!({"entityId": id})).await;
	assert_eq!(s(&unchanged, "baseCurrencyCode"), "USD");
}

#[tokio::test]
async fn when_updating_an_entity_then_renames_and_the_archive_round_trip() {
	let person = Person::new().await;
	let entity = person.create_entity("Household", "GBP").await;
	let id = s(&entity, "id");
	let renamed = person.ok("entity", "update", json!({"entityId": id, "name": "Renamed"})).await;
	assert_eq!(s(&renamed, "name"), "Renamed");
	let archived = person.ok("entity", "archive", json!({"entityId": id})).await;
	assert!(!archived["archivedAt"].is_null());
	assert!(person.list(false).await.is_empty());
	assert_eq!(person.list(true).await.len(), 1);
	let restored = person.ok("entity", "unarchive", json!({"entityId": id})).await;
	assert!(restored["archivedAt"].is_null());
}

#[tokio::test]
async fn when_listing_and_reading_entities_then_only_the_owner_entities_are_visible() {
	let person = Person::new().await;
	let other = person.other().await;
	let mine = person.create_entity("Mine", "GBP").await;
	other.create_entity("Theirs", "GBP").await;
	let rows = person.list(false).await;
	assert_eq!(rows.len(), 1);
	assert_eq!(s(&rows[0], "id"), s(&mine, "id"));
	expect_code(other.call("entity", "get", json!({"entityId": s(&mine, "id")})).await, FORBIDDEN);
}

#[tokio::test]
async fn when_deleting_an_entity_then_the_exact_name_is_required() {
	let person = Person::new().await;
	let entity = person.create_entity("Fragile", "GBP").await;
	let id = s(&entity, "id");
	expect_code(
		person.call("entity", "delete", json!({"entityId": id, "confirmName": "fragile"})).await,
		VALIDATION,
	);
	assert_eq!(person.list(false).await.len(), 1);
	let reply = person.ok("entity", "delete", json!({"entityId": id, "confirmName": "Fragile"})).await;
	assert_eq!(reply, Value::Null);
	assert!(person.list(false).await.is_empty());
}

#[tokio::test]
async fn when_exporting_an_entity_then_every_record_travels_with_minor_amounts_and_lines() {
	let person = Person::new().await;
	let entity = person.create_entity("Household", "GBP").await;
	let eid = s(&entity, "id");
	let account = person
		.ok(
			"account",
			"create",
			json!({
				"entityId": eid,
				"name": "Checking",
				"kind": "checking",
				"currencyCode": "GBP",
				"onBudget": true,
				"openingBalanceMinor": 100_000,
			}),
		)
		.await;
	let category = person.ok("category", "create", json!({"entityId": eid, "name": "Everyday"})).await;
	let envelope = person
		.ok("envelope", "create", json!({"categoryId": s(&category, "id"), "name": "Groceries"}))
		.await;
	// Payees and the register belong to another workstream; the fixture
	// stores the payee and the spend the way those endpoints do.
	let entity_row = Entity::query()
		.filter(|e| e.id.eq(Id::from_uuid(eid.parse().unwrap())))
		.one(&person.state.db)
		.await
		.expect("entity");
	let payee = NewPayee {
		entity_id: entity_row.id,
		name: "Tesco".into(),
	}
	.insert(&person.state.db)
	.await
	.expect("payee");
	let account_row = Account::query()
		.filter(|a| a.id.eq(Id::from_uuid(s(&account, "id").parse().unwrap())))
		.one(&person.state.db)
		.await
		.expect("account");
	let envelope_id = Id::from_uuid(s(&envelope, "id").parse().unwrap());
	let spend = person
		.state
		.db
		.transaction(async |tx| {
			writer::insert(
				tx,
				&entity_row,
				&account_row,
				writer::Draft {
					date: date(2026, 11, 3),
					amount_minor: -2500,
					kind: "standard",
					payee_id: Some(payee.id),
					description: "Weekly shop".into(),
					memo: None,
					external_id: None,
					recurring_id: None,
					lines: vec![writer::DraftLine {
						amount_minor: -2500,
						envelope_id: Some(envelope_id),
					}],
				},
			)
			.await
		})
		.await
		.expect("spend");
	person
		.ok(
			"budget",
			"setAllocations",
			json!({
				"entityId": eid,
				"month": 202611,
				"allocations": [{"envelopeId": s(&envelope, "id"), "allocatedMinor": 30000}],
			}),
		)
		.await;
	person
		.ok(
			"recurringTransaction",
			"create",
			json!({
				"accountId": s(&account, "id"),
				"description": "Rent",
				"amountMinor": -100_000,
				"frequency": "monthly",
				"nextDate": iso(date(2026, 12, 15)),
			}),
		)
		.await;
	let export = person.ok("entity", "exportData", json!({"entityId": eid})).await;
	let decoded: Value = serde_json::from_str(export.as_str().expect("export text")).expect("export json");
	assert_eq!(decoded["exportVersion"], json!(2));
	assert_eq!(s(&decoded["entity"], "name"), "Household");
	assert_eq!(s(&decoded["entity"], "baseCurrencyCode"), "GBP");
	let accounts = decoded["accounts"].as_array().unwrap();
	assert_eq!(accounts.len(), 1);
	// The opening 100000 minus the 2500 spend.
	assert_eq!(n(&accounts[0], "balanceMinor"), 97500);
	assert_eq!(decoded["categories"].as_array().unwrap().len(), 1);
	assert_eq!(s(&decoded["envelopes"][0], "name"), "Groceries");
	let transactions = decoded["transactions"].as_array().unwrap();
	// The opening balance fact and the weekly shop.
	assert_eq!(transactions.len(), 2);
	let shop = transactions.iter().find(|t| t["description"] == json!("Weekly shop")).expect("shop");
	assert_eq!(s(shop, "id"), spend.id.to_string());
	assert_eq!(n(shop, "amountMinor"), -2500);
	assert_eq!(n(shop, "baseAmountMinor"), -2500);
	assert_eq!(s(shop, "fxRate"), "1");
	assert_eq!(s(&shop["lines"][0], "envelopeId"), s(&envelope, "id"));
	assert_eq!(s(&decoded["payees"][0], "name"), "Tesco");
	assert_eq!(decoded["recurringTransactions"].as_array().unwrap().len(), 1);
	assert_eq!(n(&decoded["monthlyAllocations"][0], "allocatedMinor"), 30000);
}

#[tokio::test]
async fn when_exporting_an_entity_then_another_user_cannot_export() {
	let person = Person::new().await;
	let other = person.other().await;
	let entity = person.create_entity("Household", "GBP").await;
	expect_code(other.call("entity", "exportData", json!({"entityId": s(&entity, "id")})).await, FORBIDDEN);
}

#[tokio::test]
async fn entity_methods_require_login() {
	let person = Person::new().await;
	let entity = person.create_entity("Household", "GBP").await;
	let id = json!({"entityId": s(&entity, "id")});
	for method in ["get", "archive", "unarchive", "exportData"] {
		expect_code(anonymous(&person.state, "entity", method, id.clone()).await, AUTH_REQUIRED);
	}
	expect_code(anonymous(&person.state, "entity", "list", json!({})).await, AUTH_REQUIRED);
}

// ---- entity_lock_contract_concurrency_test ----
//
// The old tests held the entity row lock in one Postgres session and
// checked which other writers queued behind it. SQLite has one connection
// and serialises every writer, so the ports run the two writers together
// and check the outcome the lock contract promises for either order.

#[tokio::test]
async fn when_an_entity_write_and_a_transaction_insert_run_in_either_order_then_both_commit() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let rename = book.call("entity", "update", json!({"entityId": book.eid(), "name": "Renamed"}));
	let insert = async { book.write(&account, date(2026, 5, 2), -900, &[]).await };
	let (renamed, created) = tokio::join!(rename, insert);
	renamed.expect("rename");
	assert_eq!(created.amount_minor, -900);
	book.expect_balances_consistent().await;
}

#[tokio::test]
async fn when_two_entity_writes_run_in_either_order_then_the_later_one_is_stored() {
	let book = Book::new().await;
	// Each reply is produced after its commit, so the call that finishes
	// last is the write that committed last.
	let finished = std::sync::Mutex::new(Vec::new());
	let (book_ref, finished_ref) = (&book, &finished);
	let rename = move |name: &'static str| {
		let (book, finished) = (book_ref, finished_ref);
		async move {
			let reply = book.call("entity", "update", json!({"entityId": book.eid(), "name": name})).await;
			finished.lock().unwrap().push(name);
			reply
		}
	};
	let (first, second) = tokio::join!(rename("First writer"), rename("Renamed while locked"));
	assert_eq!(s(&first.expect("first"), "name"), "First writer");
	assert_eq!(s(&second.expect("second"), "name"), "Renamed while locked");
	let last = *finished.lock().unwrap().last().unwrap();
	let stored = book.ok("entity", "get", json!({"entityId": book.eid()})).await;
	assert_eq!(s(&stored, "name"), last);
}

#[tokio::test]
async fn when_a_base_currency_change_and_a_transaction_create_run_in_either_order_then_they_never_both_land() {
	let book = Book::new().await;
	let account = book.add_account(|_| {}).await;
	let insert = async {
		let account = book.reload(account.id).await;
		book.state
			.db
			.transaction(async |tx| {
				// A writer locks and re-reads the book, as the register does, so
				// it sees a base currency that changed before it got the lock.
				super::super::locks::entity(tx, book.entity.id, super::super::locks::Mode::NoKeyUpdate, super::super::locks::Actor::System).await?;
				let entity = Entity::query().filter(|e| e.id.eq(book.entity.id)).one(tx).await?;
				writer::insert(
					tx,
					&entity,
					&account,
					writer::Draft {
						date: date(2026, 5, 3),
						amount_minor: -500,
						kind: "standard",
						payee_id: None,
						description: String::new(),
						memo: None,
						external_id: None,
						recurring_id: None,
						lines: Vec::new(),
					},
				)
				.await
			})
			.await
	};
	let change = book.call("entity", "update", json!({"entityId": book.eid(), "baseCurrencyCode": "USD"}));
	let (created, changed) = tokio::join!(insert, change);
	let stored = book.ok("entity", "get", json!({"entityId": book.eid()})).await;
	let transactions = Transaction::query()
		.filter(|t| t.entity_id.eq(book.entity.id))
		.count(&book.state.db)
		.await
		.expect("count");
	match changed {
		Err(error) => {
			assert!(error.message.contains("Base currency is fixed after the first transaction"), "{}", error.message);
			created.expect("the create committed first");
			assert_eq!(s(&stored, "baseCurrencyCode"), "GBP");
			assert_eq!(transactions, 1);
		}
		Ok(_) => {
			// The change won the lock: the create then saw a USD book and had
			// no GBP rate, so the two never both land.
			assert!(created.is_err());
			assert_eq!(s(&stored, "baseCurrencyCode"), "USD");
			assert_eq!(transactions, 0);
		}
	}
	book.expect_balances_consistent().await;
}

// ---- entity_summary_service_test ----

fn now() -> Timestamp {
	chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2026, 6, 15, 12, 0, 0).unwrap()
}

fn today() -> Timestamp {
	date(2026, 6, 15)
}

/// The old summary fixture: a USD `BudgetFixture` with one envelope.
async fn usd_book() -> (Book, Account, Envelope) {
	let book = Book::with(|e| e.base_currency_code = "USD".into()).await;
	let account = book.add_account(|_| {}).await;
	let envelope = book.add_envelope("Envelope 0").await;
	(book, account, envelope)
}

async fn summaries(book: &Book, at: Timestamp) -> Vec<Value> {
	let rows = entities::summaries_at(&book.state, book.user, at).await.expect("summaries");
	serde_json::to_value(rows).expect("wire").as_array().expect("list").clone()
}

fn summary_of<'a>(rows: &'a [Value], entity: &Entity) -> &'a Value {
	rows.iter()
		.find(|r| r["entity"]["id"] == json!(entity.id.to_string()))
		.expect("summary row")
}

async fn add_proposal(book: &Book, status: &str, summary: &str) -> AgentProposal {
	NewAgentProposal {
		user_id: book.user,
		entity_id: book.entity.id,
		conversation_id: None,
		kind: "moveMoney".into(),
		payload_json: "{}".into(),
		summary: summary.into(),
		status: status.into(),
		rules_version: None,
		resolved_at: None,
	}
	.insert(&book.state.db)
	.await
	.expect("proposal")
}

#[tokio::test]
async fn given_a_funded_entity_with_a_schedule_and_proposals_when_summaries_load_then_every_headline_matches() {
	let (book, account, envelope) = usd_book().await;
	book.write(&account, date(2026, 6, 1), 100_000, &[]).await;
	book.add_allocation(&envelope, 202606, 40000).await;
	book.write(&account, date(2026, 6, 2), -50000, &[(-50000, Some(&envelope))]).await;
	book.write(&account, date(2026, 6, 3), -2500, &[]).await;
	book.add_recurring(&account, None, |r| {
		r.description = "Due rent".into();
		r.next_date = today();
	})
	.await;
	book.add_recurring(&account, None, |r| {
		r.description = "Future rent".into();
		r.next_date = date(2026, 6, 16);
	})
	.await;
	book.add_recurring(&account, None, |r| {
		r.description = "Inactive rent".into();
		r.next_date = today();
		r.is_active = false;
	})
	.await;
	add_proposal(&book, "pending", "Move money").await;
	add_proposal(&book, "dismissed", "Already decided").await;
	let rows = summaries(&book, now()).await;
	assert_eq!(rows.len(), 1);
	let row = &rows[0];
	assert_eq!(s(&row["entity"], "id"), book.eid());
	assert_eq!(n(row, "month"), 202606);
	assert_eq!(n(row, "readyToAssignMinor"), 57500);
	assert_eq!(n(row, "overspentEnvelopeCount"), 1);
	assert_eq!(n(row, "uncategorizedCount"), 1);
	assert_eq!(n(row, "pendingProposalCount"), 1);
	assert_eq!(n(row, "dueRecurringCount"), 1);
	assert_eq!(n(row, "netWorthMinor"), 47500);
	assert_eq!(row["netWorthComplete"], json!(true));
}

#[tokio::test]
async fn given_empty_archived_and_foreign_entities_when_summaries_load_then_only_the_active_owned_rows_appear() {
	let (book, _, _) = usd_book().await;
	let empty = book
		.add_entity(|e| {
			e.name = "Empty".into();
			e.base_currency_code = "USD".into();
		})
		.await;
	book.add_entity(|e| {
		e.name = "Archived".into();
		e.base_currency_code = "USD".into();
		e.archived_at = Some(now());
	})
	.await;
	let foreign = book.sibling().await;
	let rows = summaries(&book, now()).await;
	let mut listed: Vec<String> = rows.iter().map(|r| s(&r["entity"], "id")).collect();
	listed.sort();
	let mut expected = vec![book.eid(), empty.id.to_string()];
	expected.sort();
	assert_eq!(listed, expected);
	assert!(!listed.contains(&foreign.eid()));
	let empty_row = summary_of(&rows, &empty);
	assert!(empty_row["readyToAssignMinor"].is_null());
	assert_eq!(n(empty_row, "overspentEnvelopeCount"), 0);
	assert_eq!(n(empty_row, "netWorthMinor"), 0);
	assert_eq!(empty_row["netWorthComplete"], json!(true));
	assert_eq!(n(empty_row, "uncategorizedCount"), 0);
	assert_eq!(n(empty_row, "pendingProposalCount"), 0);
	assert_eq!(n(empty_row, "dueRecurringCount"), 0);
	assert_eq!(n(empty_row, "month"), 202606);
}

#[tokio::test]
async fn given_foreign_accounts_when_summaries_load_then_base_net_worth_uses_the_stored_rates_and_reports_a_missing_one() {
	let (book, _, _) = usd_book().await;
	book.add_account(|a| {
		a.name = "Euro wallet".into();
		a.currency_code = "EUR".into();
		a.balance_minor = 1000;
	})
	.await;
	book.add_account(|a| {
		a.name = "Pound wallet".into();
		a.currency_code = "GBP".into();
		a.balance_minor = 1000;
	})
	.await;
	book.seed_rate("USD", today(), "1").await;
	book.seed_rate("EUR", today(), "0.5").await;
	let incomplete = summaries(&book, now()).await.remove(0);
	assert_eq!(n(&incomplete, "netWorthMinor"), 2000);
	assert_eq!(incomplete["netWorthComplete"], json!(false));
	book.seed_rate("GBP", today(), "0.8").await;
	let complete = summaries(&book, now()).await.remove(0);
	assert_eq!(n(&complete, "netWorthMinor"), 3250);
	assert_eq!(complete["netWorthComplete"], json!(true));
}

#[tokio::test]
async fn given_two_entities_at_different_offsets_when_summaries_load_then_each_current_month_follows_its_own_time_zone() {
	let (book, _, _) = usd_book().await;
	let east = book
		.add_entity(|e| {
			e.name = "East".into();
			e.base_currency_code = "USD".into();
			e.time_zone = "Pacific/Kiritimati".into();
		})
		.await;
	let west = book
		.add_entity(|e| {
			e.name = "West".into();
			e.base_currency_code = "USD".into();
			e.time_zone = "Pacific/Pago_Pago".into();
		})
		.await;
	let mut east_row = account_row(&east);
	east_row.name = "East checking".into();
	let east_account = east_row.insert(&book.state.db).await.expect("east");
	let mut west_row = account_row(&west);
	west_row.name = "West checking".into();
	let west_account = west_row.insert(&book.state.db).await.expect("west");
	book.write(&east_account, date(2026, 7, 1), 1000, &[]).await;
	book.write(&west_account, date(2026, 6, 30), 2000, &[]).await;
	let at = chrono::TimeZone::with_ymd_and_hms(&chrono::Utc, 2026, 6, 30, 23, 0, 0).unwrap();
	let rows = summaries(&book, at).await;
	let east_summary = summary_of(&rows, &east);
	let west_summary = summary_of(&rows, &west);
	assert_eq!(n(east_summary, "month"), 202607);
	assert_eq!(n(east_summary, "readyToAssignMinor"), 1000);
	assert_eq!(n(west_summary, "month"), 202606);
	assert_eq!(n(west_summary, "readyToAssignMinor"), 2000);
}

/// The statements one summary read ran for `user`, taken from the
/// test-only recorder (the earlier server's debug counter).
fn reads_of(user: Id<AuthAccount>) -> Vec<&'static str> {
	let mut reads = super::super::entities::SUMMARY_READS.lock().unwrap();
	let mine = reads.iter().filter(|(who, _)| *who == user).map(|(_, label)| *label).collect();
	reads.retain(|(who, _)| *who != user);
	mine
}

/// Every fact kind is one batched read over all the caller's books, so the
/// statement count is the same for one book and for four, adding books
/// changes no figure of the first, and every added book gets its own row.
#[tokio::test]
async fn given_more_entities_when_summaries_load_then_the_statement_count_stays_fixed() {
	let (book, account, _) = usd_book().await;
	book.write(&account, today(), 1000, &[]).await;
	reads_of(book.user);
	let alone = summaries(&book, now()).await;
	let one_book = reads_of(book.user);
	assert_eq!(
		one_book,
		[
			"memberships",
			"entities",
			"accounts",
			"envelopeActivity",
			"allocations",
			"uncategorisedFlows",
			"uncategorisedCount",
			"proposals",
			"recurring",
		]
	);
	for index in 0..3 {
		let entity = book
			.add_entity(|e| {
				e.name = format!("Extra {index}");
				e.base_currency_code = "USD".into();
			})
			.await;
		let mut row = account_row(&entity);
		row.name = format!("Extra checking {index}");
		row.insert(&book.state.db).await.expect("account");
	}
	let many = summaries(&book, now()).await;
	assert_eq!(reads_of(book.user), one_book);
	assert_eq!(many.len(), 4);
	assert_eq!(summary_of(&many, &book.entity), &alone[0]);
}

#[tokio::test]
async fn given_the_entity_endpoint_when_summaries_load_then_it_delegates_to_the_service() {
	let (book, _, _) = usd_book().await;
	let rows = book.ok("entity", "listSummaries", json!({})).await;
	assert_eq!(rows.as_array().expect("list").len(), 1);
	assert_eq!(s(&rows[0]["entity"], "id"), book.eid());
}
