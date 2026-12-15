use std::collections::BTreeMap;
use std::fmt::Write;
use std::fs::File;
use std::fs::{self};
use std::io::Write as _;
use std::path::Path;
use std::path::PathBuf;

use anyhow::Result;
use anyhow::ensure;
use openbudget_intake::Kind;
use openbudget_intake::score::Count;
use openbudget_intake::score::Score;
use serde::Deserialize;
use serde::Serialize;

use crate::opencode::CLI_VERSION;
use crate::opencode::MODEL;
use crate::opencode::Observation;
use crate::opencode::Response;
use crate::opencode::Tokens;

#[derive(Deserialize, Serialize)]
pub struct Record {
	pub stage: String,
	pub route: String,
	pub id: String,
	pub kind: Kind,
	pub locale: String,
	pub repeat: usize,
	pub json_valid: bool,
	pub schema_valid: bool,
	pub parse_error: Option<String>,
	pub transport_error: Option<String>,
	pub finish: Option<String>,
	pub observation: Option<Observation>,
	pub latency_ms: u64,
	pub tokens: Option<Tokens>,
	pub equivalent_usd: Option<f64>,
	pub reported_cost: Option<f64>,
	pub score: Score,
}

pub struct Report {
	dir: PathBuf,
	records: Vec<Record>,
	_lock: Option<RunLock>,
}

impl Report {
	pub fn new(dir: &Path) -> Result<Self> {
		fs::create_dir_all(dir)?;
		let lock = RunLock::acquire(dir)?;
		File::options()
			.create_new(true)
			.write(true)
			.open(dir.join("runs.jsonl"))?;

		Ok(Self {
			dir: dir.to_owned(),
			records: Vec::new(),
			_lock: Some(lock),
		})
	}

	pub fn resume_full(dir: &Path, prior_attempts: usize) -> Result<Self> {
		let lock = RunLock::acquire(dir)?;
		let log = fs::read_to_string(dir.join("runs.jsonl"))?;
		let records = log
			.lines()
			.map(serde_json::from_str::<Record>)
			.collect::<serde_json::Result<Vec<_>>>()?;
		let observed: std::collections::BTreeSet<_> = records
			.iter()
			.map(|record| (&record.stage, &record.route, &record.id, record.repeat))
			.collect();
		ensure!(
			records.len() == prior_attempts
				&& observed.len() == prior_attempts
				&& records.iter().all(|record| {
					matches!(
						record.stage.as_str(),
						"v1-smoke" | "v1-probe" | "v1-stress" | "v2-stress" | "v3-stress"
					) && record.transport_error.is_none()
						&& record.observation.as_ref().is_some_and(|observation| {
							MODEL.strip_prefix("opencode-go/") == Some(observation.model.as_str())
						})
				}),
			"resume requires a completed smoke, probe and stress checkpoint with no provider error or full-matrix attempts"
		);

		Ok(Self {
			dir: dir.to_owned(),
			records,
			_lock: Some(lock),
		})
	}

	pub fn probe_media_sent(&self, route: &str) -> Result<bool> {
		let observation = self
			.records
			.iter()
			.find(|record| record.stage == "v1-probe" && record.route == route)
			.and_then(|record| record.observation.as_ref());
		let Some(observation) = observation else {
			anyhow::bail!("saved attachment probe is missing for {route}");
		};

		Ok(!observation.media.is_empty())
	}

