//! Widget tests for manual accounts. All money and people here are invented.
use leptoskit::native::Role;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_messages::En;
use openbudget_messages::Messages;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::routes::Accounts;
use crate::routes::Navigation;
use crate::test_api::*;

fn account() -> Value {
	json!({"id":"a","name":"Daily","entityId":"home","currencyCode":"GBP","kind":"checking","balanceMinor":0,
	"balanceSource":"transactions","onBudget":true})
}

async fn screen(api: &mut Fixture, route: Accounts, rows: Value) -> (WidgetTester, Navigation) {
	crate::navigation::TEST_WIDTH.set(390.);
	api.session.remember_entities([serde_json::from_value(json!({"id":"home","name":"Household","ownerId":"test-user","kind":"individual","countryCode":"GB","baseCurrencyCode":"GBP","timeZone":"UTC","accountingMode":"cash","fiscalYearEndMonth":12,"fiscalYearEndDay":31})).unwrap()]);
	let (mut t, nav) = mount(api.session.clone(), route);
	api.expect(
		"account/list",
		Some("test-token"),
		json!({"entityId":"home"}),
	)
	.await
	.reply(rows);
	wait_gone(&mut t, &Finder::label("Loading accounts")).await;
	(t, nav)
}

async fn create(api: &mut Fixture) -> WidgetTester {
	let (mut t, _) = screen(
		api,
		Accounts::new("home").with_sheet("new-account"),
		json!([]),
	)
	.await;
	resize(&mut t, 390., 2200.);
	wait_for_widget(&mut t, &Finder::test_id("register-account-sheet")).await;
	t
}

fn enter(t: &mut WidgetTester, label: &str, text: &str) {
	t.enter_text(&Finder::label(label), text).unwrap();
}

async fn radio(t: &mut WidgetTester, label: &str) {
	press(t, &Finder::aria_role(Role::Radio, label)).await;
}

#[tokio::test]
async fn bank_search_lists_popular_filters_and_keeps_manual_entry() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = create(&mut api).await;
			press(&mut t, &button(En.tracking_bank())).await;
			wait_for(&mut t, En.tracking_bank_busy()).await;
			api.expect(
				"institution/list",
				Some("test-token"),
				json!({"locationCode":"GB","query":""}),
			)
			.await
			.reply(json!([{"id":"bank","name":"Example Bank"}]));
			wait_for(&mut t, En.tracking_popular()).await;
			enter(&mut t, En.tracking_search(), "absent");
			api.expect(
				"institution/search",
				Some("test-token"),
				json!({"locationCode":"GB","query":"absent"}),
			)
			.await
			.reply(json!([]));
			wait_for(&mut t, En.tracking_none()).await;
			enter(&mut t, En.tracking_search(), "citi");
			api.expect(
				"institution/search",
				Some("test-token"),
				json!({"locationCode":"GB","query":"citi"}),
			)
			.await
			.reply(json!([{"id":"chosen","name":"Citi"}]));
			wait_for(&mut t, En.tracking_results()).await;
			crate::components::calm_forms::press_enter_in(&mut t, En.tracking_search());
			api.quiet().await;
			wait_for(&mut t, En.tracking_results()).await;
			absent(&t, &button("Example Bank"));
			press(&mut t, &button("Citi")).await;
			wait_for(&mut t, En.tracking_bank_hint()).await;
			press(&mut t, &button("Save")).await;
			let request = api.next().await;
			assert_eq!(request.path, "account/create");
			assert_eq!(request.body["institutionId"], "chosen");
			assert_eq!(request.body["name"], "Citi");
			request.fail(400, json!({}));
			wait_for(
				&mut t,
				"Could not save the account. Your changes are kept. Try again.",
			)
			.await;
			wait_for_widget(&mut t, &Finder::test_id("register-account-sheet")).await;
		})
		.await;
}

#[tokio::test]
async fn signed_opening_balances_and_precision_survive_a_failed_create() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = create(&mut api).await;
			enter(&mut t, "Account name", "Daily");
			enter(&mut t, "Opening balance", "12.345");
			wait_for(&mut t, "Enter a valid opening balance.").await;
			assert_eq!(t.find(&button("Save")).unwrap().props.enabled, Some(false));
			api.quiet().await;
			for (input, expected) in [("12.34", 1234), ("-12.34", -1234)] {
				enter(&mut t, "Opening balance", input);
				press(&mut t, &button("Save")).await;
				let request = api.next().await;
				assert_eq!(request.path, "account/create");
				assert_eq!(request.body["openingBalanceMinor"], expected);
				request.fail(400, json!({}));
				wait_for(
					&mut t,
					"Could not save the account. Your changes are kept. Try again.",
				)
				.await;
			}
		})
		.await;
}

