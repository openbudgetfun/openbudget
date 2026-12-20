mod admission;
mod authority;
mod meter;
mod pdf;
mod prepare;
mod provider;

#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::collections::HashSet;
use std::future::Future;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::time::Duration;

use ProblemCode::*;
use admission::Lane;
use authority::Authority;
use axum::Json;
use axum::Router;
use axum::body::Body;
use axum::body::Bytes;
use axum::body::to_bytes;
use axum::extract::ConnectInfo;
use axum::extract::Path;
use axum::extract::Request;
use axum::extract::State;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::http::StatusCode;
use axum::http::header::AUTHORIZATION;
use axum::http::header::CACHE_CONTROL;
use axum::http::header::CONTENT_TYPE;
use axum::http::header::WWW_AUTHENTICATE;
use axum::http::header::X_CONTENT_TYPE_OPTIONS;
use axum::middleware::Next;
use axum::middleware::{self};
use axum::response::IntoResponse;
use axum::response::Response;
use axum::routing::get;
use axum::routing::post;
use meter::Attempt;
use meter::DbMeter;
use meter::Meter;
use meter::NoAllowanceSource;
use meter::Reservation;
use meter::Settlement;
use openbudget_reader_types::Accepted;
use openbudget_reader_types::Context;
use openbudget_reader_types::Destination;
use openbudget_reader_types::Input;
use openbudget_reader_types::MAX_REQUEST_BYTES;
use openbudget_reader_types::MediaType;
use openbudget_reader_types::Problem;
use openbudget_reader_types::ProblemCode;
use openbudget_reader_types::Progress;
use openbudget_reader_types::ReceiptCodes;
use openbudget_reader_types::Submission;
pub use prepare::DOCUMENT_WORKER_ARGUMENT;
use prepare::MAX_PROMPT_BYTES;
use prepare::parse_sentence;
use prepare::prepare;
use prepare::prepare_kept;
pub use prepare::run_document_worker;
use provider::CallFailure;
use provider::Prompt;
use provider::Provider;
use provider::Zen;
use provider::validated;
use reqwest::Url;
use tokio::sync::Semaphore;
use tokio::time::Instant;
use tokio::time::sleep_until;
use tokio::time::timeout;
use tokio::time::timeout_at;
use uuid::Uuid;

use crate::api::state::BackendState;

const OPENCODE_KEY: &str = "opencodeZenApiKey";
const CLOUD_OPENCODE_KEY: &str = "OPENCODE_ZEN_API_KEY";
const CLOUD_ENVIRONMENT: &str = "LEPTOSKIT_ENVIRONMENT";
const API_ORIGIN: &str = "OPENBUDGET_API_URL";
const DEFAULT_API_ORIGIN: &str = openbudget_api::PRODUCTION_API_ORIGIN;
const JOB_TTL: Duration = Duration::from_secs(10 * 60);
const JOB_DEADLINE: Duration = Duration::from_secs(8 * 60);
const METER_TIMEOUT: Duration = Duration::from_secs(5);
const AUTH_TIMEOUT: Duration = Duration::from_secs(5);
const BODY_TIMEOUT: Duration = Duration::from_secs(15);
const ASYNC_JSON_LIMIT: usize = 64 * 1024;
const COMPLETION_TIMEOUT: Duration = Duration::from_secs(210);
const JOBS_PATH: &str = "/api/reader/v1/budgets/{entity}/jobs";
const JOB_PATH: &str = "/api/reader/v1/budgets/{entity}/jobs/{job}";

