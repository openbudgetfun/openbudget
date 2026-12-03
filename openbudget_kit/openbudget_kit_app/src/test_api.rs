//! A stub Serverpod for screen tests: each request waits for the test to
//! answer it, so a test sees exactly what a screen sends and when.

use std::time::Duration;

use leptoskit::native::Role;
use leptoskit::remember::ScreenState;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_serverpod_client::AuthSuccess;
use openbudget_serverpod_client::Client;
use openbudget_serverpod_client::Environment;
use reactive_graph::owner::Owner;
use serde_json::Value;
use serde_json::json;
use tokio::io::AsyncBufReadExt;
use tokio::io::AsyncReadExt;
use tokio::io::AsyncWriteExt;
use tokio::io::BufReader;
use tokio::net::TcpListener;
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tokio::sync::oneshot;

use crate::routes::Navigation;
use crate::routes::Route;
use crate::services::session::Session;
use crate::services::session::{self};

pub(crate) const WAIT: Duration = Duration::from_secs(3);

pub(crate) struct Request {
	pub(crate) path: String,
	pub(crate) token: Option<String>,
	pub(crate) body: Value,
	pub(crate) response: oneshot::Sender<(u16, Value)>,
}

impl Request {
	pub(crate) fn reply(self, body: Value) {
		let _ = self.response.send((200, body));
	}

	pub(crate) fn fail(self, status: u16, body: Value) {
		let _ = self.response.send((status, body));
	}

	/// Closes the connection without an answer, as a dropped network does.
	pub(crate) fn hang_up(self) {
		drop(self.response);
	}
}

pub(crate) struct Fixture {
	pub(crate) session: Session,
	pub(crate) requests: mpsc::UnboundedReceiver<Request>,
	pub(crate) server: tokio::task::JoinHandle<()>,
}

impl Drop for Fixture {
	fn drop(&mut self) {
		self.server.abort();
	}
}

impl Fixture {
	/// A stub server and a session signed in as `test-user`.
	pub(crate) async fn new() -> Self {
		let fixture = Self::signed_out().await;
		fixture.session.sign_in(credentials("test-token"));
		fixture
	}

	/// A stub server and a session nobody has signed in to.
	pub(crate) async fn signed_out() -> Self {
		let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
		let url = format!("http://{}/api", listener.local_addr().unwrap());
		let session = Session::new(Client::new(Environment::Dev, Some(&url)).unwrap());
		let (sender, requests) = mpsc::unbounded_channel();
		let server = tokio::spawn(async move {
			while let Ok((stream, _)) = listener.accept().await {
				tokio::spawn(serve(stream, sender.clone()));
			}
		});
		Self {
			session,
			requests,
			server,
		}
	}

	pub(crate) async fn next(&mut self) -> Request {
		tokio::time::timeout(WAIT, self.requests.recv())
			.await
			.expect("a request should arrive")
			.unwrap()
	}

	/// The next request, which must be this one exactly.
	pub(crate) async fn expect(&mut self, path: &str, token: Option<&str>, body: Value) -> Request {
		let request = self.next().await;
		assert_eq!(request.path, path);
		assert_eq!(request.token, token.map(|token| format!("Bearer {token}")));
		assert_eq!(request.body, body, "body of {path}");
		request
	}
}

impl Fixture {
	/// Asserts nothing more is sent.
	pub(crate) async fn quiet(&mut self) {
		if let Ok(Some(request)) =
			tokio::time::timeout(Duration::from_millis(80), self.requests.recv()).await
		{
			panic!("unexpected request to {}", request.path);
		}
	}
}