#[tokio::test]
async fn debt_tracks_by_transactions_or_value_and_stays_off_budget() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = create(&mut api).await;
			press(&mut t, &button(En.tracking_choose())).await;
			for kind in [
				En.tracking_loan(),
				En.tracking_mortgage(),
				En.tracking_debt(),
				En.tracking_investment(),
				En.tracking_asset(),
				En.tracking_vehicle(),
				En.tracking_property(),
			] {
				wait_for_widget(&mut t, &Finder::aria_role(Role::Radio, kind)).await;
			}
			enter(&mut t, "Account name", "Home");
			radio(&mut t, En.tracking_mortgage()).await;
			absent(&t, &Finder::aria_role(Role::Radio, En.tracking_on()));
			radio(&mut t, En.tracking_value()).await;
			enter(&mut t, "Opening balance", "123.45");
			press(&mut t, &button("Save")).await;
			let request = api.next().await;
			assert_eq!(request.path, "account/create");
			assert_eq!(request.body["kind"], "mortgage");
			assert_eq!(request.body["balanceSource"], "valuations");
			assert_eq!(request.body["openingBalanceMinor"], -12345);
			assert_eq!(request.body["onBudget"], false);
			request.fail(400, json!({}));
			wait_enabled(&mut t, &button("Save")).await;
			press(&mut t, &button(En.tracking_choose())).await;
			radio(&mut t, "Savings").await;
			radio(&mut t, En.tracking_off()).await;
			press(&mut t, &button("Save")).await;
			let request = api.next().await;
			assert_eq!(request.body["onBudget"], false);
			assert_eq!(request.body["balanceSource"], "transactions");
			assert_eq!(request.body["openingBalanceMinor"], 12345);
			request.fail(400, json!({}));
		})
		.await;
}

#[tokio::test]
async fn open_and_closed_accounts_offer_delete_and_only_the_matching_lifecycle_action() {
	LocalSet::new()
		.run_until(async {
			for closed in [false, true] {
				let mut api = Fixture::new().await;
				let mut row = account();
				if closed {
					row["closedAt"] = json!("2026-01-01");
				}
				let (mut t, _) = screen(
					&mut api,
					Accounts::new("home").with_sheet("account:a"),
					json!([row]),
				)
				.await;
				wait_for_widget(&mut t, &button(En.tracking_delete())).await;
				wait_for_widget(
					&mut t,
					&button(if closed {
						"Reopen account"
					} else {
						"Close account"
					}),
				)
				.await;
				absent(
					&t,
					&button(if closed {
						"Close account"
					} else {
						"Reopen account"
					}),
				);
			}
		})
		.await;
}

#[tokio::test]
async fn nickname_and_note_save_together() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut t, _) = screen(
				&mut api,
				Accounts::new("home").with_sheet("account:a"),
				json!([account()]),
			)
			.await;
			press(&mut t, &button(En.tracking_edit())).await;
			api.expect("account/get", Some("test-token"), json!({"accountId":"a"}))
				.await
				.reply(json!({"id":"a","note":"Old note"}));
			wait_for_widget(&mut t, &Finder::label(En.tracking_notes())).await;
			enter(&mut t, "Account name", "Pocket");
			enter(&mut t, En.tracking_notes(), "  Yearly fees  ");
			press(&mut t, &button(En.tracking_save())).await;
			let request = api.next().await;
			assert_eq!(request.path, "account/update");
			assert_eq!(request.body["name"], "Pocket");
			assert_eq!(request.body["note"], "Yearly fees");
			let mut row = account();
			row["name"] = json!("Pocket");
			row["note"] = json!("Yearly fees");
			request.reply(row);
			wait_gone(&mut t, &Finder::test_id("register-account-sheet")).await;
			wait_for(&mut t, "Pocket").await;
		})
		.await;
}

