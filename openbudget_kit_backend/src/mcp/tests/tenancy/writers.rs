//! Every MCP tool that changes a budget runs the route the app calls for
//! the same change. For each tool: the tool and the route make the same rows
//! from the same input, and the refusals that matter for it (an archived
//! book, a role taken away after it was cached, a locked period, another
//! owner's budget, a rule only the route knows) leave every budget row as
//! it was.

use openbudget_db::Account;
use openbudget_db::AccountValuation;
use openbudget_db::AgentProposal;
use openbudget_db::AuditEvent;
use openbudget_db::Category;
use openbudget_db::Entity;
use openbudget_db::EntityMember;
use openbudget_db::Envelope;
use openbudget_db::RecurringTransaction;
use openbudget_db::TransactionRule;
use openbudget_db::Transfer;
use openbudget_money::MAX_SAFE_MINOR;

use super::*;
use crate::api::budget::account_json;
use crate::api::budget::category_json;
use crate::api::budget::envelope_json;
use crate::api::budget::goal_json;
use crate::api::budget::recurring_json;
use crate::api::budget::transaction_json;
use crate::api::budget::transaction_line_json;

/// A past date inside every book's writable window.
const DAY: &str = "2026-03-10";

/// Every budget row a tool could write, in a stable order, so a refusal can
/// be shown to have changed nothing at all.
pub(super) async fn snapshot(db: &openbudget_db::Db) -> Value {
	let mut transactions: Vec<Value> = Transaction::query()
		.all(db)
		.await
		.unwrap()
		.iter()
		.map(|t| json!(transaction_json(t)))
		.collect();
	let mut lines: Vec<Value> = TransactionLine::query()
		.all(db)
		.await
		.unwrap()
		.iter()
		.map(|l| json!(transaction_line_json(l)))
		.collect();
	let mut accounts: Vec<Value> = Account::query()
		.all(db)
		.await
		.unwrap()
		.iter()
		.map(|a| json!(account_json(a)))
		.collect();
	let mut categories: Vec<Value> = Category::query()
		.all(db)
		.await
		.unwrap()
		.iter()
		.map(|c| json!(category_json(c)))
		.collect();
	let mut envelopes: Vec<Value> = Envelope::query()
		.all(db)
		.await
		.unwrap()
		.iter()
		.map(|e| json!(envelope_json(e)))
		.collect();
	let mut goals: Vec<Value> = EnvelopeGoal::query()
		.all(db)
		.await
		.unwrap()
		.iter()
		.map(|g| json!(goal_json(g)))
		.collect();
	let mut schedules: Vec<Value> = RecurringTransaction::query()
		.all(db)
		.await
		.unwrap()
		.iter()
		.map(|r| json!(recurring_json(r)))
		.collect();
	let mut allocations: Vec<Value> = MonthlyAllocation::query()
		.all(db)
		.await
		.unwrap()
		.iter()
		.map(|m| json!([m.id.to_string(), m.envelope_id.to_string(), m.month, m.allocated_minor]))
		.collect();
	let mut valuations: Vec<Value> = AccountValuation::query()
		.all(db)
		.await
		.unwrap()
		.iter()
		.map(|v| json!([v.id.to_string(), v.account_id.to_string(), v.value_minor, v.valuation_date.to_rfc3339()]))
		.collect();
	let mut transfers: Vec<Value> = Transfer::query()
		.all(db)
		.await
		.unwrap()
		.iter()
		.map(|t| json!([t.id.to_string(), t.from_transaction_id.to_string(), t.to_transaction_id.to_string()]))
		.collect();
	let audits = AuditEvent::query().all(db).await.unwrap().len();
	for rows in [
		&mut transactions,
		&mut lines,
		&mut accounts,
		&mut categories,
		&mut envelopes,
		&mut goals,
		&mut schedules,
		&mut allocations,
		&mut valuations,
		&mut transfers,
	] {
		rows.sort_by_key(Value::to_string);
	}
	json!({
		"transactions": transactions,
		"lines": lines,
		"accounts": accounts,
		"categories": categories,
		"envelopes": envelopes,
		"goals": goals,
		"schedules": schedules,
		"allocations": allocations,
		"valuations": valuations,
		"transfers": transfers,
		"audits": audits,
	})
}

/// `value` without row update times, for comparing rows written and then
/// put back.
fn timeless(mut value: Value) -> Value {
	match &mut value {
		Value::Object(map) => {
			map.remove("updatedAt");
			for item in map.values_mut() {
				*item = timeless(item.take());
			}
		}
		Value::Array(items) => {
			for item in items.iter_mut() {
				*item = timeless(item.take());
			}
		}
		_ => {}
	}
	value
}

/// Calls `name` as `token` and requires a refusal that changed no row.
pub(super) async fn refused_without_writes(w: &World, token: &str, name: &str, args: Value) {
	let before = snapshot(&w.db).await;
	let res = tool(&w.mcp, token, name, args.clone()).await;
	assert!(refused(&res), "{name} {args}: {res}");
	assert_eq!(snapshot(&w.db).await, before, "{name} {args} wrote rows");
}

pub(super) async fn called(w: &World, token: &str, name: &str, args: Value) -> Value {
	let res = tool(&w.mcp, token, name, args.clone()).await;
	assert!(accepted(&res), "{name} {args}: {res}");
	res["result"]["structuredContent"].clone()
}

/// Deletes the way an app has to: the first call changes nothing and gives a
/// code, the second sends it back.
pub(super) async fn deleted(w: &World, token: &str, name: &str, mut args: Value) -> Value {
	let before = snapshot(&w.db).await;
	let asked = called(w, token, name, args.clone()).await;
	assert_eq!(asked["confirmationNeeded"], true, "{asked}");
	assert_eq!(asked["deleted"], false, "{asked}");
	assert_eq!(snapshot(&w.db).await, before, "{name} {args} wrote rows before it was confirmed");
	args["confirmationCode"] = asked["confirmationCode"].clone();
	let done = called(w, token, name, args).await;
	assert_eq!(done["deleted"], true, "{done}");
	done
}

