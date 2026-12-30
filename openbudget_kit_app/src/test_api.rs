//! A stub API server for screen tests: each request waits for the test to
//! answer it, so a test sees exactly what a screen sends and when.

use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use leptoskit::native::Element;
use leptoskit::native::Role;
use leptoskit::native::reactive::defer_regions_scope;
use leptoskit::remember::ScreenState;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_api::AuthSuccess;
use openbudget_api::Client;
use openbudget_api::Environment;
use leptoskit::reactive::Owner;
use leptoskit::reactive::RenderEffect;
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
	/// The stub server's origin, such as `http://127.0.0.1:1234/`, for the
	/// app server's own routes.
	pub(crate) origin: String,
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
		let origin = format!("http://{}/", listener.local_addr().unwrap());
		let url = format!("{origin}api");
		let session = Session::new(Client::new_json(Environment::Dev, Some(&url)).unwrap());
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
			origin,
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

/// A screen kept up to date the way the browser keeps it, for faults
/// [`mount`] cannot show.
///
/// `leptoskit_web` runs the screen in one render effect and each `Show` and
/// `For` in a render effect of its own, and a run disposes every signal and
/// memo the run before it made. `WidgetTester` builds all of them under one
/// owner that lives as long as the test, so nothing is ever disposed there.
///
/// This stands in for the browser's ownership only. It has no DOM, no events
/// and no layout.
pub(crate) struct Browser {
	owner: Owner,
	shown: Arc<Mutex<Shown>>,
}

/// The words of an element and what is under it. A region's are replaced on
/// their own when it runs again.
#[derive(Default)]
struct Shown {
	text: Option<String>,
	children: Vec<Shown>,
	region: Option<Arc<Mutex<Vec<Shown>>>>,
}

impl Shown {
	/// Reads `element`, giving each region in it an effect and an owner.
	fn new(mut element: Element) -> Self {
		let region = element.take_region().map(|region| {
			let children = Arc::new(Mutex::new(Vec::new()));
			let slot = children.clone();
			Owner::new().with(|| {
				RenderEffect::new(move |_| {
					let next = defer_regions_scope(|| region.render())
						.into_iter()
						.map(|(_, child)| Self::new(child))
						.collect();
					*slot.lock().unwrap() = next;
				})
			});
			children
		});
		Self {
			text: element.props.text.take(),
			children: std::mem::take(&mut element.children)
				.into_iter()
				.map(Self::new)
				.collect(),
			region,
		}
	}

	fn says(&self, text: &str) -> bool {
		self.text.as_deref() == Some(text)
			|| self.children.iter().any(|child| child.says(text))
			|| self
				.region
				.as_ref()
				.is_some_and(|region| region.lock().unwrap().iter().any(|child| child.says(text)))
	}
}

impl Browser {
	pub(crate) fn mount(session: Session, route: impl Into<Route>) -> (Self, Navigation) {
		let navigation = Navigation::new(route.into());
		let render = navigation.clone();
		let owner = Owner::new();
		let shown = Arc::new(Mutex::new(Shown::default()));
		let slot = shown.clone();
		owner.with(|| {
			let state = ScreenState::new();
			state.provide();
			RenderEffect::new(move |_| {
				session::install(Ok(session.clone()));
				let screen =
					defer_regions_scope(|| state.build(|| crate::navigation::render(&render)));
				let next = Shown::new(screen);
				*slot.lock().unwrap() = next;
			})
		});
		(Self { owner, shown }, navigation)
	}

	pub(crate) fn says(&self, text: &str) -> bool {
		self.shown.lock().unwrap().says(text)
	}

	pub(crate) async fn wait_for(&self, text: &str) {
		tokio::time::timeout(WAIT, async {
			while !self.says(text) {
				tokio::time::sleep(Duration::from_millis(10)).await;
			}
		})
		.await
		.unwrap_or_else(|_| panic!("{text:?} did not appear"));
	}
}