#[derive(Debug, thiserror::Error)]
pub enum StartupError {
	#[error("missing or empty reader secret {0}")]
	MissingSecret(&'static str),
	#[error("invalid reader configuration {0}")]
	InvalidConfiguration(&'static str),
	#[error("could not initialize reader HTTP transport")]
	Http,
	#[error("could not locate the reader document worker")]
	DocumentWorker,
}

#[derive(Clone)]
pub struct Reader(Arc<Service>);

struct Service {
	auth: Authority,
	provider: Arc<dyn Provider>,
	meter: Arc<dyn Meter>,
	document_executable: PathBuf,
	uploads: Lane,
	polls: Lane,
	preparation: Semaphore,
	inference: Semaphore,
	jobs: Mutex<HashMap<Uuid, Job>>,
	limits: JobLimits,
}

struct JobLimits {
	active: usize,
	retained: usize,
	retained_per_user: usize,
	ttl: Duration,
}

impl Default for JobLimits {
	fn default() -> Self {
		Self {
			active: 16,
			retained: 128,
			retained_per_user: 16,
			ttl: JOB_TTL,
		}
	}
}

struct Job {
	owner: Uuid,
	entity: Uuid,
	expires: Instant,
	progress: Progress,
}

/// What one job prepares. A wire input carries its own bytes; a kept receipt
/// carries only the resolved storage reference.
enum Source {
	Wire(Input),
	Kept {
		url: Url,
		receipt_qr_codes: ReceiptCodes,
	},
}

// Constructed before spawning so dropping an unpolled task also returns its slot.
struct JobLease {
	service: Arc<Service>,
	id: Uuid,
}

impl Drop for JobLease {
	fn drop(&mut self) {
		self.service.erase(self.id);
	}
}

impl Reader {
	/// Validates the required reader secret before opening databases or
	/// binding ports. LeptosKit Cloud only accepts uppercase secret names, so
	/// cloud runs read `OPENCODE_ZEN_API_KEY`; local runs keep
	/// `opencodeZenApiKey`.
	pub fn validate_env() -> Result<String, StartupError> {
		let cloud = std::env::var_os(CLOUD_ENVIRONMENT).is_some();
		zen_key_from(cloud, |name| std::env::var(name))
	}

	/// Builds the reader natively on top of `BackendState` (zero external auth
	/// or metering HTTP hops).
	pub fn from_state(state: BackendState) -> Result<Self, StartupError> {
		let key = Self::validate_env()?;
		let zen = Zen::new(http(COMPLETION_TIMEOUT)?, key);
		let executable = std::env::current_exe().map_err(|_| StartupError::DocumentWorker)?;
		let meter: Arc<dyn Meter> = Arc::new(DbMeter::new(state.db.clone()));
		let auth = Authority::native(state);
		Ok(Self::new(
			auth,
			Arc::new(zen),
			meter,
			executable,
			JobLimits::default(),
		))
	}

	/// Load the Kit reader's standalone HTTP configuration.
	pub fn from_env() -> Result<Self, StartupError> {
		let key = Self::validate_env()?;

		let origin = match std::env::var(API_ORIGIN) {
			Ok(origin) => origin,
			Err(std::env::VarError::NotPresent) => DEFAULT_API_ORIGIN.into(),
			Err(_) => return Err(StartupError::InvalidConfiguration(API_ORIGIN)),
		};
		let auth = Authority::new(http(AUTH_TIMEOUT)?, &origin)
			.ok_or(StartupError::InvalidConfiguration(API_ORIGIN))?;
		let zen = Zen::new(http(COMPLETION_TIMEOUT)?, key);
		let executable = std::env::current_exe().map_err(|_| StartupError::DocumentWorker)?;
		let meter: Arc<dyn Meter> = Arc::new(NoAllowanceSource);
		Ok(Self::new(
			auth,
			Arc::new(zen),
			meter,
			executable,
			JobLimits::default(),
		))
	}

	fn new(
		auth: Authority,
		provider: Arc<dyn Provider>,
		meter: Arc<dyn Meter>,
		document_executable: PathBuf,
		limits: JobLimits,
	) -> Self {
		Self(Arc::new(Service {
			auth,
			provider,
			meter,
			document_executable,
			uploads: Lane::upload(),
			polls: Lane::poll(),
			preparation: Semaphore::new(4),
			inference: Semaphore::new(8),
			jobs: Mutex::new(HashMap::new()),
			limits,
		}))
	}

	/// Mounts the versioned reader routes without taking over the host's state.
	pub fn router<S: Clone + Send + Sync + 'static>(self) -> Router<S> {
		Router::new()
			.route(JOBS_PATH, post(submit))
			.route(JOB_PATH, get(poll))
			.layer(middleware::from_fn(no_store))
			.with_state(self)
	}
}

fn zen_key_name(cloud: bool) -> &'static str {
	if cloud {
		CLOUD_OPENCODE_KEY
	} else {
		OPENCODE_KEY
	}
}