/// Bob becomes an editor of Alice's budget, uses it once so the role is
/// cached, then is made a viewer behind the cache's back. A write that
/// trusted the cached role would still go through; the route rechecks the
/// role under the book's lock.
async fn bob_demoted_behind_the_cache(w: &World) {
	let mut member = NewEntityMember {
		entity_id: uuid(&w.alice.entity),
		user_id: uuid(&w.bob.user),
		role: "editor".into(),
		invited_by_id: None,
	}
	.insert(&w.db)
	.await
	.unwrap();
	let warm = tool(
		&w.mcp,
		&w.bob.token,
		"create_category",
		json!({"entityId":w.alice.entity,"name":"Warm the cache"}),
	)
	.await;
	assert!(accepted(&warm), "{warm}");
	member.role = "viewer".into();
	member.save(&w.db).await.unwrap();
	let stored = EntityMember::query()
		.filter(|m| m.user_id.eq(uuid(&w.bob.user)))
		.one(&w.db)
		.await
		.unwrap();
	assert_eq!(stored.role, "viewer");
}

async fn lock_period(w: &World, through: &str) {
	ok(
		&w.api,
		&w.alice.session,
		"/ledger/setLockDate",
		json!({"entityId":w.alice.entity,"lockDate":through}),
	)
	.await;
}

async fn archive(w: &World) {
	ok(&w.api, &w.alice.session, "/entity/archive", json!({"entityId":w.alice.entity})).await;
}

async fn account(w: &World, name: &str, extra: Value) -> String {
	let mut args = json!({"entityId":w.alice.entity,"name":name,"kind":"checking","currencyCode":"GBP","onBudget":true});
	for (key, value) in extra.as_object().unwrap() {
		args[key] = value.clone();
	}
	ok(&w.api, &w.alice.session, "/account/create", args).await["id"]
		.as_str()
		.unwrap()
		.to_owned()
}

pub(super) async fn envelope(w: &World, name: &str) -> String {
	ok(
		&w.api,
		&w.alice.session,
		"/envelope/create",
		json!({"categoryId":w.alices.category,"name":name}),
	)
	.await["id"]
		.as_str()
		.unwrap()
		.to_owned()
}

async fn balance(db: &openbudget_db::Db, id: &str) -> i64 {
	Account::query()
		.filter(|a| a.id.eq(uuid(id)))
		.one(db)
		.await
		.unwrap()
		.balance_minor
}

/// A transaction as written, without its id, row times or revision: what
/// the tool and the route must agree on.
async fn written(db: &openbudget_db::Db, id: &str) -> Value {
	let t = Transaction::query().filter(|t| t.id.eq(uuid(id))).one(db).await.unwrap();
	let lines: Vec<Value> = TransactionLine::query()
		.filter(|l| l.transaction_id.eq(t.id))
		.order_by(|l| l.sort_order.asc())
		.all(db)
		.await
		.unwrap()
		.iter()
		.map(|l| {
			json!([l.amount_minor, l.base_amount_minor, l.envelope_id.map(|e| e.to_string()), l.tax_category_code, l.memo])
		})
		.collect();
	json!({
		"account": t.account_id.to_string(),
		"date": t.date.to_rfc3339(),
		"amount": t.amount_minor,
		"base": t.base_amount_minor,
		"rate": t.fx_rate,
		"source": t.fx_rate_source,
		"kind": t.kind,
		"status": t.status,
		"flag": t.flag,
		"description": t.description,
		"memo": t.memo,
		"payee": t.payee_id.map(|p| p.to_string()),
		"lines": lines,
	})
}

fn created_id(out: &Value) -> String {
	out["id"].as_str().unwrap().to_owned()
}

// ---- transactions ----

#[test]
fn mcp_create_transaction_writes_what_the_register_writes() {
	big_stack(mcp_create_transaction_writes_what_the_register_writes_body);
}

/// Same input, same row: the register's default status, its payee, its
/// line, its cached balance. A foreign-currency account is priced by the
/// register (here a manual rate), never written at a rate of one.
async fn mcp_create_transaction_writes_what_the_register_writes_body() {
	let w = world().await;
	let before = balance(&w.db, &w.alices.account).await;
	let args = json!({
		"entityId":w.alice.entity,"accountId":w.alices.account,"date":DAY,"amountMinor":-4520,
		"payeeName":"Corner shop","envelopeId":w.alices.envelope,"description":"Groceries"
	});
	let out = called(&w, &w.alice.token, "create_transaction", args).await;
	assert_eq!(out["created"]["transaction"]["amountMinor"], -4520);
	let routed = ok(
		&w.api,
		&w.alice.session,
		"/transaction/create",
		json!({"input":{
			"accountId":w.alices.account,"date":DAY,"amountMinor":-4520,"payeeName":"Corner shop",
			"description":"Groceries","lines":[{"amountMinor":-4520,"envelopeId":w.alices.envelope}]
		}}),
	)
	.await;
	let mine = written(&w.db, &created_id(&out)).await;
	assert_eq!(mine, written(&w.db, routed["transaction"]["id"].as_str().unwrap()).await);
	assert_eq!(mine["status"], "uncleared");
	assert!(mine["payee"].is_string(), "the payee is made or reused: {mine}");
	assert_eq!(balance(&w.db, &w.alices.account).await, before - 9040);

	let dollars = account(&w, "Dollars", json!({"currencyCode":"USD","onBudget":false})).await;
	let foreign = json!({"entityId":w.alice.entity,"accountId":dollars,"date":DAY,"amountMinor":-1000,"fxRate":"0.8"});
	let out = called(&w, &w.alice.token, "create_transaction", foreign).await;
	let routed = ok(
		&w.api,
		&w.alice.session,
		"/transaction/create",
		json!({"input":{"accountId":dollars,"date":DAY,"amountMinor":-1000,"fxRate":"0.8"}}),
	)
	.await;
	let mine = written(&w.db, &created_id(&out)).await;
	assert_eq!(mine, written(&w.db, routed["transaction"]["id"].as_str().unwrap()).await);
	assert_eq!(mine["base"], -800);
	assert_eq!(mine["source"], "manual");
	assert_eq!(mine["lines"][0][1], -800);
}

#[test]
fn mcp_create_transaction_refusals_write_nothing() {
	big_stack(mcp_create_transaction_refusals_write_nothing_body);
}

