use openbudget_widgets::SOURCES;
use openbudget_widgets::server;
use openbudget_widgets::server::STARTERS;

use super::*;

async fn read(home: &Home, queries: Value, settings: Value, chosen: Value) -> Value {
	let spec = json!({"title": "All", "source": "Hello", "queries": queries, "settings": settings});
	home.ok(
		"/widget/getFigures",
		json!({"entityId": home.budget(), "spec": spec, "settings": chosen}),
	)
	.await
}

#[test]
fn every_source_gives_the_budgets_own_figures() {
	big_stack(async || {
		let home = Home::new().await;
		let (rent, food, trips) = (home.id("Rent"), home.id("Food"), home.id("Trips"));
		let (current, card, euros) = (home.id("Current"), home.id("Card"), home.id("Euros"));

		let first = read(
			&home,
			json!({
				"month": {"from": "budget"},
				"pots": {"from": "envelopes"},
				"over": {"from": "envelopes", "show": "overspent"},
				"groups": {"from": "groups"},
				"accounts": {"from": "accounts"},
				"shops": {"from": "spending", "by": "payee", "months": 2},
			}),
			json!([]),
			json!({}),
		)
		.await;
		assert_eq!(first["currencyCode"], "GBP");
		assert_eq!(first["canEdit"], true);
		let data = &first["data"];
		assert_eq!(
			data["month"],
			json!({
				"month": "2026-06-01", "today": "2026-06-15", "daysLeft": 16, "days": 30,
				// 1,000 and 2,000 came in, 100 was given in May and 1,200 in
				// June, and 12.50 on the card is in no envelope.
				"readyToAssign": 1687.5, "income": 2000.0, "spent": 1162.75, "assigned": 1200.0,
				"available": 49.75, "overspent": 50.25,
			})
		);
		let pot = |id: &str, name: &str, group: &str, assigned: f64, spent: f64, available: f64| {
			json!({
				"id": id, "name": name, "group": group, "assigned": assigned, "spent": spent, "available": available,
				"carried": 0.0, "goal": null, "goalKind": null, "goalDate": null, "needed": 0.0,
			})
		};
		let over = pot(food, "Food", "House", 300.0, 350.25, -50.25);
		assert_eq!(
			data["pots"],
			json!([
				pot(rent, "Rent", "House", 800.0, 800.0, 0.0),
				over,
				pot(trips, "Trips", "Fun", 100.0, 0.0, 100.0)
			])
		);
		assert_eq!(data["over"], json!([over]));
		assert_eq!(
			data["groups"],
			json!([
				{"id": home.id("House"), "name": "House", "assigned": 1100.0, "spent": 1150.25, "available": -50.25, "envelopes": 2},
				{"id": home.id("Fun"), "name": "Fun", "assigned": 100.0, "spent": 0.0, "available": 100.0, "envelopes": 1},
			])
		);
		assert_eq!(
			data["accounts"],
			json!([
				{"id": current, "name": "Current", "kind": "Current account", "balance": 1749.75, "balanceText": "£1,749.75", "onBudget": true, "owed": false},
				{"id": card, "name": "Card", "kind": "Credit card", "balance": -12.5, "balanceText": "-£12.50", "onBudget": true, "owed": true},
				// Another currency is written out and never added up.
				{"id": euros, "name": "Euros", "kind": "Savings", "balance": null, "balanceText": "€200.00", "onBudget": false, "owed": false},
			])
		);
		let shops: Vec<(&str, f64, i64)> = data["shops"]
			.as_array()
			.unwrap()
			.iter()
			.map(|row| {
				(
					row["name"].as_str().unwrap(),
					row["spent"].as_f64().unwrap(),
					row["transactions"].as_i64().unwrap(),
				)
			})
			.collect();
		assert_eq!(
			shops,
			[
				("Landlord", 800.0, 1),
				("Corner shop", 450.25, 2),
				("Mystery", 12.5, 1)
			]
		);
		let shares: f64 = data["shops"]
			.as_array()
			.unwrap()
			.iter()
			.map(|row| row["share"].as_f64().unwrap())
			.sum();
		assert!((shares - 1.0).abs() < 1e-9);

		let pot_setting = json!([{"name": "pot", "label": "Which envelope?", "kind": "envelope"}]);
		let second = read(
			&home,
			json!({
				"days": {"from": "dailySpending", "days": 7, "envelope": "$pot"},
				"months": {"from": "months", "months": 3},
				"past": {"from": "envelopeMonths", "envelope": "$pot", "months": 2},
				"worth": {"from": "netWorth", "months": 2},
				"loose": {"from": "transactions", "show": "uncategorised"},
				"due": {"from": "upcoming", "days": 30},
			}),
			pot_setting.clone(),
			json!({"pot": food}),
		)
		.await;
		let data = &second["data"];
		assert_eq!(
			data["settings"],
			json!({"pot": {"id": food, "name": "Food"}})
		);
		let days = data["days"].as_array().unwrap();
		assert_eq!(
			(days.len(), &days[0]["date"], &days[6]["date"]),
			(7, &json!("2026-06-09"), &json!("2026-06-15"))
		);
		assert_eq!(
			days[1],
			json!({"date": "2026-06-10", "weekday": 2, "spent": 350.25})
		);
		assert_eq!(
			days[3],
			json!({"date": "2026-06-12", "weekday": 4, "spent": 0.0}),
			"another envelope's spending"
		);
		assert_eq!(
			data["months"],
			json!([
				{"month": "2026-05-01", "income": 0.0, "spent": 100.0, "kept": -100.0, "assigned": 100.0},
				{"month": "2026-06-01", "income": 2000.0, "spent": 1162.75, "kept": 837.25, "assigned": 1200.0},
			])
		);
		assert_eq!(
			data["past"],
			json!([
				{"month": "2026-05-01", "assigned": 100.0, "spent": 100.0, "available": 0.0},
				{"month": "2026-06-01", "assigned": 300.0, "spent": 350.25, "available": -50.25},
			])
		);
		let loose = data["loose"].as_array().unwrap();
		assert_eq!(loose.len(), 1, "pay waits for no envelope: {loose:?}");
		assert_eq!(
			(
				&loose[0]["name"],
				&loose[0]["account"],
				&loose[0]["amount"],
				&loose[0]["envelope"],
				&loose[0]["date"]
			),
			(
				&json!("Mystery"),
				&json!("Card"),
				&json!(-12.5),
				&Value::Null,
				&json!("2026-06-12")
			)
		);
		let due: Vec<_> = data["due"]
			.as_array()
			.unwrap()
			.iter()
			.map(|row| {
				(
					&row["name"],
					&row["daysAway"],
					&row["amount"],
					&row["amountText"],
				)
			})
			.collect();
		assert_eq!(
			due,
			[
				(&json!("Club"), &json!(5), &Value::Null, &json!("-€10.00")),
				(
					&json!("Rent"),
					&json!(17),
					&json!(-800.0),
					&json!("-£800.00")
				)
			]
		);
		let worth = data["worth"].as_array().unwrap();
		assert_eq!(worth.len(), 2);
		assert_eq!(worth[1]["month"], "2026-06-01");
	});
}