impl Drop for Browser {
	fn drop(&mut self) {
		self.owner.cleanup();
	}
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

/// Types `text` over what the number field called `label` holds: into its
/// text box in a wide window, or on a phone by opening its keypad, typing on
/// it and pressing Done. A field that is not a number is typed into as it is.
pub(crate) fn type_into(tester: &mut WidgetTester, label: &str, text: &str) {
	use leptoskit::native::KeyPress;
	use leptoskit::native::NativeEvent;
	use leptoskit::native::NativeKind;

	let field = Finder::label(label);
	if tester.find(&field).unwrap().kind != NativeKind::Pressable {
		tester.enter_text(&field, text).unwrap();
		return;
	}
	tester.tap(&field).unwrap();
	let figure = |tester: &WidgetTester| {
		let surface = tester.surface();
		let mut pending: Vec<_> = surface.root().into_iter().collect();
		let start = format!("{label} ");
		while let Some(id) = pending.pop() {
			let props = surface.props(id);
			if surface.kind(id) == NativeKind::Pressable
				&& props.aria().role == Some(Role::TextBox)
				&& props
					.accessibility_label
					.as_deref()
					.is_some_and(|name| name.starts_with(&start))
			{
				return id;
			}
			pending.extend(surface.children(id).iter().copied());
		}
		panic!("no keypad for {label}\n{}", tester.describe());
	};
	let mut press = |key: &str| {
		let id = figure(tester);
		tester
			.surface()
			.dispatch_event(id, &NativeEvent::Key(KeyPress::new(key)));
		tester.pump();
	};
	for _ in 0..40 {
		press("Backspace");
	}
	for key in text.chars().filter(|key| *key != ',') {
		press(key.encode_utf8(&mut [0; 4]));
	}
	tester.tap(&Finder::test_id("keypad-done")).unwrap();
}

/// What the number field called `label` holds, without its currency: its
/// text box's value in a wide window, or its figure's on a phone.
pub(crate) fn number_in(tester: &WidgetTester, label: &str) -> Option<String> {
	let field = tester.find(&Finder::label(label)).unwrap();
	if field.kind != leptoskit::native::NativeKind::Pressable {
		return field.props.value.clone();
	}
	let shown = field.props.aria().description.clone()?;
	let figure: String = shown
		.chars()
		.map(|ch| if ch == '−' { '-' } else { ch })
		.filter(|ch| ch.is_ascii_digit() || matches!(ch, '.' | '-'))
		.collect();
	(!figure.is_empty()).then_some(figure)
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

// ── The route guard ─────────────────────────────────────────────────────

/// The widths every screen is checked at: small and common phones, a
/// portrait tablet and an iPad, a landscape tablet, a small laptop, a
/// laptop and a wide desktop.
pub(crate) const WIDTHS: [f32; 10] = [
	320.0, 360.0, 390.0, 430.0, 700.0, 834.0, 1024.0, 1210.0, 1440.0, 1920.0,
];

/// A button as the guard sees it.
struct Action {
	name: String,
	/// An outline drawn around the whole button with nothing filled in it:
	/// a secondary. Drawings inside a control, such as the welcome's
	/// envelopes, fill their shapes and are not boxes.
	boxed: bool,
	/// The box is filled with the brand: the screen's primary action.
	filled: bool,
}

/// Checks the screen at every width in [`WIDTHS`], then leaves it at the
/// last one:
///
/// - at most one primary (a box filled with the brand) and two boxed
///   secondaries among the content's buttons, or an open sheet's;
/// - no resting Retry, Refresh or Reload;
/// - on phones, content fits the window even inside vertical scroll views;
///   wider screens can hold horizontally scrolling tables;
/// - below 700 points, every button, link and field is at least 44 points
///   tall, a comfortable touch target.
///
/// `screen` names the screen in failures.
pub(crate) fn guard(tester: &mut WidgetTester, screen: &str) {
	for width in WIDTHS {
		resize(tester, width, if width < 700.0 { 844.0 } else { 1100.0 });
		let problems = check(tester, width);
		assert!(
			problems.is_empty(),
			"{screen} at {width}: {problems:#?}\n{}",
			tester.describe()
		);
	}
}

/// Fails unless the marks of the radio group `name` line up: level across
/// each row and straight down each column, at one distance from the edge of
/// options that are all as wide. Returns how tall each option is.
pub(crate) fn marks_line_up(tester: &WidgetTester, name: &str) -> Vec<f32> {
	let surface = tester.surface();
	let mut pending: Vec<_> = surface.root().into_iter().collect();
	let group = loop {
		let id = pending.pop().unwrap_or_else(|| panic!("no group {name}"));
		let props = surface.props(id);
		if props.aria().role == Some(Role::RadioGroup) && props.accessibility_label.as_deref() == Some(name) {
			break id;
		}
		pending.extend(surface.children(id));
	};
	// Each option's frame in the group, and its mark's corner in the option.
	let mut options = Vec::new();
	for &option in surface.children(group) {
		if surface.props(option).aria().role != Some(Role::Radio) {
			continue;
		}
		let mut parts = vec![(option, 0.0, 0.0)];
		let mark = loop {
			let (id, x, y) = parts.pop().expect("an option has a mark");
			let children = surface.children(id);
			// The mark is what the keyboard's focus is drawn round.
			if children.iter().any(|&child| surface.props(child).focus_indicator().is_some()) {
				break (x, y);
			}
			parts.extend(children.iter().map(|&child| {
				let frame = surface.frame(child).unwrap();
				(child, x + frame.x, y + frame.y)
			}));
		};
		options.push((surface.frame(option).unwrap(), mark));
	}
	assert!(options.len() > 1, "{name}: {options:?}");
	let near = |a: f32, b: f32| (a - b).abs() <= 1.0;
	let (first, corner) = options[0];
	let columns: Vec<_> = options.iter().filter(|(frame, _)| near(frame.y, first.y)).collect();
	for (index, (frame, mark)) in options.iter().enumerate() {
		let column = index % columns.len();
		let (above, _) = columns[column];
		let (beside, level) = &options[index - column];
		assert!(
			near(frame.x, above.x)
				&& near(frame.width, first.width)
				&& near(frame.y, beside.y)
				&& near(frame.height, beside.height)
				&& near(mark.1, level.1)
				&& (near(mark.0, corner.0) || near(frame.width - mark.0, first.width - corner.0)),
			"{name}: option {index} is out of line: {options:#?}"
		);
	}
	options.iter().map(|(frame, _)| frame.height).collect()
}

/// Whether `rgba` (`0xRRGGBBAA`, opaque) is the brand blue in either
/// appearance.
fn is_brand(rgba: u32) -> bool {
	use leptoskit_skribble::colorway::Rgba;

	use crate::theme::BRAND;
	rgba & 0xff == 0xff && [BRAND.light, BRAND.dark].contains(&Rgba::hex(rgba >> 8))
}

/// What breaks the guard on the screen as it is laid out now.
fn check(tester: &WidgetTester, width: f32) -> Vec<String> {
	use leptoskit::native::NativeKind;

	let surface = tester.surface();
	let Some(root) = surface.root() else {
		return vec!["nothing on screen".into()];
	};
	let mut problems = Vec::new();

	// The budget's main region, or an open sheet; the shell's own
	// navigation is checked once, by the shell's tests.
	let mut regions = Vec::new();
	let mut everything = vec![(root, 0.0)];
	let mut sheets = Vec::new();
	while let Some((id, parent_x)) = everything.pop() {
		let props = surface.props(id);
		let kind = surface.kind(id);
		let Some(frame) = surface.frame(id) else {
			continue;
		};
		let x = parent_x + frame.x;
		if props.test_id() == Some("budget-main") {
			regions.push((id, parent_x));
		}
		if kind == NativeKind::Modal || props.aria().modal == Some(true) {
			sheets.push((id, parent_x));
		}
		everything.extend(surface.children(id).iter().map(|&child| (child, x)));
	}
	// An open sheet holds focus, so its actions are the ones that count.
	if !sheets.is_empty() {
		regions = sheets;
	} else if regions.is_empty() {
		regions.push((root, 0.0));
	}

	let mut actions = Vec::new();
	for (region, offset) in regions {
		// Frames are relative to their parent. A vertical scroll view can
		// hide an overflowing row from sight without making it reachable.
		let mut pending = vec![(region, offset, false)];
		while let Some((id, parent_x, held)) = pending.pop() {
			let kind = surface.kind(id);
			let props = surface.props(id);
			let role = props.aria().effective_role(kind);
			let Some(frame) = surface.frame(id) else {
				continue;
			};
			let layout = surface.layout(id);
			if props.hidden == Some(true) || layout.width <= 0.0 || layout.height <= 0.0 {
				continue;
			}
			let x = parent_x + frame.x;
			let outside = x < -1.0 || x + frame.width > width + 1.0;
			if outside && !held {
				problems.push(format!(
					"{kind:?} {:?} spans {:.0}–{:.0}",
					props
						.accessible_name()
						.or(props.text.as_deref())
						.unwrap_or(""),
					x,
					x + frame.width
				));
			}
			if width < 700.0
				&& matches!(
					role,
					Some(Role::Button | Role::Link | Role::TextBox | Role::Checkbox | Role::Radio)
				)
				&& frame.height < 44.0
			{
				problems.push(format!(
					"{role:?} {:?} is {:.0} tall",
					props.accessible_name().unwrap_or(""),
					frame.height
				));
			}
			if role == Some(Role::Button) {
				let name = props.accessible_name().unwrap_or_default().to_owned();
				if ["retry", "refresh", "reload"]
					.iter()
					.any(|word| name.to_lowercase().contains(word))
				{
					problems.push(format!("a resting {name:?}"));
				}
				let (mut boxed, mut filled) = (false, false);
				let mut painted = false;
				let mut inside = surface.children(id).to_vec();
				while let Some(child) = inside.pop() {
					if surface.kind(child) == NativeKind::Vector
						&& surface.frame(child).is_some_and(|drawn| {
							drawn.width >= frame.width * 0.9 && drawn.height >= frame.height * 0.9
						}) {
						boxed = true;
						for path in surface
							.props(child)
							.drawing
							.as_ref()
							.map(|drawing| drawing.paths().to_vec())
							.unwrap_or_default()
						{
							if let Some(color) = path.fill_color() {
								painted = true;
								filled |= is_brand(color.0);
							}
						}
					}
					inside.extend_from_slice(surface.children(child));
				}
				actions.push(Action {
					name,
					boxed: boxed && !painted,
					filled,
				});
			}
			let holds = held || outside || (width >= 600.0 && kind == NativeKind::ScrollView);
			pending.extend(surface.children(id).iter().map(|&child| (child, x, holds)));
		}
	}
	let names = |pick: fn(&Action) -> bool| {
		actions
			.iter()
			.filter(|action| pick(action))
			.map(|action| action.name.as_str())
			.collect::<Vec<_>>()
	};
	let primaries = names(|action| action.filled);
	let secondaries = names(|action| action.boxed);
	if primaries.len() > 1 || secondaries.len() > 2 {
		problems.push(format!(
			"{} primaries {primaries:?} and {} boxed secondaries {secondaries:?}",
			primaries.len(),
			secondaries.len()
		));
	}
	problems
}

mod guard_tests {
	use leptoskit::prelude::*;
	use leptoskit_testing::WidgetTester;

	use super::check;
	use crate::components::entry_form::primary;
	use crate::components::sketch::SketchButton;

	fn problems(screen: impl Fn() -> Element + 'static, width: f32) -> Vec<String> {
		let tester = WidgetTester::new(screen, width, 844.0).unwrap();
		check(&tester, width)
	}

	/// The guard is only worth its passes if it fails a screen that breaks
	/// each of its rules.
	#[test]
	fn the_guard_catches_each_thing_it_checks() {
		let calm = || {
			View()
				.class("w-full gap-3 p-4")
				.child(primary("Save", "Saving…", false, || {}))
				.child(SketchButton("Cancel").on_press(|| {}))
		};
		assert_eq!(problems(calm, 390.0), Vec::<String>::new());

		let two_primaries = || {
			View()
				.class("w-full gap-3 p-4")
				.child(primary("Save", "Saving…", false, || {}))
				.child(primary("Send", "Sending…", false, || {}))
		};
		assert!(problems(two_primaries, 1440.0)[0].starts_with("2 primaries"));

		let three_boxes = || {
			View()
				.class("w-full gap-3 p-4")
				.children(["One", "Two", "Three"].map(|label| SketchButton(label).on_press(|| {})))
		};
		assert!(problems(three_boxes, 1440.0)[0].contains("3 boxed secondaries"));

		let resting_retry = || {
			View()
				.class("w-full p-4")
				.child(SketchButton("Retry").on_press(|| {}))
		};
		assert!(problems(resting_retry, 1440.0)[0].contains("resting \"Retry\""));

		let too_wide = || View().class("w-full").child(View().class("h-4 w-[500px]"));
		assert!(problems(too_wide, 390.0)[0].contains("spans 0–500"));

		let nested = || {
			ScrollView().class("w-full h-full").child(
				View().class("px-4").child(
					View()
						.class("flex-row")
						.child(Text("Payee").class("w-[310px] shrink-0")),
				),
			)
		};
		assert!(problems(nested, 320.0)[0].contains("spans 16–326"));

		let small = || {
			View()
				.class("w-full p-4")
				.child(Pressable("Tiny").class("h-6 w-24").on_press(|| {}))
		};
		assert!(problems(small, 390.0)[0].contains("\"Tiny\" is 24 tall"));
		assert!(problems(small, 1440.0).is_empty(), "pointers are precise");
	}
}

/// Fails when a control a reader can reach has no name, or is disabled
/// without saying why.
pub(crate) fn assert_accessible(tester: &WidgetTester, screen: &str) {
	use leptoskit::native::NativeKind;

	crate::components::calm::assert_disabled_controls_say_why(tester);
	let surface = tester.surface();
	let mut pending: Vec<_> = surface.root().into_iter().collect();
	while let Some(id) = pending.pop() {
		let props = surface.props(id);
		if props.aria().hidden == Some(true) {
			continue;
		}
		let control = matches!(
			surface.kind(id),
			NativeKind::Pressable
				| NativeKind::TextInput
				| NativeKind::TextArea
				| NativeKind::PasswordInput
		);
		if control
			&& surface
				.frame(id)
				.is_some_and(|frame| frame.width > 0.0 && frame.height > 0.0)
		{
			assert!(
				props
					.accessible_name()
					.is_some_and(|name| !name.trim().is_empty()),
				"{screen}: an unnamed {:?}\n{}",
				surface.kind(id),
				tester.describe()
			);
		}
		pending.extend(surface.children(id).iter().copied());
	}
}

/// Every size a page's words must fit: a small and a usual phone at each text
/// size a person is likely to choose. A native host scales the words alone. A
/// browser scales every length but those in points, so there larger text is
/// the same page on a narrower phone.
pub(crate) const LARGE_TEXT: [(f32, f32); 12] = [
	(320.0, 1.3),
	(320.0, 1.6),
	(320.0, 2.0),
	(390.0, 1.3),
	(390.0, 1.6),
	(390.0, 2.0),
	(320.0 / 1.3, 1.0),
	(320.0 / 1.6, 1.0),
	(320.0 / 2.0, 1.0),
	(390.0 / 1.3, 1.0),
	(390.0 / 1.6, 1.0),
	(390.0 / 2.0, 1.0),
];

/// Lays the page out at each of [`LARGE_TEXT`] and checks that its words stay
/// on the screen, inside what holds them and clear of each other. A name cut
/// at its end shows a few letters at least, at their whole height. Lists
/// everything that does not fit.
pub(crate) fn assert_words_fit(tester: &mut WidgetTester, page: &str) {
	let mut faults = Vec::new();
	for (width, scale) in LARGE_TEXT {
		crate::navigation::TEST_WIDTH.set(width);
		tester.set_text_scale(scale);
		tester.pump();
		// Tall enough to show the whole page.
		tester.resize(width, 9000.0).unwrap();
		tester.pump();
		for fault in words_that_do_not_fit(tester, width, scale) {
			faults.push(format!("{page}, {width:.0} wide, text at {scale}: {fault}"));
		}
	}
	assert!(faults.is_empty(), "{} faults\n{}", faults.len(), faults.join("\n"));
}

fn words_that_do_not_fit(tester: &WidgetTester, width: f32, scale: f32) -> Vec<String> {
	use leptoskit::native::Frame;
	/// Where something is drawn: left, top, right and bottom.
	#[derive(Clone, Copy)]
	struct Edges(f32, f32, f32, f32);
	impl Edges {
		fn within(self, other: Self) -> Self {
			Self(
				self.0.max(other.0),
				self.1.max(other.1),
				self.2.min(other.2),
				self.3.min(other.3),
			)
		}
		fn width(self) -> f32 {
			self.2 - self.0
		}
		fn height(self) -> f32 {
			self.3 - self.1
		}
	}

	const EVERYWHERE: Edges = Edges(-1e6, -1e6, 1e6, 1e6);
	let surface = tester.surface();
	let root = surface.root().unwrap();
	let mut faults = Vec::new();
	let mut before: Vec<(String, Edges)> = Vec::new();
	let mut pending = vec![(root, 0.0, 0.0, EVERYWHERE, EVERYWHERE, false, false)];
	while let Some((node, x, y, clip, parent, cut, inside)) = pending.pop() {
		let props = surface.props(node);
		let id = props.test_id();
		// "Skip to content" waits off the page for a keyboard.
		if props.hidden == Some(true) || props.opacity == Some(0.0) || id == Some("plan-skip") {
			continue;
		}
		let Some(Frame { x: left, y: top, width: across, height, .. }) = surface.frame(node) else {
			continue;
		};
		let edges = Edges(x + left, y + top, x + left + across, y + top + height);
		let inside = inside || id == Some("budget-main");
		let seen = edges.within(clip);
		if let Some(text) = props.text.as_deref().filter(|text| {
			inside && !text.trim().is_empty() && seen.width() > 0.5 && seen.height() > 0.5
		}) {
			if seen.0 < -0.5 || seen.2 > width + 0.5 {
				faults.push(format!("{text:?} leaves the screen at {:.0}", seen.2));
			}
			if edges.0 < parent.0 - 0.5 || edges.2 > parent.2 + 0.5 {
				faults.push(format!("{text:?} is {across:.0} wide in {:.0}", parent.width()));
			}
			if cut {
				// The two letters on a category's tile are a mark, not a name.
				let mark = text.chars().count() <= 2;
				if seen.width() < across.clamp(5.0, 20.0) - 0.5
					|| (!mark && seen.height() < 15.0 * scale)
				{
					faults.push(format!(
						"{text:?} shows {:.0} by {:.0}",
						seen.width(),
						seen.height()
					));
				}
			} else if seen.width() < across - 0.5 || seen.height() < height - 0.5 {
				faults.push(format!("{text:?} is cut"));
			}
			for (other, taken) in &before {
				let shared = seen.within(*taken);
				if shared.width() > 0.5 && shared.height() > 2.0 {
					faults.push(format!(
						"{text:?} at {:.0},{:.0} runs into {other:?}, which ends at {:.0},{:.0}",
						seen.0, seen.1, taken.2, taken.3
					));
				}
			}
			before.push((text.to_owned(), seen));
		}
		let clips = props.clip == Some(true);
		let clip = if clips { seen } else { clip };
		pending.extend(
			surface
				.children(node)
				.iter()
				.rev()
				.map(|&child| (child, edges.0, edges.1, clip, edges, clips, inside)),
		);
	}
	faults
}
