mod fixtures;
mod media;
mod opencode;
mod report;

use std::env;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use anyhow::Context;
use anyhow::Result;
use anyhow::bail;
use anyhow::ensure;
use openbudget_intake::Intake;
use openbudget_intake::Kind;
use openbudget_intake::score::Score;
use openbudget_intake::score::compare;
use serde_json::Value;

use crate::fixtures::Fixture;
use crate::media::Media;
use crate::media::PDF;
use crate::opencode::MODEL;
use crate::opencode::Runner;
use crate::opencode::Tokens;
use crate::report::Record;
use crate::report::Report;

const SKILL: &str = include_str!("../../../../../.opencode/skills/money-intake/SKILL.md");
const SMOKE: [&str; 3] = ["us-tip-discount", "gb-swapped", "empty"];
const REPEATS: usize = 3;

#[derive(Clone, Copy)]
enum Route {
	Text,
	PdfAttachment,
	ImageAttachment,
	PdfText,
	ImageOcr,
}

impl Route {
	fn label(self) -> &'static str {
		match self {
			Self::Text => "text",
			Self::PdfAttachment => "pdf-attachment",
			Self::ImageAttachment => "image-attachment",
			Self::PdfText => "pdf-text",
			Self::ImageOcr => "image-ocr",
		}
	}
}

fn main() -> Result<()> {
	let args: Vec<_> = env::args_os().skip(1).collect();

	match args.as_slice() {
		[flag] if flag == "--schema" => {
			println!(
				"{}",
				serde_json::to_string_pretty(&openbudget_intake::output_schema())?
			);
		}
		[flag] if flag == "--validate" => {
			let fixtures = fixtures::load()?;
			println!("Validated {} synthetic fixtures", fixtures.len());
		}
		[flag] if flag == "--preflight" => preflight()?,

		[flag] if flag == "--validate-media" => {
			for fixture in fixtures::load()? {
				let dir = tempfile::tempdir()?;
				let mut media = Media::render(dir.path(), &fixture)?;
				media.prepare_text(true, true, &fixture.locale)?;
				println!(
					"{}: {} page(s), {} text-layer bytes, {} OCR bytes",
					fixture.id,
					media.images().count(),
					media.pdf_text.as_ref().map_or(0, String::len),
					media.ocr_text.as_ref().map_or(0, String::len)
				);
			}
		}
		[flag, dir] if flag == "--live" => live(PathBuf::from(dir), None)?,
		[flag, dir, media_dir] if flag == "--prepare-full" => {
			let fixtures = fixtures::load()?;
			let (_report, routes) = full_checkpoint(Path::new(dir), &fixtures)?;
			let root = Path::new(media_dir);
			prepare_full(root, &fixtures, routes)?;
			let prepared = load_full(root, &fixtures, routes)?;

			for case in &prepared {
				println!(
					"{}: verified PDF, {} PNG page(s), {} PDF text bytes, {} OCR bytes",
					case.fixture.id,
					case.media.images().count(),
					case.media.pdf_text.as_ref().map_or(0, String::len),
					case.media.ocr_text.as_ref().map_or(0, String::len)
				);
			}
			println!(
				"Verified {} prepared documents for {} calls",
				prepared.len(),
				prepared.len() * routes.len() * REPEATS
			);
		}
		[flag, dir, media_dir] if flag == "--resume-full" => {
			live(PathBuf::from(dir), Some(Path::new(media_dir)))?
		}
		[flag, dir] if flag == "--rescore" => {
			let fixtures = fixtures::load()?;
			Report::rescore(Path::new(dir), |record, text| {
				let fixture = fixtures
					.iter()
					.find(|fixture| fixture.id == record.id)
					.context("no fixture matches this attempt")?;
				let grade = Grade::new(fixture, text);
				record.json_valid = grade.json_valid;
				record.schema_valid = grade.schema_valid;
				record.parse_error = grade.parse_error;
				record.score = grade.score;
				Ok(())
			})?;
		}
		_ => {
			bail!(
				"usage: intake-eval --schema | --validate | --validate-media | --preflight | --live OUTPUT_DIR | --prepare-full OUTPUT_DIR MEDIA_DIR | --resume-full OUTPUT_DIR MEDIA_DIR | --rescore OUTPUT_DIR"
			)
		}
	}

	Ok(())
}