async fn mcp_create_transaction_refusals_write_nothing_body() {
	let w = world().await;
	let args = |date: &str| {
		json!({"entityId":w.alice.entity,"accountId":w.alices.account,"date":date,"amountMinor":-100,"envelopeId":w.alices.envelope})
	};
	// Lines that do not add up, and a status only reconciliation sets.
	let mut uneven = args(DAY);
	uneven["lines"] = json!([{"amountMinor":-40,"envelopeId":w.alices.envelope}]);
	refused_without_writes(&w, &w.alice.token, "create_transaction", uneven).await;
	// Another owner's account.
	refused_without_writes(
		&w,
		&w.bob.token,
		"create_transaction",
		json!({"accountId":w.alices.account,"date":DAY,"amountMinor":-1}),
	)
	.await;
	bob_demoted_behind_the_cache(&w).await;
	refused_without_writes(&w, &w.bob.token, "create_transaction", args(DAY)).await;
	lock_period(&w, "2026-03-31").await;
	refused_without_writes(&w, &w.alice.token, "create_transaction", args(DAY)).await;
	// A closed account takes no new transactions. (An archived book still
	// takes ordinary ones in the register, as it did in the earlier server;
	// transfers, imports and reconciliation are refused there.)
	let closed = account(&w, "Closed", json!({})).await;
	ok(&w.api, &w.alice.session, "/account/close", json!({"accountId":closed})).await;
	refused_without_writes(
		&w,
		&w.alice.token,
		"create_transaction",
		json!({"accountId":closed,"date":"2026-12-01","amountMinor":-100}),
	)
	.await;
}

#[test]
fn mcp_update_transaction_edits_through_the_register() {
	big_stack(mcp_update_transaction_edits_through_the_register_body);
}

/// A new amount on a one-line transaction moves its line and the cached
/// balance, as the route's edit does; a locked period and a demoted editor
/// are refused.
async fn mcp_update_transaction_edits_through_the_register_body() {
	let w = world().await;
	let input = json!({
		"accountId":w.alices.account,"date":DAY,"amountMinor":-4520,"description":"Shop",
		"lines":[{"amountMinor":-4520,"envelopeId":w.alices.envelope}]
	});
	let first = ok(&w.api, &w.alice.session, "/transaction/create", json!({"input":input})).await;
	let second = ok(&w.api, &w.alice.session, "/transaction/create", json!({"input":input})).await;
	let before = balance(&w.db, &w.alices.account).await;
	let first = first["transaction"]["id"].as_str().unwrap().to_owned();
	let second = second["transaction"]["id"].as_str().unwrap().to_owned();
	let out = called(
		&w,
		&w.alice.token,
		"update_transaction",
		json!({"transactionId":first,"amountMinor":-4000,"memo":"Milk and bread"}),
	)
	.await;
	assert_eq!(out["updated"]["transaction"]["amountMinor"], -4000);
	let mut edited = input.clone();
	edited["amountMinor"] = json!(-4000);
	edited["memo"] = json!("Milk and bread");
	edited["lines"][0]["amountMinor"] = json!(-4000);
	ok(&w.api, &w.alice.session, "/transaction/update", json!({"transactionId":second,"input":edited})).await;
	let mine = written(&w.db, &first).await;
	assert_eq!(mine, written(&w.db, &second).await);
	assert_eq!(mine["lines"][0][0], -4000);
	assert_eq!(balance(&w.db, &w.alices.account).await, before + 1040);

	refused_without_writes(
		&w,
		&w.alice.token,
		"update_transaction",
		json!({"transactionId":first,"amountMinor":0,"lines":[{"amountMinor":-1}]}),
	)
	.await;
	bob_demoted_behind_the_cache(&w).await;
	refused_without_writes(&w, &w.bob.token, "update_transaction", json!({"transactionId":first,"amountMinor":-1})).await;
	lock_period(&w, "2026-03-31").await;
	refused_without_writes(&w, &w.alice.token, "update_transaction", json!({"transactionId":first,"amountMinor":-1})).await;
}

#[test]
fn mcp_set_transaction_status_marks_through_the_register() {
	big_stack(mcp_set_transaction_status_marks_through_the_register_body);
}

async fn mcp_set_transaction_status_marks_through_the_register_body() {
	let w = world().await;
	let input = json!({"accountId":w.alices.account,"date":DAY,"amountMinor":-10});
	let first = ok(&w.api, &w.alice.session, "/transaction/create", json!({"input":input})).await;
	let second = ok(&w.api, &w.alice.session, "/transaction/create", json!({"input":input})).await;
	let first = first["transaction"]["id"].as_str().unwrap().to_owned();
	let second = second["transaction"]["id"].as_str().unwrap().to_owned();
	let out = called(
		&w,
		&w.alice.token,
		"set_transaction_status",
		json!({"transactionIds":[first],"status":"cleared"}),
	)
	.await;
	assert_eq!(out["updated"], 1);
	ok(&w.api, &w.alice.session, "/transaction/setStatus", json!({"transactionIds":[second],"status":"cleared"})).await;
	let mine = written(&w.db, &first).await;
	assert_eq!(mine["status"], "cleared");
	assert_eq!(mine, written(&w.db, &second).await);

	refused_without_writes(
		&w,
		&w.alice.token,
		"set_transaction_status",
		json!({"transactionIds":[first],"status":"reconciled"}),
	)
	.await;
	refused_without_writes(
		&w,
		&w.bob.token,
		"set_transaction_status",
		json!({"transactionIds":[w.alices.transaction],"status":"cleared"}),
	)
	.await;
	bob_demoted_behind_the_cache(&w).await;
	refused_without_writes(
		&w,
		&w.bob.token,
		"set_transaction_status",
		json!({"transactionIds":[first],"status":"uncleared"}),
	)
	.await;
}

#[test]
fn mcp_delete_transaction_deletes_through_the_register() {
	big_stack(mcp_delete_transaction_deletes_through_the_register_body);
}

/// Deleting one leg of a transfer deletes both legs and the link and puts
/// both cached balances back, as the route does; a locked period and a
/// demoted editor are refused.
async fn mcp_delete_transaction_deletes_through_the_register_body() {
	let w = world().await;
	let savings = account(&w, "Savings", json!({})).await;
	let before = snapshot(&w.db).await;
	let legs = ok(
		&w.api,
		&w.alice.session,
		"/transaction/createTransfer",
		json!({"input":{"fromAccountId":w.alices.account,"toAccountId":savings,"date":DAY,"fromAmountMinor":700}}),
	)
	.await;
	let leg = legs[0]["transaction"]["id"].as_str().unwrap().to_owned();
	deleted(&w, &w.alice.token, "delete_transaction", json!({"transactionId":leg})).await;
	let mut after = snapshot(&w.db).await;
	// The ledger book records one audit entry per deleted leg, as the
	// route does, and the balances were written twice.
	after["audits"] = before["audits"].clone();
	assert_eq!(timeless(after), timeless(before));

	let mut doomed = Vec::new();
	for _ in 0..2 {
		let made = ok(
			&w.api,
			&w.alice.session,
			"/transaction/create",
			json!({"input":{"accountId":w.alices.account,"date":DAY,"amountMinor":-10}}),
		)
		.await;
		doomed.push(made["transaction"]["id"].as_str().unwrap().to_owned());
	}
	refused_without_writes(&w, &w.bob.token, "delete_transaction", json!({"transactionId":doomed[0]})).await;
	bob_demoted_behind_the_cache(&w).await;
	refused_without_writes(&w, &w.bob.token, "delete_transaction", json!({"transactionId":doomed[0]})).await;
	lock_period(&w, "2026-03-31").await;
	refused_without_writes(&w, &w.alice.token, "delete_transaction", json!({"transactionId":doomed[1]})).await;
}

