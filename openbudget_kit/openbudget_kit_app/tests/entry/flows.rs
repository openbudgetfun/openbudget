use std::io::BufRead;
use std::io::BufReader;
use std::io::Read;
use std::io::Write;
use std::net::TcpListener;
use std::time::Duration;

use leptoskit::native::NativeKind;
use leptoskit::native::Role;
use leptoskit::remember::ScreenState;
use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_serverpod_client::Client;
use openbudget_serverpod_client::Environment;
use reactive_graph::owner::Owner;
use serde_json::Value;
use serde_json::json;

use crate::routes::Books;
use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::session;

fn credentials() -> Value {
	json!({"authStrategy":"jwt", "token":"fixture-token", "authUserId":"user", "scopeNames":[]})
}

fn entity(id: &str, name: &str) -> Value {
	json!({
		"id": id, "name": name, "ownerId":"user", "kind":"individual",
		"countryCode":"GB", "baseCurrencyCode":"GBP", "timeZone":"Europe/London",
		"accountingMode":"envelope", "fiscalYearEndMonth":12, "fiscalYearEndDay":31,
		"includeInNetWorth":true, "sortOrder":0, "createdAt":"now", "updatedAt":"now"
	})
}

/// A loopback fixture that checks what the route actually submits.
fn fixture(
	exchanges: Vec<(&'static str, Value, &'static str, Value)>,
) -> (session::Session, std::thread::JoinHandle<()>) {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let url = format!("http://{}/api", listener.local_addr().unwrap());
	let session = session::Session::new(Client::new(Environment::Dev, Some(&url)).unwrap());
	let server = std::thread::spawn(move || {
		for (path, expected, status, response) in exchanges {
			let (mut socket, _) = listener.accept().unwrap();
			socket
				.set_read_timeout(Some(Duration::from_secs(5)))
				.unwrap();
			let mut reader = BufReader::new(&socket);
			let mut request = String::new();
			reader.read_line(&mut request).unwrap();
			assert_eq!(request.trim_end(), format!("POST /api/{path} HTTP/1.1"));

			let mut length = 0;
			loop {
				let mut header = String::new();
				assert!(reader.read_line(&mut header).unwrap() > 0);
				if header == "\r\n" {
					break;
				}
				if let Some((name, value)) = header.split_once(':')
					&& name.eq_ignore_ascii_case("content-length")
				{
					length = value.trim().parse().unwrap();
				}
			}
			let mut body = vec![0; length];
			reader.read_exact(&mut body).unwrap();
			assert_eq!(serde_json::from_slice::<Value>(&body).unwrap(), expected);

			let response = response.to_string();
			write!(
				socket,
				"HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{response}",
				response.len()
			)
			.unwrap();
		}
	});
	(session, server)
}

fn mount(navigation: Navigation, session: session::Session) -> WidgetTester {
	let owner = Owner::new();
	let screen = owner.with(ScreenState::new);
	WidgetTester::new(
		move || {
			owner.with(|| {
				screen.provide();
				session::install(Ok(session.clone()));
				screen.build(|| crate::navigation::render(&navigation))
			})
		},
		390.0,
		844.0,
	)
	.unwrap()
}

fn button(name: &str) -> Finder {
	Finder::aria_role(Role::Button, name)
}

fn assert_pending(tester: &mut WidgetTester, name: &str) {
	let pending = button(name);
	tester.get(&pending).unwrap();
	assert!(tester.tap(&pending).is_err(), "{name} must be disabled");
}

