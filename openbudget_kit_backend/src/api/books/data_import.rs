//! The entity lock serializes uploads, preview replacement and apply across
//! imports sharing a source namespace. Never hold it during a provider call.
use openbudget_core::migration::Bundle;
use openbudget_core::migration::plan_choices;
use openbudget_core::migration::read_files;
use openbudget_core::migration::read_plan;
use openbudget_db::DataImportLink;
use openbudget_db::NewDataImportLink;

use super::*;
mod apply;
mod upload;
mod ynab;

pub async fn handle_data_import(
	state: &BackendState,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Outcome<Response> {
	let user = state.authenticate(headers).await?;
	let v: Value = decode_body(headers, body)?;
	let value = Box::pin(dispatch(state, user, method, &v, &ynab::Http)).await?;
	Ok(encode_response(WireFormat::negotiate(headers), &value))
}
fn enabled(state: &BackendState) -> Outcome<()> {
	if state.secret("YNAB_IMPORT_ENABLED").as_deref() != Some("true") {
		return Err(Error::validation(
			"YNAB imports are not enabled on this server.",
		));
	}
	Ok(())
}
fn ready(r: &DataImport, method: &str) -> Outcome<()> {
	if !matches!(r.status.as_str(), "collecting" | "previewed") {
		return Err(Error::validation("This import has already started"));
	}
	if (r.source == "ynabApi") != (method == "previewYnab") {
		return Err(Error::validation(if r.source == "ynabApi" {
			"Connect YNAB with a personal access token to preview it"
		} else {
			"This import reads files"
		}));
	}
	Ok(())
}
async fn blobs(tx: &Tx, k: Id<DataImport>) -> Outcome<Vec<DataImportBlob>> {
	Ok(DataImportBlob::query()
		.filter(|b| b.data_import_id.eq(k))
		.order_by(|b| b.part_index.asc())
		.all(tx)
		.await?)
}
async fn clear(tx: &Tx, k: Id<DataImport>) -> Outcome<()> {
	DataImportBlob::query()
		.filter(|b| b.data_import_id.eq(k))
		.delete(tx)
		.await?;
	Ok(())
}
async fn links(tx: &Tx, e: &Entity, b: &Bundle) -> Outcome<Vec<DataImportLink>> {
	Ok(DataImportLink::query()
		.filter(|l| l.entity_id.eq(e.id) & l.scope.eq(b.scope.clone()))
		.all(tx)
		.await?)
}
async fn dispatch(
	state: &BackendState,
	user: User,
	m: &str,
	v: &Value,
	http: &impl ynab::Transport,
) -> Outcome<Value> {
	if m == "ynabPlans" {
		enabled(state)?;
		return Ok(
			match ynab::fetch(http, v, false)
				.await
				.and_then(|p| plan_choices(&p))
			{
				Ok(plans) => json!({"plans":plans,"error":null}),
				Err(error) => json!({"plans":[],"error":error}),
			},
		);
	}
	if matches!(m, "start" | "list") {
		let eid = id(v, "entityId")?;
		if m == "list" {
			state.require_entity(user, eid, RoleLevel::Editor).await?;
			let rows = DataImport::query()
				.filter(|r| r.entity_id.eq(eid))
				.order_by(|r| r.created_at.desc())
				.order_by(|r| r.id.desc())
				.limit(50)
				.all(&state.db)
				.await?;
			return Ok(Value::Array(rows.iter().map(data_import_json).collect()));
		}
		let (tx, _) = write(state, user, eid, RoleLevel::Editor, Operation::Import).await?;
		serde_json::from_value::<openbudget_api::DataImportSource>(v["source"].clone())
			.map_err(|_| Error::validation("Choose an import source"))?;
		let source = s_opt(v, "source").unwrap_or_default().to_owned();
		let r = NewDataImport {
			entity_id: eid,
			user_id: user,
			source,
			status: "collecting".into(),
			file_names: Json(vec![]),
			summary: None,
			progress: None,
			error: None,
			applied_at: None,
		}
		.insert(&tx)
		.await?;
		tx.commit().await?;
		return Ok(data_import_json(&r));
	}
	let k = id(v, "importId")?;
	let missing = || Error::not_found("Import not found");
	let found = DataImport::query()
		.filter(|r| r.id.eq(k))
		.first(&state.db)
		.await?
		.ok_or_else(missing)?;
	let eid = found.entity_id;
	if v.get("entityId").is_some() && id::<Entity>(v, "entityId")? != eid {
		return Err(missing());
	}
	state
		.require_entity(user, eid, RoleLevel::Editor)
		.await
		.map_err(|_| missing())?;
	let found = crate::api::state::data_import_in(&state.db, eid, k).await?;
	if m == "get" {
		return Ok(data_import_json(&found));
	}
	let downloaded = if m == "previewYnab" {
		ready(&found, m)?;
		enabled(state)?;
		Some(
			ynab::fetch(http, v, true)
				.await
				.and_then(|p| read_plan(&p))
				.and_then(|b| {
					if b.scope == format!("ynab:{}", s_opt(v, "planId").unwrap_or("")) {
						Ok(b)
					} else {
						Err("YNAB returned a different plan".into())
					}
				}),
		)
	} else {
		None
	};
	let (tx, e) = write(state, user, eid, RoleLevel::Editor, Operation::Import).await?;
	let mut r = DataImport::query()
		.filter(|r| r.id.eq(k) & r.entity_id.eq(eid))
		.first(&tx)
		.await?
		.ok_or_else(missing)?;
	match m {
		"addFilePart" => upload::add(&tx, &mut r, v).await?,
		"discard" => {
			if matches!(r.status.as_str(), "applying" | "applied") || r.progress.is_some() {
				return Err(Error::validation(
					"This import has started writing. Delete what it made instead.",
				));
			}
			clear(&tx, k).await?;
			r.status = "discarded".into();
		}
		"preview" | "previewYnab" => {
			ready(&r, m)?;
			let result = if let Some(result) = downloaded {
				result
			} else {
				if r.file_names.0.is_empty() {
					return Err(Error::validation("Add the exported files first"));
				}
				let day = v["dayFirst"].as_bool().unwrap_or(!matches!(
					e.country_code.to_uppercase().as_str(),
					"US" | "PH" | "FM" | "MH" | "PW" | "BZ"
				));
				upload::files(&r.file_names.0, &blobs(&tx, k).await?)
					.and_then(|files| read_files(&r.source, files, &e.base_currency_code, day))
			};
			match result {
				Ok(mut b) => {
					if let Some(name) = r.file_names.0.first() {
						b.title = name.clone()
					}
					let summary = summary(&b, &links(&tx, &e, &b).await?);
					let data = serde_json::to_string(&b)
						.map_err(|_| Error::validation("Cannot store this preview"))?;
					if data.len() > 128 * 1024 * 1024 {
						return Err(Error::validation("This preview is too large"));
					}
					DataImportBlob::query()
						.filter(|x| x.data_import_id.eq(k) & x.name.eq("bundle".to_owned()))
						.delete(&tx)
						.await?;
					let mut rest = data.as_str();
					let mut part_index = 0;
					while !rest.is_empty() {
						let (content, tail) = rest.split_at(rest.floor_char_boundary(1 << 20));
						NewDataImportBlob {
							data_import_id: k,
							name: "bundle".into(),
							part_index,
							content: content.into(),
						}
						.insert(&tx)
						.await?;
						rest = tail;
						part_index += 1;
					}
					r.summary = Some(Json(summary));
					r.status = "previewed".into();
					r.error = None;
				}
				Err(msg) => {
					DataImportBlob::query()
						.filter(|x| x.data_import_id.eq(k) & x.name.eq("bundle".to_owned()))
						.delete(&tx)
						.await?;
					r.error = Some(msg);
					r.summary = None;
					r.status = "collecting".into();
				}
			}
		}
		"applyStep" => {
			let version = r.updated_at;
			let result = Box::pin(apply::step(tx, e, r, user)).await;
			if result
				.as_ref()
				.is_err_and(|err| err.status.is_server_error())
			{
				let message = "Something went wrong while writing. Try again to continue.";
				// The failed transaction has rolled back. A retry may already have
				// advanced the cursor, so mark only the version that we tried.
				let (tx, _) = write(state, user, eid, RoleLevel::Editor, Operation::Import).await?;
				if let Some(mut failed) = DataImport::query()
					.filter(|x| x.entity_id.eq(eid) & x.id.eq(k) & x.updated_at.eq(version))
					.first(&tx)
					.await?
					&& matches!(failed.status.as_str(), "previewed" | "applying")
				{
					failed.status = "failed".into();
					failed.error = Some(message.into());
					failed.save(&tx).await?;
				}
				tx.commit().await?;
				return Err(Error::internal(message));
			}
			return result;
		}
		_ => return Err(Error::not_found("Unknown dataImport method")),
	}
	r.save(&tx).await?;
	tx.commit().await?;
	Ok(data_import_json(&r))
}
fn summary(b: &Bundle, links: &[DataImportLink]) -> Value {
	let mut counts = HashMap::new();
	let mut first = None;
	let mut last = None;
	let mut already = 0;
	let seen = links
		.iter()
		.map(|l| (l.kind.as_str(), l.source_id.as_str()))
		.collect::<std::collections::HashSet<_>>();
	for t in b.transactions.iter().chain(&b.transfers) {
		*counts.entry(&t.account).or_insert(0) += 1;
		if let Some(to) = &t.to {
			*counts.entry(to).or_insert(0) += 1
		}
		first = Some(t.date.min(first.unwrap_or(t.date)));
		last = Some(t.date.max(last.unwrap_or(t.date)));
		if seen.contains(&(
			if t.to.is_some() {
				"transfer"
			} else {
				"transaction"
			},
			t.id.as_str(),
		)) {
			already += 1
		}
	}
	let accounts = b
		.accounts
		.iter()
		.map(|a| {
			json!({
				"name": a.name, "kind": a.kind, "currencyCode": a.currency,
				"onBudget": a.on_budget, "closed": a.closed, "sourceBalanceMinor": a.balance,
				"transactionCount": counts.get(&a.id).copied().unwrap_or_default(),
				"alreadyImported": seen.contains(&("account",a.id.as_str()))
			})
		})
		.collect::<Vec<_>>();
	let plan = !b.allocations.is_empty() || !b.goals.is_empty();
	json!({
		"title": b.title, "accounts": accounts, "planCurrencyCode": plan.then_some(&b.currency),
		"categoryCount": b.groups.len(), "envelopeCount": b.envelopes.len(),
		"transactionCount": b.transactions.len(), "transferCount": b.transfers.len(),
		"allocationCount": b.allocations.len(), "goalCount": b.goals.len(),
		"contactCount": b.contacts.len(), "invoiceCount": b.invoices.len(),
		"firstDate": first, "lastDate": last, "alreadyImportedCount": already,
		"notes": b.notes, "chartCount": b.chart.len(), "trialBalanceCount": b.balances.len()
	})
}

#[cfg(test)]
mod tests;