fn zen_key_from<F>(cloud: bool, lookup: F) -> Result<String, StartupError>
where
	F: FnOnce(&str) -> Result<String, std::env::VarError>,
{
	let name = zen_key_name(cloud);
	let key = match lookup(name) {
		Ok(key) => key,
		Err(std::env::VarError::NotPresent) => return Err(StartupError::MissingSecret(name)),
		Err(_) => return Err(StartupError::InvalidConfiguration(name)),
	};
	Ok(checked_zen_key_for(&key, name)?.to_owned())
}

fn checked_zen_key_for<'a>(key: &'a str, name: &'static str) -> Result<&'a str, StartupError> {
	let key = key.trim();
	if key.is_empty() {
		return Err(StartupError::MissingSecret(name));
	}
	if !key.bytes().all(|byte| byte.is_ascii_graphic()) {
		return Err(StartupError::InvalidConfiguration(name));
	}
	Ok(key)
}

#[cfg(test)]
fn checked_zen_key(key: &str) -> Result<&str, StartupError> {
	checked_zen_key_for(key, OPENCODE_KEY)
}

fn http(timeout: Duration) -> Result<reqwest::Client, StartupError> {
	reqwest::Client::builder()
		.redirect(reqwest::redirect::Policy::none())
		.no_proxy()
		.connect_timeout(AUTH_TIMEOUT)
		.timeout(timeout)
		.build()
		.map_err(|_| StartupError::Http)
}