/// Gives the loopback response time to settle, then checks the committed frame.
async fn wait_for(tester: &mut WidgetTester, finder: &Finder) {
	tokio::time::timeout(Duration::from_secs(5), async {
		while tester.query(finder).unwrap().is_none() {
			tokio::time::sleep(Duration::from_millis(10)).await;
			tester.pump();
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{finder:?} did not appear\n{}", tester.describe()));
}

#[tokio::test(flavor = "current_thread")]
async fn login_reports_failure_and_accepts_retry() {
	let details = json!({"email":"kit@example.test", "password":"fixture-password"});
	let (session, server) = fixture(vec![
		(
			"emailIdp/login",
			details.clone(),
			"400 Bad Request",
			Value::Null,
		),
		("emailIdp/login", details, "200 OK", credentials()),
		(
			"entity/list",
			json!({"includeArchived":null}),
			"200 OK",
			json!([]),
		),
	]);
	tokio::task::LocalSet::new()
		.run_until(async {
			let mut tester = mount(Navigation::new(Route::Login), session);
			tester
				.enter_text(&Finder::label("Email"), "kit@example.test")
				.unwrap();
			tester
				.enter_text(&Finder::label("Password"), "fixture-password")
				.unwrap();
			tester.tap(&button("Sign in")).unwrap();
			assert_pending(&mut tester, "Signing in…");
			wait_for(
				&mut tester,
				&Finder::text("Could not sign in. Check your details and try again."),
			)
			.await;
			tester.tap(&button("Sign in")).unwrap();
			wait_for(&mut tester, &Finder::text("No entities yet.")).await;
		})
		.await;
	server.join().unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn protected_book_links_resume_only_for_the_authorized_entity() {
	const DETAIL: &str = "/budgets/studio/books/journals/draft-1";
	const BANK: &str = "/budgets/studio/books/journals/new/bank";
	const MANUAL: &str = "/budgets/studio/books/journals/new/manual";

	for (path, entity_response, expected_request, destination, message) in [
		(
			DETAIL,
			entity("studio", "Studio"),
			(
				"ledger/listJournals",
				json!({"entityId":"studio","limit":100,"cursor":null}),
			),
			DETAIL,
			"Journal not found in this entity.",
		),
		(
			BANK,
			entity("studio", "Studio"),
			("account/list", json!({"entityId":"studio"})),
			BANK,
			"Add a checking, savings or credit card account before importing bank transactions.",
		),
		(
			DETAIL,
			entity("household", "Household"),
			("entity/list", json!({"includeArchived":null})),
			"/",
			"No entities yet.",
		),
		(
			MANUAL,
			entity("household", "Household"),
			("entity/list", json!({"includeArchived":null})),
			"/",
			"No entities yet.",
		),
	] {
		let (session, server) = fixture(vec![
			(
				"emailIdp/login",
				json!({"email":"kit@example.test", "password":"fixture-password"}),
				"200 OK",
				credentials(),
			),
			(
				"entity/get",
				json!({"entityId":"studio"}),
				"200 OK",
				entity_response,
			),
			(expected_request.0, expected_request.1, "200 OK", json!([])),
		]);
		let navigation = Navigation::new(Route::parse(path).unwrap());

		tokio::task::LocalSet::new()
			.run_until(async {
				let mut tester = mount(navigation.clone(), session);
				tester.get_by_role(Role::Heading, "Sign in").unwrap();
				assert_eq!(navigation.current().href().as_str(), path);
				tester
					.enter_text(&Finder::label("Email"), "kit@example.test")
					.unwrap();
				tester
					.enter_text(&Finder::label("Password"), "fixture-password")
					.unwrap();
				tester.tap(&button("Sign in")).unwrap();
				wait_for(&mut tester, &Finder::text(message)).await;
				assert_eq!(navigation.current().href().as_str(), destination);
				assert!(!navigation.back());

				if path == BANK {
					tester.tap(&button("Back")).unwrap();
					assert_eq!(
						navigation.current().href().as_str(),
						"/budgets/studio/books/journals/new"
					);
					assert!(!navigation.back());
				}
			})
			.await;
		server.join().unwrap();
	}
}

#[tokio::test(flavor = "current_thread")]
async fn register_create_and_choose_the_right_entity() {
	let home = entity("home", "Household budget");
	let studio = entity("studio", "A studio with a long business name");
	let (session, server) = fixture(vec![
		(
			"emailIdp/startRegistration",
			json!({"email":"kit@example.test"}),
			"200 OK",
			json!("request"),
		),
		(
			"emailIdp/verifyRegistrationCode",
			json!({"accountRequestId":"request", "verificationCode":"004321"}),
			"200 OK",
			json!("registration"),
		),
		(
			"emailIdp/finishRegistration",
			json!({"registrationToken":"registration", "password":"fixture-password"}),
			"200 OK",
			credentials(),
		),
		(
			"entity/list",
			json!({"includeArchived":null}),
			"200 OK",
			json!([home]),
		),
		(
			"entity/create",
			json!({"name":"A studio with a long business name", "kind":"individual", "countryCode":"GB", "baseCurrencyCode":"GBP", "timeZone":"Europe/London", "fiscalYearEndMonth":null, "fiscalYearEndDay":null, "linkedPersonalEntityId":null}),
			"200 OK",
			studio.clone(),
		),
		(
			"entity/list",
			json!({"includeArchived":null}),
			"200 OK",
			json!([home, studio]),
		),
	]);
	tokio::task::LocalSet::new()
		.run_until(async {
			let navigation = Navigation::new(Route::Register);
			let mut tester = mount(navigation.clone(), session);
			tester.resize(390.0, 400.0).unwrap();
			for (label, kind, value) in [
				("Email", NativeKind::TextInput, "kit@example.test"),
				("Verification code", NativeKind::TextInput, "004321"),
				("Password", NativeKind::PasswordInput, "fixture-password"),
			] {
				let field = Finder::label(label);
				wait_for(&mut tester, &field).await;
				tester.get_by_text(label).unwrap();
				let editor = tester.get(&field).unwrap();
				assert_eq!(editor.kind, kind);
				assert_eq!(editor.frame.height, 44.0);
				tester.enter_text(&field, value).unwrap();
				tester.tap(&button("Continue")).unwrap();
				assert_pending(&mut tester, "Please wait…");
			}

			tester.resize(390.0, 844.0).unwrap();
			wait_for(&mut tester, &button("Books for Household budget")).await;
			tester.tap(&button("Create entity")).unwrap();
			for label in ["Name", "Country code", "Currency code", "Time zone"] {
				tester.get_by_text(label).unwrap();
				let editor = tester.get_by_label(label).unwrap();
				assert_eq!(editor.kind, NativeKind::TextInput);
				assert_eq!(editor.frame.height, 44.0);
			}

			let create = tester.get(&button("Create")).unwrap().frame;
			tester.resize(390.0, 400.0).unwrap();
			{
				let surface = tester.surface();
				let [viewport] = surface.children(surface.root().unwrap()) else {
					panic!("expected one create entity viewport");
				};
				assert_eq!(surface.kind(*viewport), NativeKind::ScrollView);
				let frame = surface.frame(*viewport).unwrap();
				assert_eq!((frame.width, frame.height), (390.0, 400.0));
				let [form] = surface.children(*viewport) else {
					panic!("expected one create entity form");
				};
				let content_bottom = surface.frame(*form).unwrap().height;
				let create_bottom = create.y + create.height;
				assert!(400.0 < create_bottom && create_bottom <= content_bottom);
			}
			tester.resize(390.0, 844.0).unwrap();
			tester.tap(&button("Create")).unwrap();
			tester.get_by_text("Enter a name.").unwrap();
			tester
				.enter_text(&Finder::label("Name"), "A studio with a long business name")
				.unwrap();
			tester.tap(&button("Create")).unwrap();
			assert_pending(&mut tester, "Creating…");

			let books = button("Books for A studio with a long business name");
			wait_for(&mut tester, &books).await;
			let home_books = tester.get(&button("Books for Household budget")).unwrap();
			let studio_name = tester
				.get_by_role(Role::Heading, "A studio with a long business name")
				.unwrap();
			let studio_books = tester.get(&books).unwrap();
			assert!(home_books.frame.y + home_books.frame.height <= studio_name.frame.y);
			assert!(studio_name.frame.y + studio_name.frame.height <= studio_books.frame.y);
			tester.tap(&books).unwrap();
			assert_eq!(
				navigation.current(),
				Route::Books(Books {
					entity_id: "studio".into()
				})
			);
		})
		.await;
	server.join().unwrap();
}