#[test]
fn mcp_create_transfer_writes_what_the_register_writes() {
	big_stack(mcp_create_transfer_writes_what_the_register_writes_body);
}

async fn mcp_create_transfer_writes_what_the_register_writes_body() {
	let w = world().await;
	let savings = account(&w, "Savings", json!({})).await;
	let (from, to) = (balance(&w.db, &w.alices.account).await, balance(&w.db, &savings).await);
	let out = called(
		&w,
		&w.alice.token,
		"create_transfer",
		json!({"entityId":w.alice.entity,"fromAccountId":w.alices.account,"toAccountId":savings,"date":DAY,"amountMinor":500,"memo":"Top up"}),
	)
	.await;
	let routed = ok(
		&w.api,
		&w.alice.session,
		"/transaction/createTransfer",
		json!({"input":{"fromAccountId":w.alices.account,"toAccountId":savings,"date":DAY,"fromAmountMinor":500,"memo":"Top up"}}),
	)
	.await;
	for i in 0..2 {
		let mine = out["created"][i]["transaction"]["id"].as_str().unwrap();
		let theirs = routed[i]["transaction"]["id"].as_str().unwrap();
		assert_eq!(written(&w.db, mine).await, written(&w.db, theirs).await);
	}
	assert!(out["id"].is_string(), "{out}");
	assert_eq!(Transfer::query().all(&w.db).await.unwrap().len(), 2);
	assert_eq!(balance(&w.db, &w.alices.account).await, from - 1000);
	assert_eq!(balance(&w.db, &savings).await, to + 1000);

	let args = |amount: i64| {
		json!({"fromAccountId":w.alices.account,"toAccountId":savings,"date":DAY,"amountMinor":amount})
	};
	refused_without_writes(&w, &w.alice.token, "create_transfer", args(-500)).await;
	refused_without_writes(
		&w,
		&w.bob.token,
		"create_transfer",
		json!({"fromAccountId":w.bobs.account,"toAccountId":w.alices.account,"date":DAY,"amountMinor":5}),
	)
	.await;
	bob_demoted_behind_the_cache(&w).await;
	refused_without_writes(&w, &w.bob.token, "create_transfer", args(5)).await;
	archive(&w).await;
	refused_without_writes(&w, &w.alice.token, "create_transfer", args(5)).await;
}

// ---- accounts ----

#[test]
fn mcp_account_tools_follow_the_household_rules() {
	big_stack(mcp_account_tools_follow_the_household_rules_body);
}

/// Rename and note through `account/update`; closing needs a zero balance;
/// reopen undoes a close; a demoted editor and an archived book are refused.
async fn mcp_account_tools_follow_the_household_rules_body() {
	let w = world().await;
	let spare = account(&w, "Spare", json!({})).await;
	let other = account(&w, "Other", json!({})).await;
	called(&w, &w.alice.token, "update_account", json!({"accountId":spare,"name":"Holiday","note":" Trips "})).await;
	ok(&w.api, &w.alice.session, "/account/update", json!({"accountId":other,"name":"Holiday","note":" Trips "})).await;
	let shape = |a: Account| (a.name, a.note, a.kind, a.on_budget, a.closed_at.is_some());
	let one = Account::query().filter(|a| a.id.eq(uuid(&spare))).one(&w.db).await.unwrap();
	let two = Account::query().filter(|a| a.id.eq(uuid(&other))).one(&w.db).await.unwrap();
	assert_eq!(one.name, "Holiday");
	assert_eq!(shape(one), shape(two));

	// The seeded account holds the rent payment, so it cannot close.
	refused_without_writes(&w, &w.alice.token, "close_account", json!({"accountId":w.alices.account})).await;
	let out = called(&w, &w.alice.token, "close_account", json!({"accountId":spare})).await;
	assert!(out["closed"]["closedAt"].is_string(), "{out}");
	called(&w, &w.alice.token, "reopen_account", json!({"accountId":spare})).await;
	let reopened = Account::query().filter(|a| a.id.eq(uuid(&spare))).one(&w.db).await.unwrap();
	assert!(reopened.closed_at.is_none());
	// A loan cannot be put on budget, whatever the tool is asked.
	let loan = account(&w, "Loan", json!({"kind":"loan","onBudget":false})).await;
	refused_without_writes(&w, &w.alice.token, "update_account", json!({"accountId":loan,"onBudget":true})).await;

	bob_demoted_behind_the_cache(&w).await;
	refused_without_writes(&w, &w.bob.token, "update_account", json!({"accountId":spare,"name":"Mine"})).await;
	refused_without_writes(&w, &w.bob.token, "close_account", json!({"accountId":spare})).await;
	archive(&w).await;
	refused_without_writes(&w, &w.alice.token, "update_account", json!({"accountId":spare,"name":"Late"})).await;
}

#[test]
fn mcp_set_account_valuation_follows_the_valuation_rules() {
	big_stack(mcp_set_account_valuation_follows_the_valuation_rules_body);
}