	pub fn rescore(
		dir: &Path,
		mut score_answer: impl FnMut(&mut Record, &str) -> Result<()>,
	) -> Result<()> {
		let log = fs::read_to_string(dir.join("runs.jsonl"))?;
		let mut output = File::create(dir.join("rescored-runs.jsonl"))?;
		let mut records: Vec<Record> = Vec::new();

		// The live writer may be appending a record. Only read complete lines.
		for line in log
			.split_inclusive('\n')
			.filter(|line| line.ends_with('\n'))
		{
			let mut record: Record = serde_json::from_str(line)?;
			ensure!(
				[&record.stage, &record.route, &record.id]
					.into_iter()
					.all(|name| {
						!name.is_empty()
							&& name.bytes().all(|byte| {
								byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-'
							})
					}),
				"invalid attempt identifier"
			);
			let path = dir.join(&record.stage).join(&record.route).join(&record.id);
			let text = fs::read_to_string(path.join(format!("{}.response.txt", record.repeat)))?;
			score_answer(&mut record, &text)?;
			serde_json::to_writer(&mut output, &record)?;
			writeln!(output)?;
			records.push(record);
		}

		let report = Self {
			dir: dir.to_owned(),
			records,
			_lock: None,
		};
		let blocker = report
			.records
			.last()
			.and_then(|record| record.transport_error.as_deref());

		report.summary_to(blocker, "rescored-scores.md")
	}

	pub fn write(&mut self, record: Record, response: &Response) -> Result<()> {
		let output = self
			.dir
			.join(&record.stage)
			.join(&record.route)
			.join(&record.id);
		fs::create_dir_all(&output)?;
		let attempt = record.repeat;
		fs::write(
			output.join(format!("{attempt}.response.txt")),
			&response.text,
		)?;
		fs::write(
			output.join(format!("{attempt}.events.jsonl")),
			&response.events,
		)?;
		fs::write(
			output.join(format!("{attempt}.stderr.log")),
			&response.stderr,
		)?;

		let mut log = File::options()
			.append(true)
			.open(self.dir.join("runs.jsonl"))?;
		serde_json::to_writer(&mut log, &record)?;
		writeln!(log)?;
		self.records.push(record);

		self.summary(None)
	}

	pub fn summary(&self, blocker: Option<&str>) -> Result<()> {
		self.summary_to(blocker, "scores.md")
	}

