use std::io::Write;
use std::process::Command;
use std::process::Stdio;

const EXE: &str = env!("CARGO_BIN_EXE_openbudget_kit");

#[test]
fn serving_requires_database_configuration_at_startup() {
	let output = Command::new(EXE).env_clear().output().unwrap();
	assert!(!output.status.success());
	assert!(String::from_utf8_lossy(&output.stderr).contains("DATABASE_URL"));
	assert!(output.stdout.is_empty());
}

#[test]
fn pdf_worker_reads_text_without_the_web_server_environment() {
	let contents = "BT /F1 12 Tf 10 50 Td (Synthetic receipt 4.50) Tj ET";
	let objects = [
		"<< /Type /Catalog /Pages 2 0 R >>".to_owned(),
		"<< /Type /Pages /Count 1 /Kids [3 0 R] >>".to_owned(),
		"<< /Type /Page /Parent 2 0 R /Resources << /Font << /F1 4 0 R >> >> /MediaBox [0 0 200 200] /Contents 5 0 R >>".to_owned(),
		"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_owned(),
		format!("<< /Length {} >>\nstream\n{contents}\nendstream", contents.len()),
	];
	let mut pdf = b"%PDF-1.4\n".to_vec();
	let mut offsets = Vec::new();
	for (i, object) in objects.iter().enumerate() {
		offsets.push(pdf.len());
		writeln!(pdf, "{} 0 obj\n{object}\nendobj", i + 1).unwrap();
	}
	let xref = pdf.len();
	pdf.extend_from_slice(b"xref\n0 6\n0000000000 65535 f \n");
	for offset in offsets {
		writeln!(pdf, "{offset:010} 00000 n ").unwrap();
	}
	writeln!(
		pdf,
		"trailer\n<< /Size 6 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF"
	)
	.unwrap();

	let mut child = Command::new(EXE)
		.arg(openbudget_kit_backend::DOCUMENT_WORKER_ARGUMENT)
		.env_clear()
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.spawn()
		.unwrap();
	child.stdin.take().unwrap().write_all(&pdf).unwrap();
	let output = child.wait_with_output().unwrap();
	assert!(output.status.success());
	assert_eq!(output.stdout, b"\x00Synthetic receipt 4.50\n");
	assert!(output.stderr.is_empty());
}

#[test]
fn serving_rejects_an_invalid_database_url_without_echoing_it() {
	let output = Command::new(EXE)
		.env_clear()
		.env("DATABASE_URL", "synthetic-invalid\nkey-material")
		.output()
		.unwrap();
	assert!(!output.status.success());
	let error = String::from_utf8_lossy(&output.stderr);
	assert!(error.contains("invalid DATABASE_URL"));
	assert!(!error.contains("key-material"));
	assert!(output.stdout.is_empty());
}

#[test]
#[ignore = "needs a disposable local Postgres database, run explicitly in CI"]
fn the_running_web_binary_mounts_both_reader_routes() {
	let db = std::env::var("SYNTHETIC_DATABASE_URL").unwrap();
	assert!(db.starts_with("postgres://synthetic@127.0.0.1:"));
	use std::io::Read;
	use std::net::TcpListener;
	use std::net::TcpStream;
	use std::time::Duration;
	use std::time::Instant;

	struct Server(std::process::Child);
	impl Drop for Server {
		fn drop(&mut self) {
			let _ = self.0.kill();
			let _ = self.0.wait();
		}
	}
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let address = listener.local_addr().unwrap();
	drop(listener);
	let mut server = Server(
		Command::new(EXE)
			.env_clear()
			.env("LEPTOS_SITE_ADDR", address.to_string())
			.env("OPENBUDGET_API_URL", "http://127.0.0.1:1")
			.env("DATABASE_URL", db)
			.env(
				"AUTH_ENCRYPTION_KEYS",
				"local:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA",
			)
			.env("OPENBUDGET_SMTP_URL", "smtp://127.0.0.1:1")
			.env("opencodeZenApiKey", "synthetic-startup-key")
			.stdin(Stdio::null())
			.stdout(Stdio::null())
			.stderr(Stdio::null())
			.spawn()
			.unwrap(),
	);
	let start = Instant::now();
	for (method, path) in [
		(
			"POST",
			"/api/reader/v1/budgets/00000000-0000-0000-0000-000000000001/jobs",
		),
		(
			"GET",
			"/api/reader/v1/budgets/00000000-0000-0000-0000-000000000001/jobs/00000000-0000-0000-0000-000000000002",
		),
	] {
		let mut stream = loop {
			if let Ok(stream) = TcpStream::connect(address) {
				break stream;
			}
			assert!(
				server.0.try_wait().unwrap().is_none(),
				"web binary exited before mounting reader routes"
			);
			assert!(
				start.elapsed() < Duration::from_secs(10),
				"web binary did not bind"
			);
			std::thread::sleep(Duration::from_millis(20));
		};
		stream
			.set_read_timeout(Some(Duration::from_secs(2)))
			.unwrap();
		write!(
			stream,
			"{method} {path} HTTP/1.1\r\nHost: {address}\r\nConnection: close\r\nContent-Length: 0\r\n\r\n"
		)
		.unwrap();
		let mut reply = String::new();
		stream.read_to_string(&mut reply).unwrap();
		assert!(reply.starts_with("HTTP/1.1 401"));
		assert!(reply.contains("cache-control: no-store"));
		assert!(reply.contains("x-content-type-options: nosniff"));
		assert!(reply.contains("authentication_required"));
	}
}
