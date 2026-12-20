//! Bound decoded response bytes, including chunked and compressed replies.
const MAX_BYTES: usize = 8 * 1024 * 1024;

pub(crate) async fn read(mut response: reqwest::Response) -> Result<Vec<u8>, ()> {
	let mut bytes = Vec::new();
	while let Some(chunk) = response.chunk().await.map_err(|_| ())? {
		if chunk.len() > MAX_BYTES - bytes.len() {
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