#[tokio::test]
async fn delete_names_the_account_keeps_a_failed_dialog_and_returns_after_success() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut t, nav) = screen(
				&mut api,
				Accounts::new("home").with_sheet("account:a"),
				json!([account()]),
			)
			.await;
			press(&mut t, &button(En.tracking_delete())).await;
			wait_for(&mut t, "Daily").await;
			wait_for(&mut t, En.tracking_warning()).await;
			api.quiet().await;
			for failed in [true, false] {
				press(&mut t, &button(En.tracking_confirm())).await;
				let check = api.next().await;
				assert_eq!(check.path, "transaction/list");
				assert_eq!(check.body["query"]["accountId"], "a");
				check.reply(json!({"items":[]}));
				let request = api
					.expect(
						"account/delete",
						Some("test-token"),
						json!({"accountId":"a"}),
					)
					.await;
				if failed {
					request.fail(400, json!({}));
					wait_for(&mut t, En.tracking_delete_error()).await;
					wait_for_widget(&mut t, &button(En.tracking_confirm())).await;
				} else {
					request.reply(json!({"ok":true}));
					api.expect(
						"account/list",
						Some("test-token"),
						json!({"entityId":"home"}),
					)
					.await
					.reply(json!([]));
					wait_gone(&mut t, &Finder::test_id("register-account-sheet")).await;
					assert_eq!(nav.current(), Accounts::new("home").into());
				}
			}
		})
		.await;
}

#[tokio::test]
async fn valuation_accounts_show_history_accept_values_and_confirm_removal() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut row = account();
			row["kind"] = json!("property");
			row["onBudget"] = json!(false);
			row["balanceSource"] = json!("valuations");
			let (mut t, _) = screen(
				&mut api,
				Accounts::for_account("home", Some("a".into())),
				json!([row.clone()]),
			)
			.await;
			wait_for(&mut t, En.tracking_history()).await;
			api.expect(
				"account/listValuations",
				Some("test-token"),
				json!({"accountId":"a"}),
			)
			.await
			.reply(json!([]));
			wait_for(&mut t, En.tracking_empty()).await;
			enter(&mut t, En.tracking_value_label(), "4200000.00");
			press(&mut t, &button(En.tracking_add())).await;
			let set = api.next().await;
			assert_eq!(set.path, "account/setValuation");
			assert_eq!(set.body["valueMinor"], 420000000);
			let mut value = set.body.clone();
			value["id"] = json!("value");
			value["source"] = json!("manual");
			value["note"] = json!("Valued today");
			set.reply(value.clone());
			row["balanceMinor"] = json!(420000000);
			wait_for(&mut t, En.tracking_read()).await;
			for _ in 0..2 {
				let request = api.next().await;
				match request.path.as_str() {
					"account/list" => request.reply(json!([row.clone()])),
					"account/listValuations" => request.reply(json!([value.clone()])),
					path => panic!("{path}"),
				}
			}
			wait_for(&mut t, "Valued today").await;
			press(&mut t, &button(En.tracking_remove())).await;
			wait_for(&mut t, En.tracking_remove_confirm()).await;
			press(&mut t, &button(En.tracking_confirm())).await;
			api.expect(
				"account/deleteValuation",
				Some("test-token"),
				json!({"valuationId":"value"}),
			)
			.await
			.reply(Value::Null);
			wait_for(&mut t, En.tracking_read()).await;
		})
		.await;
}

#[tokio::test]
async fn foreign_account_preview_uses_the_budget_day_and_flags_stale_quotes() {
	LocalSet::new().run_until(async{
		let mut api=Fixture::new().await;
		let mut t=create(&mut api).await;
		enter(&mut t,"Opening balance","1000");
		enter(&mut t,"Currency code","NGN");
		let today=crate::services::entity_today("UTC").unwrap();
		let day=format!("{today}T00:00:00.000Z");
		api.expect("fxRate/quote",Some("test-token"),json!({"fromCurrencyCode":"NGN","toCurrencyCode":"GBP","date":day})).await.reply(Value::Null);
		wait_for(&mut t,En.tracking_quote_error()).await;
		enter(&mut t,"Currency code","USD");
		api.expect("fxRate/quote",Some("test-token"),json!({"fromCurrencyCode":"USD","toCurrencyCode":"GBP","date":day})).await.reply(json!({
			"fromCurrencyCode":"USD","toCurrencyCode":"GBP","rate":"0.4316","rateDate":"2026-09-15","source":"market","isStale":true
		}));
		wait_for(&mut t,En.tracking_quote_preview()).await;
		wait_for(&mut t,"≈ GBP £431.60 · 1 USD = 0.4316 GBP · 2026-09-15 · Out of date").await;
	}).await;
}

