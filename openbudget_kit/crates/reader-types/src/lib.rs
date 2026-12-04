//! The shared reader wire contract. This crate has no HTTP transport.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
pub use openbudget_debt::Product;
pub use openbudget_intake::CurrencyCode;
pub use openbudget_intake::Date;
pub use openbudget_intake::Intake;
use serde::Deserialize;
use serde::Serialize;
use uuid::Uuid;

/// Maximum decoded file size.
pub const MAX_FILE_BYTES: usize = 4 * 1024 * 1024;
/// Maximum request body, including base64 overhead and context.
pub const MAX_REQUEST_BYTES: usize = MAX_FILE_BYTES.div_ceil(3) * 4 + 64 * 1024;
/// Maximum reader response body.
pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Submission {
	pub input: Input,
	pub context: Context,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Input {
	Text { text: String },
	File { mime: MediaType, data: String },
}

impl Input {
	/// Encode one source file without including its filename or local path.
	pub fn file(mime: MediaType, bytes: &[u8]) -> Result<Self, ProblemCode> {
		if bytes.len() > MAX_FILE_BYTES {
			return Err(ProblemCode::InputTooLarge);
		}
		Ok(Self::File {
			mime,
			data: STANDARD.encode(bytes),
		})
	}
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
pub enum MediaType {
	#[serde(rename = "text/plain")]
	Text,
	#[serde(rename = "application/pdf")]
	Pdf,
	#[serde(rename = "image/png")]
	Png,
	#[serde(rename = "image/jpeg")]
	Jpeg,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Context {
	pub currency: CurrencyCode,
	pub locale: String,
	pub today: Date,
	#[serde(default)]
	pub accounts: Vec<Destination>,
	#[serde(default)]
	pub categories: Vec<Destination>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Destination {
	pub id: Uuid,
	pub name: String,
	/// What an account is, so a sentence can name it by type ("my car
	/// finance"). Absent for categories.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub product: Option<Product>,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Accepted {
	/// Present only when there is a job to poll.
	pub job_id: Option<Uuid>,
	pub expires_in_seconds: u64,
	pub progress: Progress,
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case", deny_unknown_fields)]
pub enum Progress {
	Preparing,
	Reading,
	Complete { result: Box<Intake> },
	Failed { problem: Problem },
}

#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Problem {
	pub code: ProblemCode,
	pub message: String,
}

#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemCode {
	AuthenticationRequired,
	BudgetUnavailable,
	JobUnavailable,
	InvalidRequest,
	TypeMismatch,
	InputTooLarge,
	TooManyPages,
	BlankInput,
	UnreadableDocument,
	Busy,
	AllowanceExhausted,
	MeteringUnavailable,
	MeteringInvalidRequest,
	MeteringUnauthorized,
	MeteringNotFound,
	MeteringRequestTimeout,
	MeteringRequestTooLarge,
	MeteringUnsupportedMediaType,
	MeteringRateLimited,
	MeteringProtocolError,
	MeteringSettlementUnconfirmed,
	EntitlementRequired,
	ByoRequired,
	ReservationMissing,
	ReservationExpired,
	ReservationAlreadySettled,
	ReservationAlreadyReleased,
	AttemptConflict,
	MeteringAnomaly,
	ProviderUnavailable,
	InvalidModelOutput,
	TimedOut,
	ServiceUnavailable,
}
