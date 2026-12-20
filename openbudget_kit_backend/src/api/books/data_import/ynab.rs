use std::future::Future;

use super::*;
pub(super) trait Transport {
	fn get(
		&self,
		url: String,
		authorization: String,
	) -> impl Future<Output = Result<(u16, Vec<u8>), String>> + Send;
}
pub(super) struct Http;
impl Transport for Http {
	async fn get(&self, url: String, authorization: String) -> Result<(u16, Vec<u8>), String> {
		let failed =
			|_: reqwest::Error| "OpenBudget couldn’t reach YNAB. Try again in a moment.".to_owned();
		let mut res = reqwest::Client::builder()
			.timeout(std::time::Duration::from_secs(60))
			.redirect(reqwest::redirect::Policy::none())
			.build()
			.map_err(failed)?
			.get(url)
			.header("Authorization", authorization)
			.header("Accept", "application/json")
			.send()
			.await
			.map_err(failed)?;
		let status = res.status().as_u16();
		let mut bytes = vec![];
		if status == 200 {
			while let Some(chunk) = res.chunk().await.map_err(failed)? {
				if bytes.len() + chunk.len() > 64 * 1024 * 1024 {
					return Err("This plan is too large. Export it as files instead.".into());
				}
				bytes.extend_from_slice(&chunk);
			}
		}
		Ok((status, bytes))
	}
}
pub(super) async fn fetch(http: &impl Transport, v: &Value, plan: bool) -> Result<Value, String> {
	let token = v["token"].as_str().unwrap_or("").trim();
	if !(1..=512).contains(&token.len())
		|| !token
			.bytes()
			.all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
	{
		return Err("That doesn’t look like a YNAB personal access token. Copy it again from YNAB’s Developer Settings.".into());
	}
	let mut url = "https://api.ynab.com/v1/plans".to_owned();
	if plan {
		let id = v["planId"].as_str().unwrap_or("");
		if !(1..=64).contains(&id.len())
			|| !id.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-')
		{
			return Err("Choose one of your YNAB plans.".into());
		}
		url.push('/');
		url.push_str(id);
	}
	let (status, bytes) = http.get(url, format!("Bearer {token}")).await?;
	match status {
		200 => serde_json::from_slice(&bytes).map_err(|_| "YNAB sent something unexpected.".into()),
		401 => {
			Err(concat!(
				"YNAB didn’t accept that token. Make a new personal access token ",
				"in YNAB’s Developer Settings and paste it here."
			)
			.into())
		}
		404 => Err("YNAB couldn’t find that plan. Choose it again.".into()),
		429 => {
			Err(concat!(
				"YNAB allows 200 requests an hour for each token. ",
				"Wait a few minutes and try again."
			)
			.into())
		}
		_ => {
			Err(format!(
				"YNAB answered with an error ({status}). Try again in a moment."
			))
		}
	}
}
