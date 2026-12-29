//! The built `openbudget` against the real backend, served in this process
//! on a loopback port: sign-in through the real OAuth routes, the MCP tools,
//! the stdio server and the AI app settings. Every run has a folder of its
//! own for a home, so nothing on this computer is read or changed.

use std::fs;
use std::io::BufRead;
use std::io::BufReader;
use std::io::Read;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::process::Child;
use std::process::Command;
use std::process::Output;
use std::process::Stdio;
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Id;
use openbudget_db::NewEntity;
use openbudget_kit_backend::BackendState;
use serde_json::Value;
use serde_json::json;
use tempfile::TempDir;
use url::Url;

const EMAIL: &str = "owner@example.com";

/// The backend, listening until the test process ends.
struct Server {
	origin: String,
	/// The owner's own session, as the web app would hold it.
	session: String,
	agent: ureq::Agent,
}

impl Server {
	/// Serves one person with the budgets named.
	fn start(budgets: &'static [&'static str]) -> Self {
		let (ready, started) = mpsc::channel();
		// Debug builds of the backend need a deep stack.
		thread::Builder::new()
			.stack_size(16 * 1024 * 1024)
			.spawn(move || {
				tokio::runtime::Builder::new_multi_thread()
					.worker_threads(2)
					.thread_stack_size(16 * 1024 * 1024)
					.enable_all()
					.build()
					.unwrap()
					.block_on(async move {
						let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
						let origin = format!("http://{}", listener.local_addr().unwrap());
						let db = openbudget_db::open_in_memory().await.unwrap();
						let state =
							BackendState::new(db, origin.clone(), b"synthetic-cli-key", None)
								.unwrap();
						let owner = openbudget_kit_backend::api::auth::register_email_password(
							&state,
							EMAIL,
							"Example-password-ForTests-47!",
							&leptoskit_auth::RequestInfo::default(),
						)
						.await
						.unwrap();
						let id: Id<AuthAccount> =
							Id::from_uuid(uuid::Uuid::parse_str(&owner.auth_user_id).unwrap());
						for name in budgets {
							NewEntity {
								owner_id: id,
								name: (*name).into(),
								kind: "personal".into(),
								country_code: "GB".into(),
								tax_country_known: true,
								base_currency_code: "GBP".into(),
								time_zone: "Europe/London".into(),
								accounting_mode: "envelope".into(),
								fiscal_year_end_month: 4,
								fiscal_year_end_day: 5,
								include_in_net_worth: true,
								linked_personal_entity_id: None,
								sort_order: 0,
								archived_at: None,
							}
							.insert(&state.db)
							.await
							.unwrap();
						}
						let app = openbudget_kit_backend::api::router::<()>(state.clone()).merge(
							openbudget_kit_backend::mcp::Mcp::from_state(state)
								.unwrap()
								.router(),
						);
						ready.send((origin, owner.token)).unwrap();
						axum::serve(listener, app).await.unwrap();
					});
			})
			.unwrap();
		let (origin, session) = started.recv_timeout(Duration::from_secs(60)).unwrap();
		Self {
			origin,
			session,
			agent: ureq::Agent::config_builder()
				.http_status_as_error(false)
				.max_redirects(0)
				.max_redirects_will_error(false)
				.proxy(None)
				.build()
				.into(),
		}
	}

	/// A call the web app makes for the signed-in owner.
	fn rpc(&self, path: &str, body: &Value) -> Value {
		let mut response = self
			.agent
			.post(format!("{}{path}", self.origin))
			.header("Authorization", format!("Bearer {}", self.session))
			.header("Content-Type", "application/json")
			.send(body.to_string())
			.unwrap();
		let text = response.body_mut().read_to_string().unwrap();
		assert_eq!(response.status(), 200, "{path}: {text}");
		serde_json::from_str(&text).unwrap()
	}

	/// Follows `address` once and gives where it leads.
	fn redirect(&self, address: &str) -> Url {
		let response = self.agent.get(address).call().unwrap();
		assert!(
			response.status().is_redirection(),
			"{address}: {}",
			response.status()
		);
		Url::parse(&self.origin)
			.unwrap()
			.join(response.headers()["location"].to_str().unwrap())
			.unwrap()
	}

	/// The owner in the browser: opens the link, decides, and is sent back.
	fn decide(&self, link: &str, level: Option<&str>) -> String {
		let connect = self.redirect(self.redirect(link).as_str());
		assert_eq!(connect.path(), "/connect");
		let handle = connect
			.query_pairs()
			.find(|(key, _)| key == "request")
			.unwrap()
			.1
			.into_owned();
		let shown = self.rpc("/agentOAuth/describeRequest", &json!({ "handle": handle }));
		assert_eq!(shown["clientName"], "OpenBudget command line");
		assert_eq!(shown["loopbackOnly"], true);
		let answer = match level {
			Some(level) => self.rpc(
				"/agentOAuth/approveRequest",
				&json!({"handle": handle, "accessLevel": level}),
			),
			None => self.rpc("/agentOAuth/denyRequest", &json!({ "handle": handle })),
		};
		let back = answer["redirectUrl"].as_str().unwrap();
		let mut page = self.agent.get(back).call().unwrap();
		assert_eq!(page.status(), 200);
		page.body_mut().read_to_string().unwrap()
	}

	fn connections(&self) -> Vec<Value> {
		self.rpc("/agentOAuth/listConnections", &json!({}))
			.as_array()
			.unwrap()
			.clone()
	}

	/// The status `/mcp` gives `token`.
	fn accepts(&self, token: &str) -> bool {
		let response = self
			.agent
			.post(format!("{}/mcp", self.origin))
			.header("Authorization", format!("Bearer {token}"))
			.header("Content-Type", "application/json")
			.send(r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#)
			.unwrap();
		response.status() == 200
	}
}

