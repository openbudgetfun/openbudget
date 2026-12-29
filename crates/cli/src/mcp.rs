//! The server's MCP tools, called with the stored sign-in, and the stdio
//! server that passes another app's calls to them.

use std::collections::HashSet;
use std::io::BufRead;
use std::io::Write;
use std::sync::Mutex;
use std::sync::PoisonError;
use std::sync::mpsc;
use std::thread;

use serde_json::Value;
use serde_json::json;

use crate::auth::Session;
use crate::error::Error;
use crate::error::Kind;
use crate::error::Result;
use crate::http::Answer;
use crate::http::Http;
use crate::http::Server;
use crate::http::unexpected;
use crate::store::Credential;
use crate::store::Level;
use crate::ui::clean;

/// The version this command speaks. The server needs no `initialize` for it.
const PROTOCOL: &str = "2025-11-25";
const VERSION_IN_META: &str = "io.modelcontextprotocol/protocolVersion";
/// How many calls the stdio server passes on at once.
const WORKERS: usize = 4;

/// How to raise the level, for the kind of sign-in in use.
pub fn raise(credential: &Credential, to: Level) -> String {
	match credential {
		Credential::OAuth { .. } => {
			format!(
				"Run `openbudget login --level {}` and choose {} in your browser.",
				to.name(),
				to.title()
			)
		}
		Credential::Token { .. } => format!(
			"Make an access token with {} in OpenBudget, then run `openbudget login --token-stdin` with it.",
			to.title()
		),
	}
}

/// Whether the server marks a listed tool as changing nothing.
pub fn only_reads(tool: &Value) -> bool {
	tool["annotations"]["readOnlyHint"] == true
}

fn request(method: &str, params: &Value) -> String {
	json!({"jsonrpc": "2.0", "id": 1, "method": method, "params": params}).to_string()
}

/// The `result` of a JSON-RPC answer.
fn result_of(server: &Server, answer: &Answer) -> Result<Value> {
	let mut document = answer.json().unwrap_or_default();
	if let Some(message) = document["error"]["message"].as_str() {
		return Err(Error::failed(sentence(message)));
	}
	if answer.status != 200 || !document["result"].is_object() {
		return Err(unexpected(server, answer));
	}
	Ok(document["result"].take())
}

/// A server's message, ready to print.
fn sentence(message: &str) -> String {
	let mut text = clean(message.trim());
	if !text.ends_with(['.', '!', '?']) {
		text.push('.');
	}
	text
}

/// The level behind `token`, from the tools the server lists for it. This is
/// also how a new token is checked.
pub fn level_of_token(http: &Http, token: &str) -> Result<Level> {
	let answer = http.post_json(
		&http.server().mcp_url(),
		Some(token),
		&[("MCP-Protocol-Version", PROTOCOL)],
		&request("tools/list", &json!({})),
	)?;
	if answer.status == 401 {
		return Err(Error::new(
			Kind::SignIn,
			format!(
				"{} does not accept that access token.",
				http.server().name()
			),
		)
		.next("Make a new one in OpenBudget under Your AI, in the letter to another app."));
	}
	Ok(level_of_tools(&result_of(http.server(), &answer)?))
}

/// A tool only the write level lists, then one only propose and write list.
fn level_of_tools(result: &Value) -> Level {
	let has = |name: &str| {
		result["tools"]
			.as_array()
			.is_some_and(|tools| tools.iter().any(|tool| tool["name"] == name))
	};
	if has("create_transaction") {
		Level::Write
	} else if has("propose_move_money") {
		Level::Propose
	} else {
		Level::Read
	}
}

impl Session {
	/// Posts one JSON-RPC message, with a new token if the server refuses the
	/// current one. A refused message was not acted on, so it is safe to send
	/// again.
	fn post(&self, headers: &[(&str, &str)], body: &str) -> Result<Answer> {
		let address = self.http().server().mcp_url();
		// A lost answer to a refresh says nothing about this message.
		let token = self.bearer().map_err(|error| error.lost(false))?;
		let answer = self
			.http()
			.post_json(&address, Some(&token), headers, body)?;
		if answer.status != 401 {
			return Ok(answer);
		}
		let token = self.refresh(&token).map_err(|error| error.lost(false))?;
		let answer = self
			.http()
			.post_json(&address, Some(&token), headers, body)?;
		if answer.status == 401 {
			return Err(Error::sign_in(format!(
				"Your sign-in to {} has ended.",
				self.http().server().name()
			)));
		}
		Ok(answer)
	}

