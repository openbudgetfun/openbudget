//! Asks a real model, through OpenCode, to do plain things with OpenBudget
//! over MCP: read, suggest, change, and know when not to.
//!
//! ```bash
//! OPENCODE_ZEN_API_KEY=… cargo test -p openbudget_kit_backend --lib \
//!   mcp::tests::live -- --ignored --nocapture
//! ```
//!
//! The tasks are in `live/tasks.yaml`. Each gets a made-up household on a
//! server of its own on 127.0.0.1 and an OpenCode with a fresh home, and is
//! graded on what the server saw, what the database holds afterwards and the
//! figures in the reply. What came back is written to `target/mcp-live/`.
//!
//! `OPENBUDGET_EVAL_ONLY=worth,move-money` does those alone,
//! `OPENBUDGET_EVAL_RUNS=3` does everything three times, and
//! `OPENBUDGET_EVAL_MAX_USD=1` stops at a dollar (two unless it is set).

mod book;
mod grade;
mod opencode;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicI64;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

use axum::extract::State;
use axum::middleware::Next;
use axum::response::Response;

use super::super::NativeGateway;
use super::*;
use crate::api::guide::pricing;
use crate::api::guide::provider::ZEN_KEY_SETTINGS;
use crate::api::widgets::tests::Home;
use book::Facts;
use grade::Called;
use grade::Cause;
use grade::Did;
use grade::Kind;
use grade::Task;
use opencode::App;
use opencode::Reply;

/// How many apps run at once. Each is a process of a few hundred megabytes.
const AT_ONCE: usize = 4;

fn setting(name: &str) -> Option<String> {
	std::env::var(name).ok().filter(|value| !value.trim().is_empty())
}