async fn serve(stream: TcpStream, sender: mpsc::UnboundedSender<Request>) {
	let mut stream = BufReader::new(stream);
	let mut line = String::new();
	if stream.read_line(&mut line).await.unwrap_or(0) == 0 {
		return;
	}
	let path = line
		.trim_end()
		.strip_prefix("POST /api/")
		.and_then(|path| path.strip_suffix(" HTTP/1.1"))
		.unwrap()
		.to_owned();
	let mut length = 0;
	let mut token = None;
	loop {
		line.clear();
		if stream.read_line(&mut line).await.unwrap_or(0) == 0 {
			return;
		}
		if line == "\r\n" {
			break;
		}
		let (name, value) = line.split_once(':').unwrap();
		if name.eq_ignore_ascii_case("content-length") {
			length = value.trim().parse().unwrap();
		}
		if name.eq_ignore_ascii_case("authorization") {
			token = Some(value.trim().to_owned());
		}
	}
	let mut body = vec![0; length];
	if stream.read_exact(&mut body).await.is_err() {
		return;
	}
	let (response, receive) = oneshot::channel();
	let request = Request {
		path,
		token,
		body: serde_json::from_slice(&body).unwrap(),
		response,
	};
	if sender.send(request).is_err() {
		return;
	}
	if let Ok((status, body)) = receive.await {
		let body = body.to_string();
		let reply = format!(
			"HTTP/1.1 {status} response\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
			body.len()
		);
		let _ = stream.write_all(reply.as_bytes()).await;
	}
}

pub(crate) fn credentials(token: &str) -> AuthSuccess {
	serde_json::from_value(auth(token)).unwrap()
}

pub(crate) fn auth(token: &str) -> Value {
	json!({
		"authStrategy": "jwt", "token": token, "refreshToken": "refresh-token",
		"authUserId": "test-user", "scopeNames": [],
	})
}

pub(crate) fn mount(session: Session, route: impl Into<Route>) -> (WidgetTester, Navigation) {
	let navigation = Navigation::new(route.into());
	let render = navigation.clone();
	let owner = Owner::new();
	let state = owner.with(ScreenState::new);
	let tester = WidgetTester::new(
		move || {
			owner.with(|| {
				state.provide();
				session::install(Ok(session.clone()));
				state.build(|| crate::navigation::render(&render))
			})
		},
		390.0,
		844.0,
	)
	.unwrap();
	(tester, navigation)
}

/// Waits until a control can be used: a change's Undo waits for the read
/// that follows it.
pub(crate) async fn wait_enabled(tester: &mut WidgetTester, finder: &Finder) {
	tokio::time::timeout(WAIT, async {
		loop {
			tester.pump();
			if tester
				.find_all(finder)
				.first()
				.is_some_and(|widget| widget.props.enabled != Some(false))
			{
				break;
			}
			tokio::time::sleep(Duration::from_millis(10)).await;
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{finder:?} did not become usable\n{}", tester.describe()));
}

pub(crate) async fn wait_gone(tester: &mut WidgetTester, finder: &Finder) {
	tokio::time::timeout(WAIT, async {
		loop {
			tester.pump();
			if tester.find_all(finder).is_empty() {
				break;
			}
			tokio::time::sleep(Duration::from_millis(10)).await;
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{finder:?} stayed on screen\n{}", tester.describe()));
}

/// Taps a control once it can be used.
pub(crate) async fn press(tester: &mut WidgetTester, finder: &Finder) {
	wait_enabled(tester, finder).await;
	tester.tap(finder).unwrap();
}

/// Resizes the window the width model reads as well as the tester's.
pub(crate) fn resize(tester: &mut WidgetTester, width: f32, height: f32) {
	crate::navigation::TEST_WIDTH.set(width);
	tester.resize(width, height).unwrap();
	tester.pump();
}

pub(crate) fn button(name: &str) -> Finder {
	Finder::aria_role(Role::Button, name)
}

pub(crate) fn link(name: &str) -> Finder {
	Finder::aria_role(Role::Link, name)
}

pub(crate) fn absent(tester: &WidgetTester, finder: &Finder) {
	assert!(
		tester.find_all(finder).is_empty(),
		"{finder:?} should not be on screen\n{}",
		tester.describe()
	);
}

pub(crate) async fn wait_for(tester: &mut WidgetTester, text: &str) {
	tokio::time::timeout(WAIT, async {
		loop {
			tester.pump();
			if !tester.query_all_by_text(text).is_empty() {
				break;
			}
			tokio::time::sleep(Duration::from_millis(10)).await;
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{text:?} did not appear\n{}", tester.describe()));
}

pub(crate) async fn wait_for_widget(tester: &mut WidgetTester, finder: &Finder) {
	tokio::time::timeout(WAIT, async {
		loop {
			tester.pump();
			if !tester.find_all(finder).is_empty() {
				break;
			}
			tokio::time::sleep(Duration::from_millis(10)).await;
		}
	})
	.await
	.unwrap_or_else(|_| panic!("{finder:?} did not appear\n{}", tester.describe()));
}
