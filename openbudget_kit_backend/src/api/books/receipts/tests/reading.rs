//! Receipt reading's child processes, against fake `pdftoppm` and
//! `tesseract` scripts: the old arguments, the private directory, the
//! limits, the kill on timeout and the error answers. None of these needs
//! the real tools; `extractor.rs` has the tests that do.

use std::ffi::OsStr;
use std::path::Path;
use std::path::PathBuf;
use std::time::Duration;
use std::time::Instant;

use super::extract::extract_receipt;
use super::ocr;
use super::ocr::Tools;
use super::*;

/// A directory of fake tools, removed when dropped.
struct Fakes {
	dir: tempfile::TempDir,
}

impl Fakes {
	fn new() -> Self {
		Self {
			dir: tempfile::tempdir().unwrap(),
		}
	}

	fn path(&self, name: &str) -> PathBuf {
		self.dir.path().join(name)
	}

	/// Writes an executable `/bin/sh` script.
	fn tool(&self, name: &str, body: &str) -> PathBuf {
		let path = self.path(name);
		std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
		set_mode(&path, 0o755);
		path
	}

	/// Both tools, from the given bodies, used by this thread's readings.
	fn install(&self, pdftoppm: &str, tesseract: &str) -> Tools {
		self.tool("pdftoppm", pdftoppm);
		self.tool("tesseract", tesseract);
		let tools = ocr::discover(Some(self.dir.path().as_os_str())).unwrap();
		ocr::tests_hook::set(Some(tools.clone()));
		tools
	}

	fn log(&self) -> String {
		std::fs::read_to_string(self.path("log")).unwrap_or_default()
	}
}