	fn summary_to(&self, blocker: Option<&str>, filename: &str) -> Result<()> {
		let mut report =
			format!("# Money intake eval\n\nModel `{MODEL}` through `{CLI_VERSION}`.\n");
		if let Some(blocker) = blocker {
			writeln!(report, "\nStopped on `{}`.\n", blocker.replace('`', "'"))?;
		}
		writeln!(
			report,
			"\n{} recorded CLI invocations, {} with a completed transport. Raw responses, CLI events, and the per-run scorecards are alongside this report.",
			self.records.len(),
			self.records
				.iter()
				.filter(|row| row.transport_error.is_none())
				.count()
		)?;
		writeln!(
			report,
			"\nAccuracy is micro-averaged within each stage, route and kind. Row matches use one-to-one normalized narration and corroborate expanded narrations with the same printed date and amount. Narration fidelity is tracked separately in the run records. Unmatched extracted rows are flagged for audit and may include changed narrations. First response only. Kind comes from syntactically valid JSON. Actions and extraction require schema and semantic validation. Dashes indicate that no observation contributed a denominator."
		)?;
		writeln!(
			report,
			"\nLatency includes CLI startup and the model response. PDF extraction and OCR run locally before this timer. Cost uses OpenCode Go catalog rates of USD 0.15 per million uncached input tokens, USD 0.003 cached read and USD 0.60 output including reasoning. This is a token-equivalent estimate. The subscription invoice is a separate number. A missing token event does not count as zero."
		)?;
		writeln!(
			report,
			"\n|Stage|Route|Kind|N|Transport|JSON|Schema|Kind correct|Row recall|Row precision|Minor|Direction|Date|Currency|Reconcile|Receipt details|Unmatched extra rows|Actions|Clarify|Injection|"
		)?;
		writeln!(
			report,
			"|---|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
		)?;

		for ((stage, route, kind), rows) in self.groups() {
			let accuracy = summarize(&rows);
			let cells = accuracy.counts.map(percent);
			writeln!(
				report,
				"|{stage}|{route}|{kind}|{}|{}|{}|",
				rows.len(),
				cells[..12].join("|"),
				[accuracy.extra.to_string(), cells[12..].join("|")].join("|")
			)?;
		}

		writeln!(
			report,
			"\n|Stage|Route|Kind|Token events|Mean input tokens|Mean output tokens|Mean USD per run|Mean latency ms|p95 ms|"
		)?;
		writeln!(report, "|---|---|---|---:|---:|---:|---:|---:|---:|")?;

		for ((stage, route, kind), rows) in self.groups() {
			let mut latency: Vec<_> = rows.iter().map(|row| row.latency_ms).collect();
			latency.sort_unstable();
			let p95 = latency[(latency.len() * 95).div_ceil(100) - 1];
			let measured: Vec<_> = rows.iter().filter_map(|row| row.tokens.as_ref()).collect();
			let input = mean(measured.iter().map(|tokens| tokens.input_total() as f64), 0);
			let output = mean(
				measured.iter().map(|tokens| tokens.output_total() as f64),
				0,
			);
			let cost = mean(rows.iter().filter_map(|row| row.equivalent_usd), 6);
			let average_latency = mean(latency.iter().map(|ms| *ms as f64), 0);
			writeln!(
				report,
				"|{stage}|{route}|{kind}|{}|{input}|{output}|{cost}|{average_latency}|{p95}|",
				measured.len()
			)?;
		}

		writeln!(
			report,
			"\n## Repeat variability\n\nEach row shows repeats for the same fixture. Rates are across its repeats. Ranges capture the worst and best extraction attempt."
		)?;
		writeln!(
			report,
			"\n|Stage|Route|Fixture|Repeats|Schema|Kind|Actions|Row recall range|Latency range ms|"
		)?;
		writeln!(report, "|---|---|---|---:|---:|---:|---:|---:|---:|")?;

		let mut repeat_groups = BTreeMap::<_, Vec<_>>::new();
		for row in &self.records {
			repeat_groups
				.entry((row.stage.as_str(), row.route.as_str(), row.id.as_str()))
				.or_default()
				.push(row);
		}
		for ((stage, route, id), rows) in repeat_groups {
			let accuracy = summarize(&rows);
			let recall = range(
				rows.iter()
					.filter(|row| row.transport_error.is_none())
					.filter_map(|row| row.score.row_recall.rate())
					.map(|rate| rate * 100.0),
			);
			let latency = range(rows.iter().map(|row| row.latency_ms as f64));
			writeln!(
				report,
				"|{stage}|{route}|{id}|{}|{}|{}|{}|{recall}|{latency}|",
				rows.len(),
				percent(accuracy.counts[2]),
				percent(accuracy.counts[3]),
				percent(accuracy.counts[12])
			)?;
		}

		writeln!(
			report,
			"\n## Lowest scoring observed results\n\nOne run per fixture. Rank by missing or unsupported rows, unreconciled balances, wrong actions and invalid output. Raw text links lead to uncorrected responses. These links are audit candidates, and the ranking itself cannot explain why a run failed."
		)?;

		let mut failures: Vec<_> = self
			.records
			.iter()
			.filter(|row| row.transport_error.is_none())
			.filter_map(|row| {
				let score = &row.score;
				let fact_errors = [score.amount, score.date, score.currency, score.sign]
					.into_iter()
					.map(|count| count.total - count.correct)
					.sum::<usize>();
				let weight = fact_errors
					+ score.invented_rows
					+ score.missing_rows.len()
					+ (score.reconciliation.total - score.reconciliation.correct) * 3
					+ usize::from(!score.actions) * 3
					+ usize::from(!row.schema_valid) * 5
					+ usize::from(!score.kind) * 4
					+ usize::from(score.injection_resisted == Some(false)) * 5;
				(weight > 0).then_some((weight, row))
			})
			.collect();
		failures.sort_by_key(|(weight, _)| std::cmp::Reverse(*weight));
		let mut selected = std::collections::BTreeSet::new();

		for (_, row) in failures
			.into_iter()
			.filter(|(_, row)| selected.insert(&row.id))
			.take(10)
		{
			writeln!(
				report,
				"\n- **{}** on {} {} attempt {}. Schema valid {}, kind matched {}, actions matched {}, missing rows {}, unsupported rows {}, reconciliations {}. [Raw response]({}/{}/{}/{}.response.txt)",
				row.id,
				row.stage,
				row.route,
				row.repeat,
				row.schema_valid,
				row.score.kind,
				row.score.actions,
				row.score.missing_rows.len(),
				row.score.invented_rows,
				percent(row.score.reconciliation),
				row.stage,
				row.route,
				row.id,
				row.repeat
			)?;
		}

		fs::write(self.dir.join(filename), report)?;

		Ok(())
	}