/// A widget that moves money from one envelope to another shows nothing when
/// both start on the same one, and a savings tracker little on an envelope
/// that saves for nothing.
#[test]
fn settings_start_on_rows_that_make_sense_together() {
	big_stack(async || {
		let home = Home::new().await;
		let (rent, food, trips) = (home.id("Rent"), home.id("Food"), home.id("Trips"));
		let starts = async |settings: &Value, chosen: Value| -> Value {
			read(&home, json!({}), settings.clone(), chosen).await["settings"].clone()
		};
		let two = json!([
			{"name": "source", "label": "Take from", "kind": "envelope"},
			{"name": "target", "label": "Give to", "kind": "envelope"},
		]);
		assert_eq!(
			starts(&two, json!({})).await,
			json!({"source": rent, "target": food})
		);
		assert_eq!(
			starts(&two, json!({"target": rent})).await,
			json!({"source": food, "target": rent}),
			"a setting starts beside what the person chose for a later one"
		);
		assert_eq!(
			starts(&two, json!({"source": trips, "target": trips})).await,
			json!({"source": trips, "target": trips}),
			"what the person chose stands"
		);

		let saving =
			json!([{"name": "pot", "label": "Which?", "kind": "envelope", "default": "goal"}]);
		assert_eq!(starts(&saving, json!({})).await, json!({"pot": rent}));
		home.ok("/envelopeGoal/upsert", json!({"envelopeId": trips, "kind": "targetByDate", "amountMinor": 90_000, "targetDate": "2026-12-01"})).await;
		assert_eq!(starts(&saving, json!({})).await, json!({"pot": trips}));
		assert_eq!(
			starts(&saving, json!({"pot": food})).await,
			json!({"pot": food})
		);

		// Words to look for in the names, the first that is there.
		let named = |default: &str| json!([{"name": "pot", "label": "Which?", "kind": "envelope", "default": default}]);
		for (default, start) in [
			("groceries, FOOD", food),
			("holiday, trip, food", trips),
			("car", rent),
		] {
			assert_eq!(
				starts(&named(default), json!({})).await,
				json!({"pot": start})
			);
		}

		// Where a button would put money there, the person says which.
		let asks = async |default: &str, chosen: Value| -> (Value, Value) {
			let spec = json!({
				"title": "Add",
				"source": "<Button action=\"add_spending\" value={{account: settings.account.id, envelope: settings.pot.id, amount: 1, payee: \"Cafe\"}}>Add</Button>",
				"settings": [
					{"name": "account", "label": "Paid from", "kind": "account", "default": "current"},
					{"name": "pot", "label": "Which?", "kind": "envelope", "default": default},
				],
			});
			let read = home
				.ok(
					"/widget/getFigures",
					json!({"entityId": home.budget(), "spec": spec, "settings": chosen}),
				)
				.await;
			(read["settings"]["pot"].clone(), read["unanswered"].clone())
		};
		assert_eq!(asks("food", json!({})).await, (json!(food), json!([])));
		assert_eq!(asks("car", json!({})).await, (Value::Null, json!(["pot"])));
		assert_eq!(
			asks("car", json!({"pot": trips})).await,
			(json!(trips), json!([]))
		);

		for (kind, default) in [("envelope", json!(3)), ("account", json!(" "))] {
			let spec = json!({
				"title": "All",
				"source": "Hello",
				"settings": [{"name": "pot", "label": "Which?", "kind": kind, "default": default}],
			});
			let refused = home
				.refused(
					"/widget/getFigures",
					json!({"entityId": home.budget(), "spec": spec, "settings": {}}),
				)
				.await;
			assert!(refused.contains("`default`"), "{refused}");
		}
	});
}