/// A valuation lands on a valued account only, inside its date and amount
/// bounds, and refreshes the account's balance, as `account/setValuation`
/// does.
async fn mcp_set_account_valuation_follows_the_valuation_rules_body() {
	let w = world().await;
	let valued = json!({"kind":"property","onBudget":false,"balanceSource":"valuations"});
	let house = account(&w, "House", valued.clone()).await;
	let flat = account(&w, "Flat", valued).await;
	let out = called(
		&w,
		&w.alice.token,
		"set_account_valuation",
		json!({"accountId":house,"date":DAY,"valueMinor":25_000_000,"note":"Survey"}),
	)
	.await;
	assert!(out["id"].is_string(), "{out}");
	ok(
		&w.api,
		&w.alice.session,
		"/account/setValuation",
		json!({"accountId":flat,"valuationDate":DAY,"valueMinor":25_000_000,"note":"Survey"}),
	)
	.await;
	assert_eq!(balance(&w.db, &house).await, 25_000_000);
	assert_eq!(balance(&w.db, &flat).await, 25_000_000);
	let rows = AccountValuation::query().all(&w.db).await.unwrap();
	assert_eq!(rows.len(), 2);
	assert!(rows.iter().all(|v| v.source == "manual" && v.note.as_deref() == Some("Survey")));

	let args = |account: &str, date: &str, value: i64| json!({"accountId":account,"date":date,"valueMinor":value});
	refused_without_writes(&w, &w.alice.token, "set_account_valuation", args(&w.alices.account, DAY, 1)).await;
	refused_without_writes(&w, &w.alice.token, "set_account_valuation", args(&house, "2999-01-01", 1)).await;
	refused_without_writes(&w, &w.alice.token, "set_account_valuation", args(&house, DAY, MAX_SAFE_MINOR + 1)).await;
	bob_demoted_behind_the_cache(&w).await;
	refused_without_writes(&w, &w.bob.token, "set_account_valuation", args(&house, DAY, 1)).await;
}

// ---- catalogue ----

#[test]
fn mcp_catalogue_creators_follow_the_household_rules() {
	big_stack(mcp_catalogue_creators_follow_the_household_rules_body);
}

/// Categories and envelopes are placed after the existing ones, named by
/// the route's rules and checked against the tax catalogue, exactly as the
/// routes make them.
async fn mcp_catalogue_creators_follow_the_household_rules_body() {
	let w = world().await;
	let eid = &w.alice.entity;
	let out = called(&w, &w.alice.token, "create_category", json!({"entityId":eid,"name":" Fun "})).await;
	let routed = ok(&w.api, &w.alice.session, "/category/create", json!({"entityId":eid,"name":" Fun "})).await;
	let mine = Category::query().filter(|c| c.id.eq(uuid(out["id"].as_str().unwrap()))).one(&w.db).await.unwrap();
	assert_eq!(mine.name, "Fun");
	assert_eq!(mine.sort_order, 1, "after the seeded category");
	assert_eq!(routed["sortOrder"], 2);

	let category = mine.id.to_string();
	let out = called(&w, &w.alice.token, "create_envelope", json!({"categoryId":category,"name":"Cinema","note":" Fridays "})).await;
	let routed = ok(&w.api, &w.alice.session, "/envelope/create", json!({"categoryId":category,"name":"Cinema","note":" Fridays "})).await;
	let mine = Envelope::query().filter(|e| e.id.eq(uuid(out["id"].as_str().unwrap()))).one(&w.db).await.unwrap();
	assert_eq!((mine.sort_order, routed["sortOrder"].as_i64()), (0, Some(1)));
	assert_eq!(mine.note.as_deref(), Some("Fridays"));
	assert_eq!(json!(mine.note), routed["note"]);

	refused_without_writes(&w, &w.alice.token, "create_category", json!({"entityId":eid,"name":"   "})).await;
	refused_without_writes(&w, &w.alice.token, "create_envelope", json!({"categoryId":category,"name":"  "})).await;
	refused_without_writes(
		&w,
		&w.alice.token,
		"create_envelope",
		json!({"categoryId":category,"name":"Made up","taxCategoryCode":"made.up.code"}),
	)
	.await;
	refused_without_writes(
		&w,
		&w.alice.token,
		"create_envelope",
		json!({"entityId":w.bob.entity,"categoryId":category,"name":"Elsewhere"}),
	)
	.await;
	bob_demoted_behind_the_cache(&w).await;
	refused_without_writes(&w, &w.bob.token, "create_category", json!({"entityId":eid,"name":"Mine"})).await;
	refused_without_writes(&w, &w.bob.token, "create_envelope", json!({"categoryId":category,"name":"Mine"})).await;
	archive(&w).await;
	refused_without_writes(&w, &w.alice.token, "create_category", json!({"entityId":eid,"name":"Late"})).await;
}

#[test]
fn mcp_update_and_delete_envelope_follow_the_household_rules() {
	big_stack(mcp_update_and_delete_envelope_follow_the_household_rules_body);
}

/// An edit applies every field the route takes (name, hidden, note) under
/// its name rule; a delete of an envelope that transactions use is refused
/// without somewhere to move them, and with one moves the lines first.
async fn mcp_update_and_delete_envelope_follow_the_household_rules_body() {
	let w = world().await;
	let spare = envelope(&w, "Spare").await;
	let out = called(
		&w,
		&w.alice.token,
		"update_envelope",
		json!({"envelopeId":spare,"name":"Holidays","isHidden":true,"note":"Summer"}),
	)
	.await;
	assert_eq!(out["updated"]["isHidden"], true);
	let stored = Envelope::query().filter(|e| e.id.eq(uuid(&spare))).one(&w.db).await.unwrap();
	assert_eq!((stored.name.as_str(), stored.is_hidden, stored.note.as_deref()), ("Holidays", true, Some("Summer")));
	refused_without_writes(&w, &w.alice.token, "update_envelope", json!({"envelopeId":spare,"name":"   "})).await;

	// The seeded rent payment is coded to the rent envelope.
	refused_without_writes(&w, &w.alice.token, "delete_envelope", json!({"envelopeId":w.alices.envelope})).await;
	refused_without_writes(
		&w,
		&w.alice.token,
		"delete_envelope",
		json!({"envelopeId":w.alices.envelope,"reassignToEnvelopeId":w.bobs.envelope}),
	)
	.await;
	bob_demoted_behind_the_cache(&w).await;
	refused_without_writes(&w, &w.bob.token, "update_envelope", json!({"envelopeId":spare,"name":"Mine"})).await;
	refused_without_writes(&w, &w.bob.token, "delete_envelope", json!({"envelopeId":spare})).await;

	deleted(
		&w,
		&w.alice.token,
		"delete_envelope",
		json!({"envelopeId":w.alices.envelope,"reassignToEnvelopeId":spare}),
	)
	.await;
	assert!(Envelope::query().filter(|e| e.id.eq(uuid(&w.alices.envelope))).first(&w.db).await.unwrap().is_none());
	let line = TransactionLine::query().filter(|l| l.id.eq(uuid(&w.alices.line))).one(&w.db).await.unwrap();
	assert_eq!(line.envelope_id, Some(uuid(&spare)));
}

// ---- plan ----

#[test]
fn mcp_plan_tools_follow_the_plan_writer() {
	big_stack(mcp_plan_tools_follow_the_plan_writer_body);
}