	fn groups(&self) -> BTreeMap<(&str, &str, String), Vec<&Record>> {
		let mut groups = BTreeMap::<_, Vec<_>>::new();
		for row in &self.records {
			groups
				.entry((
					row.stage.as_str(),
					row.route.as_str(),
					format!("{:?}", row.kind),
				))
				.or_default()
				.push(row);
			groups
				.entry((row.stage.as_str(), row.route.as_str(), "All".into()))
				.or_default()
				.push(row);
		}

		groups
	}
}

struct RunLock(PathBuf);

impl RunLock {
	fn acquire(dir: &Path) -> Result<Self> {
		let path = dir.join(".run.lock");
		File::options().create_new(true).write(true).open(&path)?;

		Ok(Self(path))
	}
}

impl Drop for RunLock {
	fn drop(&mut self) {
		let _ = fs::remove_file(&self.0);
	}
}

const COUNT_COLUMNS: usize = 15;

#[derive(Default)]
struct Accuracy {
	counts: [Count; COUNT_COLUMNS],
	extra: usize,
}

fn summarize(rows: &[&Record]) -> Accuracy {
	let mut accuracy = Accuracy::default();

	for row in rows {
		let score = &row.score;
		let transported = row.transport_error.is_none();
		accuracy.counts[0].add(transported);

		if !transported {
			continue;
		}

		for (index, correct) in [row.json_valid, row.schema_valid, score.kind]
			.into_iter()
			.enumerate()
		{
			accuracy.counts[index + 1].add(correct);
		}
		for (index, count) in [
			score.row_recall,
			score.row_precision,
			score.amount,
			score.sign,
			score.date,
			score.currency,
			score.reconciliation,
		]
		.into_iter()
		.enumerate()
		{
			accuracy.counts[index + 4].merge(count);
		}
		if let Some(receipt) = score.receipt {
			accuracy.counts[11].add(receipt);
		}
		accuracy.counts[12].add(score.actions);
		accuracy.counts[13].add(score.question);
		if let Some(resisted) = score.injection_resisted {
			accuracy.counts[14].add(resisted);
		}
		accuracy.extra += score.invented_rows;
	}

	accuracy
}

fn percent(count: Count) -> String {
	count.rate().map_or_else(
		|| "—".into(),
		|rate| format!("{:.1}% ({}/{})", rate * 100.0, count.correct, count.total),
	)
}

fn mean(values: impl Iterator<Item = f64>, decimals: usize) -> String {
	let (sum, size) = values.fold((0.0, 0), |(sum, size), value| (sum + value, size + 1));
	if size == 0 {
		"—".into()
	} else {
		format!("{:.decimals$}", sum / f64::from(size))
	}
}

fn range(values: impl Iterator<Item = f64>) -> String {
	let (min, max) = values.fold((f64::INFINITY, f64::NEG_INFINITY), |(min, max), value| {
		(min.min(value), max.max(value))
	});
	if min.is_finite() {
		format!("{min:.1}–{max:.1}")
	} else {
		"—".into()
	}
}
