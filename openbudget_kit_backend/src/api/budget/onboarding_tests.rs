//! The same typed requests as household setup, against the real HTTP router.
use super::BackendState;
use openbudget_api::{
	AccountBalanceSource, AccountKind, AllocationInput, Client, CreateAccount, CreateEntity,
	CreateEnvelope, EntityKind, EnvelopeGoalKind, Environment,
};

// The full debug router future exceeds the default test thread stack.
fn exercise(scenario: impl Future<Output = ()> + Send + 'static) {
	std::thread::Builder::new()
		.stack_size(8 * 1024 * 1024)
		.spawn(move || {
			tokio::runtime::Builder::new_current_thread()
				.enable_all()
				.build()
				.unwrap()
				.block_on(scenario)
		})
		.unwrap()
		.join()
		.unwrap()
}

const MONTH: i32 = 202612;

async fn household() -> (Client, String, String) {
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let origin = format!("http://{}", listener.local_addr().unwrap());
	let state = BackendState::new(
		openbudget_db::open_in_memory().await.unwrap(),
		&origin,
		b"budget-onboarding-test-key",
		None,
	)
	.unwrap();
	let auth = crate::api::auth::register_email_password(
		&state,
		"onboarding@example.test",
		"TestPassword123!",
		&leptoskit_auth::RequestInfo::default(),
	)
	.await
	.unwrap();
	let token = auth.token;
	let app = crate::api::router::<()>(state);
	tokio::spawn(async move {
		axum::serve(listener, app).await.unwrap();
	});
	let client = Client::new(Environment::Dev, Some(&origin)).unwrap();
	let entity = client
		.create_entity(
			&token,
			&CreateEntity {
				name: "Demo household",
				kind: EntityKind::Individual,
				country_code: "GB",
				base_currency_code: "GBP",
				time_zone: "Europe/London",
				fiscal_year_end_month: None,
				fiscal_year_end_day: None,
				linked_personal_entity_id: None,
				tax_countries: &[],
			},
		)
		.await
		.unwrap()
		.id
		.unwrap();
	client
		.create_account(
			&token,
			&CreateAccount {
				entity_id: &entity,
				name: "Current",
				kind: AccountKind::Checking,
				currency_code: "GBP",
				balance_source: Some(AccountBalanceSource::Transactions),
				on_budget: Some(true),
				opening_balance_minor: Some(100_000),
				opening_date: Some("2026-12-01"),
				institution_id: None,
				note: None,
			},
		)
		.await
		.unwrap();
	(client, token, entity)
}

#[test]
fn household_month_loads_before_any_categories() {
	exercise(async {
		let (client, token, entity) = household().await;
		let plan = client.budget_month(&token, &entity, MONTH).await.unwrap();
		assert_eq!(plan.currency_code, "GBP");
		assert_eq!(plan.summary.month, MONTH);
		assert_eq!(plan.summary.ready_to_assign_minor, 100_000);
		assert_eq!(plan.summary.income_minor, 100_000);
		assert!(plan.envelopes.is_empty());
	});
}

#[test]
fn first_starter_category_loads_with_its_goal_and_allocation() {
	exercise(async {
		let (client, token, entity) = household().await;
		let group = client
			.create_category(&token, &entity, "Bills")
			.await
			.unwrap()
			.id
			.unwrap();
		let category = client
			.create_envelope(
				&token,
				&CreateEnvelope {
					category_id: &group,
					name: "Rent or mortgage",
					note: None,
					tax_category_code: None,
				},
			)
			.await
			.unwrap();
		assert_eq!(category.entity_id, entity);
		let id = category.id.unwrap();
		client
			.upsert_envelope_goal(&token, &id, EnvelopeGoalKind::MonthlyFunding, 60_000, None)
			.await
			.unwrap();
		let updated = client
			.set_allocations(
				&token,
				&entity,
				MONTH,
				&[AllocationInput {
					envelope_id: id,
					allocated_minor: 40_000,
				}],
			)
			.await
			.unwrap();
		let loaded = client.budget_month(&token, &entity, MONTH).await.unwrap();
		for plan in [updated, loaded] {
			assert_eq!(plan.summary.ready_to_assign_minor, 60_000);
			assert_eq!(plan.envelopes.len(), 1);
			assert_eq!(plan.envelopes[0].envelope.category_id, group);
			assert_eq!(plan.envelopes[0].goal_underfunded_minor, 20_000);
		}
	});
}

#[test]
fn an_explicit_budget_must_match_the_selected_group() {
	exercise(async {
		let (client, token, entity) = household().await;
		let group = client
			.create_category(&token, &entity, "Bills")
			.await
			.unwrap()
			.id
			.unwrap();
		let args = serde_json::json!({
			"categoryId": group,
			"entityId": uuid::Uuid::new_v4(),
			"name": "Wrong budget",
		});
		let result = client
			.call::<_, openbudget_api::Envelope>("envelope", "create", &args, Some(&token))
			.await;
		assert!(matches!(
			result,
			Err(openbudget_api::Error::Server {
				status: 400,
				exception: Some(openbudget_api::ServerException::Validation)
			})
		));
		assert!(
			client
				.budget_month(&token, &entity, MONTH)
				.await
				.unwrap()
				.envelopes
				.is_empty()
		);
	});
}

#[test]
fn a_valued_account_keeps_one_value_a_day_and_its_balance_follows_the_latest() {
	exercise(async {
		let (client, token, entity) = household().await;
		let home = client
			.create_account(
				&token,
				&CreateAccount {
					entity_id: &entity,
					name: "Home",
					kind: AccountKind::Property,
					currency_code: "GBP",
					balance_source: Some(AccountBalanceSource::Valuations),
					on_budget: Some(false),
					opening_balance_minor: None,
					opening_date: None,
					institution_id: None,
					note: None,
				},
			)
			.await
			.unwrap()
			.account
			.id
			.unwrap();
		let balance = async |client: &Client| {
			client
				.account_balances(&token, &home)
				.await
				.unwrap()
				.balance_minor
		};

		client
			.set_valuation(&token, &home, "2026-12-10", 30_000_000, None)
			.await
			.unwrap();
		// A second value for the same day corrects the first.
		let corrected = client
			.set_valuation(&token, &home, "2026-12-10", 31_000_000, Some("survey"))
			.await
			.unwrap();
		let rows = client.list_valuations(&token, &home).await.unwrap();
		assert_eq!(rows.len(), 1);
		assert_eq!(rows[0].id, corrected.id);
		assert_eq!(rows[0].value_minor, 31_000_000);
		assert_eq!(balance(&client).await, 31_000_000);

		// An earlier value is history; the balance stays on the latest day.
		let earlier = client
			.set_valuation(&token, &home, "2026-11-01", 20_000_000, None)
			.await
			.unwrap();
		assert_eq!(client.list_valuations(&token, &home).await.unwrap().len(), 2);
		assert_eq!(balance(&client).await, 31_000_000);

		// Removing the latest value falls back to the one before it, then to nothing.
		client.delete_valuation(&token, &corrected.id).await.unwrap();
		assert_eq!(balance(&client).await, 20_000_000);
		client.delete_valuation(&token, &earlier.id).await.unwrap();
		assert_eq!(balance(&client).await, 0);
	});
}