/// `assign_money` takes the catalog's allocation list and the month it is
/// given (there is no default month); `move_money` checks the sums. Both
/// write what `budget/setAllocations` and `budget/moveMoney` write.
async fn mcp_plan_tools_follow_the_plan_writer_body() {
	let w = world().await;
	let eid = &w.alice.entity;
	let rent = &w.alices.envelope;
	let food = envelope(&w, "Food").await;
	let out = called(
		&w,
		&w.alice.token,
		"assign_money",
		json!({"entityId":eid,"month":202603,"allocations":[{"envelopeId":rent,"assignedMinor":30000}]}),
	)
	.await;
	assert_eq!(out["month"], 202603);
	let row = out["envelopes"].as_array().unwrap().iter().find(|r| r["id"] == json!(rent)).unwrap();
	assert_eq!(row["assignedMinor"], 30000);
	ok(
		&w.api,
		&w.alice.session,
		"/budget/setAllocations",
		json!({"entityId":eid,"month":202604,"allocations":[{"envelopeId":rent,"allocatedMinor":30000}]}),
	)
	.await;
	called(
		&w,
		&w.alice.token,
		"move_money",
		json!({"entityId":eid,"month":202603,"fromEnvelopeId":rent,"toEnvelopeId":food,"amountMinor":10000}),
	)
	.await;
	ok(
		&w.api,
		&w.alice.session,
		"/budget/moveMoney",
		json!({"entityId":eid,"month":202604,"fromEnvelopeId":rent,"toEnvelopeId":food,"amountMinor":10000}),
	)
	.await;
	let mut rows: Vec<(String, i32, i64)> = MonthlyAllocation::query()
		.all(&w.db)
		.await
		.unwrap()
		.into_iter()
		.map(|m| (m.envelope_id.to_string(), m.month, m.allocated_minor))
		.collect();
	rows.sort();
	let mut expected = vec![
		(rent.clone(), 202603, 20000),
		(rent.clone(), 202604, 20000),
		(food.clone(), 202603, 10000),
		(food.clone(), 202604, 10000),
	];
	expected.sort();
	assert_eq!(rows, expected);

	let assign = |month: Value, amount: i64| {
		json!({"entityId":eid,"month":month,"allocations":[{"envelopeId":rent,"assignedMinor":amount}]})
	};
	refused_without_writes(&w, &w.alice.token, "assign_money", assign(Value::Null, 5)).await;
	refused_without_writes(&w, &w.alice.token, "assign_money", assign(json!(202613), 5)).await;
	refused_without_writes(&w, &w.alice.token, "assign_money", json!({"entityId":eid,"month":202603,"allocations":[]})).await;
	// After one unit has moved, moving the largest safe amount would take
	// both envelopes past the safe range.
	ok(
		&w.api,
		&w.alice.session,
		"/budget/moveMoney",
		json!({"entityId":eid,"month":202605,"fromEnvelopeId":rent,"toEnvelopeId":food,"amountMinor":1}),
	)
	.await;
	refused_without_writes(
		&w,
		&w.alice.token,
		"move_money",
		json!({"entityId":eid,"month":202605,"fromEnvelopeId":rent,"toEnvelopeId":food,"amountMinor":MAX_SAFE_MINOR}),
	)
	.await;
	refused_without_writes(
		&w,
		&w.alice.token,
		"move_money",
		json!({"entityId":eid,"fromEnvelopeId":rent,"toEnvelopeId":food,"amountMinor":1}),
	)
	.await;
	bob_demoted_behind_the_cache(&w).await;
	refused_without_writes(&w, &w.bob.token, "assign_money", assign(json!(202603), 1)).await;
	refused_without_writes(
		&w,
		&w.bob.token,
		"move_money",
		json!({"entityId":eid,"month":202603,"fromEnvelopeId":rent,"toEnvelopeId":food,"amountMinor":1}),
	)
	.await;
	archive(&w).await;
	refused_without_writes(&w, &w.alice.token, "assign_money", assign(json!(202603), 1)).await;
}

#[test]
fn mcp_goal_tools_follow_the_goal_rules() {
	big_stack(mcp_goal_tools_follow_the_goal_rules_body);
}

async fn mcp_goal_tools_follow_the_goal_rules_body() {
	let w = world().await;
	let rent = &w.alices.envelope;
	let food = envelope(&w, "Food").await;
	let out = called(
		&w,
		&w.alice.token,
		"set_envelope_goal",
		json!({"envelopeId":rent,"kind":"targetByDate","amountMinor":5000,"targetDate":"2027-01-01"}),
	)
	.await;
	let routed = ok(
		&w.api,
		&w.alice.session,
		"/envelopeGoal/upsert",
		json!({"envelopeId":food,"kind":"targetByDate","amountMinor":5000,"targetDate":"2027-01-01"}),
	)
	.await;
	let shape = |g: &Value| (g["kind"].clone(), g["amountMinor"].clone(), g["targetDate"].clone());
	assert_eq!(shape(&out["goal"]), shape(&routed));

	for args in [
		json!({"envelopeId":rent,"amountMinor":5000}),
		json!({"envelopeId":rent,"kind":"monthlyAllocation","amountMinor":5000}),
		json!({"envelopeId":rent,"kind":"targetByDate","amountMinor":5000}),
		json!({"envelopeId":rent,"kind":"targetBalance","amountMinor":0}),
	] {
		refused_without_writes(&w, &w.alice.token, "set_envelope_goal", args).await;
	}

	bob_demoted_behind_the_cache(&w).await;
	let mine = out["goal"]["id"].as_str().unwrap().to_owned();
	refused_without_writes(&w, &w.bob.token, "delete_envelope_goal", json!({"goalId":mine})).await;
	refused_without_writes(
		&w,
		&w.bob.token,
		"set_envelope_goal",
		json!({"envelopeId":rent,"kind":"targetBalance","amountMinor":1}),
	)
	.await;
	deleted(&w, &w.alice.token, "delete_envelope_goal", json!({"goalId":mine})).await;
	let left: Vec<String> = EnvelopeGoal::query().all(&w.db).await.unwrap().iter().map(|g| g.id.to_string()).collect();
	assert_eq!(left, vec![routed["id"].as_str().unwrap().to_owned()]);
}

// ---- schedules ----

#[test]
fn mcp_recurring_tools_follow_the_schedule_rules() {
	big_stack(mcp_recurring_tools_follow_the_schedule_rules_body);
}