#[tokio::test]
async fn overview_groups_assets_and_debts_and_names_missing_equivalents() {
	LocalSet::new().run_until(async{
		crate::components::budget_picker::READS_WORTH.set(true);
		let mut api=Fixture::new().await;
		let mut euro=account();
		euro["currencyCode"]=json!("EUR");euro["name"]=json!("Euro");
		let mut debt=account();debt["name"]=json!("Credit");debt["id"]=json!("b");debt["kind"]=json!("creditCard");
		let mut yen=account();yen["id"]=json!("c");yen["name"]=json!("Yen");yen["currencyCode"]=json!("JPY");yen["balanceMinor"]=json!(1000);debt["balanceMinor"]=json!(-3000);
		let (mut t,_)=screen(&mut api,Accounts::new("home"),json!([euro,debt,yen])).await;
		wait_for(&mut t,En.worth_loading()).await;
		api.expect("report/netWorth",Some("test-token"),json!({"entityIds":["home"],"currencyCode":"GBP","asOf":null})).await.reply(json!({
			"currencyCode":"GBP","asOf":"2026-09-15","assetsMinor":43160,"liabilitiesMinor":-3000,"netWorthMinor":40160,"isComplete":false,
			"hasStaleRates":false,"missingCurrencyCodes":["JPY"],"entities":[],"currencies":[],
			"accounts":[
				{"accountId":"a","entityId":"home","kind":"checking","name":"Euro","currencyCode":"EUR","isLiability":false,"balanceMinor":100000,"convertedMinor":43160},
				{"accountId":"b","entityId":"home","kind":"creditCard","name":"Credit","currencyCode":"GBP","isLiability":true,"balanceMinor":-3000,"convertedMinor":-3000},
				{"accountId":"c","entityId":"home","kind":"checking","name":"Yen","currencyCode":"JPY","isLiability":false,"balanceMinor":1000}
			]
		}));
		wait_for(&mut t,En.worth_assets()).await;
		wait_for(&mut t,En.worth_debts()).await;
		wait_for(&mut t,"GBP £401.60").await;
		wait_for(&mut t,"No rate available · JPY").await;
		wait_for(&mut t,"Euro · EUR €1,000.00 · GBP £431.60").await;
		assert!(t.describe().contains("Yen · JPY"));
	}).await;
}

#[tokio::test]
async fn closed_accounts_expand_at_the_end_and_open_their_settings() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut t, _) = screen(&mut api, Accounts::new("home"), json!([])).await;
			press(&mut t, &button(En.tracking_closed())).await;
			let mut row = account();
			row["closedAt"] = json!("2026-01-01");
			api.expect(
				"account/list",
				Some("test-token"),
				json!({"entityId":"home","includeClosed":true}),
			)
			.await
			.reply(json!([row]));
			press(&mut t, &button("Daily")).await;
			wait_for_widget(&mut t, &button("Reopen account")).await;
		})
		.await;
}

#[tokio::test]
async fn foreign_account_detail_displays_the_server_equivalent_in_the_budget_currency() {
	LocalSet::new().run_until(async{
		crate::components::budget_picker::READS_WORTH.set(true);
		let mut api=Fixture::new().await;
		let mut row=account();
		row["kind"]=json!("investment");row["onBudget"]=json!(false);row["balanceSource"]=json!("valuations");
		row["currencyCode"]=json!("EUR");row["balanceMinor"]=json!(100000);
		let (mut t,_)=screen(&mut api,Accounts::for_account("home",Some("a".into())),json!([row])).await;
		wait_for(&mut t,En.tracking_history()).await;
		for _ in 0..2{
			let req=api.next().await;
			match req.path.as_str(){
				"account/listValuations"=>req.reply(json!([])),
				"report/netWorth"=>{
					assert_eq!(req.body,json!({"entityIds":["home"],"currencyCode":"GBP","asOf":null}));
					req.reply(json!({
						"currencyCode":"GBP","asOf":"2026-09-15","assetsMinor":43160,"liabilitiesMinor":0,"netWorthMinor":43160,"isComplete":true,
						"hasStaleRates":false,"missingCurrencyCodes":[],"entities":[],"currencies":[],
						"accounts":[{"accountId":"a","entityId":"home","kind":"investment","name":"Daily","currencyCode":"EUR","isLiability":false,"balanceMinor":100000,"convertedMinor":43160}]
					}));
				}
				path=>panic!("{path}"),
			}
		}
		wait_for(&mut t,"≈ GBP £431.60").await;
	}).await;
}

