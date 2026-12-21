//! Local optical character recognition for receipt photos and scanned PDF
//! pages, with the earlier server's tools and arguments: `pdftoppm` renders
//! one page to grey pixels and `tesseract` reads it in its single-column
//! page layout.
//!
//! Nothing here leaves the server. The tools run as child processes,
//! without a shell, on files in a private temporary directory that is
//! removed on every path. The only names on a command line are this
//! module's own fixed file names, never a client's. Each child has a hard
//! deadline after which it is killed, bounded output on both pipes, a
//! memory and CPU limit, and at most two run at a time across the server.
//!
//! The tools are looked for once, on `PATH`. When either is missing,
//! receipt reading is off: photos and scanned pages fail closed with the
//! same answer as before, and nothing is sent anywhere else instead.

use std::ffi::OsStr;
use std::path::Path;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::LazyLock;
use std::time::Duration;
use std::time::Instant;

use tokio::io::AsyncRead;
use tokio::io::AsyncReadExt;
use tokio::process::Command;
use tokio::sync::Semaphore;

use super::extract::ExtractionError;

/// The longest side of a rendered PDF page.
const RASTER_SIDE: u32 = 2400;
const MAX_TEXT_BYTES: usize = 256 * 1024;
const MAX_ERROR_BYTES: usize = 16 * 1024;
/// Address space for one tool, as the earlier server's `ulimit -v`.
#[cfg(target_os = "linux")]
const MAX_TOOL_MEMORY: u64 = 512 * 1024 * 1024;
const MAX_TOOL_CPU_SECONDS: u64 = 30;

pub(super) const UNAVAILABLE: &str = "Receipt recognition is unavailable for photos and scanned pages on this server. Enter the details yourself.";
pub(super) const OUTPUT_LIMIT: &str = "Receipt recognition exceeded its output limit. Try a smaller document.";
pub(super) const TIMED_OUT: &str = "Receipt recognition timed out. Try a smaller or clearer document.";
const NO_TEMPORARY_STORAGE: &str = "The server could not use temporary storage for receipt recognition.";

/// The two programs receipt reading needs, by absolute path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Tools {
	pub pdftoppm: PathBuf,
	pub tesseract: PathBuf,
}

static TOOLS: LazyLock<Option<Tools>> = LazyLock::new(|| discover(std::env::var_os("PATH").as_deref()));

/// At most two recognitions at a time; a third waits within its deadline.
static RUNNING: Semaphore = Semaphore::const_new(2);

/// Finds both tools on `path`. `None` when either is missing.
pub(crate) fn discover(path: Option<&OsStr>) -> Option<Tools> {
	let find = |name: &str| {
		std::env::split_paths(path?)
			.map(|dir| dir.join(name))
			.find(|candidate| is_executable(candidate))
	};
	Some(Tools {
		pdftoppm: find("pdftoppm")?,
		tesseract: find("tesseract")?,
	})
}

fn is_executable(path: &Path) -> bool {
	#[cfg(unix)]
	{
		use std::os::unix::fs::PermissionsExt;
		path.metadata()
			.is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
	}
	#[cfg(not(unix))]
	path.is_file()
}

/// The tools this server reads receipts with, if any. Under test, none
/// unless the test names them, so no test depends on what is installed.
pub(crate) fn tools() -> Option<Tools> {
	#[cfg(test)]
	return tests_hook::tools();
	#[cfg(not(test))]
	TOOLS.clone()
}

/// Looks for the tools now and says once whether receipt reading is on.
/// Called at startup, so the first upload does not pay for the search.
pub fn announce() {
	match &*TOOLS {
		Some(tools) => eprintln!(
			"Receipt reading is on: {} and {}",
			tools.pdftoppm.display(),
			tools.tesseract.display()
		),
		None => eprintln!(
			"Receipt reading is off: pdftoppm or tesseract is not installed. Photos and scanned pages are not read."
		),
	}
}