fn set_mode(path: &Path, mode: u32) {
	use std::os::unix::fs::PermissionsExt;
	std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

/// A program the scripts can run by absolute path; the tools start with no
/// `PATH` of their own.
fn program(name: &str) -> String {
	std::env::split_paths(&std::env::var_os("PATH").unwrap())
		.map(|dir| dir.join(name))
		.find(|path| path.is_file())
		.or_else(|| [Path::new("/bin").join(name), Path::new("/usr/bin").join(name)].into_iter().find(|path| path.is_file()))
		.unwrap_or_else(|| panic!("{name} is needed by these tests"))
		.display()
		.to_string()
}

const PRINTED: &str = "printf 'Linden Market\\nDate: 2026-11-29\\nNet: GBP 41.25\\nVAT: GBP 8.25\\nTotal: GBP 49.50\\n'";

async fn read(bytes: Vec<u8>, mime: &str) -> Result<extract::Extraction, String> {
	extract_receipt(bytes, mime, "EUR").await.map_err(|e| e.0)
}

fn photo() -> Vec<u8> {
	png(&receipt_image())
}

/// The argument lines the fakes logged, each split on spaces.
fn calls(log: &str, tool: &str) -> Vec<Vec<String>> {
	log.lines()
		.filter_map(|line| line.strip_prefix(&format!("{tool} ")))
		.map(|rest| rest.split(' ').map(str::to_owned).collect())
		.collect()
}

#[test]
fn finds_the_tools_only_when_both_are_executable() {
	let fakes = Fakes::new();
	let path = fakes.dir.path().as_os_str();
	assert_eq!(ocr::discover(None), None);
	assert_eq!(ocr::discover(Some(path)), None);
	fakes.tool("pdftoppm", "exit 0");
	assert_eq!(ocr::discover(Some(path)), None);
	let tesseract = fakes.tool("tesseract", "exit 0");
	set_mode(&tesseract, 0o644);
	assert_eq!(ocr::discover(Some(path)), None, "a file that cannot run is no tool");
	set_mode(&tesseract, 0o755);
	let found = ocr::discover(Some(&std::env::join_paths([Path::new("/nonexistent"), fakes.dir.path()]).unwrap())).unwrap();
	assert_eq!(found.pdftoppm, fakes.path("pdftoppm"));
	assert_eq!(found.tesseract, fakes.path("tesseract"));
}

#[tokio::test]
async fn without_the_tools_photos_and_scans_fail_closed() {
	ocr::tests_hook::set(None);
	assert_eq!(read(photo(), "image/png").await.unwrap_err(), ocr::UNAVAILABLE);
	assert_eq!(read(scanned_pdf(), "application/pdf").await.unwrap_err(), ocr::UNAVAILABLE);
	// A text layer needs no tools at all.
	let receipt = read(text_pdf(&["Alder Supplies", "Total: EUR 31.24"]), "application/pdf").await.unwrap();
	assert_eq!(receipt.total_minor, Some(3124));
}

#[tokio::test]
async fn reads_a_photo_with_the_old_arguments_in_a_private_directory() {
	let fakes = Fakes::new();
	let log = fakes.path("log");
	fakes.install(
		"exit 99",
		&format!(
			"echo \"tesseract $*\" >> '{log}'\necho \"env ${{HOME:-unset}} $LC_ALL $OMP_THREAD_LIMIT\" >> '{log}'\n{PRINTED}",
			log = log.display()
		),
	);
	let receipt = read(photo(), "image/png").await.unwrap();
	assert_eq!(receipt.supplier.as_deref(), Some("Linden Market"));
	assert_eq!(receipt.currency_code.as_deref(), Some("GBP"));
	assert_eq!(receipt.net_minor, Some(4125));
	assert_eq!(receipt.tax_minor, Some(825));
	assert_eq!(receipt.total_minor, Some(4950));

	let log = fakes.log();
	let calls = calls(&log, "tesseract");
	assert_eq!(calls.len(), 1);
	let input = Path::new(&calls[0][0]);
	assert_eq!(input.file_name(), Some(OsStr::new("input.png")), "only this server's own file names");
	assert!(input.parent().unwrap().file_name().unwrap().to_str().unwrap().starts_with("receipt-"));
	assert_eq!(&calls[0][1..], ["stdout", "-l", "eng", "--psm", "6"]);
	assert!(!input.parent().unwrap().exists(), "the private directory is removed");
	// Nothing from the server's environment reaches the tool.
	assert!(log.contains("env unset C 1"), "{log}");
}

#[tokio::test]
async fn a_jpeg_photo_is_read_as_a_jpeg() {
	let fakes = Fakes::new();
	let log = fakes.path("log");
	fakes.install("exit 99", &format!("echo \"tesseract $*\" >> '{}'\n{PRINTED}", log.display()));
	read(jpeg(&receipt_image(), 90), "image/jpeg").await.unwrap();
	let calls = calls(&fakes.log(), "tesseract");
	assert_eq!(Path::new(&calls[0][0]).file_name(), Some(OsStr::new("input.jpg")));
}

#[tokio::test]
async fn renders_a_scanned_page_to_grey_pixels_then_reads_it() {
	let fakes = Fakes::new();
	let log = fakes.path("log");
	fakes.install(
		&format!("echo \"pdftoppm $*\" >> '{}'\nprintf 'P5 1 1 255\\n\\377'", log.display()),
		&format!(
			"echo \"tesseract $*\" >> '{}'\nprintf 'Juniper Cafe\\nDate: 2026-11-28\\nTotal: EUR 27.08\\n'",
			log.display()
		),
	);
	let receipt = read(scanned_pdf(), "application/pdf").await.unwrap();
	assert_eq!(receipt.supplier.as_deref(), Some("Juniper Cafe"));
	assert_eq!(receipt.date.as_deref(), Some("2026-11-28"));
	assert_eq!(receipt.total_minor, Some(2708));

	let log = fakes.log();
	let render = calls(&log, "pdftoppm");
	let recognize = calls(&log, "tesseract");
	assert_eq!(render.len(), 1);
	assert_eq!(&render[0][..8], ["-f", "1", "-l", "1", "-singlefile", "-gray", "-scale-to", "2400"]);
	let pdf = Path::new(&render[0][8]);
	assert_eq!(pdf.file_name(), Some(OsStr::new("input.pdf")));
	let pixels = Path::new(&recognize[0][0]);
	assert_eq!(pixels.file_name(), Some(OsStr::new("page.pgm")));
	assert_eq!(pdf.parent(), pixels.parent());
	assert_eq!(&recognize[0][1..], ["stdout", "-l", "eng", "--psm", "6"]);
	assert!(!pdf.parent().unwrap().exists());
}

#[tokio::test]
async fn only_pages_without_text_are_rendered() {
	let fakes = Fakes::new();
	let log = fakes.path("log");
	fakes.install(
		&format!("echo \"pdftoppm $*\" >> '{}'\nprintf 'P5 1 1 255\\n\\377'", log.display()),
		"printf 'Total: EUR 11.90\\n'",
	);
	let objects = |text: &[u8]| {
		pdf(&[
			b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
			b"<< /Type /Pages /Count 2 /Kids [3 0 R 6 0 R] >>".to_vec(),
			b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 600] /Resources << /Font << /F1 4 0 R >> >> /Contents 5 0 R >>".to_vec(),
			b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica >>".to_vec(),
			stream("", text),
			b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 600 600] /Contents 7 0 R >>".to_vec(),
			stream("", b"q Q"),
		])
	};
	let receipt = read(objects(b"BT /F1 26 Tf 45 550 Td (Willow Cafe) Tj ET"), "application/pdf").await.unwrap();
	assert_eq!(receipt.total_minor, Some(1190));
	assert_eq!(receipt.raw_text.split('\u{c}').next().unwrap().trim(), "Willow Cafe");
	let render = calls(&fakes.log(), "pdftoppm");
	assert_eq!(render.len(), 1);
	assert_eq!(&render[0][..4], ["-f", "2", "-l", "2"]);
}

