//! Typed LeptosKit guest API for on-device receipt suggestions.
//!
//! Android supplies the LiteRT-LM host and its model file is installed separately.

/// The exact model accepted by the Android host.
#[derive(Clone, Copy, Debug)]
pub struct Model {
	/// Display name for an installation prompt.
	pub name: &'static str,
	/// Name of the upstream file the user can import.
	pub file_name: &'static str,
	/// Size of the upstream file and minimum space needed for the app's copy.
	pub size_bytes: u64,
	/// Upstream model page with the download, version and license.
	pub source_url: &'static str,
}

/// Public installation metadata for the pinned Gemma 4 E2B vision model.
pub const MODEL: Model = Model {
	name: "Gemma 4 E2B",
	file_name: "gemma-4-E2B-it.litertlm",
	size_bytes: 2_583_085_056,
	source_url: "https://huggingface.co/litert-community/gemma-4-E2B-it-litert-lm/blob/068a1bccf497c9be8c7f03c89d2be9dae44857e2/gemma-4-E2B-it.litertlm",
};

/// Largest JPEG or PNG that fits a single LeptosKit bridge request.
pub const MAX_IMAGE_BYTES: usize = 8 * 1024 * 1024;

/// Whether this host can attempt inference with the selected model.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Availability {
	/// This build, operating system or device cannot run the Android binding.
	Unsupported,
	/// The device is eligible and needs the pinned model to be imported.
	ModelAbsent,
	/// The verified model is installed and can be used offline.
	Ready,
}

/// Fields for the caller to review before making any changes to a journal.
#[derive(Clone, Debug, Eq, PartialEq)]
#[cfg_attr(
	all(feature = "guest", target_arch = "wasm32"),
	derive(serde::Deserialize)
)]
pub struct ReceiptSuggestion {
	/// Merchant heading transcribed from the receipt when readable.
	pub merchant: Option<String>,
	/// Exact unsigned receipt total in minor units when the currency and amount agree.
	pub total_minor: Option<i64>,
	/// ISO 4217 code supported by visible evidence.
	pub currency_code: Option<String>,
	/// Wall-clock milliseconds spent loading the runtime and generating the suggestion.
	pub inference_ms: u64,
}

/// Errors the receipt flow can handle without modifying the attachment or ledger.
#[derive(Clone, Copy, Debug, Eq, PartialEq, thiserror::Error)]
pub enum Error {
	#[error("on-device Gemma is unavailable on this platform")]
	Unsupported,
	#[error("install the Gemma model before scanning a receipt")]
	ModelAbsent,
	#[error("the operation was cancelled")]
	Cancelled,
	#[error("Gemma is already installing a model or scanning a receipt")]
	Busy,
	#[error("choose a readable JPEG or PNG")]
	InvalidImage,
	#[error("receipt image exceeds the 8 MiB limit")]
	ImageTooLarge,
	#[error("the selected file does not match the supported Gemma model")]
	IncompatibleModel,
	#[error("there is not enough free space to import the Gemma model")]
	InsufficientStorage,
	#[error("the Android document picker denied access to the model")]
	PermissionDenied,
	#[error("the local Gemma operation failed")]
	Host,
}

/// Checks the native binding and local model without loading weights or starting I/O elsewhere.
pub async fn availability() -> Result<Availability, Error> {
	match host::call(0, &[]).await {
		Ok(reply) => {
			match reply.as_slice() {
				[0] => Ok(Availability::Unsupported),
				[1] => Ok(Availability::ModelAbsent),
				[2] => Ok(Availability::Ready),
				_ => Err(Error::Host),
			}
		}
		Err(Error::Unsupported) => Ok(Availability::Unsupported),
		Err(error) => Err(error),
	}
}

/// Opens Android's document picker and imports a user-provided copy of [`MODEL`].
///
/// Show the model's size and source before offering this action. Dropping the
/// future cancels the bridge call and stops an in-progress copy.
pub async fn install_model() -> Result<(), Error> {
	match host::call(1, &[]).await?.as_slice() {
		[0] => Ok(()),
		[1] => Err(Error::Unsupported),
		[2] => Err(Error::IncompatibleModel),
		[3] => Err(Error::InsufficientStorage),
		_ => Err(Error::Host),
	}
}

/// Sends a JPEG or PNG to the local vision runtime for one receipt suggestion.
///
/// Pass the selected image before starting any upload. Dropping the future
/// cancels the bridge call and an active generation.
pub async fn suggest_receipt(image: &[u8]) -> Result<ReceiptSuggestion, Error> {
	if image.len() > MAX_IMAGE_BYTES {
		return Err(Error::ImageTooLarge);
	}

	if !image.starts_with(b"\xff\xd8\xff") && !image.starts_with(b"\x89PNG\r\n\x1a\n") {
		return Err(Error::InvalidImage);
	}

	match host::call(2, image).await?.as_slice() {
		[0, json @ ..] => host::decode_suggestion(json),
		[1] => Err(Error::Unsupported),
		[2] => Err(Error::ModelAbsent),
		_ => Err(Error::Host),
	}
}

#[cfg(all(feature = "guest", target_arch = "wasm32"))]
mod host {
	use leptoskit_bridge::MethodId;
	use leptoskit_bridge::guest::Client;

	use super::Error;
	use super::ReceiptSuggestion;

	pub(super) async fn call(method: u32, payload: &[u8]) -> Result<Vec<u8>, Error> {
		let client = Client::new("gemma").map_err(bridge_error)?;
		client
			.call(MethodId(method), payload)
			.map_err(bridge_error)?
			.await
			.map(|reply| reply.to_vec())
			.map_err(bridge_error)
	}

	pub(super) fn decode_suggestion(bytes: &[u8]) -> Result<ReceiptSuggestion, Error> {
		serde_json::from_slice(bytes).map_err(|_| Error::Host)
	}

	fn bridge_error(error: leptoskit_bridge::Error) -> Error {
		use leptoskit_bridge::Error as BridgeError;

		match error {
			BridgeError::Unavailable => Error::Unsupported,
			BridgeError::Cancelled => Error::Cancelled,
			BridgeError::Busy => Error::Busy,
			BridgeError::InvalidArgument => Error::InvalidImage,
			BridgeError::TooLarge => Error::ImageTooLarge,
			BridgeError::PermissionDenied => Error::PermissionDenied,
			_ => Error::Host,
		}
	}
}

#[cfg(not(all(feature = "guest", target_arch = "wasm32")))]
mod host {
	use super::Error;
	use super::ReceiptSuggestion;

	pub(super) async fn call(_: u32, _: &[u8]) -> Result<Vec<u8>, Error> {
		Err(Error::Unsupported)
	}

	pub(super) fn decode_suggestion(_: &[u8]) -> Result<ReceiptSuggestion, Error> {
		Err(Error::Unsupported)
	}
}