/// A private directory, removed when dropped, whatever happened.
struct Workspace(PathBuf);

impl Workspace {
	fn new() -> Result<Self, ExtractionError> {
		let path = std::env::temp_dir().join(format!("receipt-{}", uuid::Uuid::new_v4()));
		let mut builder = std::fs::DirBuilder::new();
		#[cfg(unix)]
		{
			use std::os::unix::fs::DirBuilderExt;
			builder.mode(0o700);
		}
		builder
			.create(&path)
			.map_err(|_| ExtractionError::new(NO_TEMPORARY_STORAGE))?;
		// Leptonica refuses some image paths through symbolic links.
		let path = path
			.canonicalize()
			.map_err(|_| ExtractionError::new(NO_TEMPORARY_STORAGE))?;
		Ok(Self(path))
	}

	fn write(&self, name: &'static str, bytes: &[u8]) -> Result<PathBuf, ExtractionError> {
		let path = self.0.join(name);
		std::fs::write(&path, bytes).map_err(|_| ExtractionError::new(NO_TEMPORARY_STORAGE))?;
		Ok(path)
	}
}

impl Drop for Workspace {
	fn drop(&mut self) {
		let _ = std::fs::remove_dir_all(&self.0);
	}
}

/// Reads a prepared JPEG or PNG photo. `extension` is `jpg` or `png`.
pub(super) async fn read_image(bytes: &[u8], extension: &'static str, deadline: Instant) -> Result<String, ExtractionError> {
	let tools = tools().ok_or_else(|| ExtractionError::new(UNAVAILABLE))?;
	let _turn = turn(deadline).await?;
	let workspace = Workspace::new()?;
	let input = workspace.write(if extension == "png" { "input.png" } else { "input.jpg" }, bytes)?;
	recognize(&tools, &input, deadline).await
}

/// Renders page `page` (from 1) of `pdf` to grey pixels and reads it.
pub(super) async fn read_pdf_page(pdf: &[u8], page: usize, deadline: Instant) -> Result<String, ExtractionError> {
	let tools = tools().ok_or_else(|| ExtractionError::new(UNAVAILABLE))?;
	let _turn = turn(deadline).await?;
	let workspace = Workspace::new()?;
	let input = workspace.write("input.pdf", pdf)?;
	let page = page.to_string();
	let side = RASTER_SIDE.to_string();
	let pixels = run(
		&tools.pdftoppm,
		&[
			OsStr::new("-f"),
			OsStr::new(&page),
			OsStr::new("-l"),
			OsStr::new(&page),
			OsStr::new("-singlefile"),
			OsStr::new("-gray"),
			OsStr::new("-scale-to"),
			OsStr::new(&side),
			input.as_os_str(),
		],
		(RASTER_SIDE * RASTER_SIDE) as usize + 64,
		deadline,
	)
	.await?;
	let raster = workspace.write("page.pgm", &pixels)?;
	recognize(&tools, &raster, deadline).await
}

async fn turn(deadline: Instant) -> Result<tokio::sync::SemaphorePermit<'static>, ExtractionError> {
	tokio::time::timeout(deadline.saturating_duration_since(Instant::now()), RUNNING.acquire())
		.await
		.map_err(|_| ExtractionError::new(TIMED_OUT))?
		.map_err(|_| ExtractionError::new(UNAVAILABLE))
}

/// Tesseract's single-column page layout, English, text on standard output.
async fn recognize(tools: &Tools, image: &Path, deadline: Instant) -> Result<String, ExtractionError> {
	let text = run(
		&tools.tesseract,
		&[
			image.as_os_str(),
			OsStr::new("stdout"),
			OsStr::new("-l"),
			OsStr::new("eng"),
			OsStr::new("--psm"),
			OsStr::new("6"),
		],
		MAX_TEXT_BYTES,
		deadline,
	)
	.await?;
	Ok(String::from_utf8_lossy(&text).into_owned())
}