	fn rpc(&self, method: &str, params: &Value) -> Result<Value> {
		let answer = self.post(
			&[("MCP-Protocol-Version", PROTOCOL)],
			&request(method, params),
		)?;
		result_of(self.http().server(), &answer)
	}

	/// The tools this sign-in may use.
	pub fn tools(&self) -> Result<Vec<Value>> {
		match self.rpc("tools/list", &json!({}))?["tools"].take() {
			Value::Array(tools) => Ok(tools),
			_ => Err(Error::failed("The server did not list its tools.")),
		}
	}

	/// The level the server gives this sign-in now.
	pub fn level(&self) -> Result<Level> {
		Ok(level_of_tools(&self.rpc("tools/list", &json!({}))?))
	}

	/// Runs a tool and gives its data.
	pub fn call(&self, name: &str, arguments: &Value) -> Result<Value> {
		let mut result = self.rpc("tools/call", &json!({"name": name, "arguments": arguments}))?;
		let text = result["content"]
			.as_array()
			.into_iter()
			.flatten()
			.find_map(|block| block["text"].as_str())
			.unwrap_or_default()
			.to_owned();
		if result["isError"] == true {
			let challenge = result["_meta"]["mcp/www_authenticate"].to_string();
			if challenge.contains("insufficient_scope") {
				let credential = self.credential();
				let needed = if challenge.contains("openbudget.write") {
					Level::Write
				} else {
					Level::Propose
				};
				return Err(Error::new(
					Kind::Level,
					format!(
						"`{}` needs {}, and you are signed in with {}.",
						clean(name),
						needed.title(),
						credential.level().title()
					),
				)
				.next(raise(&credential, needed)));
			}
			return Err(Error::failed(sentence(if text.is_empty() {
				"The server refused."
			} else {
				&text
			})));
		}
		Ok(match result["structuredContent"].take() {
			Value::Null => serde_json::from_str(&text).unwrap_or(Value::String(text)),
			data => data,
		})
	}
}

/// Serves MCP on standard input and output, one JSON message a line, until
/// the input ends. Only messages go to standard output.
pub fn serve(session: &Session) -> Result<()> {
	let learned = Mutex::new(Learned::default());
	let (lines, queue) = mpsc::sync_channel::<String>(WORKERS);
	let queue = Mutex::new(queue);
	thread::scope(|scope| {
		for _ in 0..WORKERS {
			scope.spawn(|| {
				loop {
					let next = queue.lock().unwrap_or_else(PoisonError::into_inner).recv();
					let Ok(line) = next else { break };
					if let Some(reply) = pass_on(session, &learned, &line) {
						let mut out = std::io::stdout().lock();
						// The app has gone when this fails, and its input
						// ends too.
						let _ = writeln!(out, "{reply}").and_then(|()| out.flush());
					}
				}
			});
		}
		for line in std::io::stdin().lock().lines() {
			let line = line.map_err(|error| {
				Error::failed(format!("Could not read standard input: {error}."))
			})?;
			if !line.trim().is_empty() && lines.send(line).is_err() {
				break;
			}
		}
		drop(lines);
		Ok(())
	})
}

/// What earlier answers told the stdio server.
#[derive(Default)]
struct Learned {
	/// Settled by `initialize`; older clients send it in no message.
	version: Option<String>,
	/// The tools listed as changing nothing.
	readers: HashSet<String>,
}

