//! The one-time listener the browser returns to after sign-in.
//!
//! It listens on `127.0.0.1` only, on a port the system picks, and answers
//! one path. A return that does not carry this sign-in's `state` is turned
//! away and the wait goes on, so another page cannot end or replace it.

use std::io;
use std::io::Read;
use std::io::Write;
use std::net::Ipv4Addr;
use std::net::TcpListener;
use std::net::TcpStream;
use std::sync::Arc;
use std::sync::mpsc;
use std::sync::mpsc::RecvTimeoutError;
use std::thread;
use std::time::Duration;

const PATH: &str = "/callback";
/// The longest request read. A code and a state are far shorter.
const MAX_REQUEST_BYTES: usize = 16 * 1024;

/// What the browser brought back.
#[derive(Debug, PartialEq, Eq)]
pub enum Return {
	Code(String),
	/// The OAuth error, such as `access_denied`.
	Refused(String),
}

pub struct Listener {
	listener: TcpListener,
	port: u16,
}

impl Listener {
	pub fn open() -> io::Result<Self> {
		let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
		let port = listener.local_addr()?.port();
		Ok(Self { listener, port })
	}

	/// The address to register: a loopback redirect may use any port.
	pub fn registered_uri() -> String {
		format!("http://127.0.0.1{PATH}")
	}

	pub fn redirect_uri(&self) -> String {
		format!("http://127.0.0.1:{}{PATH}", self.port)
	}

	/// Waits for the return that carries `state` and comes from `issuer`, or
	/// `None` when `patience` runs out.
	pub fn wait(self, state: &str, issuer: &str, patience: Duration) -> Option<Return> {
		let expected = Arc::new((state.to_owned(), issuer.to_owned()));
		let (found, returned) = mpsc::channel();
		let listener = self.listener;
		// Browsers open spare connections and leave them idle, so each one
		// gets a thread of its own. They all end with the process.
		thread::spawn(move || {
			for stream in listener.incoming().flatten() {
				let (expected, found) = (Arc::clone(&expected), found.clone());
				thread::spawn(move || {
					if let Ok(Some(result)) = answer(stream, &expected.0, &expected.1) {
						let _ = found.send(result);
					}
				});
			}
		});
		match returned.recv_timeout(patience) {
			Ok(result) => Some(result),
			Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => None,
		}
	}
}

/// Answers one request, and gives its result when it is the awaited return.
fn answer(mut stream: TcpStream, state: &str, issuer: &str) -> io::Result<Option<Return>> {
	stream.set_read_timeout(Some(Duration::from_secs(10)))?;
	stream.set_write_timeout(Some(Duration::from_secs(10)))?;
	let mut request = Vec::new();
	let mut chunk = [0; 2048];
	while !request.windows(4).any(|end| end == b"\r\n\r\n") {
		let read = stream.read(&mut chunk)?;
		if read == 0 || request.len() + read > MAX_REQUEST_BYTES {
			return Ok(None);
		}
		request.extend_from_slice(&chunk[..read]);
	}
	let request = String::from_utf8_lossy(&request);
	let target = request
		.lines()
		.next()
		.and_then(|line| line.strip_prefix("GET "))
		.and_then(|rest| rest.split(' ').next());
	let result = target.and_then(|target| read_return(target, state, issuer));
	let (status, heading, message) = match &result {
		Some(Return::Code(_)) => (
			"200 OK",
			"You can go back to your terminal",
			"OpenBudget is finishing your sign-in there.",
		),
		Some(Return::Refused(_)) => (
			"200 OK",
			"Nothing was connected",
			"You can close this page and go back to your terminal.",
		),
		None => (
			"404 Not Found",
			"This page is not part of your sign-in",
			"Go back to your terminal and use the link shown there.",
		),
	};
	// The address bar loses the code, which works only once and only here.
	let body = format!(
		"<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" \
		 content=\"width=device-width\"><title>OpenBudget</title><style>:root{{color-scheme:light \
		 dark}}body{{font:1.1rem/1.5 system-ui;max-width:32rem;margin:20vh auto;padding:0 \
		 1.5rem}}</style></head><body><h1>{heading}</h1><p>{message}</p>\
		 <script>history.replaceState(null,\"\",\"/\")</script></body></html>"
	);
	write!(
		stream,
		"HTTP/1.1 {status}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\n\
		 Cache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{body}",
		body.len()
	)?;
	stream.flush()?;
	Ok(result)
}