#[tokio::test]
async fn answers_each_tool_failure_as_the_earlier_server_did() {
	let cases = [
		("exit 127", "Receipt recognition is unavailable. Check the server installation of tesseract."),
		("exit 126", "Receipt recognition is unavailable. Check the server installation of tesseract."),
		(
			"echo \"Failed loading language 'eng'\" >&2; exit 1",
			"Receipt recognition is unavailable. Check the server installation of tesseract.",
		),
		("echo 'Image too small' >&2; exit 1", "Could not read the receipt with tesseract. Try a valid, clearer copy."),
	];
	for (body, message) in cases {
		let fakes = Fakes::new();
		fakes.install("exit 99", body);
		assert_eq!(read(photo(), "image/png").await.unwrap_err(), message, "{body}");
	}
	let fakes = Fakes::new();
	fakes.install("echo 'Command Line Error: Incorrect password' >&2; exit 1", PRINTED);
	assert_eq!(
		read(scanned_pdf(), "application/pdf").await.unwrap_err(),
		"The receipt PDF is password protected. Upload an unlocked copy."
	);
	fakes.install("exit 3", PRINTED);
	assert_eq!(
		read(scanned_pdf(), "application/pdf").await.unwrap_err(),
		"Could not read the receipt with pdftoppm. Try a valid, clearer copy."
	);
	// A tool removed after start-up is reported, not retried elsewhere.
	let tools = fakes.install("exit 0", PRINTED);
	std::fs::remove_file(&tools.tesseract).unwrap();
	assert_eq!(
		read(photo(), "image/png").await.unwrap_err(),
		"Receipt recognition is unavailable. Check the server installation of tesseract."
	);
}

#[tokio::test]
async fn blank_recognised_text_is_no_receipt() {
	let fakes = Fakes::new();
	fakes.install("exit 99", "printf '  \\n\\n'");
	assert_eq!(
		read(photo(), "image/png").await.unwrap_err(),
		"No readable receipt text was found. Try a clearer image or PDF."
	);
}

#[tokio::test]
async fn refuses_output_past_its_limit_and_removes_the_directory() {
	let fakes = Fakes::new();
	let log = fakes.path("log");
	// About 400 KiB of text, past the 256 KiB bound.
	fakes.install(
		"exit 99",
		&format!(
			"echo \"tesseract $*\" >> '{}'\ni=0\nwhile [ $i -lt 4000 ]; do printf '%0100d\\n' 0; i=$((i+1)); done",
			log.display()
		),
	);
	assert_eq!(read(photo(), "image/png").await.unwrap_err(), ocr::OUTPUT_LIMIT);
	let calls = calls(&fakes.log(), "tesseract");
	assert!(!Path::new(&calls[0][0]).parent().unwrap().exists());
}