async fn mcp_recurring_tools_follow_the_schedule_rules_body() {
	let w = world().await;
	let args = json!({
		"accountId":w.alices.account,"description":" Rent ","amountMinor":-120000,"frequency":"monthly",
		"nextDate":"2027-01-01","endDate":"2027-12-01","envelopeId":w.alices.envelope,"memo":"Flat"
	});
	let out = called(&w, &w.alice.token, "create_recurring", args.clone()).await;
	let routed = ok(&w.api, &w.alice.session, "/recurringTransaction/create", args.clone()).await;
	let shape = |r: &Value| {
		let mut r = r.clone();
		// The tool says the currency too, and writes the amount to be read.
		for key in ["id", "createdAt", "updatedAt", "currencyCode", "amountDisplay"] {
			r.as_object_mut().unwrap().remove(key);
		}
		r
	};
	assert_eq!(shape(&out["created"]), shape(&routed));
	assert_eq!(routed["description"], "Rent");

	let with = |key: &str, value: Value| {
		let mut a = args.clone();
		a[key] = value;
		a
	};
	refused_without_writes(&w, &w.alice.token, "create_recurring", with("frequency", json!("fortnightly"))).await;
	refused_without_writes(&w, &w.alice.token, "create_recurring", with("endDate", json!("2026-01-01"))).await;
	refused_without_writes(&w, &w.alice.token, "create_recurring", with("nextDate", json!("2027-01-01T10:00:00Z"))).await;
	refused_without_writes(&w, &w.alice.token, "create_recurring", with("amountMinor", json!(MAX_SAFE_MINOR + 1))).await;
	refused_without_writes(&w, &w.bob.token, "create_recurring", args.clone()).await;
	bob_demoted_behind_the_cache(&w).await;
	refused_without_writes(&w, &w.bob.token, "create_recurring", args.clone()).await;
	let schedule = created_id(&out);
	refused_without_writes(&w, &w.bob.token, "delete_recurring", json!({"recurringId":schedule})).await;
	deleted(&w, &w.alice.token, "delete_recurring", json!({"recurringId":schedule})).await;
	let left: Vec<String> = RecurringTransaction::query()
		.all(&w.db)
		.await
		.unwrap()
		.iter()
		.map(|r| r.id.to_string())
		.collect();
	assert_eq!(left, vec![routed["id"].as_str().unwrap().to_owned()]);
	archive(&w).await;
	refused_without_writes(&w, &w.alice.token, "create_recurring", args).await;
}

// ---- proposals ----

#[test]
fn mcp_apply_proposal_moves_money_through_the_plan_writer() {
	big_stack(mcp_apply_proposal_moves_money_through_the_plan_writer_body);
}

/// A move-money proposal is applied by `budget/moveMoney`'s writer: an
/// archived book refuses it and the proposal stays pending with no money
/// moved; once the book is back it moves exactly what the route moves.
async fn mcp_apply_proposal_moves_money_through_the_plan_writer_body() {
	let w = world().await;
	let eid = &w.alice.entity;
	let rent = &w.alices.envelope;
	let food = envelope(&w, "Food").await;
	let proposed = called(
		&w,
		&w.alice.token,
		"propose_move_money",
		json!({"entityId":eid,"fromEnvelopeId":rent,"toEnvelopeId":food,"month":202603,"amountMinor":2500,"reason":"Feed"}),
	)
	.await;
	let id = proposed["proposalId"].as_str().unwrap().to_owned();
	archive(&w).await;
	refused_without_writes(&w, &w.alice.token, "apply_proposal", json!({"proposalId":id})).await;
	let pending = AgentProposal::query().filter(|p| p.id.eq(uuid(&id))).one(&w.db).await.unwrap();
	assert_eq!(pending.status, "pending");
	ok(&w.api, &w.alice.session, "/entity/unarchive", json!({"entityId":eid})).await;
	called(&w, &w.alice.token, "apply_proposal", json!({"proposalId":id})).await;
	ok(
		&w.api,
		&w.alice.session,
		"/budget/moveMoney",
		json!({"entityId":eid,"month":202604,"fromEnvelopeId":rent,"toEnvelopeId":food,"amountMinor":2500}),
	)
	.await;
	let mut rows: Vec<(String, i32, i64)> = MonthlyAllocation::query()
		.all(&w.db)
		.await
		.unwrap()
		.into_iter()
		.map(|m| (m.envelope_id.to_string(), m.month, m.allocated_minor))
		.collect();
	rows.sort();
	let mut expected = vec![
		(rent.clone(), 202603, -2500),
		(rent.clone(), 202604, -2500),
		(food.clone(), 202603, 2500),
		(food.clone(), 202604, 2500),
	];
	expected.sort();
	assert_eq!(rows, expected);
	let applied = AgentProposal::query().filter(|p| p.id.eq(uuid(&id))).one(&w.db).await.unwrap();
	assert_eq!(applied.status, "applied");

	// A demoted editor's proposal is refused under the book's lock too.
	bob_demoted_behind_the_cache(&w).await;
	let row = openbudget_db::NewAgentProposal {
		user_id: uuid(&w.bob.user),
		entity_id: uuid(eid),
		conversation_id: None,
		kind: "moveMoney".into(),
		payload_json: json!({"fromEnvelopeId":rent,"toEnvelopeId":food,"month":202603,"amountMinor":1}).to_string(),
		summary: "Sneaky".into(),
		status: "pending".into(),
		rules_version: None,
		resolved_at: None,
		connection_id: None,
		app_name: None,
	}
	.insert(&w.db)
	.await
	.unwrap();
	refused_without_writes(&w, &w.bob.token, "apply_proposal", json!({"proposalId":row.id.to_string()})).await;
}

#[test]
fn mcp_files_payments_only_at_the_level_that_may() {
	big_stack(mcp_files_payments_only_at_the_level_that_may_body);
}