async fn no_store(request: Request, next: Next) -> Response {
	let mut response = next.run(request).await;
	response
		.headers_mut()
		.insert(CACHE_CONTROL, HeaderValue::from_static("no-store"));
	response
		.headers_mut()
		.insert(X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
	response
}

async fn submit(
	State(reader): State<Reader>,
	Path(entity): Path<String>,
	request: Request,
) -> Result<impl IntoResponse, ApiError> {
	let service = &reader.0;
	let (token, entity) = caller(request.headers(), &entity)?;
	let token = token.to_owned();
	let _peer_slot = service.uploads.peer(peer(&request)?.ip())?;
	let budget = service.auth.check(&token, entity).await?;
	let _owner_slot = service.uploads.owner(budget.owner_id)?;
	check_content_type(request.headers())?;
	let submission = read_submission(request.into_body()).await?;
	if matches!(&submission.input, Input::Text { text } if text.len() > MAX_PROMPT_BYTES) {
		return Err(InputTooLarge.into());
	}
	validate_context(&submission.context)?;
	if submission.context.currency != budget.base_currency_code {
		return Err(InvalidRequest.into());
	}

	if let Input::Text { text } = &submission.input
		&& let Some(result) = parse_sentence(text.trim(), &submission.context)
	{
		return Ok((
			StatusCode::ACCEPTED,
			Json(Accepted {
				job_id: None,
				expires_in_seconds: 0,
				progress: Progress::Complete {
					result: Box::new(result),
				},
			}),
		));
	}
	// Resolve the one reference the reader may fetch while the caller's
	// token is still in this request. The job gets the short-lived private
	// capability, never the bearer.
	let kept_scan = match &submission.input {
		Input::Receipt { receipt_id, .. } => Some(
			service
				.auth
				.kept_scan_url(&token, entity, *receipt_id)
				.await?,
		),
		_ => None,
	};

	let job_id = Uuid::new_v4();
	let deadline = Instant::now() + JOB_DEADLINE;
	service.admit(
		job_id,
		Job {
			owner: budget.owner_id,
			entity,
			expires: deadline,
			progress: Progress::Preparing,
		},
	)?;

	let lease = JobLease {
		service: Arc::clone(service),
		id: job_id,
	};
	tokio::spawn(run_job(
		lease,
		budget.owner_id,
		submission,
		kept_scan,
		deadline,
	));
	Ok((
		StatusCode::ACCEPTED,
		Json(Accepted {
			job_id: Some(job_id),
			expires_in_seconds: reader.0.limits.ttl.as_secs(),
			progress: Progress::Preparing,
		}),
	))
}

async fn run_job(
	lease: JobLease,
	owner: Uuid,
	submission: Submission,
	kept_scan: Option<Url>,
	deadline: Instant,
) {
	let progress = match lease
		.service
		.process(lease.id, owner, submission, kept_scan, deadline)
		.await
	{
		Ok(result) => {
			Progress::Complete {
				result: Box::new(result),
			}
		}
		Err(code) => {
			Progress::Failed {
				problem: problem(code),
			}
		}
	};
	let expires = lease.service.finish(lease.id, progress);
	sleep_until(expires).await;
	// The lease owns the store entry through preparation, inference and retention.
	drop(lease);
}

async fn poll(
	State(reader): State<Reader>,
	Path((entity, job)): Path<(String, String)>,
	request: Request,
) -> Result<Json<Progress>, ApiError> {
	let service = &reader.0;
	let (token, entity) = caller(request.headers(), &entity)?;
	let _peer_slot = service.polls.peer(peer(&request)?.ip())?;
	let budget = service.auth.check(token, entity).await?;
	let _owner_slot = service.polls.owner(budget.owner_id)?;
	let job = Uuid::parse_str(&job).map_err(|_| JobUnavailable)?;
	let jobs = service.jobs.lock().map_err(|_| ServiceUnavailable)?;
	let job = jobs
		.get(&job)
		.filter(|job| {
			job.owner == budget.owner_id
				&& job.entity == entity
				&& (job.active() || Instant::now() < job.expires)
		})
		.ok_or(JobUnavailable)?;
	Ok(Json(job.progress.clone()))
}

fn peer(request: &Request) -> Result<SocketAddr, ProblemCode> {
	request
		.extensions()
		.get::<ConnectInfo<SocketAddr>>()
		.map(|ConnectInfo(peer)| *peer)
		.ok_or(ServiceUnavailable)
}

fn caller<'a>(headers: &'a HeaderMap, entity: &str) -> Result<(&'a str, Uuid), ProblemCode> {
	let mut auth = headers.get_all(AUTHORIZATION).iter();
	let token = auth
		.next()
		.and_then(|value| value.to_str().ok())
		.and_then(|value| value.split_once(' '))
		.filter(|(scheme, _)| scheme.eq_ignore_ascii_case("bearer"))
		.map(|(_, token)| token)
		.filter(|token| {
			!token.is_empty()
				&& token.len() <= 8192
				&& token.split('.').count() == 3
				&& token.split('.').all(|part| {
					!part.is_empty()
						&& part
							.bytes()
							.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
				})
		})
		.ok_or(AuthenticationRequired)?;
	if auth.next().is_some() {
		return Err(AuthenticationRequired);
	}
	let entity = Uuid::parse_str(entity).map_err(|_| InvalidRequest)?;
	Ok((token, entity))
}

fn check_content_type(headers: &HeaderMap) -> Result<(), ProblemCode> {
	let mut values = headers.get_all(CONTENT_TYPE).iter();
	let is_json = values
		.next()
		.and_then(|value| value.to_str().ok())
		.is_some_and(|value| {
			value
				.split(';')
				.next()
				.is_some_and(|mime| mime.trim().eq_ignore_ascii_case("application/json"))
		});
	if !is_json || values.next().is_some() {
		return Err(InvalidRequest);
	}
	Ok(())
}