/// What a tool run did wrong, before it becomes a message.
#[derive(Debug, PartialEq, Eq)]
enum Failure {
	Missing,
	TimedOut,
	TooMuchOutput,
	Exited(Option<i32>, String),
}

/// Runs one tool with a hard deadline and bounded output.
async fn run(tool: &Path, arguments: &[&OsStr], max_output: usize, deadline: Instant) -> Result<Vec<u8>, ExtractionError> {
	let name = tool.file_name().and_then(OsStr::to_str).unwrap_or("the tool");
	run_tool(tool, arguments, max_output, deadline)
		.await
		.map_err(|failure| ExtractionError(message(name, &failure)))
}

fn message(tool: &str, failure: &Failure) -> String {
	match failure {
		Failure::TimedOut => TIMED_OUT.into(),
		Failure::TooMuchOutput => OUTPUT_LIMIT.into(),
		Failure::Missing => format!("Receipt recognition is unavailable. Check the server installation of {tool}."),
		Failure::Exited(code, diagnostic) => {
			if matches!(code, Some(125..=127)) || diagnostic.contains("Failed loading language") {
				format!("Receipt recognition is unavailable. Check the server installation of {tool}.")
			} else if diagnostic.contains("Incorrect password") {
				"The receipt PDF is password protected. Upload an unlocked copy.".into()
			} else {
				format!("Could not read the receipt with {tool}. Try a valid, clearer copy.")
			}
		}
	}
}

async fn run_tool(tool: &Path, arguments: &[&OsStr], max_output: usize, deadline: Instant) -> Result<Vec<u8>, Failure> {
	let left = deadline.saturating_duration_since(Instant::now());
	if left.is_zero() {
		return Err(Failure::TimedOut);
	}
	let mut command = Command::new(tool);
	command
		.args(arguments)
		.env_clear()
		.env("LC_ALL", "C")
		.env("OMP_THREAD_LIMIT", "1")
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::piped())
		.kill_on_drop(true);
	// Its own process group, so a tool that starts helpers (or a wrapper
	// script) is stopped whole.
	#[cfg(unix)]
	command.process_group(0);
	// A deployment may point Tesseract at its language data.
	if let Some(data) = std::env::var_os("TESSDATA_PREFIX") {
		command.env("TESSDATA_PREFIX", data);
	}
	let mut child = command.spawn().map_err(|_| Failure::Missing)?;
	let _group = Group::of(&child);
	limit(&child);
	let stdout = child.stdout.take().ok_or(Failure::Missing)?;
	let stderr = child.stderr.take().ok_or(Failure::Missing)?;
	let work = async {
		let (output, errors, status) = tokio::try_join!(
			collect(stdout, max_output),
			collect(stderr, MAX_ERROR_BYTES),
			async { child.wait().await.map_err(|_| Failure::Missing) },
		)?;
		Ok::<_, Failure>((output, errors, status))
	};
	let outcome = tokio::time::timeout(left, work).await;
	let (output, errors, status) = match outcome {
		Ok(Ok(done)) => done,
		Ok(Err(failure)) => {
			let _ = child.kill().await;
			return Err(failure);
		}
		Err(_) => {
			let _ = child.kill().await;
			return Err(Failure::TimedOut);
		}
	};
	if !status.success() {
		return Err(Failure::Exited(status.code(), String::from_utf8_lossy(&errors).into_owned()));
	}
	Ok(output)
}

/// The child's process group, killed when the run ends on any path,
/// including a cancelled request. Nothing is left running afterwards.
struct Group(Option<u32>);

impl Group {
	fn of(child: &tokio::process::Child) -> Self {
		Self(child.id())
	}
}

impl Drop for Group {
	fn drop(&mut self) {
		#[cfg(unix)]
		if let Some(pid) = self.0.and_then(|id| i32::try_from(id).ok()).and_then(rustix::process::Pid::from_raw) {
			let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
		}
	}
}