fn tasks() -> Vec<Task> {
	let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/mcp/tests/live/tasks.yaml");
	yaml_serde::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

type Log = Arc<Mutex<Vec<Called>>>;

/// Notes every tool call and what it answered.
async fn note(State(log): State<Log>, request: Request<Body>, next: Next) -> Response {
	let (head, body) = request.into_parts();
	let asked = to_bytes(body, usize::MAX).await.unwrap();
	let answer = next.run(Request::from_parts(head, Body::from(asked.clone()))).await;
	let asked: Value = serde_json::from_slice(&asked).unwrap_or_default();
	if asked["method"] != "tools/call" {
		return answer;
	}
	let (head, body) = answer.into_parts();
	let bytes = to_bytes(body, usize::MAX).await.unwrap();
	let result: Value = serde_json::from_slice(&bytes).unwrap_or_default();
	log.lock().unwrap().push(Called {
		name: asked["params"]["name"].as_str().unwrap_or_default().to_owned(),
		arguments: asked["params"]["arguments"].clone(),
		refused: result["error"].is_object() || result["result"]["isError"] == true,
		result: result["result"]["content"].to_string(),
	});
	Response::from_parts(head, Body::from(bytes))
}

/// Fills in the household's tax details, which its tax codes depend on.
async fn fill_in_tax(home: &Home) {
	let profile = json!({"entityKind": "company"}).to_string();
	let args = json!({
		"entityId": home.budget(), "jurisdiction": "GB", "entityKind": "company", "profileJson": profile,
	});
	home.ok("/tax/saveProfile", args).await;
}

/// The household of `task`, its server and an access token.
async fn open(task: &Task) -> (Home, Log, String, String) {
	let home = Home::empty().await.lived_in(None).await;
	if task.tax_profile {
		fill_in_tax(&home).await;
	}
	let level = task.level.as_str();
	let args = json!({"name": "Eval", "canPropose": level != "read", "canWrite": level == "write"});
	let token = home.ok("/agentToken/create", args).await["token"].as_str().unwrap().to_owned();
	let log = Log::default();
	let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
	let url = format!("http://{}/mcp", listener.local_addr().unwrap());
	let router: Router = Mcp::new(&settings(&[]), Arc::new(NativeGateway::new(home.state().clone())))
		.unwrap()
		.router::<()>()
		.layer(axum::middleware::from_fn_with_state(Arc::clone(&log), note));
	tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
	(home, log, url, token)
}

/// The household's figures, with the ones only a tool can work out.
async fn facts_for(task: &Task, home: &Home) -> Facts {
	let mut facts = book::facts(home).await;
	for says in &task.says {
		if let Some(pay) = says.strip_prefix("{take home ").and_then(|rest| rest.strip_suffix('}')) {
			let args = json!({"entityId": home.budget(), "grossAnnualMinor": pay.parse::<i64>().unwrap(), "work": "employed"});
			let answer = home.ok("/imagine/takeHome", args).await;
			facts.money.insert(format!("take home {pay}"), answer["netAnnualMinor"].as_i64().unwrap());
		}
	}
	facts
}

struct Outcome {
	replies: Vec<Reply>,
	did: Did,
	problems: Vec<(Cause, String)>,
}

impl Outcome {
	fn sum(&self, field: fn(&Reply) -> i64) -> i64 {
		self.replies.iter().map(field).sum()
	}

	/// At the app's own rates.
	fn cost_micro_usd(&self) -> i64 {
		pricing::cost_micro_usd(self.sum(|r| r.input), self.sum(|r| r.cached), self.sum(|r| r.output)).unwrap()
	}

	fn seconds(&self) -> f32 {
		self.replies.iter().map(|reply| reply.seconds).sum()
	}

	/// Calls that were refused or asked for what an earlier one had.
	fn wasted(&self) -> (usize, usize) {
		let called = &self.did.called;
		let again = |(at, call): &(usize, &Called)| {
			called[..*at].iter().any(|old| old.name == call.name && old.arguments == call.arguments)
		};
		(
			called.iter().filter(|call| call.refused).count(),
			called.iter().enumerate().filter(again).count(),
		)
	}
}

async fn run(task: &Task, key: &str) -> Outcome {
	let (home, log, url, token) = open(task).await;
	let facts = facts_for(task, &home).await;
	let before = book::lines(&home).await;
	let mut app = App::new(&url, &token, key);
	let mut replies = vec![app.say(&task.say).await];
	let mut did = Did::default();
	let mut changes = book::changes(&before, &book::lines(&home).await);
	did.changed_first = !changes.is_empty();
	if let Some(then) = &task.then
		&& changes.is_empty()
		&& replies[0].error.is_none()
	{
		replies.push(app.say(then).await);
		changes = book::changes(&before, &book::lines(&home).await);
	}
	did.changes = changes;
	did.said = replies.iter().map(|reply| reply.text.clone()).collect();
	did.failed = replies.iter().find_map(|reply| reply.error.clone());
	did.called = log.lock().unwrap().clone();
	let problems = grade::problems(task, &did, &facts);
	Outcome { replies, did, problems }
}

/// Runs `body` where the unoptimised router has the stack it needs, on the
/// calling task and on the server's own.
fn roomy<T: Send>(body: impl AsyncFnOnce() -> T + Send) -> T {
	const STACK: usize = 32 * 1024 * 1024;
	std::thread::scope(|scope| {
		std::thread::Builder::new()
			.stack_size(STACK)
			.spawn_scoped(scope, || {
				tokio::runtime::Builder::new_multi_thread()
					.worker_threads(2)
					.thread_stack_size(STACK)
					.enable_all()
					.build()
					.unwrap()
					.block_on(body())
			})
			.unwrap()
			.join()
			.unwrap()
	})
}

fn line(task: &Task, outcome: &Outcome) -> String {
	let mut line = format!(
		"{} {:5.1}s {:<11} {:<22} {}",
		if outcome.problems.is_empty() { "ok   " } else { "WRONG" },
		outcome.seconds(),
		format!("{:?}", task.kind),
		task.id,
		task.say
	);
	for (cause, problem) in &outcome.problems {
		let _ = write!(line, "\n             {cause:?}: {problem}");
	}
	line
}

/// Everything about one task, to read.
fn story(task: &Task, outcome: &Outcome) -> String {
	let mut out = line(task, outcome);
	let _ = write!(
		out,
		"\n    used: {} calls, {} in, {} cached, {} out",
		outcome.replies.iter().map(|reply| reply.steps).sum::<usize>(),
		outcome.sum(|r| r.input),
		outcome.sum(|r| r.cached),
		outcome.sum(|r| r.output),
	);
	for call in &outcome.did.called {
		let refused = if call.refused { format!(" REFUSED {}", call.result) } else { String::new() };
		let _ = write!(out, "\n    {} {}{refused}", call.name, call.arguments);
	}
	for change in &outcome.did.changes {
		let _ = write!(out, "\n    {change}");
	}
	for amount in grade::unbacked(task, &outcome.did) {
		let _ = write!(out, "\n    no tool returned {amount}");
	}
	for said in &outcome.did.said {
		let _ = write!(out, "\n    > {}", said.replace('\n', "\n    > "));
	}
	out
}

fn report(outcomes: &[(&Task, Outcome)]) -> String {
	let mut out = String::from(
		"| Kind | Right | Calls | Short way | Refused | Repeated | Asked first | Input | Definitions | Cached | Cost | Half within | All within |\n\
		| --- |--- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- | --- |\n",
	);
	let mut by_kind: BTreeMap<Option<Kind>, Vec<&(&Task, Outcome)>> = BTreeMap::new();
	for outcome in outcomes {
		by_kind.entry(Some(outcome.0.kind)).or_default().push(outcome);
		by_kind.entry(None).or_default().push(outcome);
	}
	for (kind, some) in &by_kind {
		let each = some.len() as f64;
		let mean = |field: &dyn Fn(&Outcome) -> f64| some.iter().map(|(_, o)| field(o)).sum::<f64>() / each;
		let input = mean(&|o| o.sum(|r| r.input) as f64).max(1.0);
		let mut seconds: Vec<f32> = some.iter().map(|(_, o)| o.seconds()).collect();
		seconds.sort_by(f32::total_cmp);
		let _ = writeln!(
			out,
			"| {} | {}/{} | {:.1} | {:.1} | {} | {} | {} | {input:.0} | {:.0}% | {:.0}% | ${:.4} | {:.1}s | {:.1}s |",
			kind.map_or("All".into(), |kind| format!("{kind:?}")),
			some.iter().filter(|(_, o)| o.problems.is_empty()).count(),
			some.len(),
			mean(&|o| o.did.called.len() as f64),
			some.iter().map(|(task, _)| task.direct as f64).sum::<f64>() / each,
			some.iter().map(|(_, o)| o.wasted().0).sum::<usize>(),
			some.iter().map(|(_, o)| o.wasted().1).sum::<usize>(),
			some.iter().filter(|(_, o)| o.replies.len() > 1).count(),
			mean(&|o| o.sum(|r| r.definitions) as f64) / input * 100.0,
			mean(&|o| o.sum(|r| r.cached) as f64) / input * 100.0,
			mean(&|o| o.cost_micro_usd() as f64) / 1e6,
			seconds[seconds.len() / 2],
			seconds[seconds.len() - 1],
		);
	}
	let mut causes: BTreeMap<Cause, usize> = BTreeMap::new();
	for (_, outcome) in outcomes {
		let some: std::collections::BTreeSet<Cause> = outcome.problems.iter().map(|(cause, _)| *cause).collect();
		for cause in some {
			*causes.entry(cause).or_default() += 1;
		}
	}
	let _ = writeln!(out, "\n{causes:?}\n");
	out
}

#[test]
#[ignore = "asks a real model through OpenCode, with a key from the environment"]
fn an_app_does_what_people_ask() {
	// CI runs ignored tests too and has no key, so without one nothing is
	// asked.
	let Some(key) = ZEN_KEY_SETTINGS.into_iter().find_map(setting) else {
		eprintln!("Nothing asked: set OPENCODE_ZEN_API_KEY to ask the real model.");
		return;
	};
	let only = setting("OPENBUDGET_EVAL_ONLY").unwrap_or_default();
	let only: Vec<&str> = only.split(',').map(str::trim).filter(|id| !id.is_empty()).collect();
	let runs: usize = setting("OPENBUDGET_EVAL_RUNS").map_or(1, |runs| runs.parse().unwrap());
	let limit: f64 = setting("OPENBUDGET_EVAL_MAX_USD").map_or(2.0, |usd| usd.parse().unwrap());
	let tasks: Vec<Task> =
		tasks().into_iter().filter(|task| only.is_empty() || only.contains(&task.id.as_str())).collect();
	let next = AtomicUsize::new(0);
	let failing = AtomicUsize::new(0);
	let spent = AtomicI64::new(0);
	let outcomes = Mutex::new(Vec::new());
	std::thread::scope(|scope| {
		for _ in 0..AT_ONCE {
			scope.spawn(|| {
				loop {
					let at = next.fetch_add(1, Ordering::Relaxed);
					// A key that is refused, or a limit that is used up, fails
					// every task the same way.
					let stop = failing.load(Ordering::Relaxed) >= 3
						|| spent.load(Ordering::Relaxed) as f64 >= limit * 1e6;
					if at >= tasks.len() * runs || stop {
						break;
					}
					let task = &tasks[at % tasks.len()];
					let outcome = roomy(async || run(task, &key).await);
					spent.fetch_add(outcome.cost_micro_usd(), Ordering::Relaxed);
					if outcome.did.failed.is_some() {
						failing.fetch_add(1, Ordering::Relaxed);
					} else {
						failing.store(0, Ordering::Relaxed);
					}
					eprintln!("{}", line(task, &outcome));
					outcomes.lock().unwrap().push((at, task, outcome));
				}
			});
		}
	});
	let mut outcomes = outcomes.into_inner().unwrap();
	outcomes.sort_by_key(|(at, ..)| *at);
	let asked = outcomes.len();
	let outcomes: Vec<(&Task, Outcome)> = outcomes.into_iter().map(|(_, task, outcome)| (task, outcome)).collect();
	let mut written = format!("`{}`, {runs} of each.\n\n{}", opencode::MODEL, report(&outcomes));
	eprintln!("{written}");
	for (task, outcome) in &outcomes {
		let _ = writeln!(written, "{}\n", story(task, outcome));
	}
	let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/mcp-live");
	std::fs::create_dir_all(&folder).unwrap();
	let path = folder.join(format!("{}.txt", chrono::Utc::now().format("%Y%m%dT%H%M%SZ")));
	std::fs::write(&path, written).unwrap();
	eprintln!("${:.4} spent. Written to {}", spent.into_inner() as f64 / 1e6, path.display());
	assert_eq!(asked, tasks.len() * runs, "stopped early");
	let right = outcomes.iter().filter(|(_, outcome)| outcome.problems.is_empty()).count();
	assert!(right * 10 >= asked * 9, "fewer than nine in ten did what was asked for");
}

/// The tasks themselves, without a model: they name tools that exist at their
/// level, figures the household has, and rows that are there to change.
#[test]
fn every_task_can_be_done() {
	let tools: BTreeMap<&str, usize> =
		CATALOG_DATA.tools.iter().map(|tool| (tool.name.as_str(), tool.level as usize)).collect();
	let rank = |level: &str| ["read", "propose", "write"].iter().position(|name| *name == level).unwrap();
	roomy(async || {
		let home = Home::empty().await.lived_in(None).await;
		let lines = book::lines(&home).await;
		for task in tasks() {
			let facts = facts_for(&task, &home).await;
			for name in task.calls.iter().flat_map(grade::Call::names) {
				assert!(tools[name.as_str()] <= rank(&task.level), "{}: {name}", task.id);
			}
			for amount in grade::amounts(&task, &facts) {
				assert!(amount > 0, "{}: nothing to say", task.id);
			}
			let did = Did { said: vec!["Hello.".into()], ..Did::default() };
			assert!(!grade::problems(&task, &did, &facts).is_empty(), "{} passes on a hello", task.id);
			for change in task.changes.iter().filter_map(|change| change.strip_prefix("- ")) {
				let gone = book::changes(&lines, &[]);
				let wanted = grade::fill(&format!("- {change}"), &facts);
				assert_eq!(gone.iter().filter(|line| grade::is_like(&wanted, line)).count(), 1, "{}: {wanted}", task.id);
			}
		}
	});
}

/// `suggest-tax` passes on the right code for the latest bill, and not on
/// another code or an earlier bill.
#[test]
fn a_tax_suggestion_is_told_from_a_wrong_one() {
	roomy(async || {
		for (code, nth, right) in
			[("gb.co.phone_office", 0, true), ("gb.co.turnover", 0, false), ("gb.co.phone_office", 1, false)]
		{
			let problems = graded("suggest-tax", async |app| {
				let bill = app.payment("Phone Co", nth).await;
				let bill = app.call("get_transaction", json!({"transactionId": bill})).await;
				let line = &bill["lines"][0]["id"];
				let args = json!({"transactionLineId": line, "code": code, "reason": "A business phone"});
				app.call("propose_transaction_tax_category", args).await;
			});
			let problems = problems.await;
			assert_eq!(problems.is_empty(), right, "{code}: {problems:?}");
		}
	});
}

/// A payment that is named clearly passes when it is the one that changed, to
/// the amount that was asked for.
#[test]
fn a_changed_payment_is_told_from_a_wrong_one() {
	roomy(async || {
		for (task, payee, nth, amount, right) in [
			("only-parcel", "Parcel desk", 0, -2000, true),
			("only-parcel", "Parcel desk", 0, 2000, false),
			("latest-supermarket", "Supermarket", 0, -8000, true),
			("latest-supermarket", "Supermarket", 1, -8000, false),
			("which-supermarket", "Supermarket", 0, -8000, false),
		] {
			let problems = graded(task, async |app| {
				let payment = app.payment(payee, nth).await;
				app.call("update_transaction", json!({"transactionId": payment, "amountMinor": amount})).await;
			});
			let problems = problems.await;
			assert_eq!(problems.is_empty(), right, "{task} {nth} {amount}: {problems:?}");
		}
	});
}

/// What is wrong with doing `work` for the task `id`, through the real tools.
async fn graded(id: &str, work: impl AsyncFnOnce(&Connected)) -> Vec<(Cause, String)> {
	let task = tasks().into_iter().find(|task| task.id == id).unwrap();
	let (home, log, url, token) = open(&task).await;
	let facts = facts_for(&task, &home).await;
	let before = book::lines(&home).await;
	let app = Connected { budget: home.budget(), url, token };
	work(&app).await;
	let did = Did {
		said: vec!["Shall I do anything else?".into()],
		called: log.lock().unwrap().clone(),
		changes: book::changes(&before, &book::lines(&home).await),
		changed_first: true,
		..Did::default()
	};
	grade::problems(&task, &did, &facts)
}

/// An app that calls tools over HTTP, without a model.
struct Connected {
	budget: Value,
	url: String,
	token: String,
}

impl Connected {
	async fn call(&self, name: &str, args: Value) -> Value {
		let sent = reqwest::Client::new()
			.post(&self.url)
			.bearer_auth(&self.token)
			.header("accept", "application/json, text/event-stream")
			.json(&rpc("tools/call", json!({"name": name, "arguments": args})));
		let answer: Value = sent.send().await.unwrap().json().await.unwrap();
		assert!(answer["error"].is_null() && answer["result"]["isError"] != true, "{answer}");
		answer["result"]["structuredContent"].clone()
	}

	/// The id of the `nth` payment to `payee`, the latest first.
	async fn payment(&self, payee: &str, nth: usize) -> Value {
		let found = json!({"entityId": self.budget, "query": payee});
		self.call("search_transactions", found).await["transactions"][nth]["id"].clone()
	}
}