async fn read_submission(body: Body) -> Result<Submission, ProblemCode> {
	let body = timeout(BODY_TIMEOUT, to_bytes(body, MAX_REQUEST_BYTES))
		.await
		.map_err(|_| TimedOut)?
		.map_err(|error| {
			if std::error::Error::source(&error)
				.is_some_and(|error| error.is::<http_body_util::LengthLimitError>())
			{
				InputTooLarge
			} else {
				InvalidRequest
			}
		})?;
	parse_submission(body).await
}

fn decode_submission(body: &[u8]) -> Result<Submission, ProblemCode> {
	let submission: Submission = serde_json::from_slice(body).map_err(|_| InvalidRequest)?;

	match &submission.input {
		Input::File {
			mime,
			receipt_qr_codes,
			..
		} if *mime != MediaType::Jpeg && !receipt_qr_codes.is_empty() => {
			return Err(InvalidRequest);
		}
		Input::Receipt { receipt_id, .. } if receipt_id.is_nil() => {
			return Err(InvalidRequest);
		}
		_ => {}
	}

	Ok(submission)
}

async fn parse_submission(body: Bytes) -> Result<Submission, ProblemCode> {
	if body.len() < ASYNC_JSON_LIMIT {
		return decode_submission(&body);
	}
	tokio::task::spawn_blocking(move || decode_submission(&body))
		.await
		.map_err(|_| ServiceUnavailable)?
}