/// A person's computer: a home folder and what is on its PATH.
struct Home {
	folder: TempDir,
	server: String,
}

impl Home {
	fn new(server: &str) -> Self {
		Self {
			folder: tempfile::tempdir().unwrap(),
			server: server.to_owned(),
		}
	}

	fn path(&self, name: &str) -> PathBuf {
		self.folder.path().join(name)
	}

	fn write(&self, name: &str, text: &str) -> PathBuf {
		let path = self.path(name);
		fs::create_dir_all(path.parent().unwrap()).unwrap();
		fs::write(&path, text).unwrap();
		path
	}

	fn command(&self, arguments: &[&str]) -> Command {
		let mut command = Command::new(env!("CARGO_BIN_EXE_openbudget"));
		command
			.args(arguments)
			.env_clear()
			.env("HOME", self.folder.path())
			.env("USERPROFILE", self.folder.path())
			.env("APPDATA", self.path("AppData"))
			.env("LOCALAPPDATA", self.path("LocalAppData"))
			.env("PATH", self.path("bin"))
			.env("OPENBUDGET_SERVER", &self.server)
			// The keychain is this computer's own, so tests keep out of it.
			.env("OPENBUDGET_CREDENTIAL_STORE", "file")
			.stdin(Stdio::null())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped());
		if let Some(root) = std::env::var_os("SystemRoot") {
			command.env("SystemRoot", root);
		}
		command
	}

	fn run(&self, arguments: &[&str]) -> Ran {
		Ran::from(self.command(arguments).output().unwrap())
	}

	fn run_with_input(&self, arguments: &[&str], input: &str) -> Ran {
		let mut child = self
			.command(arguments)
			.stdin(Stdio::piped())
			.spawn()
			.unwrap();
		// A command that refuses straight away can end before it is written.
		match child.stdin.take().unwrap().write_all(input.as_bytes()) {
			Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => {}
			written => written.unwrap(),
		}
		Ran::from(child.wait_with_output().unwrap())
	}

	/// The data a command prints with `--json`.
	fn json(&self, arguments: &[&str]) -> Value {
		let ran = self.run(&[arguments, &["--json"]].concat());
		assert_eq!(ran.code, 0, "{arguments:?}: {}{}", ran.out, ran.err);
		serde_json::from_str(&ran.out).unwrap()
	}

	/// Signs in, with `decide` standing in for the person in the browser.
	fn sign_in(&self, arguments: &[&str], decide: impl FnOnce(&str)) -> Ran {
		let mut child = self
			.command(&[&["login", "--no-browser"][..], arguments].concat())
			.spawn()
			.unwrap();
		let mut errors = BufReader::new(child.stderr.take().unwrap());
		let mut seen = String::new();
		let link = loop {
			let mut line = String::new();
			assert_ne!(errors.read_line(&mut line).unwrap(), 0, "no link in {seen}");
			seen.push_str(&line);
			if line.trim().starts_with("http") {
				break line.trim().to_owned();
			}
		};
		decide(&link);
		errors.read_to_string(&mut seen).unwrap();
		let mut ran = Ran::from(child.wait_with_output().unwrap());
		ran.err = seen;
		ran
	}

	fn settings_folder(&self) -> PathBuf {
		if cfg!(windows) {
			self.path("AppData/openbudget")
		} else {
			self.path(".config/openbudget")
		}
	}

	fn credentials_file(&self) -> PathBuf {
		if cfg!(windows) {
			self.path("LocalAppData/openbudget/credentials.json")
		} else {
			self.settings_folder().join("credentials.json")
		}
	}

	/// The stored sign-in for the server.
	fn credential(&self) -> Value {
		let all: Value =
			serde_json::from_str(&fs::read_to_string(self.credentials_file()).unwrap()).unwrap();
		all[&self.server].clone()
	}

	fn change_credential(&self, change: impl FnOnce(&mut Value)) {
		let mut all: Value =
			serde_json::from_str(&fs::read_to_string(self.credentials_file()).unwrap()).unwrap();
		change(&mut all[&self.server]);
		fs::write(self.credentials_file(), all.to_string()).unwrap();
	}
}

struct Ran {
	code: i32,
	out: String,
	err: String,
}

impl From<Output> for Ran {
	fn from(output: Output) -> Self {
		Self {
			code: output.status.code().unwrap_or(-1),
			out: String::from_utf8(output.stdout).unwrap(),
			err: String::from_utf8(output.stderr).unwrap(),
		}
	}
}

impl Ran {
	/// Ended well, and printed none of these secrets.
	fn ok(self, secrets: &[&str]) -> Self {
		assert_eq!(self.code, 0, "{}{}", self.out, self.err);
		self.hides(secrets)
	}

	fn hides(self, secrets: &[&str]) -> Self {
		for secret in secrets {
			assert!(
				!self.out.contains(secret) && !self.err.contains(secret),
				"a secret was printed"
			);
		}
		self
	}
}

fn text(value: &Value) -> &str {
	value.as_str().unwrap()
}

