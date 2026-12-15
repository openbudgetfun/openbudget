use std::env;
use std::ffi::OsStr;
use std::ffi::OsString;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::process::Stdio;
use std::thread;
use std::time::Duration;
use std::time::Instant;

use anyhow::Context;
use anyhow::Result;
use anyhow::ensure;
use serde::Deserialize;
use serde::Serialize;
use serde_json::Value;
use serde_json::json;
use tempfile::TempDir;

pub const MODEL: &str = "opencode-go/deepseek-v4.1-flash";
pub const CLI_VERSION: &str = "opencode v2.4.3";
const LIMIT: Duration = Duration::from_secs(240);
const PLUGIN: &str = include_str!("isolation.js");

pub struct Runner {
	executable: PathBuf,
	key: OsString,
	path: OsString,
	root: TempDir,
}

#[derive(Default, Debug, Deserialize, Serialize)]
pub struct Tokens {
	pub input: u64,
	pub output: u64,
	#[serde(default)]
	pub reasoning: u64,
	#[serde(default)]
	pub cache: Cache,
}

#[derive(Default, Debug, Deserialize, Serialize)]
pub struct Cache {
	#[serde(default)]
	pub read: u64,
	#[serde(default)]
	pub write: u64,
}

impl Tokens {
	pub fn add(&mut self, other: Self) {
		self.input += other.input;
		self.output += other.output;
		self.reasoning += other.reasoning;
		self.cache.read += other.cache.read;
		self.cache.write += other.cache.write;
	}

	pub fn input_total(&self) -> u64 {
		self.input + self.cache.read + self.cache.write
	}

	pub fn output_total(&self) -> u64 {
		self.output + self.reasoning
	}

	/// Models.dev OpenCode Go catalog, 2026-12-03. These are token-equivalent
	/// USD estimates. A Go subscription may cover the actual usage.
	pub fn equivalent_usd(&self) -> f64 {
		((self.input + self.cache.write) as f64 * 0.15
			+ self.cache.read as f64 * 0.003
			+ self.output_total() as f64 * 0.60)
			/ 1_000_000.0
	}
}

#[derive(Default, Debug, Deserialize, Serialize)]
pub struct Observation {
	pub media: Vec<String>,
	pub model: String,
	pub purpose: String,
}

#[derive(Default)]
pub struct Response {
	pub text: String,
	pub events: String,
	pub stderr: String,
	pub error: Option<String>,
	pub finish: Option<String>,
	pub tokens: Option<Tokens>,
	pub reported_cost: Option<f64>,
	pub observation: Option<Observation>,
	pub latency_ms: u64,
}

impl Runner {
	pub fn new(key: OsString) -> Result<Self> {
		ensure!(!key.is_empty(), "OPENCODE_API_KEY is empty");
		let path = env::var_os("PATH").context("PATH is unavailable")?;
		let executable = env::split_paths(&path)
			.map(|dir| dir.join("opencode"))
			.find(|path| path.is_absolute() && path.is_file())
			.context("opencode is missing from PATH")?;
		// Use an anonymous directory outside the repo and user home.
		let root = tempfile::Builder::new()
			.prefix("intake-eval-")
			.tempdir_in("/tmp")?;

		let runner = Self {
			executable,
			key,
			path,
			root,
		};
		let version = runner.command().arg("--version").output()?;
		ensure!(
			version.status.success()
				&& String::from_utf8_lossy(&version.stdout).trim() == CLI_VERSION,
			"expected {CLI_VERSION} for the verified isolation hook and NDJSON format"
		);

		Ok(runner)
	}

	pub fn case_dir(&self) -> Result<TempDir> {
		Ok(tempfile::Builder::new()
			.prefix("case-")
			.tempdir_in(self.root.path())?)
	}

	pub fn run(&self, dir: &Path, system: &str, prompt: &str, files: &[&str]) -> Result<Response> {
		self.prepare(dir, system, prompt)?;
		self.invoke(dir, prompt, files)
	}

	fn prepare(&self, dir: &Path, system: &str, prompt: &str) -> Result<()> {
		let plugins = dir.join(".opencode/plugins/intake-eval-isolation");
		fs::create_dir_all(&plugins)?;
		fs::write(plugins.join("index.js"), PLUGIN)?;
		fs::write(dir.join("extractor.txt"), system)?;
		fs::write(dir.join("prompt.txt"), prompt)?;
		let config = json!({
			"agents": {"intake": {"mode": "primary", "system": system, "steps": 1}},
			"enabled_providers": ["opencode-go"],
			"providers": {"opencode-go": {"settings": {"baseURL": "http://127.0.0.1:0"}}},

			"compaction": {"auto": false},
			"snapshot": false,
			"warming": false,
			"username": "intake-eval"
		});

		fs::write(dir.join("opencode.json"), serde_json::to_vec(&config)?)?;

		Ok(())
	}

	fn command(&self) -> Command {
		let mut command = Command::new(&self.executable);
		command
			.env_clear()
			.env("PATH", &self.path)
			.env("HOME", self.root.path())
			.env("XDG_DATA_HOME", self.root.path().join("data"))
			.env("XDG_CONFIG_HOME", self.root.path().join("config"))
			.env("XDG_STATE_HOME", self.root.path().join("state"))
			.env("XDG_CACHE_HOME", self.root.path().join("cache"))
			.env("TMPDIR", self.root.path())
			.env("LANG", "en_US.UTF-8")
			.current_dir(self.root.path())
			.stdin(Stdio::null());

		command
	}

