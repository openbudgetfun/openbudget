use std::cmp::Reverse;
use std::sync::LazyLock;

use openbudget_db::Entity;
use openbudget_db::Envelope;
use openbudget_db::LifePreference;
use openbudget_db::NewLifePreference;
use serde_json::Value;
use serde_json::json;

use super::ApiError;
use super::BackendState;
use super::parse_id;
use super::service::*;

pub(super) static BENCHMARKS: LazyLock<Vec<Value>> =
	LazyLock::new(|| serde_json::from_str(include_str!("benchmarks.json")).unwrap());
pub(super) static SOURCES: LazyLock<Vec<Value>> =
	LazyLock::new(|| serde_json::from_str(include_str!("sources.json")).unwrap());
static IDEAS: LazyLock<Vec<Value>> =
	LazyLock::new(|| serde_json::from_str(include_str!("income.json")).unwrap());
const SECTOR: &str = "work.sector:";
pub(super) fn sources(e: &Entity, ids: &[&str]) -> Vec<Value> {
	ids.iter()
		.filter_map(|id| {
			SOURCES.iter().find(|s| {
				s["id"] == *id && (s["countryCode"].is_null() || s["countryCode"] == e.country_code)
			})
		})
		.cloned()
		.collect()
}
pub(super) async fn list(s: &BackendState, e: &Entity) -> Result<Vec<LifePreference>> {
	let mut rows = LifePreference::query()
		.filter(|p| p.entity_id.eq(e.id))
		.all(&s.db)
		.await?;
	rows.sort_by_key(|p| Reverse((p.importance, p.updated_at)));
	Ok(rows)
}
fn view(p: &LifePreference) -> Value {
	json!({
		"id": p.id.to_string(),
		"entityId": p.entity_id.to_string(),
		"topic": p.topic,
		"statement": p.statement,
		"importance": p.importance,
		"questionKey": p.question_key,
		"createdAt": p.created_at,
		"updatedAt": p.updated_at
	})
}
fn income(e: &Entity, rows: &[LifePreference]) -> Value {
	let mut ideas = IDEAS.clone();
	let mut ids = vec![];
	for i in &mut ideas {
		let key = format!("income.{}", i["id"].as_str().unwrap());
		i["enjoys"] = json!(
			rows.iter()
				.find(|r| r.question_key.as_ref() == Some(&key))
				.map(|p| p.importance >= 3)
		);
		i["questionKey"] = json!(key);
		let uk = e.country_code == "GB";
		if uk && !i["ukEarnings"].is_null() {
			i["earnings"] = i["ukEarnings"].take()
		}
		i["taxNote"] = if uk {
			i["ukTaxNote"].take()
		} else {
			Value::Null
		};
		for k in ["ukEarnings", "ukTaxNote", "topic"] {
			i.as_object_mut().unwrap().remove(k);
		}
		i["sourceIds"].as_array_mut().unwrap().retain(|id| {
			if sources(e, &[id.as_str().unwrap()]).is_empty() {
				return false;
			}
			if !ids.contains(id) {
				ids.push(id.clone())
			}
			true
		});
	}
	ideas.sort_by_key(|i| {
		match i["enjoys"].as_bool() {
			Some(true) => 0,
			None => 1,
			_ => 2,
		}
	});
	let pay: Vec<_> = BENCHMARKS
		.iter()
		.filter(|b| b["countryCode"] == e.country_code)
		.collect();
	for b in &pay {
		if !ids.contains(&b["sourceId"]) {
			ids.push(b["sourceId"].clone())
		}
	}
	let sector = rows
		.iter()
		.find_map(|r| r.question_key.as_deref()?.strip_prefix(SECTOR));
	json!({
		"countryCode": e.country_code,
		"ideas": ideas,
		"payBenchmarks": pay,
		"sectorId": sector,
		"sources": sources(e, &ids.iter().filter_map(Value::as_str).collect::<Vec<_>>()),
		"disclaimerKey": disclaimer(e)
	})
}
pub(super) async fn handle(s: &BackendState, e: &Entity, m: &str, v: &Value) -> Result<Value> {
	let rows = list(s, e).await?;
	let mut existing = None;
	let (topic, statement, importance, key) = match m {
		"listPreferences" => return Ok(Value::Array(rows.iter().map(view).collect())),
		"incomeIdeas" => return Ok(income(e, &rows)),
		"setSector" => {
			let benchmark = if v["benchmarkId"].is_null() {
				None
			} else {
				Some(
					BENCHMARKS
						.iter()
						.find(|b| b["id"] == v["benchmarkId"])
						.ok_or_else(|| {
							ApiError::validation(format!(
								"Unknown pay figure {}.",
								v["benchmarkId"]
							))
						})?,
				)
			};
			for r in rows.iter().filter(|p| {
				p.question_key
					.as_deref()
					.is_some_and(|q| q.starts_with(SECTOR))
			}) {
				if benchmark.is_some() && existing.is_none() {
					existing = Some(r.clone())
				} else {
					r.clone().destroy(&s.db).await?;
				}
			}
			let Some(b) = benchmark else {
				return Ok(Value::Null);
			};
			(
				"work".into(),
				format!("I work in: {}", text(b, "label")?),
				4,
				Some(format!("{SECTOR}{}", text(b, "id")?)),
			)
		}
		"answer" => {
			let key = text(v, "questionKey")?;
			let yes: bool = decode(&v["yes"])?;
			let (topic, statement, key) = if let Some(id) = key.strip_prefix("income.") {
				let idea = IDEAS.iter().find(|i| i["id"] == id).ok_or_else(|| {
					ApiError::validation(format!("Unknown income idea \"{id}\"."))
				})?;
				(
					text(idea, "topic")?.to_string(),
					format!(
						"{}: {}",
						if yes {
							"I would enjoy this"
						} else {
							"Not for me"
						},
						text(idea, "title")?
					),
					key.into(),
				)
			} else if let Some(id) = key.strip_prefix("spending.") {
				let id = parse_id::<Envelope>(id, "envelopeId")
					.map_err(|_| ApiError::validation("Not an envelope id."))?;
				// PARITY-SEAM: use envelope_in here after the tenant helpers land.
				let env = Envelope::query()
					.filter(|a| a.entity_id.eq(e.id) & a.id.eq(id))
					.first(&s.db)
					.await?
					.ok_or_else(|| ApiError::not_found("Envelope not found"))?;
				(
					"enjoyment".into(),
					format!(
						"{} {}",
						if yes {
							"I enjoy what I spend on"
						} else {
							"I could spend less on"
						},
						env.name
					),
					format!("spending.{id}"),
				)
			} else {
				return Err(ApiError::validation(format!("Unknown question \"{key}\".")));
			};
			existing = rows
				.iter()
				.find(|p| p.question_key.as_ref() == Some(&key))
				.cloned();
			(topic, statement, if yes { 4 } else { 1 }, Some(key))
		}
		"savePreference" | "deletePreference" => {
			if !v["id"].is_null() || m == "deletePreference" {
				let id = parse_id::<LifePreference>(text(v, "id")?, "id")?;
				let p = rows
					.iter()
					.find(|p| p.id == id)
					.ok_or_else(|| ApiError::not_found("Preference not found"))?
					.clone();
				if m == "deletePreference" {
					p.destroy(&s.db).await?;
					return Ok(Value::Null);
				}
				existing = Some(p);
			}
			let _: openbudget_api::LifePreferenceTopic = decode(&v["topic"])?;
			(
				text(v, "topic")?.into(),
				text(v, "statement")?.trim().into(),
				range(decode(&v["importance"])?, "importance", 0, 5)
					.map_err(|_| ApiError::validation("importance must be 0 to 5."))?
					as i32,
				None,
			)
		}
		_ => return Err(ApiError::not_found("Unknown preference method")),
	};
	if statement.is_empty() || statement.encode_utf16().count() > 280 {
		return Err(ApiError::validation(
			"statement must be 1 to 280 characters long.",
		));
	}
	let p = if let Some(mut p) = existing {
		p.topic = topic;
		p.statement = statement;
		p.importance = importance;
		p.question_key = key.or(p.question_key);
		p.updated_at = chrono::Utc::now();
		p.save(&s.db).await?;
		p
	} else {
		if rows.len() >= 50 {
			return Err(ApiError::validation(
				"This budget already keeps 50 preferences.",
			));
		}
		NewLifePreference {
			entity_id: e.id,
			topic,
			statement,
			importance,
			question_key: key,
		}
		.insert(&s.db)
		.await?
	};
	Ok(if m == "setSector" {
		Value::Null
	} else {
		view(&p)
	})
}