#[tokio::test]
async fn account_list_loads_retries_and_opens_add_from_the_empty_state() {
	LocalSet::new()
		.run_until(async {
			crate::navigation::TEST_WIDTH.set(390.);
			let mut api = Fixture::new().await;
			let (mut t, nav) = mount(api.session.clone(), Accounts::new("home"));
			wait_for_widget(&mut t, &Finder::test_id("register-pencil")).await;
			api.expect(
				"account/list",
				Some("test-token"),
				json!({"entityId":"home"}),
			)
			.await
			.fail(400, json!({}));
			wait_for(&mut t, "Could not load accounts. Your entries are safe.").await;
			press(&mut t, &button("Retry")).await;
			api.expect(
				"account/list",
				Some("test-token"),
				json!({"entityId":"home"}),
			)
			.await
			.reply(json!([]));
			wait_for(&mut t, "No accounts yet.").await;
			press(&mut t, &button("Add account")).await;
			assert_eq!(
				nav.current(),
				Accounts::new("home").with_sheet("new-account").into()
			);
			wait_for_widget(&mut t, &Finder::test_id("register-account-sheet")).await;
		})
		.await;
}

#[tokio::test]
async fn a_link_to_the_books_blocks_an_unverifiable_deletion() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut row = account();
			row["ledgerAccountId"] = json!("ledger");
			let (mut t, _) = screen(
				&mut api,
				Accounts::new("home").with_sheet("account:a"),
				json!([row]),
			)
			.await;
			press(&mut t, &button(En.tracking_delete())).await;
			wait_for(&mut t, En.tracking_refused()).await;
			absent(&t, &button(En.tracking_confirm()));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn a_property_opening_records_a_missing_initial_valuation_once() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = create(&mut api).await;
			enter(&mut t, "Account name", "House");
			press(&mut t, &button(En.tracking_choose())).await;
			radio(&mut t, En.tracking_property()).await;
			absent(
				&t,
				&Finder::aria_role(Role::Radio, En.tracking_transactions()),
			);
			enter(&mut t, "Opening balance", "165000");
			press(&mut t, &button("Save")).await;
			let req = api.next().await;
			assert_eq!(req.path, "account/create");
			assert_eq!(req.body["kind"], "property");
			assert_eq!(req.body["balanceSource"], "valuations");
			let date = req.body["openingDate"].clone();
			let mut row = req.body.clone();
			row["id"] = json!("a");
			row["balanceMinor"] = json!(16500000);
			req.reply(row);
			api.expect(
				"account/listValuations",
				Some("test-token"),
				json!({"accountId":"a"}),
			)
			.await
			.reply(json!([]));
			let req = api
				.expect(
					"account/setValuation",
					Some("test-token"),
					json!({"accountId":"a","valuationDate":date,"valueMinor":16500000,"note":null}),
				)
				.await;
			let mut entry = req.body.clone();
			entry["id"] = json!("v");
			entry["source"] = json!("manual");
			req.reply(entry.clone());
			wait_for(&mut t, En.tracking_history()).await;
			api.expect(
				"account/listValuations",
				Some("test-token"),
				json!({"accountId":"a"}),
			)
			.await
			.reply(json!([entry]));
			wait_for_widget(&mut t, &button(En.tracking_remove())).await;
			api.quiet().await;
		})
		.await;
}

fn transaction(id: &str, name: &str, minor: i64) -> Value {
	json!({"transaction":{"id":id,"accountId":"a","date":"2026-01-01T00:00:00.000Z","description":name,"amountMinor":minor,"status":"cleared"},
		"accountCurrencyCode":"GBP","accountName":"Daily","payeeName":name,"lines":[{"amountMinor":minor}]})
}