/// An app reads the list to sort, suggests an envelope or files into it, each
/// at its own access level, and a suggestion files only what was there when it
/// was made.
async fn mcp_files_payments_only_at_the_level_that_may_body() {
	use crate::mcp::AccessLevel;
	let w = world().await;
	let eid = &w.alice.entity;
	let token = &w.alice.token;
	let food = envelope(&w, "Food").await;
	let bought = async |minor: i64| {
		let made = called(
			&w,
			token,
			"create_transaction",
			json!({"accountId":w.alices.account,"date":"2026-03-10","amountMinor":minor,"payeeName":"Corner Market"}),
		)
		.await;
		created_id(&made)
	};
	let first = bought(-400).await;
	let second = bought(-600).await;
	let list = called(&w, token, "list_unsorted", json!({"entityId":eid})).await;
	let group = list["items"]
		.as_array()
		.unwrap()
		.iter()
		.find(|item| item["name"] == "Corner Market")
		.unwrap()
		.clone();
	assert_eq!(group["count"], 2);
	assert_eq!(group["totals"][0]["amountMinor"], -1000);
	assert_eq!(group["totals"][0]["amountDisplay"], "-10.00 GBP");
	for sample in group["samples"].as_array().unwrap() {
		assert!(sample["amountDisplay"].as_str().unwrap().ends_with(" GBP"), "{sample}");
	}
	let filing = json!({"entityId":eid,"payeeId":group["payeeId"],"envelopeId":food});
	let mut suggestion = filing.clone();
	suggestion["reason"] = json!("Food shopping");
	suggestion["remember"] = json!(true);

	// Each level does what it says and no more, and another person nothing.
	let user = uuid(&w.alice.user);
	for (level, name, args) in [
		(AccessLevel::Read, "propose_file_payments", &suggestion),
		(AccessLevel::Read, "file_payments", &filing),
		(AccessLevel::Propose, "file_payments", &filing),
	] {
		let before = snapshot(&w.db).await;
		let answer = Box::pin(crate::mcp::native::run_native_tool(&w.state, user, level, None, name, args.clone())).await;
		assert!(answer.is_err(), "{name}");
		assert_eq!(snapshot(&w.db).await, before, "{name} wrote rows");
	}
	for (name, args) in [
		("list_unsorted", &json!({"entityId":eid})),
		("propose_file_payments", &suggestion),
		("file_payments", &filing),
	] {
		refused_without_writes(&w, &w.bob.token, name, args.clone()).await;
	}

	// Suggesting files nothing; saying yes files those two and remembers.
	let proposed = called(&w, token, "propose_file_payments", suggestion).await;
	assert_eq!(proposed["summary"], "Put 2 payments to Corner Market in Food, and later ones too.");
	let envelope_of = async |id: &str| {
		called(&w, token, "get_transaction", json!({"transactionId":id})).await["lines"][0]["envelopeId"].clone()
	};
	assert!(envelope_of(&first).await.is_null());
	let late = bought(-700).await;
	called(&w, token, "apply_proposal", json!({"proposalId":proposed["proposalId"]})).await;
	assert_eq!(envelope_of(&first).await, food.as_str());
	assert_eq!(envelope_of(&second).await, food.as_str());
	assert!(envelope_of(&late).await.is_null(), "it arrived after the suggestion");
	assert_eq!(envelope_of(&bought(-800).await).await, food.as_str(), "the payee is remembered");

	let filed = called(&w, token, "file_payments", filing.clone()).await;
	assert_eq!(filed["filedCount"], 1);
	assert_eq!(envelope_of(&late).await, food.as_str());
	assert_eq!(called(&w, token, "file_payments", filing.clone()).await["filedCount"], 0);

	// The app said yes to its own suggestion, so that is its choice too.
	let mark_of = async |id: &str| {
		called(&w, token, "get_transaction", json!({"transactionId":id})).await["lines"][0]["filing"].clone()
	};
	for id in [&first, &second, &late] {
		assert_eq!(mark_of(id).await, "app");
	}

	// Remembering another envelope says which rule it replaces, and one that is
	// off is said to come back on.
	let fun = envelope(&w, "Fun").await;
	let rule = TransactionRule::query()
		.filter(|r| r.entity_id.eq(uuid::<Entity>(eid)))
		.one(&w.db)
		.await
		.unwrap();
	let mut waiting = Vec::new();
	for (to, enabled, said) in [
		(&fun, true, " This replaces the rule for Food."),
		(&food, false, " This turns the payee's rule back on."),
		(&food, true, ""),
	] {
		TransactionRule::update()
			.filter(|r| r.id.eq(rule.id))
			.set(|r| r.enabled, false)
			.run(&w.db)
			.await
			.unwrap();
		waiting.push(bought(-900).await);
		TransactionRule::update()
			.filter(|r| r.id.eq(rule.id))
			.set(|r| r.enabled, enabled)
			.run(&w.db)
			.await
			.unwrap();
		let mut suggestion = filing.clone();
		suggestion["envelopeId"] = json!(to);
		suggestion["reason"] = json!("Test");
		suggestion["remember"] = json!(true);
		let proposed = called(&w, token, "propose_file_payments", suggestion).await;
		let summary = proposed["summary"].as_str().unwrap();
		assert!(summary.ends_with(&format!(", and later ones too.{said}")), "{summary}");
		if to == &fun {
			// The person's own yes leaves no mark.
			crate::api::guide::proposals::apply(
				&w.state,
				user,
				uuid(proposed["proposalId"].as_str().unwrap()),
				crate::api::guide::proposals::AppliedBy::Person,
			)
			.await
			.unwrap();
			assert_eq!(envelope_of(&waiting[0]).await, fun.as_str());
			assert!(mark_of(&waiting[0]).await.is_null());
			TransactionRule::update()
				.filter(|r| r.id.eq(rule.id))
				.set(|r| r.envelope_id, uuid(&food))
				.run(&w.db)
				.await
				.unwrap();
		}
	}
}

#[test]
fn mcp_dismiss_proposal_leaves_a_resolved_proposal_alone() {
	big_stack(mcp_dismiss_proposal_leaves_a_resolved_proposal_alone_body);
}

async fn mcp_dismiss_proposal_leaves_a_resolved_proposal_alone_body() {
	let w = world().await;
	let food = envelope(&w, "Food").await;
	let proposed = called(
		&w,
		&w.alice.token,
		"propose_move_money",
		json!({"entityId":w.alice.entity,"fromEnvelopeId":w.alices.envelope,"toEnvelopeId":food,"month":202603,"amountMinor":5,"reason":"Feed"}),
	)
	.await;
	let id = proposed["proposalId"].as_str().unwrap().to_owned();
	called(&w, &w.alice.token, "apply_proposal", json!({"proposalId":id})).await;
	let res = tool(&w.mcp, &w.alice.token, "dismiss_proposal", json!({"proposalId":id})).await;
	assert!(refused(&res), "{res}");
	let stored = AgentProposal::query().filter(|p| p.id.eq(uuid(&id))).one(&w.db).await.unwrap();
	assert_eq!(stored.status, "applied");
	let res = tool(&w.mcp, &w.bob.token, "dismiss_proposal", json!({"proposalId":id})).await;
	assert!(refused(&res), "{res}");
}
