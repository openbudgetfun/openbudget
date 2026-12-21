//! Separate server states and real commits in the disposable history cluster.
use super::*;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;
use tokio::sync::Notify;

async fn database() -> Db {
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

async fn instance() -> BackendState {
	BackendState::new_with_providers(
		database().await,
		"https://app.openbudget.test",
		b"synthetic-reports-test-signing-key",
		None,
		|key| match key {
			"CURRENCY_API_KEY" => Some("key".into()),
			"CURRENCY_API_BASE_URL" => Some("https://example.test/v3/".into()),
			_ => None,
		},
	)
	.unwrap()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn a_valuation_committed_between_fact_queries_is_visible_only_to_the_next_report() {
	let state = instance().await;
	let user = user(&state.db).await;
	let e = entity(&state.db, user, 0).await;
	let writer = Book {
		state: instance().await,
		user,
		e: e.clone(),
	};
	let b = Book { state, user, e };
	let cash = b.cash("USD", 0).await;
	b.movement(&cash, "2023-12-31", 100).await;
	let house = worth_tests::property(&b, "USD", 0).await;
	b.value(&house, "2023-12-01", 100000).await;
	let read = || worth_tests::history(&b, "2024-01-05", "2024-01-06", "day");
	let start = Arc::new(Notify::new());
	let committed = Arc::new(Notify::new());
	let signal = (start.clone(), Some(committed.clone()));
	let write = tokio::spawn(async move {
		start.notified().await;
		writer.value(&house, "2024-01-05", 999999).await;
		committed.notify_one();
	});
	let first = tokio::time::timeout(
		std::time::Duration::from_secs(30),
		WRITER.scope(signal, read()),
	)
	.await
	.unwrap();
	write.await.unwrap();
	assert_eq!(values(&first, "netWorthMinor"), json!([100100, 100100]));
	assert_eq!(
		values(&read().await, "netWorthMinor"),
		json!([1000099, 1000099])
	);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn backfill_claim_is_shared_across_instances() {
	let (a, b) = (instance().await, instance().await);
	fx_tests::one_fetch(&a, &b).await;
}

#[derive(Default)]
struct Count(AtomicUsize);
impl provider::Source for Count {
	async fn fetch(&self, _url: url::Url) -> Result<String> {
		self.0.fetch_add(1, Ordering::SeqCst);
		Ok(r#"{"data":{"GBP":"0.8"}}"#.into())
	}
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
#[ignore]
async fn forced_and_hourly_refresh_share_one_window_across_instances() {
	let (a, b) = (instance().await, instance().await);
	let source = Count::default();
	let first = fx::handle(&a, "refresh", &Value::Null, now(), &source)
		.await
		.unwrap();
	provider::scheduled(&b, &source, None, now() + Duration::minutes(5))
		.await
		.unwrap();
	assert_eq!(
		fx::handle(
			&b,
			"refresh",
			&Value::Null,
			now() + Duration::seconds(599),
			&source
		)
		.await
		.unwrap(),
		first
	);
	assert_eq!(source.0.load(Ordering::SeqCst), 1);
	provider::scheduled(&b, &source, None, now() + Duration::minutes(10))
		.await
		.unwrap();
	assert_eq!(source.0.load(Ordering::SeqCst), 2);

	// The date lock changes at midnight. A second process must still observe
	// the first attempt while it is waiting for the upstream response.
	let late = now() + Duration::hours(12) - Duration::seconds(1);
	let paused = fx_tests::Paused::default();
	let first = provider::scheduled(&a, &paused, None, late);
	let other = async {
		paused.entered.notified().await;
		fx::handle(
			&b,
			"refresh",
			&Value::Null,
			late + Duration::seconds(1),
			&source,
		)
		.await
		.unwrap();
		assert_eq!(source.0.load(Ordering::SeqCst), 2);
		paused.release.notify_one();
	};
	tokio::time::timeout(std::time::Duration::from_secs(15), async {
		let (result, ()) = tokio::join!(first, other);
		result.unwrap();
	})
	.await
	.unwrap();
}

#[tokio::test]
#[ignore]
async fn authenticated_report_routes_on_postgres() {
	wire_round_trip(instance().await).await;
}

#[tokio::test]
#[ignore]
async fn postgres_numeric_sum_is_validated_before_narrowing() {
	let state = instance().await;
	let user = user(&state.db).await;
	let e = entity(&state.db, user, 0).await;
	plan_tests::overflowing_import(Book { state, user, e }).await;
}