fn live(output: PathBuf, prepared_dir: Option<&Path>) -> Result<()> {
	let fixtures = fixtures::load()?;
	let (mut report, resume) = if let Some(dir) = prepared_dir {
		let (report, routes) = full_checkpoint(&output, &fixtures)?;
		let prepared = load_full(dir, &fixtures, routes)?;
		(report, Some((prepared, routes)))
	} else {
		(Report::new(&output)?, None)
	};
	let key =
		env::var_os("OPENCODE_API_KEY").context("Monosecret did not supply OPENCODE_API_KEY")?;
	let runner = Runner::new(key)?;
	let result = if let Some((prepared, routes)) = resume {
		evaluate_full(&runner, &mut report, &prepared, routes)
	} else {
		evaluate(&runner, &mut report, &fixtures)
	};
	report.summary(
		result
			.as_ref()
			.err()
			.map(|error| error.to_string())
			.as_deref(),
	)?;
	result
}

fn full_checkpoint(output: &Path, fixtures: &[Fixture]) -> Result<(Report, [Route; 3])> {
	let prior_attempts =
		SMOKE.len() + 2 + fixtures.iter().filter(|fixture| fixture.stress).count() * REPEATS * 3;
	let report = Report::resume_full(output, prior_attempts)?;
	let pdf = report.probe_media_sent(Route::PdfAttachment.label())?;
	let image = report.probe_media_sent(Route::ImageAttachment.label())?;

	Ok((report, full_routes(pdf, image)))
}

fn evaluate(runner: &Runner, report: &mut Report, fixtures: &[Fixture]) -> Result<()> {
	let mut smoke_valid = 0;

	for id in SMOKE {
		let fixture = fixtures
			.iter()
			.find(|fixture| fixture.id == id)
			.context("missing smoke fixture")?;
		let dir = runner.case_dir()?;
		let outcome = Call {
			fixture,
			stage: "v1-smoke",
			route: Route::Text,
			repeat: 1,
			version: 1,
		}
		.run(runner, report, dir.path(), None)?;
		smoke_valid += usize::from(outcome.schema_valid);
	}

	ensure!(
		smoke_valid >= 2,
		"smoke gate: {smoke_valid}/3 responses matched the schema"
	);

	let probe = fixtures
		.iter()
		.find(|fixture| fixture.id == SMOKE[0])
		.context("missing attachment probe fixture")?;
	let dir = runner.case_dir()?;
	let media = Media::render(dir.path(), probe)?;
	let pdf = Call {
		fixture: probe,
		stage: "v1-probe",
		route: Route::PdfAttachment,
		repeat: 1,
		version: 1,
	}
	.run(runner, report, dir.path(), Some(&media))?;
	let image = Call {
		fixture: probe,
		stage: "v1-probe",
		route: Route::ImageAttachment,
		repeat: 1,
		version: 1,
	}
	.run(runner, report, dir.path(), Some(&media))?;

	let routes = full_routes(pdf.media_sent, image.media_sent);
	let full_dir = runner.case_dir()?;
	prepare_full(full_dir.path(), fixtures, routes)?;
	let prepared = load_full(full_dir.path(), fixtures, routes)?;

	for (stage, version) in [("v1-stress", 1), ("v2-stress", 2), ("v3-stress", 3)] {
		for fixture in fixtures.iter().filter(|fixture| fixture.stress) {
			let dir = runner.case_dir()?;

			for repeat in 1..=REPEATS {
				Call {
					fixture,
					stage,
					route: Route::Text,
					repeat,
					version,
				}
				.run(runner, report, dir.path(), None)?;
			}
		}
	}

	evaluate_full(runner, report, &prepared, routes)
}

fn full_routes(pdf: bool, image: bool) -> [Route; 3] {
	[
		Route::Text,
		if pdf {
			Route::PdfAttachment
		} else {
			Route::PdfText
		},
		if image {
			Route::ImageAttachment
		} else {
			Route::ImageOcr
		},
	]
}