/// Sends one message to the server and gives the line to answer with, if it
/// needs one.
fn pass_on(session: &Session, learned: &Mutex<Learned>, line: &str) -> Option<String> {
	let Ok(message) = serde_json::from_str::<Value>(line) else {
		return Some(failure(&Value::Null, -32700, "The message is not JSON."));
	};
	let id = &message["id"];
	// The server asks this app nothing, so an answer from it has no use.
	let Some(method) = message["method"].as_str() else {
		return (!id.is_null()
			&& message.get("result").is_none()
			&& message.get("error").is_none())
		.then(|| failure(id, -32600, "The message has no method."));
	};
	let learn = || learned.lock().unwrap_or_else(PoisonError::into_inner);
	let known = learn().version.clone();
	let mut headers = Vec::new();
	let stated = message["params"]["_meta"][VERSION_IN_META].as_str();
	if let Some(version) = stated.or(known.as_deref().filter(|_| method != "initialize")) {
		headers.push(("MCP-Protocol-Version", version));
	}
	if stated.is_some() {
		headers.push(("Mcp-Method", method));
		let name = message["params"]["name"]
			.as_str()
			.or(message["params"]["uri"].as_str());
		if let Some(name) = name.filter(|name| name.bytes().all(|b| b.is_ascii_graphic())) {
			headers.push(("Mcp-Name", name));
		}
	}
	if headers
		.iter()
		.any(|(_, value)| !value.bytes().all(|b| b.is_ascii_graphic()))
	{
		return (!id.is_null()).then(|| {
			failure(
				id,
				-32600,
				"The message names an unknown method or version.",
			)
		});
	}

	let answer = session.post(&headers, line);
	if id.is_null() {
		return None;
	}
	// An AI app may act on this text, so it must not invite it to make a
	// change twice.
	let failed = |error: Error| {
		let tool = message["params"]["name"].as_str().unwrap_or_default();
		let error = if method == "tools/call" && !learn().readers.contains(tool) {
			error.if_lost(
				&format!("`{tool}` may have made its change."),
				"Do not call it again until you have checked the budget for that change.",
			)
		} else {
			error
		};
		Some(failure(id, -32603, &explain(&error)))
	};
	let answer = match answer {
		Ok(answer) => answer,
		Err(error) => return failed(error),
	};
	let Some(reply) = answer.json().filter(|reply| reply["jsonrpc"] == "2.0") else {
		return failed(unexpected(session.http().server(), &answer));
	};
	if let Some(settled) = reply["result"]["protocolVersion"].as_str()
		&& method == "initialize"
	{
		learn().version = Some(settled.to_owned());
	}
	if let Some(tools) = reply["result"]["tools"].as_array()
		&& method == "tools/list"
	{
		let readers = tools.iter().filter(|tool| only_reads(tool));
		learn().readers.extend(
			readers
				.filter_map(|tool| tool["name"].as_str())
				.map(str::to_owned),
		);
	}
	if reply["id"] != *id {
		// Refused before the server read the message, such as too many calls.
		let text = reply["error"]["message"]
			.as_str()
			.unwrap_or("The server gave no answer.");
		return Some(failure(id, -32603, text));
	}
	Some(reply.to_string())
}

fn explain(error: &Error) -> String {
	match &error.next {
		Some(next) => format!("{} {next}", error.message),
		None => error.message.clone(),
	}
}

fn failure(id: &Value, code: i32, message: &str) -> String {
	json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}}).to_string()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_default_server_is_the_catalog_s() {
		let catalog: Value = serde_json::from_str(include_str!(
			"../../../openbudget_kit_backend/src/mcp/catalog.json"
		))
		.unwrap();
		let server = Server::parse(crate::http::DEFAULT_SERVER).unwrap();
		assert_eq!(catalog["server"]["url"], server.mcp_url());
	}

	/// The two tools that tell the levels apart must keep their levels.
	#[test]
	fn the_catalog_still_tells_the_levels_apart() {
		let catalog: Value = serde_json::from_str(include_str!(
			"../../../openbudget_kit_backend/src/mcp/catalog.json"
		))
		.unwrap();
		let tools = catalog["tools"].as_array().unwrap();
		let listed = |levels: &[&str]| {
			let shown: Vec<&Value> = tools
				.iter()
				.filter(|tool| levels.contains(&tool["level"].as_str().unwrap()))
				.collect();
			level_of_tools(&json!({ "tools": shown }))
		};
		assert_eq!(listed(&["read"]), Level::Read);
		assert_eq!(listed(&["read", "propose"]), Level::Propose);
		assert_eq!(listed(&["read", "propose", "write"]), Level::Write);
	}
}