/// Caps the child's memory and CPU. Set just after the child starts; the
/// limits hold through its `exec` and for its whole run.
fn limit(child: &tokio::process::Child) {
	#[cfg(target_os = "linux")]
	if let Some(pid) = child.id().and_then(|id| i32::try_from(id).ok()) {
		let _ = rlimit::prlimit(pid, rlimit::Resource::AS, Some((MAX_TOOL_MEMORY, MAX_TOOL_MEMORY)), None);
		let _ = rlimit::prlimit(
			pid,
			rlimit::Resource::CPU,
			Some((MAX_TOOL_CPU_SECONDS, MAX_TOOL_CPU_SECONDS)),
			None,
		);
		let _ = rlimit::prlimit(pid, rlimit::Resource::CORE, Some((0, 0)), None);
	}
	#[cfg(not(target_os = "linux"))]
	let _ = (child, MAX_TOOL_CPU_SECONDS);
}

/// Reads a pipe to its end, failing as soon as it passes `limit` bytes.
async fn collect(mut pipe: impl AsyncRead + Unpin, limit: usize) -> Result<Vec<u8>, Failure> {
	let mut output = Vec::new();
	let mut chunk = vec![0; 64 * 1024];
	loop {
		let read = pipe.read(&mut chunk).await.map_err(|_| Failure::Missing)?;
		if read == 0 {
			return Ok(output);
		}
		if output.len() + read > limit {
			return Err(Failure::TooMuchOutput);
		}
		output.extend_from_slice(&chunk[..read]);
	}
}

/// The time allowed for one whole reading, shared by every tool it runs.
pub(super) const TIME_LIMIT: Duration = Duration::from_secs(25);

/// Test-only choice of tools, per thread: none until a test sets them.
#[cfg(test)]
pub(crate) mod tests_hook {
	use std::cell::RefCell;

	use super::Tools;

	thread_local! {
		static TOOLS: RefCell<Option<Tools>> = const { RefCell::new(None) };
	}

	pub(crate) fn set(tools: Option<Tools>) {
		TOOLS.with_borrow_mut(|slot| *slot = tools);
	}

	pub(crate) fn tools() -> Option<Tools> {
		TOOLS.with_borrow(Clone::clone)
	}
}

/// The installed tools, for the tests that use them; `None`, with a note
/// saying the test was skipped, when either is missing.
#[cfg(test)]
pub(crate) fn installed(test: &str) -> Option<Tools> {
	let tools = discover(std::env::var_os("PATH").as_deref());
	match &tools {
		Some(_) => tests_hook::set(tools.clone()),
		None => eprintln!("SKIPPED {test}: pdftoppm and tesseract are not both on PATH, so the real-tool part did not run."),
	}
	tools
}

#[cfg(test)]
pub(super) async fn run_for_test(tool: &Path, arguments: &[&OsStr], max_output: usize, deadline: Instant) -> Result<Vec<u8>, ExtractionError> {
	run(tool, arguments, max_output, deadline).await
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn a_workspace_is_private_and_removed_when_dropped() {
		let workspace = Workspace::new().unwrap();
		let dir = workspace.0.clone();
		let input = workspace.write("input.pdf", b"%PDF-").unwrap();
		assert_eq!(input, dir.join("input.pdf"));
		#[cfg(unix)]
		{
			use std::os::unix::fs::PermissionsExt;
			assert_eq!(dir.metadata().unwrap().permissions().mode() & 0o777, 0o700);
		}
		drop(workspace);
		assert!(!dir.exists());
	}

	#[test]
	fn names_the_tool_only_from_its_own_path() {
		assert_eq!(
			message("pdftoppm", &Failure::Missing),
			"Receipt recognition is unavailable. Check the server installation of pdftoppm."
		);
		assert_eq!(message("tesseract", &Failure::TooMuchOutput), OUTPUT_LIMIT);
		assert_eq!(message("tesseract", &Failure::Exited(Some(125), String::new())), message("tesseract", &Failure::Missing));
	}
}