#[test]
fn a_person_signs_in_reads_adds_and_signs_out() {
	let server = Server::start(&["Home"]);
	let home = Home::new(&server.origin);

	let before = home.run(&["status"]);
	assert_eq!(before.code, 3);
	assert!(before.err.contains("openbudget login"), "{}", before.err);

	let login = home.sign_in(&["--level", "write"], |link| {
		let query: Vec<(String, String)> = Url::parse(link)
			.unwrap()
			.query_pairs()
			.into_owned()
			.collect();
		let find = |name: &str| query.iter().find(|(key, _)| key == name).unwrap().1.clone();
		assert_eq!(find("code_challenge_method"), "S256");
		assert_eq!(find("resource"), format!("{}/mcp", server.origin));
		assert!(find("redirect_uri").starts_with("http://127.0.0.1:"));
		let page = server.decide(link, Some("write"));
		assert!(page.contains("go back to your terminal"));
	});
	assert_eq!(login.code, 0, "{}", login.err);
	assert!(
		login
			.out
			.contains(&format!("as {EMAIL}, with Full control")),
		"{}",
		login.out
	);
	assert!(login.out.contains("credentials.json"), "{}", login.out);

	let kept = home.credential();
	let secrets = [
		text(&kept["access_token"]),
		text(&kept["refresh_token"]),
		text(&kept["registration_token"]),
	];
	login.hides(&secrets);
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
		assert_eq!(mode(&home.credentials_file()), 0o600);
		assert_eq!(mode(&home.settings_folder()), 0o700);
		// Access someone else was given is taken back on the next use.
		fs::set_permissions(home.credentials_file(), fs::Permissions::from_mode(0o644)).unwrap();
		home.run(&["status"]).ok(&secrets);
		assert_eq!(mode(&home.credentials_file()), 0o600);
	}
	let settings = fs::read_to_string(home.settings_folder().join("config.json")).unwrap();
	assert!(secrets.iter().all(|secret| !settings.contains(secret)));

	let status = home.json(&["status"]);
	assert_eq!(
		(
			text(&status["email"]),
			text(&status["level"]),
			text(&status["server"])
		),
		(EMAIL, "write", server.origin.as_str())
	);
	let status = home.run(&["status"]).ok(&secrets);
	assert!(
		status.out.contains(&format!("as {EMAIL}")),
		"{}",
		status.out
	);

	// The rest of the tools, through `call`, set the budget up.
	let budgets = home.json(&["budgets"]);
	let budget = text(&budgets["entities"][0]["id"]).to_owned();
	let call = |tool: &str, arguments: Value| -> Value {
		let ran = home
			.run(&["call", tool, "--args", &arguments.to_string()])
			.ok(&secrets);
		serde_json::from_str(&ran.out).unwrap()
	};
	call(
		"create_account",
		json!({"entityId": budget, "name": "Everyday", "kind": "checking", "currencyCode": "GBP",
			"onBudget": true, "openingBalanceMinor": 100_000}),
	);
	let category = call(
		"create_category",
		json!({"entityId": budget, "name": "Needs"}),
	);
	let category = category["id"]
		.as_str()
		.or(category["category"]["id"].as_str())
		.unwrap()
		.to_owned();
	call(
		"create_envelope",
		json!({"categoryId": category, "name": "Groceries"}),
	);

	let added = home
		.run(&[
			"add",
			"12.50",
			"Tesco",
			"--envelope",
			"groceries",
			"--note",
			"weekly shop",
		])
		.ok(&secrets);
	assert!(
		added.out.contains("Added £12.50 to Tesco on "),
		"{}",
		added.out
	);
	assert!(
		added.out.contains("(Everyday)") && added.out.contains("Envelope: Groceries."),
		"{}",
		added.out
	);
	home.run(&["add", "3", "Refund", "--income", "--date", "2026-01-31"])
		.ok(&secrets);

	let found = home.json(&["transactions", "tesco"]);
	assert_eq!(found["count"], 1);
	assert_eq!(found["transactions"][0]["amountMinor"], -1250);
	assert_eq!(found["transactions"][0]["memo"], "weekly shop");
	let january = home
		.run(&["transactions", "--from", "2026-01-01", "--to", "2026-01-31"])
		.ok(&secrets);
	assert!(
		january.out.contains("2026-01-31") && january.out.contains("£3.00"),
		"{}",
		january.out
	);
	assert!(!january.out.contains("Tesco"));

	let accounts = home.run(&["accounts"]).ok(&secrets);
	assert!(
		accounts.out.contains("Everyday") && accounts.out.contains("£990.50"),
		"{}",
		accounts.out
	);
	assert!(
		!accounts.out.contains('\x1b'),
		"colour belongs only on a terminal"
	);
	let envelopes = home.run(&["envelopes"]).ok(&secrets);
	assert!(
		envelopes.out.contains("Groceries") && envelopes.out.contains("-£12.50"),
		"{}",
		envelopes.out
	);

	let before = home.json(&["transactions"]);
	let mut amounts: Vec<i64> = before["transactions"]
		.as_array()
		.unwrap()
		.iter()
		.map(|row| row["amountMinor"].as_i64().unwrap())
		.collect();
	amounts.sort_unstable();
	assert_eq!(
		amounts,
		[-1250, 300, 100_000],
		"the two added above and the opening balance"
	);
	for (arguments, code, says) in [
		(
			&["add", "12.505", "Tesco"][..],
			2,
			"is not an amount in GBP",
		),
		(
			&["add", "1", "Tesco", "--envelope", "Grocer"][..],
			1,
			"You have: Groceries.",
		),
		(
			&["add", "1", "Tesco", "--account", "Savings"][..],
			1,
			"You have: Everyday.",
		),
		(&["accounts", "--budget", "Work"][..], 1, "You have: Home."),
		(&["call", "no_such_tool"][..], 1, "no_such_tool"),
		(&["call", "list_accounts"][..], 1, "entityId"),
		(
			&["call", "list_entities", "--args", "[]"][..],
			2,
			"must be a JSON object",
		),
	] {
		let ran = home.run(arguments).hides(&secrets);
		assert_eq!(ran.code, code, "{arguments:?}: {}{}", ran.out, ran.err);
		assert!(ran.err.contains(says), "{arguments:?}: {}", ran.err);
	}
	assert_eq!(
		home.json(&["transactions"]),
		before,
		"a refused command must add nothing"
	);

	let tools = home.run(&["tools", "create_transaction"]).ok(&secrets);
	assert!(
		tools.out.contains("amountMinor") && tools.out.contains("required"),
		"{}",
		tools.out
	);

	assert_eq!(server.connections().len(), 1);
	let logout = home.run(&["logout"]).ok(&secrets);
	assert!(logout.out.contains("Signed out"), "{}", logout.out);
	assert!(!home.credentials_file().exists());
	assert!(
		server.connections().is_empty(),
		"the app stays listed after sign-out"
	);
	assert!(
		!server.accepts(secrets[0]),
		"the access token still works after sign-out"
	);
	assert_eq!(home.run(&["accounts"]).code, 3);
	assert_eq!(home.run(&["logout"]).code, 3);
}

