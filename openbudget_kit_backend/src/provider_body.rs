//! Bound decoded response bytes, including chunked and compressed replies.
pub(crate) const MAX_BYTES: usize = 8 * 1024 * 1024;

pub(crate) async fn read(response: reqwest::Response) -> Result<Vec<u8>, ()> {
	read_at_most(response, MAX_BYTES).await
}

/// For a reply that has no reason to be near [`MAX_BYTES`].
pub(crate) async fn read_at_most(
	mut response: reqwest::Response,
	max_bytes: usize,
) -> Result<Vec<u8>, ()> {
	let mut bytes = Vec::new();
	while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
		if chunk.len() > max_bytes - bytes.len() {
			return Err(());
		}
		bytes.extend_from_slice(&chunk);
	}
	Ok(bytes)
}

#[cfg(test)]
mod tests {
	use super::*;
	#[tokio::test]
	async fn wallets_and_plaid_bound_decoded_responses() {
		for size in [MAX_BYTES, MAX_BYTES + 1] {
			let response = axum::http::Response::new(reqwest::Body::from(vec![0u8; size]));
			assert_eq!(read(response.into()).await.is_ok(), size == MAX_BYTES);
		}
	}
}