/// Whether `pid` has gone (or is only waiting to be reaped).
#[cfg(target_os = "linux")]
fn gone(pid: &str) -> bool {
	match std::fs::read_to_string(format!("/proc/{pid}/stat")) {
		Err(_) => true,
		Ok(stat) => stat.rsplit(')').next().is_some_and(|rest| rest.trim_start().starts_with('Z')),
	}
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn kills_a_tool_and_its_children_at_the_deadline() {
	let fakes = Fakes::new();
	let pids = fakes.path("pids");
	let tool = fakes.tool(
		"tesseract",
		&format!(
			"echo \"input $1\" >> '{pids}'\n{sleep} 600 &\necho \"child $!\" >> '{pids}'\necho \"tool $$\" >> '{pids}'\nwait",
			pids = pids.display(),
			sleep = program("sleep")
		),
	);
	let started = Instant::now();
	let failure = ocr::run_for_test(
		&tool,
		&[OsStr::new("input.png")],
		1024,
		Instant::now() + Duration::from_millis(1500),
	)
	.await
	.unwrap_err();
	assert_eq!(failure.0, ocr::TIMED_OUT);
	assert!(started.elapsed() < Duration::from_secs(10));
	let written = std::fs::read_to_string(&pids).unwrap();
	let pid = |label: &str| {
		written
			.lines()
			.find_map(|line| line.strip_prefix(&format!("{label} ")))
			.unwrap()
			.to_owned()
	};
	let (tool, child) = (pid("tool"), pid("child"));
	let until = Instant::now() + Duration::from_secs(5);
	while !(gone(&tool) && gone(&child)) && Instant::now() < until {
		tokio::time::sleep(Duration::from_millis(50)).await;
	}
	assert!(gone(&tool), "the tool was killed");
	assert!(gone(&child), "the tool's own child was killed with it");
}

#[cfg(target_os = "linux")]
#[tokio::test]
async fn a_slow_reading_times_out_with_the_old_answer() {
	let fakes = Fakes::new();
	fakes.tool("pdftoppm", "exit 99");
	let tool = fakes.tool("tesseract", &format!("{} 600", program("sleep")));
	let failure = ocr::run_for_test(&tool, &[], 1024, Instant::now() + Duration::from_millis(300)).await.unwrap_err();
	assert_eq!(failure.0, "Receipt recognition timed out. Try a smaller or clearer document.");
	// A deadline already passed starts nothing.
	let failure = ocr::run_for_test(&tool, &[], 1024, Instant::now()).await.unwrap_err();
	assert_eq!(failure.0, ocr::TIMED_OUT);
}

#[test]
fn at_most_two_readings_run_at_once() {
	let fakes = Fakes::new();
	let log = fakes.path("log");
	let tools = Tools {
		pdftoppm: fakes.tool("pdftoppm", "exit 99"),
		tesseract: fakes.tool(
			"tesseract",
			&format!(
				"echo + >> '{log}'\n{sleep} 0.4\necho - >> '{log}'\n{PRINTED}",
				log = log.display(),
				sleep = program("sleep")
			),
		),
	};
	// Several threads, each its own runtime, as concurrent requests are.
	let readers: Vec<_> = (0..5)
		.map(|_| {
			let tools = tools.clone();
			std::thread::spawn(move || {
				ocr::tests_hook::set(Some(tools));
				tokio::runtime::Builder::new_current_thread()
					.enable_all()
					.build()
					.unwrap()
					.block_on(read(photo(), "image/png"))
			})
		})
		.collect();
	for reader in readers {
		assert_eq!(reader.join().unwrap().unwrap().total_minor, Some(4950));
	}
	let mut running = 0;
	let mut most = 0;
	for mark in fakes.log().lines() {
		running += if mark == "+" { 1 } else { -1 };
		most = most.max(running);
	}
	assert_eq!(running, 0);
	// Other tests may hold a turn too, so this run can see fewer.
	assert!((1..=2).contains(&most), "at most two at a time, saw {most}");
}