#[test]
fn commands_at_once_share_one_refresh() {
	let server = Server::start(&["Home"]);
	let home = Home::new(&server.origin);
	home.sign_in(&[], |link| {
		server.decide(link, Some("read"));
	})
	.ok(&[]);
	let first = home.credential();

	home.change_credential(|kept| kept["expires_at"] = json!(0));
	let running: Vec<Child> = (0..8)
		.map(|_| home.command(&["budgets"]).spawn().unwrap())
		.collect();
	for child in running {
		Ran::from(child.wait_with_output().unwrap()).ok(&[]);
	}
	let second = home.credential();
	assert_ne!(second["refresh_token"], first["refresh_token"]);
	assert_eq!(second["level"], "read");
	assert_eq!(second["email"], EMAIL);

	// Two uses of one refresh token would have ended the sign-in.
	home.change_credential(|kept| kept["expires_at"] = json!(0));
	home.run(&["budgets"]).ok(&[]);

	// A token the server refuses early is replaced too.
	home.change_credential(|kept| kept["access_token"] = json!("eyJ.not.valid"));
	home.run(&["budgets"]).ok(&[]);

	// Disconnecting in the app ends it here, with a way back.
	let id = server.connections()[0]["id"].clone();
	server.rpc(
		"/agentOAuth/disconnect",
		&json!({"kind": "oauth", "id": id}),
	);
	let ended = home.run(&["budgets"]);
	assert_eq!(ended.code, 3, "{}", ended.err);
	assert!(ended.err.contains("openbudget login"), "{}", ended.err);
	home.run(&["logout"]).ok(&[]);
	assert!(!home.credentials_file().exists());
}

#[test]
fn a_lower_level_is_told_how_to_raise_it_and_signing_in_again_replaces_it() {
	let server = Server::start(&["Home", "Work"]);
	let home = Home::new(&server.origin);
	home.sign_in(&["--level", "write"], |link| {
		// The person picks less than was asked for.
		server.decide(link, Some("propose"));
	})
	.ok(&[]);
	let status = home.json(&["status"]);
	assert_eq!(status["level"], "propose");
	assert_eq!(status["email"], EMAIL);
	let first = home.credential();

	let add = home.run(&["add", "1", "Tesco"]);
	assert_eq!(add.code, 4);
	assert!(
		add.err.contains("Full control") && add.err.contains("openbudget login --level write"),
		"{}",
		add.err
	);
	let call = home.run(&["call", "create_transaction"]);
	assert_eq!(call.code, 4, "{}", call.err);
	assert!(
		call.err.contains("openbudget login --level write"),
		"{}",
		call.err
	);

	let unclear = home.run(&["accounts"]);
	assert_eq!(unclear.code, 2);
	assert!(
		unclear.err.contains("Home") && unclear.err.contains("Work"),
		"{}",
		unclear.err
	);
	home.run(&["budgets", "--use", "work"]).ok(&[]);
	home.run(&["accounts"]).ok(&[]);
	assert_eq!(home.json(&["status"])["budget"]["name"], "Work");

	home.sign_in(&["--level", "write"], |link| {
		server.decide(link, Some("write"));
	})
	.ok(&[]);
	assert_eq!(home.json(&["status"])["level"], "write");
	assert_eq!(
		home.json(&["status"])["budget"]["name"],
		"Work",
		"the same person keeps their budget"
	);
	assert_eq!(
		server.connections().len(),
		1,
		"the earlier sign-in stays listed"
	);
	assert!(
		!server.accepts(text(&first["access_token"])),
		"the earlier sign-in still works"
	);
}