#[tokio::test]
async fn account_row_opens_the_register_with_split_balances_reported_line_and_paged_transactions() {
	LocalSet::new().run_until(async{
		let mut api=Fixture::new().await;
		let mut row=account();row["balanceMinor"]=json!(5202000);
		let (mut t,nav)=screen(&mut api,Accounts::new("home"),json!([row])).await;
		// Tall enough that the tab bar never covers the paging button.
		resize(&mut t,390.,2200.);
		wait_for_widget(&mut t,&button("Add account")).await;
		press(&mut t,&button("Daily")).await;
		assert_eq!(nav.current(),Accounts::for_account("home",Some("a".into())).into());
		for _ in 0..4{
			let req=api.next().await;
			match req.path.as_str(){
				"account/getBalances"=>req.reply(json!({"balanceMinor":5202000,"clearedMinor":5000000,"unclearedMinor":202000,"reportedBalanceMinor":5199000})),
				"document/listForAccount"=>req.reply(json!([])),
				"envelope/list"=>req.reply(json!([])),
				"transaction/list"=>req.reply(json!({"items":[transaction("rent","Rent",-50000)],"nextCursor":"older"})),
				path=>panic!("{path}"),
			}
		}
		for text in ["Daily","Cleared","Uncleared","Bank says","£50,000.00","£2,020.00","£51,990.00","Rent"]{
			wait_for(&mut t,text).await;
		}
		press(&mut t,&button("Load more")).await;
		let req=api.next().await;
		assert_eq!(req.path,"transaction/list");
		assert_eq!(req.body["query"]["cursor"],"older");
		req.reply(json!({"items":[transaction("salary","Payroll",150000)],"nextCursor":null}));
		wait_for(&mut t,"Payroll").await;
		wait_for(&mut t,"Rent").await;
		absent(&t,&button("Load more"));
	}).await;
}

#[tokio::test]
async fn deletion_checks_later_pages_for_transfers_before_any_write() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut t, _) = screen(
				&mut api,
				Accounts::new("home").with_sheet("account:a"),
				json!([account()]),
			)
			.await;
			press(&mut t, &button(En.tracking_delete())).await;
			press(&mut t, &button(En.tracking_confirm())).await;
			let first = api.next().await;
			assert_eq!(first.path, "transaction/list");
			first.reply(json!({"items":[transaction("rent","Rent",-50000)],"nextCursor":"older"}));
			let second = api.next().await;
			assert_eq!(second.body["query"]["cursor"], "older");
			let mut transfer = transaction("move", "Transfer", -2000);
			transfer["transferPeer"] = json!({"accountName":"Savings"});
			second.reply(json!({"items":[transfer]}));
			wait_for(&mut t, En.tracking_transfer_refused()).await;
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn mortgage_overview_has_no_invented_terms_and_closing_points_to_value_history() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut row = account();
			row["kind"] = json!("mortgage");
			row["balanceSource"] = json!("valuations");
			row["onBudget"] = json!(false);
			row["balanceMinor"] = json!(-100000);
			let route = Accounts::for_account("home", Some("a".into()));
			let (mut t, nav) = screen(&mut api, route.clone(), json!([row])).await;
			wait_for(&mut t, En.tracking_loan_title()).await;
			wait_for(&mut t, En.tracking_terms()).await;
			api.expect(
				"account/listValuations",
				Some("test-token"),
				json!({"accountId":"a"}),
			)
			.await
			.reply(json!([]));
			wait_for(&mut t, En.tracking_opening()).await;
			press(&mut t, &button(En.tracking_settings())).await;
			wait_for(&mut t, En.tracking_close_value()).await;
			absent(&t, &button("Move the balance"));
			press(&mut t, &button(En.tracking_history())).await;
			assert_eq!(nav.current(), route.into());
		})
		.await;
}

#[tokio::test]
async fn populated_list_opens_add_and_account_settings_from_their_controls() {
	LocalSet::new()
		.run_until(async {
			for (label, sheet) in [
				("Add account", "new-account"),
				("Settings for Daily", "account:a"),
			] {
				let mut api = Fixture::new().await;
				let (mut t, nav) =
					screen(&mut api, Accounts::new("home"), json!([account()])).await;
				wait_for(&mut t, "Accounts").await;
				press(&mut t, &button(label)).await;
				assert_eq!(
					nav.current(),
					Accounts::new("home").with_sheet(sheet).into()
				);
				wait_for_widget(&mut t, &Finder::test_id("register-account-sheet")).await;
			}
		})
		.await;
}
