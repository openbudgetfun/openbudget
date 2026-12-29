//! Runs OpenCode as someone's AI app: a fresh home in `/tmp`, OpenBudget as
//! its only MCP server, none of its own tools, and one model.

use std::process::Stdio;
use std::time::Duration;
use std::time::Instant;

use serde_json::Value;
use serde_json::json;
use tempfile::TempDir;

const PLUGIN: &str = include_str!("isolation.js");
/// The Money guide's own model, on the service the app uses.
pub(super) const MODEL: &str = "opencode/deepseek-v4.1-flash";
/// The longest one message may take.
const LIMIT: Duration = Duration::from_secs(300);
/// An assistant like any other. What it knows of OpenBudget comes over MCP.
const SYSTEM: &str = "You are a helpful personal assistant.";

pub(super) struct App {
	home: TempDir,
	key: String,
	session: Option<String>,
}

/// What came back for one message.
#[derive(Default)]
pub(super) struct Reply {
	pub text: String,
	pub error: Option<String>,
	pub seconds: f32,
	pub steps: usize,
	/// Every prompt token of every step, cached ones among them.
	pub input: i64,
	pub cached: i64,
	pub output: i64,
	/// The part of `input` that was tool definitions, by their share of each
	/// request's bytes.
	pub definitions: i64,
}

impl App {
	pub(super) fn new(url: &str, token: &str, key: &str) -> Self {
		let home = tempfile::Builder::new().prefix("mcp-eval-").tempdir_in("/tmp").unwrap();
		let plugin = home.path().join("work/.opencode/plugins/mcp-eval");
		std::fs::create_dir_all(&plugin).unwrap();
		std::fs::write(plugin.join("index.js"), PLUGIN).unwrap();
		let config = json!({
			"agents": {"assistant": {"mode": "primary", "system": SYSTEM}},
			"enabled_providers": ["opencode"],
			"permissions": [
				{"action": "*", "resource": "*", "effect": "deny"},
				{"action": "openbudget_*", "resource": "*", "effect": "allow"},
			],
			"mcp": {"servers": {"openbudget": {
				"type": "remote", "url": url, "headers": {"Authorization": format!("Bearer {token}")},
			}}},
			"compaction": {"auto": false},
			"snapshot": false,
			"warming": false,
			"username": "someone",
		});
		std::fs::write(home.path().join("work/opencode.json"), config.to_string()).unwrap();
		Self { home, key: key.to_owned(), session: None }
	}

	/// Says `message`, in the conversation so far.
	pub(super) async fn say(&mut self, message: &str) -> Reply {
		let root = self.home.path();
		let work = root.join("work");
		let requests = work.join("requests.ndjson");
		let _ = std::fs::remove_file(&requests);
		let mut command = tokio::process::Command::new("opencode");
		command
			.env_clear()
			.env("PATH", std::env::var_os("PATH").unwrap_or_default())
			.env("HOME", root)
			.env("TMPDIR", root)
			.env("LANG", "en_GB.UTF-8")
			.env("OPENCODE_API_KEY", &self.key)
			.current_dir(&work)
			.args(["run", "--standalone", "--format", "json", "--agent", "assistant", "--model", MODEL])
			.stdin(Stdio::null())
			.kill_on_drop(true);
		for (name, folder) in [("DATA", "data"), ("CONFIG", "config"), ("STATE", "state"), ("CACHE", "cache")] {
			command.env(format!("XDG_{name}_HOME"), root.join(folder));
		}
		match &self.session {
			Some(id) => command.args(["--session", id]),
			None => command.args(["--title", "Made-up household"]),
		};
		command.arg("--").arg(message);
		let started = Instant::now();
		let output = tokio::time::timeout(LIMIT, command.output()).await;
		let mut reply = Reply { seconds: started.elapsed().as_secs_f32(), ..Reply::default() };
		let output = match output {
			Err(_) => {
				reply.error = Some("no answer in time".into());
				return reply;
			}
			Ok(output) => output.unwrap(),
		};
		let sizes: Vec<Value> = std::fs::read_to_string(&requests)
			.unwrap_or_default()
			.lines()
			.filter_map(|line| serde_json::from_str(line).ok())
			.collect();
		for event in String::from_utf8_lossy(&output.stdout).lines() {
			let Ok(event) = serde_json::from_str::<Value>(event) else { continue };
			if let Some(id) = event["sessionID"].as_str() {
				self.session = Some(id.to_owned());
			}
			reply.read(&event, &sizes);
		}
		if reply.error.is_none() && !output.status.success() {
			let why = String::from_utf8_lossy(&output.stderr).replace(&self.key, "[key]");
			reply.error = Some(format!("{}: {}", output.status, why.trim()));
		}
		reply
	}
}

impl Reply {
	fn read(&mut self, event: &Value, sizes: &[Value]) {
		let part = &event["part"];
		match event["type"].as_str() {
			Some("text") => {
				if !self.text.is_empty() {
					self.text.push_str("\n\n");
				}
				self.text.push_str(part["text"].as_str().unwrap_or_default());
			}
			Some("step_finish") => {
				let count = |value: &Value| value.as_i64().unwrap_or(0);
				let tokens = &part["tokens"];
				let cached = count(&tokens["cache"]["read"]);
				let input = count(&tokens["input"]) + cached + count(&tokens["cache"]["write"]);
				if let Some(size) = sizes.get(self.steps) {
					let tools = count(&size["toolBytes"]);
					let all = tools + count(&size["messageBytes"]);
					self.definitions += input * tools / all.max(1);
				}
				self.steps += 1;
				self.input += input;
				self.cached += cached;
				self.output += count(&tokens["output"]) + count(&tokens["reasoning"]);
			}
			Some("error") => {
				let error = &event["error"];
				let message = error["message"].as_str().map_or_else(|| error.to_string(), str::to_owned);
				self.error.get_or_insert(message);
			}
			_ => {}
		}
	}
}