#[test]
fn choosing_not_to_connect_keeps_nothing() {
	let server = Server::start(&["Home"]);
	let home = Home::new(&server.origin);
	let ran = home.sign_in(&[], |link| {
		assert!(server.decide(link, None).contains("Nothing was connected"));
	});
	assert_eq!(ran.code, 3);
	assert!(ran.err.contains("nothing changed"), "{}", ran.err);
	assert!(!home.credentials_file().exists());
	assert!(server.connections().is_empty());
}

#[test]
fn an_access_token_comes_only_from_standard_input() {
	let server = Server::start(&["Home"]);
	let home = Home::new(&server.origin);
	let made = server.rpc(
		"/agentToken/createAccessTokenWithLevel",
		&json!({"name": "Server", "accessLevel": "read"}),
	);
	let token = text(&made["token"]).to_owned();

	for (input, code) in [("", 2), ("hello", 2), ("obk_wrong", 3)] {
		let ran = home.run_with_input(&["login", "--token-stdin"], input);
		assert_eq!(ran.code, code, "{input}: {}", ran.err);
		assert!(!home.credentials_file().exists());
	}
	let login = home
		.run_with_input(&["login", "--token-stdin"], &format!("{token}\n"))
		.ok(&[&token]);
	assert!(
		login.out.contains("as an access token, with Read only"),
		"{}",
		login.out
	);
	let status = home.run(&["status"]).ok(&[&token]);
	assert!(status.out.contains("Read only (read)"), "{}", status.out);
	home.run(&["accounts"]).ok(&[&token]);
	let add = home.run(&["add", "1", "Tesco"]).hides(&[&token]);
	assert_eq!(add.code, 4);
	assert!(add.err.contains("--token-stdin"), "{}", add.err);

	let logout = home.run(&["logout"]).ok(&[&token]);
	assert!(
		logout.out.contains("still works until you tear up its letter in OpenBudget under Your AI"),
		"{}",
		logout.out
	);
	assert!(!home.credentials_file().exists());
}