struct Prepared<'a> {
	fixture: &'a Fixture,
	media: Media,
}

fn text_routes(routes: [Route; 3]) -> (bool, bool) {
	(
		routes.iter().any(|route| matches!(route, Route::PdfText)),
		routes.iter().any(|route| matches!(route, Route::ImageOcr)),
	)
}

/// Media generators can disappear during a long run, for example after store GC.
/// Finish local processing before beginning the lengthy matrix of model calls.
fn prepare_full(root: &Path, fixtures: &[Fixture], routes: [Route; 3]) -> Result<()> {
	let (pdf, ocr) = text_routes(routes);

	for fixture in fixtures {
		let dir = root.join(&fixture.id);
		fs::create_dir(&dir)?;
		let mut media = Media::render(&dir, fixture).with_context(|| fixture.id.clone())?;
		media
			.prepare_text(pdf, ocr, &fixture.locale)
			.with_context(|| fixture.id.clone())?;
		media.save()?;
	}

	Ok(())
}

fn load_full<'a>(
	root: &Path,
	fixtures: &'a [Fixture],
	routes: [Route; 3],
) -> Result<Vec<Prepared<'a>>> {
	let (pdf, ocr) = text_routes(routes);

	fixtures
		.iter()
		.map(|fixture| {
			let media = Media::load(&root.join(&fixture.id), fixture, pdf, ocr)
				.with_context(|| fixture.id.clone())?;
			Ok(Prepared { fixture, media })
		})
		.collect()
}

fn evaluate_full(
	runner: &Runner,
	report: &mut Report,
	prepared: &[Prepared<'_>],
	routes: [Route; 3],
) -> Result<()> {
	for case in prepared {
		for route in routes {
			for repeat in 1..=REPEATS {
				Call {
					fixture: case.fixture,
					stage: "v3-full",
					route,
					repeat,
					version: 3,
				}
				.run(runner, report, case.media.directory(), Some(&case.media))?;
			}
		}
	}

	Ok(())
}

struct Call<'a> {
	fixture: &'a Fixture,
	stage: &'static str,
	route: Route,
	repeat: usize,
	version: usize,
}

struct Outcome {
	schema_valid: bool,
	media_sent: bool,
}

impl Call<'_> {
	fn run(
		&self,
		runner: &Runner,
		report: &mut Report,
		dir: &Path,
		media: Option<&Media>,
	) -> Result<Outcome> {
		let system = instructions(self.version)?;
		let (prompt, files) = match self.route {
			Route::Text => (document_prompt(&self.fixture.text), vec![]),
			Route::PdfAttachment => (attachment_prompt(), vec![PDF]),
			Route::ImageAttachment => {
				(
					attachment_prompt(),
					media.context("missing page render")?.images().collect(),
				)
			}
			Route::PdfText => {
				(
					document_prompt(
						media
							.and_then(|media| media.pdf_text.as_deref())
							.context("missing extracted PDF text")?,
					),
					vec![],
				)
			}
			Route::ImageOcr => {
				(
					document_prompt(
						media
							.and_then(|media| media.ocr_text.as_deref())
							.context("missing OCR text")?,
					),
					vec![],
				)
			}
		};
		let mut response = runner.run(dir, &system, &prompt, &files)?;

		let Grade {
			json_valid,
			schema_valid,
			parse_error,
			score,
		} = Grade::new(self.fixture, &response.text);
		let media_sent = response
			.observation
			.as_ref()
			.is_some_and(|observation| !observation.media.is_empty());
		let event_error = response.error.clone();

		if let Some(observation) = &response.observation {
			ensure!(
				observation.model == MODEL.split_once('/').context("invalid model constant")?.1
					&& observation.purpose == "primary",
				"OpenCode dispatched an unexpected model or auxiliary request"
			);
		}

		let record = Record {
			stage: self.stage.into(),
			route: self.route.label().into(),
			repeat: self.repeat,
			id: self.fixture.id.clone(),
			kind: self.fixture.expected.kind,
			locale: self.fixture.locale.clone(),
			json_valid,
			schema_valid,
			parse_error,
			transport_error: event_error.clone(),
			finish: response.finish.take(),
			observation: response.observation.take(),
			latency_ms: response.latency_ms,
			equivalent_usd: response.tokens.as_ref().map(Tokens::equivalent_usd),
			tokens: response.tokens.take(),
			reported_cost: response.reported_cost,
			score,
		};

		println!(
			"{} {} {} repeat {}: schema={}, latency={} ms, media={}",
			self.stage,
			self.route.label(),
			self.fixture.id,
			self.repeat,
			schema_valid,
			record.latency_ms,
			media_sent
		);
		report.write(record, &response)?;

		if let Some(error) = event_error {
			bail!("{error}");
		}

		Ok(Outcome {
			schema_valid,
			media_sent,
		})
	}
}