/// The result in `target`, when it is this sign-in's return.
fn read_return(target: &str, state: &str, issuer: &str) -> Option<Return> {
	let (path, query) = target.split_once('?')?;
	if path != PATH {
		return None;
	}
	let find = |name: &str| {
		let mut values = url::form_urlencoded::parse(query.as_bytes())
			.filter(|(key, _)| key == name)
			.map(|(_, value)| value.into_owned());
		let value = values.next();
		// A repeated parameter is never one the server wrote.
		if values.next().is_some() { None } else { value }
	};
	if find("state")? != state || find("iss")? != issuer {
		return None;
	}
	if let Some(error) = find("error") {
		return Some(Return::Refused(error));
	}
	find("code")
		.filter(|code| !code.is_empty())
		.map(Return::Code)
}

#[cfg(test)]
mod tests {
	use super::*;

	const ISSUER: &str = "https://openbudget.fun";

	fn read(query: &str) -> Option<Return> {
		read_return(&format!("/callback?{query}"), "s1", ISSUER)
	}

	#[test]
	fn only_this_sign_ins_return_counts() {
		let iss = "iss=https%3A%2F%2Fopenbudget.fun";
		assert_eq!(
			read(&format!("code=c1&state=s1&{iss}")),
			Some(Return::Code("c1".into()))
		);
		assert_eq!(
			read(&format!("error=access_denied&state=s1&{iss}")),
			Some(Return::Refused("access_denied".into()))
		);
		for query in [
			format!("code=c1&state=other&{iss}"),
			format!("code=c1&{iss}"),
			"code=c1&state=s1".to_owned(),
			"code=c1&state=s1&iss=https%3A%2F%2Fexample.com".to_owned(),
			format!("code=c1&state=s1&state=s1&{iss}"),
			format!("code=c1&code=c2&state=s1&{iss}"),
			format!("code=&state=s1&{iss}"),
		] {
			assert_eq!(read(&query), None, "{query}");
		}
		assert_eq!(
			read_return(&format!("/other?code=c1&state=s1&{iss}"), "s1", ISSUER),
			None
		);
	}

	#[test]
	fn a_stray_or_idle_connection_does_not_end_the_wait() {
		let listener = Listener::open().unwrap();
		let port = listener.port;
		let visitor = thread::spawn(move || {
			let _idle = TcpStream::connect(("127.0.0.1", port)).unwrap();
			let visit = |target: &str| {
				let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
				write!(stream, "GET {target} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
				let mut reply = String::new();
				stream.read_to_string(&mut reply).unwrap();
				reply
			};
			assert!(visit("/favicon.ico").starts_with("HTTP/1.1 404"));
			assert!(visit("/callback?code=bad&state=no&iss=x").starts_with("HTTP/1.1 404"));
			let reply = visit("/callback?code=c1&state=s1&iss=https%3A%2F%2Fopenbudget.fun");
			assert!(reply.starts_with("HTTP/1.1 200"));
			assert!(!reply.contains("c1"));
		});
		let result = listener.wait("s1", ISSUER, Duration::from_secs(20));
		visitor.join().unwrap();
		assert_eq!(result, Some(Return::Code("c1".into())));
	}

	#[test]
	fn the_wait_ends() {
		let listener = Listener::open().unwrap();
		assert_eq!(listener.wait("s1", ISSUER, Duration::from_millis(20)), None);
	}
}