	fn invoke(&self, dir: &Path, prompt: &str, files: &[&str]) -> Result<Response> {
		let observation = dir.join("request-observation.json");

		if observation.exists() {
			fs::remove_file(&observation)?;
		}

		let start = Instant::now();
		let mut command = self.command();
		command
			.env("OPENCODE_API_KEY", &self.key)
			.current_dir(dir)
			.args([
				"run",
				"--standalone",
				"--model",
				MODEL,
				"--agent",
				"intake",
				"--format",
				"json",
				"--title",
				"Synthetic intake",
				"--archived",
			]);

		for file in files {
			ensure!(
				Path::new(file).file_name() == Some(OsStr::new(file)),
				"attachments need anonymous basenames"
			);
			command.args(["--file", file]);
		}

		let mut child = command
			.arg("--")
			.arg(prompt)
			.stdout(Stdio::piped())
			.stderr(Stdio::piped())
			.spawn()?;
		let stdout = read_pipe(child.stdout.take().context("missing OpenCode stdout")?);
		let stderr = read_pipe(child.stderr.take().context("missing OpenCode stderr")?);

		let status = loop {
			if let Some(status) = child.try_wait()? {
				break Some(status);
			}

			if start.elapsed() >= LIMIT {
				child.kill()?;
				child.wait()?;
				break None;
			}

			thread::sleep(Duration::from_millis(25));
		};

		let events = self.scrub(&join_pipe(stdout)?);
		let stderr = self.scrub(&join_pipe(stderr)?);
		let mut response = parse_events(events);
		response.stderr = stderr;
		response.latency_ms = start.elapsed().as_millis() as u64;

		if observation.exists() {
			response.observation = Some(serde_json::from_slice(&fs::read(observation)?)?);
		}

		if response.error.is_none() {
			response.error = match status {
				None => Some(format!("OpenCode exceeded {} seconds", LIMIT.as_secs())),
				Some(status) if !status.success() => {
					Some(format!("OpenCode {status}: {}", response.stderr.trim()))
				}
				_ if response.observation.is_none() => {
					Some("OpenCode did not record an isolated provider request".into())
				}
				_ => None,
			};
		}

		Ok(response)
	}

	fn scrub(&self, bytes: &[u8]) -> String {
		let text = String::from_utf8_lossy(bytes);
		text.replace(&*self.key.to_string_lossy(), "[redacted]")
	}
}

fn parse_events(events: String) -> Response {
	let mut response = Response::default();

	for event in events
		.lines()
		.filter_map(|line| serde_json::from_str::<Value>(line).ok())
	{
		match event["type"].as_str() {
			Some("text") => {
				if let Some(text) = event["part"]["text"].as_str() {
					response.text.push_str(text);
				}
			}
			Some("step_finish") => {
				let part = &event["part"];
				response.finish = part["reason"].as_str().map(str::to_owned);
				if let Ok(tokens) = serde_json::from_value::<Tokens>(part["tokens"].clone()) {
					response
						.tokens
						.get_or_insert_with(Tokens::default)
						.add(tokens);
				}
				if let Some(cost) = part["cost"].as_f64() {
					*response.reported_cost.get_or_insert(0.0) += cost;
				}
			}
			Some("error" | "retry") => {
				let error = &event["error"];
				response.error.get_or_insert_with(|| {
					error["message"]
						.as_str()
						.map_or_else(|| error.to_string(), str::to_owned)
				});
			}
			_ => {}
		}
	}

	response.events = events;
	response
}

fn read_pipe(mut pipe: impl Read + Send + 'static) -> thread::JoinHandle<std::io::Result<Vec<u8>>> {
	thread::spawn(move || {
		let mut bytes = Vec::new();
		pipe.read_to_end(&mut bytes)?;
		Ok(bytes)
	})
}

fn join_pipe(handle: thread::JoinHandle<std::io::Result<Vec<u8>>>) -> Result<Vec<u8>> {
	Ok(handle
		.join()
		.map_err(|_| anyhow::anyhow!("OpenCode output reader failed"))??)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn cli_error_survives_even_without_a_process_failure() {
		let response = parse_events(
			r#"{"type":"error","error":{"type":"provider.rate-limit","message":"Limit reached"}}"#
				.into(),
		);
		assert_eq!(response.error.as_deref(), Some("Limit reached"));
		assert!(response.tokens.is_none());
	}

	#[test]
	fn cli_text_deltas_and_token_components_are_preserved() {
		let response = parse_events(
			r#"{"type":"text","part":{"text":"{\"kind\":\"receipt\""}}
{"type":"text","part":{"text":"}"}}
{"type":"step_finish","part":{"reason":"stop","cost":0.02,"tokens":{"input":200,"output":8,"reasoning":20,"cache":{"read":10,"write":0}}}}"#.into(),
		);
		assert_eq!(response.text, r#"{"kind":"receipt"}"#);
		assert_eq!(response.reported_cost, Some(0.02));
		let tokens = response.tokens.expect("step supplies tokens");
		assert_eq!(tokens.input_total(), 210);
		assert_eq!(tokens.output_total(), 28);
		assert!(response.error.is_none());
	}
}