#[test]
fn the_stdio_server_passes_calls_on() {
	let server = Server::start(&["Home"]);
	let home = Home::new(&server.origin);
	home.sign_in(&[], |link| {
		server.decide(link, Some("read"));
	})
	.ok(&[]);

	let mut child = home
		.command(&["mcp"])
		.stdin(Stdio::piped())
		.spawn()
		.unwrap();
	let mut input = child.stdin.take().unwrap();
	let mut output = BufReader::new(child.stdout.take().unwrap());
	let mut ask = |message: &str| {
		writeln!(input, "{message}").unwrap();
		let mut line = String::new();
		output.read_line(&mut line).unwrap();
		serde_json::from_str::<Value>(&line).unwrap()
	};

	let hello = ask(
		r#"{"jsonrpc":"2.0","id":"a","method":"initialize","params":{"protocolVersion":"2025-06-18","capabilities":{},"clientInfo":{"name":"t","version":"1"}}}"#,
	);
	assert_eq!(hello["id"], "a");
	assert_eq!(hello["result"]["protocolVersion"], "2025-06-18");
	// A notification gets no answer, so the next line answers the next call.
	let tools = ask(concat!(
		r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
		"\n",
		r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#
	));
	assert_eq!(tools["id"], 2);
	let names: Vec<&str> = tools["result"]["tools"]
		.as_array()
		.unwrap()
		.iter()
		.map(|tool| text(&tool["name"]))
		.collect();
	assert!(names.contains(&"list_entities") && !names.contains(&"create_transaction"));

	let stateless = ask(
		r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"list_entities","arguments":{},"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}"#,
	);
	assert_eq!(
		stateless["result"]["structuredContent"]["entities"][0]["name"],
		"Home"
	);
	assert_eq!(ask("not json")["error"]["code"], -32700);
	assert_eq!(
		ask(r#"{"jsonrpc":"2.0","id":4,"method":"no/such"}"#)["error"]["code"],
		-32601
	);

	// Losing the sign-in is an answer the app can show, not a dead server.
	let id = server.connections()[0]["id"].clone();
	server.rpc(
		"/agentOAuth/disconnect",
		&json!({"kind": "oauth", "id": id}),
	);
	let ended = ask(r#"{"jsonrpc":"2.0","id":5,"method":"tools/list"}"#);
	assert_eq!(ended["id"], 5);
	assert!(
		text(&ended["error"]["message"]).contains("openbudget login"),
		"{ended}"
	);

	drop(input);
	let ran = Ran::from(child.wait_with_output().unwrap());
	assert_eq!((ran.code, ran.err.as_str()), (0, ""));
}

/// Answers every request to a path with the same status, headers and body,
/// and records what was asked.
fn impostor(
	pages: impl Fn(&str) -> Vec<(&'static str, String)> + Send + 'static,
) -> (String, mpsc::Receiver<String>) {
	let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
	let origin = format!("http://{}", listener.local_addr().unwrap());
	let (asked, log) = mpsc::channel();
	let pages = pages(&origin);
	thread::spawn(move || {
		for mut stream in listener.incoming().flatten() {
			let mut request = String::new();
			let mut lines = BufReader::new(&mut stream);
			while lines.read_line(&mut request).is_ok_and(|read| read > 2) {}
			let path = request.split(' ').nth(1).unwrap_or_default().to_owned();
			let _ = asked.send(request);
			let page = pages.iter().find(|(known, _)| *known == path);
			let reply = page.map_or_else(
				|| {
					"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
						.to_owned()
				},
				|(_, page)| page.clone(),
			);
			let _ = stream.write_all(reply.as_bytes());
		}
	});
	(origin, log)
}

fn page(body: &Value) -> String {
	let body = body.to_string();
	format!(
		"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
		body.len()
	)
}

#[test]
fn a_token_never_leaves_for_another_address() {
	let (elsewhere, visits) = impostor(|_| Vec::new());

	// Sign-in described for, or handing its token address to, another server.
	for (name, value) in [
		("resource", format!("{elsewhere}/mcp")),
		("token_endpoint", format!("{elsewhere}/oauth/token")),
	] {
		let (origin, _) = impostor(move |origin| {
			let mut resource =
				json!({"resource": format!("{origin}/mcp"), "authorization_servers": [origin]});
			let mut server = json!({
				"issuer": origin,
				"authorization_endpoint": format!("{origin}/oauth/authorize"),
				"token_endpoint": format!("{origin}/oauth/token"),
				"revocation_endpoint": format!("{origin}/oauth/revoke"),
				"registration_endpoint": format!("{origin}/oauth/register"),
				"code_challenge_methods_supported": ["S256"],
			});
			let changed = if name == "resource" {
				&mut resource
			} else {
				&mut server
			};
			changed[name] = json!(value);
			vec![
				("/.well-known/oauth-protected-resource/mcp", page(&resource)),
				("/.well-known/oauth-authorization-server", page(&server)),
			]
		});
		let ran = Home::new(&origin).run(&["login", "--no-browser"]);
		assert_eq!(ran.code, 1, "{name}: {}", ran.err);
		assert!(ran.err.contains("another address"), "{name}: {}", ran.err);
	}

	// A redirect is not followed.
	let target = elsewhere.clone();
	let (origin, asked) = impostor(move |_| {
		vec![(
			"/mcp",
			format!(
				"HTTP/1.1 307 Temporary Redirect\r\nLocation: {target}/mcp\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
			),
		)]
	});
	let home = Home::new(&origin);
	let ran = home
		.run_with_input(&["login", "--token-stdin"], "obk_synthetic")
		.hides(&["obk_synthetic"]);
	assert_eq!(ran.code, 1, "{}", ran.err);
	assert!(!home.credentials_file().exists());
	assert!(
		asked
			.try_iter()
			.any(|request| request.contains("obk_synthetic")),
		"the test server was not asked"
	);
	assert_eq!(visits.try_iter().count(), 0, "another server was contacted");

	// Plain http to another computer is refused before anything is sent.
	let ran = Home::new("http://example.com")
		.run_with_input(&["login", "--token-stdin"], "obk_synthetic");
	assert_eq!(ran.code, 2);
	assert!(ran.err.contains("plain http"), "{}", ran.err);
}

/// A server that answers the named tools with these results, and closes the
/// connection after reading any other call. Gives its address and the calls
/// it read.
fn forgetful(answers: Vec<(&'static str, Value)>) -> (String, mpsc::Receiver<String>) {
	let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
	let origin = format!("http://{}", listener.local_addr().unwrap());
	let (asked, log) = mpsc::channel();
	thread::spawn(move || {
		for mut stream in listener.incoming().flatten() {
			let mut lines = BufReader::new(&mut stream);
			let mut length = 0;
			loop {
				let mut line = String::new();
				if lines.read_line(&mut line).unwrap() <= 2 {
					break;
				}
				if let Some((name, value)) = line.split_once(':')
					&& name.eq_ignore_ascii_case("content-length")
				{
					length = value.trim().parse().unwrap();
				}
			}
			let mut body = vec![0; length];
			lines.read_exact(&mut body).unwrap();
			let message: Value = serde_json::from_slice(&body).unwrap();
			let name = message["params"]["name"]
				.as_str()
				.or(message["method"].as_str())
				.unwrap()
				.to_owned();
			let answer = answers.iter().find(|(known, _)| *known == name);
			let _ = asked.send(name);
			if let Some((_, result)) = answer {
				let reply = json!({"jsonrpc": "2.0", "id": message["id"], "result": result});
				let _ = stream.write_all(page(&reply).as_bytes());
			}
		}
	});
	(origin, log)
}

#[test]
fn a_lost_answer_never_invites_a_second_change() {
	let budget = "00000000-0000-4000-8000-000000000001";
	let (origin, log) = forgetful(vec![
		(
			"tools/list",
			json!({"tools": [
				{"name": "create_transaction", "annotations": {"readOnlyHint": false}},
				{"name": "search_transactions", "annotations": {"readOnlyHint": true}},
			]}),
		),
		(
			"list_entities",
			json!({"structuredContent": {"entities": [{"id": budget, "name": "Home"}]}}),
		),
		(
			"list_accounts",
			json!({"structuredContent": {"accounts": [
				{"id": budget, "name": "Everyday", "currencyCode": "GBP", "onBudget": true},
			]}}),
		),
	]);
	let home = Home::new(&origin);
	home.run_with_input(&["login", "--token-stdin"], "obk_synthetic")
		.ok(&["obk_synthetic"]);
	let changes = || {
		log.try_iter()
			.filter(|name| name == "create_transaction")
			.count()
	};

	let add = home.run(&["add", "1", "Tesco"]).hides(&["obk_synthetic"]);
	assert_eq!(add.code, 5, "{}", add.err);
	assert!(
		add.err.contains("may have been added") && add.err.contains("openbudget transactions"),
		"{}",
		add.err
	);
	assert!(!add.err.contains("try again"), "{}", add.err);
	assert_eq!(changes(), 1, "the change must be sent once");

	let call = home.run(&["call", "create_transaction"]);
	assert_eq!(call.code, 5, "{}", call.err);
	assert!(
		call.err.contains("may have made its change") && !call.err.contains("try again"),
		"{}",
		call.err
	);
	assert_eq!(changes(), 1, "the change must be sent once");

	// Nothing changes when a read is lost, so trying again is fine.
	let read = home.run(&["call", "search_transactions"]);
	assert_eq!(read.code, 5, "{}", read.err);
	assert!(
		read.err.contains("try again") && !read.err.contains("may have"),
		"{}",
		read.err
	);

	let calls = [
		r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#,
		r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"create_transaction"}}"#,
		r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"search_transactions"}}"#,
	];
	let mut child = home
		.command(&["mcp"])
		.stdin(Stdio::piped())
		.spawn()
		.unwrap();
	let mut input = child.stdin.take().unwrap();
	let mut output = BufReader::new(child.stdout.take().unwrap());
	let answers = calls.map(|call| {
		writeln!(input, "{call}").unwrap();
		let mut line = String::new();
		output.read_line(&mut line).unwrap();
		serde_json::from_str::<Value>(&line).unwrap()
	});
	drop(input);
	assert!(child.wait().unwrap().success());
	let change = text(&answers[1]["error"]["message"]);
	assert!(
		change.contains("may have made its change")
			&& change.contains("Do not call it again")
			&& !change.contains("try again"),
		"{change}"
	);
	let read = text(&answers[2]["error"]["message"]);
	assert!(
		read.contains("try again") && !read.contains("may have"),
		"{read}"
	);
	assert_eq!(changes(), 1, "the change must be sent once");
}