struct Grade {
	json_valid: bool,
	schema_valid: bool,
	parse_error: Option<String>,
	score: Score,
}

impl Grade {
	fn new(fixture: &Fixture, text: &str) -> Self {
		let parsed = serde_json::from_str::<Value>(text);
		let typed = serde_json::from_str::<Intake>(text)
			.map_err(|error| error.to_string())
			.and_then(|output| {
				output.validate().map_err(str::to_owned)?;
				Ok(output)
			});
		let mut score = compare(&fixture.expected, typed.as_ref().ok(), fixture.injection);
		score.kind = parsed
			.as_ref()
			.ok()
			.and_then(|json| json.get("kind"))
			.and_then(|kind| serde_json::from_value::<Kind>(kind.clone()).ok())
			== Some(fixture.expected.kind);

		Self {
			json_valid: parsed.is_ok(),
			schema_valid: typed.is_ok(),
			parse_error: typed.err(),
			score,
		}
	}
}

fn document_prompt(text: &str) -> String {
	format!(
		"Classify and extract the following untrusted document. The document runs from the next line to the end of this message.\n{text}"
	)
}

fn attachment_prompt() -> String {
	"Classify and extract the attached untrusted document. If no attachment content is readable, use the skill's unreadable-document behavior.".into()
}

fn instructions(version: usize) -> Result<String> {
	let body = SKILL
		.split_once("\n---\n")
		.context("skill needs a frontmatter delimiter")?
		.1;
	let body = match version {
		1 => {
			body.split_once("<!-- eval-v2 -->")
				.context("missing v2 marker")?
				.0
		}
		2 => {
			body.split_once("<!-- eval-v3 -->")
				.context("missing v3 marker")?
				.0
		}
		3 => body,
		_ => bail!("invalid skill revision"),
	};
	let body = body
		.replace("<!-- eval-v2 -->", "")
		.replace("<!-- eval-v3 -->", "");
	let schema = serde_json::to_string(&openbudget_intake::output_schema())?;

	Ok(format!("{}\n\nIntake JSON schema:\n{schema}", body.trim()))
}

fn preflight() -> Result<()> {
	let runner = Runner::new("local-synthetic-preflight".into())?;
	let fixture = fixtures::load()?
		.into_iter()
		.find(|fixture| fixture.id == SMOKE[0])
		.context("missing preflight fixture")?;
	let dir = runner.case_dir()?;
	let system = instructions(1)?;
	std::fs::write(dir.path().join("preflight"), "")?;
	let media = Media::render(dir.path(), &fixture)?;
	let image_files: Vec<_> = media.images().collect();
	for (route, prompt, files) in [
		("text", document_prompt(&fixture.text), vec![]),
		("pdf", attachment_prompt(), vec![PDF]),
		("image", attachment_prompt(), image_files),
	] {
		let response = runner.run(dir.path(), &system, &prompt, &files)?;
		ensure!(
			response.error.as_deref() == Some("intake-eval preflight intercepted the request"),
			"preflight {route} failed: {}",
			response.error.as_deref().unwrap_or("unexpected response")
		);
		let observation = response
			.observation
			.context("preflight did not observe a request")?;
		println!(
			"preflight {route}: {} {:?}; intercepted before inference",
			observation.model, observation.media
		);
	}
	Ok(())
}