fn validate_context(context: &Context) -> Result<(), ProblemCode> {
	const MAX_DESTINATIONS: usize = 128;

	let locale = &context.locale;
	let mut tags = locale.split('-');
	let valid_locale = locale.len() <= 35
		&& tags.next().is_some_and(|tag| {
			(2..=8).contains(&tag.len()) && tag.bytes().all(|b| b.is_ascii_alphabetic())
		})
		&& tags.all(|tag| {
			(1..=8).contains(&tag.len()) && tag.bytes().all(|b| b.is_ascii_alphanumeric())
		});

	if !valid_locale || context.accounts.len() + context.categories.len() > MAX_DESTINATIONS {
		return Err(InvalidRequest);
	}
	for destinations in [&context.accounts, &context.categories] {
		let mut ids = HashSet::with_capacity(destinations.len());
		for Destination { id, name } in destinations {
			if id.is_nil()
				|| !ids.insert(id)
				|| name.is_empty()
				|| name.len() > 120
				|| name.trim() != name
				|| name.chars().any(|c| {
					c.is_control() || matches!(c, '\u{061c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
				})
			{
				return Err(InvalidRequest);
			}
		}
	}
	Ok(())
}

impl Service {
	fn admit(&self, id: Uuid, job: Job) -> Result<(), ProblemCode> {
		let mut jobs = self.jobs.lock().map_err(|_| ServiceUnavailable)?;
		let now = Instant::now();
		jobs.retain(|_, job| now < job.expires || job.active());
		if jobs
			.values()
			.any(|entry| entry.owner == job.owner && entry.active())
			|| jobs.values().filter(|entry| entry.active()).count() >= self.limits.active
		{
			return Err(Busy);
		}
		if jobs
			.values()
			.filter(|entry| entry.owner == job.owner)
			.count()
			>= self.limits.retained_per_user
		{
			evict_finished(&mut jobs, |entry| entry.owner == job.owner)?;
		}
		if jobs.len() >= self.limits.retained {
			evict_finished(&mut jobs, |_| true)?;
		}
		jobs.insert(id, job);
		Ok(())
	}

	fn update(&self, id: Uuid, progress: Progress) {
		if let Ok(mut jobs) = self.jobs.lock()
			&& let Some(job) = jobs.get_mut(&id)
		{
			job.progress = progress;
		}
	}

	fn finish(&self, id: Uuid, progress: Progress) -> Instant {
		let expires = Instant::now() + self.limits.ttl;
		if let Ok(mut jobs) = self.jobs.lock()
			&& let Some(job) = jobs.get_mut(&id)
		{
			job.progress = progress;
			job.expires = expires;
		}
		expires
	}

	fn erase(&self, id: Uuid) {
		if let Ok(mut jobs) = self.jobs.lock() {
			jobs.remove(&id);
		}
	}

	async fn process(
		&self,
		job: Uuid,
		owner: Uuid,
		submission: Submission,
		kept_scan: Option<Url>,
		deadline: Instant,
	) -> Result<openbudget_intake::Intake, ProblemCode> {
		let Submission { input, context } = submission;
		let source = match (input, kept_scan) {
			(Input::Receipt { receipt_qr_codes, .. }, Some(url)) => Source::Kept {
				url,
				receipt_qr_codes,
			},
			(Input::Receipt { .. }, None) => return Err(InvalidRequest),
			(input, None) => Source::Wire(input),
			(_, Some(_)) => return Err(InvalidRequest),
		};
		self.process_source(job, owner, source, context, deadline)
			.await
	}

	async fn process_source(
		&self,
		job: Uuid,
		owner: Uuid,
		source: Source,
		context: Context,
		deadline: Instant,
	) -> Result<openbudget_intake::Intake, ProblemCode> {
		// Binary workers only run after the meter grants the first attempt. Keep that
		// exact lease for inference so preparing an upload never spends twice.
		let mut first = if matches!(
			&source,
			Source::Kept { .. }
				| Source::Wire(Input::File {
					mime: MediaType::Png | MediaType::Jpeg | MediaType::Pdf,
					..
				})
		) {
			Some(self.reserve(owner, deadline).await?)
		} else {
			None
		};
		let prepared = self.prepare_model(source, context, deadline).await;
		let (prompt, context, _slot) = match prepared {
			Ok(prepared) => prepared,
			Err(code) => {
				if let Some(reservation) = first {
					self.finish_attempt(reservation.attempt, Settlement::Released)
						.await?;
				}
				return Err(code);
			}
		};
		self.update(job, Progress::Reading);

		let mut correction = None;
		for _ in 0..2 {
			let reservation = match first.take() {
				Some(reservation) => reservation,
				None => self.reserve(owner, deadline).await?,
			};
			let completion = self
				.dispatch(
					reservation,
					Arc::clone(&prompt),
					correction.as_deref(),
					deadline,
				)
				.await?;
			match validated(&completion.content, &context) {
				Ok(result) => return Ok(result),
				Err(error) => correction = Some(error),
			}
		}
		Err(InvalidModelOutput)
	}

	async fn prepare_model(
		&self,
		source: Source,
		context: Context,
		deadline: Instant,
	) -> Result<(Arc<Prompt>, Arc<Context>, tokio::sync::SemaphorePermit<'_>), ProblemCode> {
		let evidence = before(deadline, async {
			let _slot = self
				.preparation
				.acquire()
				.await
				.map_err(|_| ServiceUnavailable)?;
			match source {
				Source::Kept {
					url,
					receipt_qr_codes,
				} => {
					let bytes = self.auth.kept_scan(&url).await?;
					prepare_kept(bytes, receipt_qr_codes, self.document_executable.clone()).await
				}
				Source::Wire(input) => {
					prepare(input, self.document_executable.clone()).await
				}
			}
		})
		.await?;
		let slot = before(deadline, async {
			self.inference
				.acquire()
				.await
				.map_err(|_| ServiceUnavailable)
		})
		.await?;
		let context = Arc::new(context);
		let prompt_context = Arc::clone(&context);
		let prompt = before(deadline, async move {
			tokio::task::spawn_blocking(move || Arc::new(Prompt::new(&prompt_context, evidence)))
				.await
				.map_err(|_| ServiceUnavailable)
		})
		.await?;
		Ok((prompt, context, slot))
	}

	async fn reserve(&self, owner: Uuid, deadline: Instant) -> Result<Reservation, ProblemCode> {
		let attempt = Attempt {
			owner,
			id: Uuid::new_v4(),
		};
		before(
			deadline.min(Instant::now() + METER_TIMEOUT),
			self.meter.reserve(attempt),
		)
		.await
	}

	async fn dispatch(
		&self,
		reservation: Reservation,
		prompt: Arc<Prompt>,
		correction: Option<&str>,
		deadline: Instant,
	) -> Result<provider::Completion, ProblemCode> {
		let now = Instant::now();
		if reservation.expired() || now >= deadline {
			self.finish_attempt(reservation.attempt, Settlement::Released)
				.await?;
			return Err(if now >= deadline {
				TimedOut
			} else {
				ReservationExpired
			});
		}
		let completion = timeout_at(
			deadline.min(now + COMPLETION_TIMEOUT),
			self.provider.complete(prompt, correction),
		)
		.await
		.unwrap_or_else(|_| Err(CallFailure::unreported()));
		let settlement = completion.as_ref().map_or_else(
			|failure| failure.settlement,
			|reply| Settlement::Charged(reply.usage),
		);
		let settlement = match settlement {
			Settlement::Charged(usage) if usage.checked().is_none() => Settlement::UnreportedUsage,
			valid => valid,
		};
		self.finish_attempt(reservation.attempt, settlement).await?;
		if matches!(settlement, Settlement::UnreportedUsage) {
			return Err(MeteringAnomaly);
		}
		completion.map_err(|failure| failure.code)
	}

	async fn finish_attempt(
		&self,
		attempt: Attempt,
		settlement: Settlement,
	) -> Result<(), ProblemCode> {
		if matches!(settlement, Settlement::UnreportedUsage) {
			eprintln!(
				"Reader usage reconciliation required for attempt {}",
				attempt.id
			);
		}
		let result = before(
			Instant::now() + METER_TIMEOUT,
			self.meter.settle(attempt, settlement),
		)
		.await;
		if matches!(settlement, Settlement::Charged(_))
			&& let Err(code) = result
		{
			let code = if matches!(code, TimedOut | MeteringUnavailable) {
				MeteringSettlementUnconfirmed
			} else {
				code
			};
			eprintln!(
				"Reader could not confirm usage settlement for attempt {} ({code:?})",
				attempt.id
			);
			return Err(code);
		}
		result
	}
}

async fn before<T>(
	deadline: Instant,
	future: impl Future<Output = Result<T, ProblemCode>>,
) -> Result<T, ProblemCode> {
	if Instant::now() >= deadline {
		return Err(TimedOut);
	}
	timeout_at(deadline, future).await.map_err(|_| TimedOut)?
}

fn evict_finished(
	jobs: &mut HashMap<Uuid, Job>,
	eligible: impl Fn(&Job) -> bool,
) -> Result<(), ProblemCode> {
	let oldest = jobs
		.iter()
		.filter(|(_, job)| !job.active() && eligible(job))
		.min_by_key(|(id, job)| (job.expires, **id))
		.map(|(id, _)| *id)
		.ok_or(Busy)?;
	jobs.remove(&oldest);
	Ok(())
}

impl Job {
	fn active(&self) -> bool {
		matches!(self.progress, Progress::Preparing | Progress::Reading)
	}
}

async fn read_body(mut response: reqwest::Response, limit: usize) -> Option<Vec<u8>> {
	let mut body = Vec::new();
	while let Some(chunk) = response.chunk().await.ok()? {
		if chunk.len() > limit - body.len() {
			return None;
		}
		body.extend_from_slice(&chunk);
	}
	Some(body)
}

struct ApiError(ProblemCode);

impl From<ProblemCode> for ApiError {
	fn from(code: ProblemCode) -> Self {
		Self(code)
	}
}

impl IntoResponse for ApiError {
	fn into_response(self) -> Response {
		let status = match self.0 {
			AuthenticationRequired => StatusCode::UNAUTHORIZED,
			BudgetUnavailable => StatusCode::FORBIDDEN,
			JobUnavailable => StatusCode::NOT_FOUND,
			InputTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
			Busy | AllowanceExhausted => StatusCode::TOO_MANY_REQUESTS,
			ServiceUnavailable | MeteringUnavailable | MeteringAnomaly | ProviderUnavailable => {
				StatusCode::SERVICE_UNAVAILABLE
			}
			TimedOut => StatusCode::REQUEST_TIMEOUT,
			_ => StatusCode::BAD_REQUEST,
		};
		let mut response = (status, Json(problem(self.0))).into_response();
		if self.0 == AuthenticationRequired {
			response
				.headers_mut()
				.insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
		}
		response
	}
}

fn problem(code: ProblemCode) -> Problem {
	let message = match code {
		AuthenticationRequired => "Sign in again to use the reader.",
		BudgetUnavailable => "You cannot use this budget with the reader.",
		JobUnavailable => "This reader job is unavailable or has expired.",
		InvalidRequest => "The reader request or budget context is invalid.",
		TypeMismatch => "The file contents do not match a supported declared type.",
		InputTooLarge => "The input exceeds the reader's size limit.",
		TooManyPages => "The reader accepts PDFs up to 20 pages.",
		BlankInput => "Add a sentence or upload a nonblank document.",
		UnreadableDocument => {
			"The reader could not read this file. For a scanned PDF, try uploading an image."
		}
		Busy => "The reader is busy. Try again shortly.",
		AllowanceExhausted => "Your AI allowance limit has been reached.",
		MeteringUnavailable => "The AI allowance service is temporarily unavailable.",
		MeteringInvalidRequest => "The AI allowance service rejected the reader request.",
		MeteringUnauthorized => "The reader could not authenticate to the AI allowance service.",
		MeteringNotFound => "The private AI allowance route is unavailable.",
		MeteringRequestTimeout => "The AI allowance service timed out receiving the request.",
		MeteringRequestTooLarge => "The AI allowance service rejected the request size.",
		MeteringUnsupportedMediaType => "The AI allowance service rejected the request format.",
		MeteringRateLimited => "The AI allowance service is busy. Try again shortly.",
		MeteringProtocolError => "The AI allowance service returned an unexpected response.",
		MeteringSettlementUnconfirmed => "The reader could not confirm the AI usage charge.",
		EntitlementRequired => "An active AI plan is required to read this document.",
		ByoRequired => {
			"Your own AI provider is enabled. The reader requires a compatible provider connection."
		}
		ReservationMissing => "The AI allowance reservation could not be found.",
		ReservationExpired => "The AI allowance reservation expired before the reader could start.",
		ReservationAlreadySettled => "The AI allowance reservation was already charged.",
		ReservationAlreadyReleased => "The AI allowance reservation was already released.",
		AttemptConflict => "The AI allowance service found a conflict with this attempt.",
		MeteringAnomaly => {
			"The provider did not report usable billing information for this attempt."
		}
		ProviderUnavailable => "The AI reader is temporarily unavailable.",
		InvalidModelOutput => "The reader could not produce a valid result for review.",
		TimedOut => "The reader took too long. Try a shorter input.",
		ServiceUnavailable => "The reader service is temporarily unavailable.",
	};
	Problem {
		code,
		message: message.into(),
	}
}

/// The text layer of each page of a receipt PDF, read in process with the
/// reader's bounded parser. Nothing leaves the server.
pub(crate) fn receipt_pdf_pages(bytes: &[u8], max_pages: usize) -> Result<Vec<String>, ProblemCode> {
	pdf::page_texts(bytes, max_pages)
}