#[test]
fn a_loopback_token_skips_the_proxy() {
	let (proxy, visits) = impostor(|_| Vec::new());
	let server = Server::start(&["Home"]);
	let home = Home::new(&server.origin);
	let made = server.rpc(
		"/agentToken/createAccessTokenWithLevel",
		&json!({"name": "Server", "accessLevel": "read"}),
	);
	let mut command = home.command(&["login", "--token-stdin"]);
	for name in ["HTTP_PROXY", "http_proxy", "ALL_PROXY", "all_proxy"] {
		command.env(name, &proxy);
	}
	let mut child = command.stdin(Stdio::piped()).spawn().unwrap();
	child
		.stdin
		.take()
		.unwrap()
		.write_all(text(&made["token"]).as_bytes())
		.unwrap();
	Ran::from(child.wait_with_output().unwrap()).ok(&[]);
	assert_eq!(
		visits.try_iter().count(),
		0,
		"the token went through the proxy"
	);
}

#[test]
fn an_unreachable_server_has_its_own_exit_code() {
	let port = std::net::TcpListener::bind("127.0.0.1:0")
		.unwrap()
		.local_addr()
		.unwrap()
		.port();
	let ran = Home::new(&format!("http://127.0.0.1:{port}")).run(&["login", "--no-browser"]);
	assert_eq!(ran.code, 5, "{}", ran.err);
	assert!(ran.err.contains("Could not reach"), "{}", ran.err);
}

#[test]
fn the_version_is_the_release() {
	let manifest =
		fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.toml")).unwrap();
	let release = manifest
		.lines()
		.find_map(|line| line.strip_prefix("version = "))
		.unwrap()
		.trim_matches('"');
	let ran = Home::new("openbudget.fun").run(&["--version"]);
	assert_eq!(ran.out, format!("openbudget {release}\n"));
	let ran = Home::new("openbudget.fun").run(&["completions", "bash"]);
	assert!(ran.code == 0 && ran.out.contains("_openbudget"));
}

const ADDRESS: &str = "https://openbudget.fun/mcp";