/// Months before the budget began are not months in which nothing was spent,
/// or every average and every comparison would be wrong for a new budget.
#[test]
fn months_before_the_budget_began_are_left_out() {
	big_stack(async || {
		let home = Home::new().await;
		let settings = json!([{"name": "pot", "label": "Which envelope?", "kind": "envelope"}]);
		let answer = read(
			&home,
			json!({
				"months": {"from": "months", "months": 12},
				"past": {"from": "envelopeMonths", "envelope": "$pot", "months": 12},
				"worth": {"from": "netWorth", "months": 12},
				"pots": {"from": "spending", "by": "envelope", "months": 12},
				"april": {"from": "budget", "back": 2},
			}),
			settings,
			json!({"pot": home.id("Food")}),
		)
		.await;
		let data = &answer["data"];
		let months = |name: &str| -> Vec<&str> {
			let rows = data[name].as_array().unwrap();
			rows.iter()
				.filter_map(|row| row["month"].as_str())
				.collect()
		};
		assert_eq!(months("months"), ["2026-05-01", "2026-06-01"]);
		assert_eq!(months("past"), months("months"));
		// The accounts were added in April with what was in them, which nobody
		// earned then.
		assert_eq!(
			(&data["april"]["month"], &data["april"]["income"]),
			(&json!("2026-04-01"), &json!(0.0))
		);
		// The accounts held money from April.
		assert_eq!(months("worth"), ["2026-04-01", "2026-05-01", "2026-06-01"]);
		let pots = data["pots"].as_array().unwrap();
		let food = pots.iter().find(|row| row["name"] == "Food").unwrap();
		// May was the only full month. June is still under way.
		assert_eq!(
			(&food["spent"], &food["monthly"]),
			(&json!(450.25), &json!(100.0))
		);

		// One that began today has this month and no other.
		let home = Home::empty().await;
		let answer = read(
			&home,
			json!({"months": {"from": "months"}}),
			json!([]),
			json!({}),
		)
		.await;
		assert_eq!(answer["data"]["months"].as_array().unwrap().len(), 1);
	});
}