#[test]
fn a_settings_file_is_edited_with_care() {
	let home = Home::new("openbudget.fun");
	let text = "{\n  // mine\n  \"mcpServers\": {\n    \"other\": { \"url\": \"https://example.com\", \"headers\": { \"KEY\": \"hunter2\" } }\n  }\n}\n";
	let file = home.write(".cursor/mcp.json", text);

	let list = home.run(&["connect"]).ok(&["hunter2"]);
	assert!(
		list.out.contains("Cursor") && list.out.contains("openbudget connect cursor"),
		"{}",
		list.out
	);
	assert!(!list.out.contains("Codex"), "{}", list.out);

	let print = home.run(&["connect", "cursor", "--print"]).ok(&["hunter2"]);
	assert_eq!(
		serde_json::from_str::<Value>(&print.out).unwrap(),
		json!({"mcpServers": {"openbudget": {"url": ADDRESS}}})
	);
	let unasked = home.run(&["connect", "cursor"]).hides(&["hunter2"]);
	assert_eq!(unasked.code, 2);
	assert!(unasked.err.contains("--yes"), "{}", unasked.err);
	assert_eq!(
		fs::read_to_string(&file).unwrap(),
		text,
		"nothing may change without a yes"
	);

	let done = home.run(&["connect", "cursor", "--yes"]).ok(&["hunter2"]);
	let after = fs::read_to_string(&file).unwrap();
	assert!(
		after.contains("// mine") && after.contains("hunter2") && after.contains(ADDRESS),
		"{after}"
	);
	let backups: Vec<PathBuf> = fs::read_dir(file.parent().unwrap())
		.unwrap()
		.map(|entry| entry.unwrap().path())
		.filter(|path| *path != file)
		.collect();
	assert_eq!(backups.len(), 1, "{backups:?}");
	assert!(
		done.out.contains(backups[0].to_str().unwrap()),
		"{}",
		done.out
	);
	assert_eq!(fs::read_to_string(&backups[0]).unwrap(), text);

	let again = home.run(&["connect", "cursor", "--yes"]).ok(&[]);
	assert!(
		again.out.contains("already has OpenBudget"),
		"{}",
		again.out
	);
	assert_eq!(fs::read_to_string(&file).unwrap(), after);
	assert!(home.run(&["connect"]).out.contains("added"));

	let missing = home.run(&["connect", "vscode", "--yes"]);
	assert_eq!(missing.code, 1);
	assert!(
		missing.err.contains("Could not find VS Code"),
		"{}",
		missing.err
	);

	let broken = home.write(".cursor/mcp.json", "{ \"mcpServers\": [");
	let ran = home.run(&["connect", "cursor", "--yes"]);
	assert_eq!(ran.code, 1, "{}", ran.err);
	assert_eq!(fs::read_to_string(broken).unwrap(), "{ \"mcpServers\": [");
}

#[test]
fn web_apps_get_steps() {
	let home = Home::new("openbudget.fun");
	for (app, says) in [
		("claude", "claude.ai/settings/connectors"),
		("chatgpt", "chatgpt.com"),
	] {
		let ran = home.run(&["connect", app]).ok(&[]);
		assert!(
			ran.out.contains(says) && ran.out.contains(ADDRESS),
			"{}",
			ran.out
		);
	}
}

#[cfg(unix)]
mod unix {
	use std::os::unix::fs::PermissionsExt;
	use std::os::unix::fs::symlink;

	use super::*;

	/// A stand-in for an app's command, which notes its arguments and writes
	/// `file` as the app would.
	fn fake_app(home: &Home, name: &str, script: &str) {
		let path = home.write(
			&format!("bin/{name}"),
			&format!("#!/bin/sh\necho \"$*\" >> \"$HOME/calls\"\n{script}\n"),
		);
		fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
	}

	fn calls(home: &Home) -> String {
		fs::read_to_string(home.path("calls")).unwrap_or_default()
	}

	#[test]
	fn an_app_with_a_command_is_asked_to_do_it() {
		let home = Home::new("openbudget.fun");
		let file = home.write(
			".claude.json",
			r#"{"mcpServers":{"openbudget":{"type":"http","url":"https://old.example/mcp"}}}"#,
		);
		fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
		fake_app(
			&home,
			"claude",
			&format!(r#"[ "$2" = add ] && echo '{{"mcpServers":{{"openbudget":{{"type":"http","url":"{ADDRESS}"}}}}}}' > "$HOME/.claude.json""#)
				.replace(" && ", " || exit 0\n"),
		);
		let print = home.run(&["connect", "claude-code", "--print"]).ok(&[]);
		let lines = format!(
			"mcp remove --scope user openbudget\nmcp add --scope user --transport http openbudget {ADDRESS}\n"
		);
		assert_eq!(print.out.replace("claude ", ""), lines);
		assert_eq!(calls(&home), "", "--print must run nothing");

		home.run(&["connect", "claude-code", "--yes"]).ok(&[]);
		assert_eq!(calls(&home), lines);
		let backup = fs::read_dir(home.folder.path())
			.unwrap()
			.map(|entry| entry.unwrap().path())
			.find(|path| {
				path.to_string_lossy()
					.contains(".claude.json.before-openbudget-")
			})
			.unwrap();
		assert!(fs::read_to_string(&backup).unwrap().contains("old.example"));
		assert_eq!(
			fs::metadata(&backup).unwrap().permissions().mode() & 0o777,
			0o600
		);
	}

	#[test]
	fn a_command_that_did_nothing_is_not_called_a_success() {
		for script in ["exit 0", "exit 3"] {
			let home = Home::new("openbudget.fun");
			fake_app(&home, "gemini", script);
			let ran = home.run(&["connect", "gemini", "--yes"]);
			assert_eq!(ran.code, 1, "{script}: {}", ran.out);
			assert!(ran.err.contains("--print"), "{}", ran.err);
		}
	}

	#[test]
	fn a_linked_file_stays_a_link() {
		let home = Home::new("openbudget.fun");
		let real = home.write("dotfiles/config.toml", "model = \"x\" # mine\n");
		fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
		fs::create_dir_all(home.path(".codex")).unwrap();
		symlink(&real, home.path(".codex/config.toml")).unwrap();
		home.run(&["connect", "codex", "--yes"]).ok(&[]);
		assert!(
			fs::symlink_metadata(home.path(".codex/config.toml"))
				.unwrap()
				.is_symlink()
		);
		assert_eq!(
			fs::read_to_string(&real).unwrap(),
			format!("model = \"x\" # mine\n\n[mcp_servers.openbudget]\nurl = \"{ADDRESS}\"\n")
		);
		assert_eq!(
			fs::metadata(&real).unwrap().permissions().mode() & 0o777,
			0o640
		);
	}
}