/// The guide tells an AI what each source gives, so what it gives has to be
/// exactly that.
#[test]
fn every_row_has_the_fields_the_guide_promises() {
	big_stack(async || {
		let home = Home::new().await;
		home.ok("/envelopeGoal/upsert", json!({"envelopeId": home.id("Trips"), "kind": "targetByDate", "amountMinor": 90_000, "targetDate": "2026-12-01"})).await;
		for source in SOURCES {
			let mut query = json!({"from": source.name});
			if source.name == "spending" {
				query["by"] = json!("envelope");
			}
			if source.name == "envelopeMonths" {
				query["envelope"] = json!("$pot");
			}
			let settings = json!([{"name": "pot", "label": "Which?", "kind": "envelope"}]);
			let answer = read(&home, json!({"rows": query}), settings, json!({})).await;
			let rows = &answer["data"]["rows"];
			assert_eq!(rows.is_array(), source.list, "{}", source.name);
			let rows: Vec<&Value> = rows
				.as_array()
				.map_or_else(|| vec![rows], |rows| rows.iter().collect());
			assert!(!rows.is_empty(), "{}", source.name);
			for row in rows {
				let row = row.as_object().unwrap();
				let mut promised: Vec<&str> =
					source.fields.iter().map(|field| field.name).collect();
				promised.sort_unstable();
				let mut given: Vec<&str> = row.keys().map(String::as_str).collect();
				given.sort_unstable();
				assert_eq!(given, promised, "{}", source.name);
				for field in source.fields {
					assert!(
						field.maybe || !row[field.name].is_null(),
						"{}.{} is null",
						source.name,
						field.name
					);
				}
			}
		}
	});
}

#[test]
fn every_starter_draws_on_a_real_budget_and_on_an_empty_one() {
	big_stack(async || {
		for home in [Home::new().await, Home::empty().await] {
			for starter in STARTERS {
				let spec = starter.spec();
				let answer = home
					.ok(
						"/widget/getFigures",
						json!({"entityId": home.budget(), "spec": spec}),
					)
					.await;
				if !answer["missing"].is_null() {
					// The app asks for an envelope or an account instead.
					assert_eq!(home.ids.len(), 0, "{}", starter.slug);
					continue;
				}
				let broken =
					server::check_against(&spec, answer["data"].as_object().unwrap(), "GBP");
				assert_eq!(broken, 0, "{} {}", starter.slug, answer["data"]);
			}
		}
	});
}

#[test]
fn a_choice_that_is_not_in_the_budget_is_never_read() {
	big_stack(async || {
		let home = Home::new().await;
		let member = &home.world.member.0;
		let own = json!({"name": "Private", "kind": "individual", "countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London"});
		let other = home.ok_as(member, "/entity/create", own).await["id"].clone();
		let group = home
			.ok_as(
				member,
				"/category/create",
				json!({"entityId": other, "name": "Secret"}),
			)
			.await;
		let args = json!({"entityId": other, "categoryId": group["id"], "name": "Hidden pot"});
		let theirs = home.ok_as(member, "/envelope/create", args).await["id"].clone();

		let settings = json!([{"name": "pot", "label": "Which?", "kind": "envelope"}]);
		let queries = json!({"pot": {"from": "envelopes", "envelope": "$pot"}, "past": {"from": "envelopeMonths", "envelope": "$pot"}});
		for chosen in [
			theirs,
			json!("not an id"),
			json!(7),
			json!({"id": 1}),
			Value::Null,
		] {
			let answer = read(
				&home,
				queries.clone(),
				settings.clone(),
				json!({"pot": chosen}),
			)
			.await;
			assert_eq!(answer["data"]["settings"]["pot"]["name"], "Rent");
			assert_eq!(answer["data"]["pot"].as_array().unwrap().len(), 1);
			assert!(!answer.to_string().contains("Hidden pot"));
		}

		// Nor can anyone read a budget they are not in.
		let spec =
			json!({"title": "All", "source": "Hi", "queries": {"month": {"from": "budget"}}});
		home.refused(
			"/widget/getFigures",
			json!({"entityId": other, "spec": spec}),
		)
		.await;
	});
}

#[test]
fn a_query_that_is_not_on_the_list_is_refused() {
	big_stack(async || {
		let home = Home::new().await;
		for query in [
			json!({"from": "users"}),
			json!({"from": "transactions", "entityId": home.budget()}),
			json!({"from": "transactions", "days": 100_000}),
			json!({"from": "envelopes", "envelope": home.id("Food")}),
			json!({"from": "envelopes", "envelope": "$account"}),
			json!({"from": "spending", "by": "payee' OR 1=1"}),
		] {
			let settings = json!([{"name": "account", "label": "Which?", "kind": "account"}]);
			let spec = json!({"title": "All", "source": "Hi", "queries": {"rows": query}, "settings": settings});
			home.refused(
				"/widget/getFigures",
				json!({"entityId": home.budget(), "spec": spec}),
			)
			.await;
			home.refused(
				"/widget/save",
				json!({"entityId": home.budget(), "spec": spec}),
			)
			.await;
		}
	});
}
