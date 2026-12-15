//! Durable, owner-private decisions. Only a versioned app selection may
//! replace a single linked schedule in the same serializable transaction.
use super::{
	AuthAccount, BackendState, Entity, Id, ProjectDraft, ProjectRunError as Error, bounded,
	decode_project_object, decode_snapshot, encode_snapshot, invalid, parse_id,
};
use openbudget_core::project::purchase::{self, Link, Links};
use openbudget_db::{
	NewPurchaseDecision, NewPurchaseReference, PurchaseDecision, PurchaseReference,
};
use serde_json::{Value, json};

fn summary(row: &PurchaseDecision) -> Value {
	json!({"decisionId":row.id.to_string(),"title":row.title,"revision":row.revision,
        "selectedPlan":row.selected_plan,"projectId":row.project_id.map(|id|id.to_string())})
}

fn revision(v: &Value) -> Option<i32> {
	v.as_i64()
		.and_then(|n| i32::try_from(n).ok())
		.filter(|n| *n > 0 && *n < i32::MAX)
}

pub(super) async fn run(
	state: &BackendState,
	owner: Id<AuthAccount>,
	budget: Id<Entity>,
	currency: &str,
	action: &str,
	req: &Value,
) -> Result<Value, Error> {
	let len = req
		.as_object()
		.ok_or_else(|| invalid("Expected an object."))?
		.len();
	if action == "list" && len == 0 {
		let mut rows = PurchaseDecision::query()
			.filter(|d| d.user_id.eq(owner) & d.entity_id.eq(budget))
			.all(&state.db)
			.await?;
		rows.sort_by_key(|row| std::cmp::Reverse(row.updated_at));
		return Ok(json!({"decisions":rows.iter().map(summary).collect::<Vec<_>>()}));
	}
	let id = req["decisionId"].as_str();
	let rev = revision(&req["revision"]);
	let valid = match action {
		"open" => len == 1 && id.is_some(),
		"simulate" | "save" => {
			req["decision"].is_object() && (len == 1 || (len == 3 && id.is_some() && rev.is_some()))
		}
		"select" => {
			len == 4
				&& id.is_some()
				&& rev.is_some()
				&& revision(&req["projectRevision"]).is_some()
				&& req
					.get("planId")
					.is_some_and(|v| v.is_null() || v.is_string())
		}
		_ => false,
	};
	if !valid {
		return Err(invalid("Check decision, ID and revision."));
	}
	let tx = state.db.begin_serializable().await?;
	let mut row = if let Some(raw) = id {
		let key = parse_id::<PurchaseDecision>(raw, "decisionId")?;
		let saved = PurchaseDecision::query()
			.filter(|d| d.id.eq(key) & d.user_id.eq(owner) & d.entity_id.eq(budget))
			.first(&tx)
			.await?
			.ok_or(Error::NotFound("Purchase not found."))?;
		if action != "open" && Some(saved.revision) != rev {
			return Err(invalid("Decision changed. Reopen before editing."));
		}
		if action == "save" && saved.selected_plan.is_some() {
			return Err(invalid("Remove the selection in Purchases before editing."));
		}
		Some(saved)
	} else {
		None
	};
	let decision = if matches!(action, "open" | "select") {
		decode_project_object(&row.as_ref().unwrap().plan_json)?
	} else {
		req["decision"].clone()
	};
	let mut links = Links::new();
	let mut original = None;
	let mut selected = None;
	let mut project = if let Some(raw) = decision["projectId"].as_str() {
		let key = parse_id::<ProjectDraft>(raw, "projectId")?;
		let project = ProjectDraft::query()
			.filter(|d| d.id.eq(key) & d.user_id.eq(owner) & d.entity_id.eq(budget))
			.first(&tx)
			.await?
			.ok_or(Error::NotFound("Project not found."))?;
		let (plan, stored) = decode_snapshot(&project.plan_json)?;
		original = Some(plan);
		links = stored;
		if let Some(saved) = &row {
			selected = links.remove(&saved.id.to_string());
		}
		Some(project)
	} else {
		None
	};
	let removing = action == "select" && req["planId"].is_null();
	let base = original
		.as_ref()
		.map(|p| purchase::with_links(p, &links))
		.transpose()?;
	let comparison = purchase::compare(
		&decision,
		currency,
		base.as_ref(),
		if action == "open" {
			selected.as_ref()
		} else {
			None
		},
	);
	let mut out = json!({"decision":decision});
	match comparison {
		Ok(comparison) => {
			out["report"] = comparison.report;
			if action == "save" {
				for (reference, details) in comparison.references {
					let prior = PurchaseReference::query()
						.filter(|r| {
							r.user_id.eq(owner)
								& r.entity_id.eq(budget) & r.reference.eq(reference.clone())
						})
						.first(&tx)
						.await?;
					if let Some(old) = prior {
						if decode_project_object(&old.details_json)? != details {
							return Err(invalid(&format!("Use a new ID for changed {reference}.")));
						}
					} else {
						NewPurchaseReference {
							user_id: owner,
							entity_id: budget,
							reference,
							details_json: bounded(&details)?,
						}
						.insert(&tx)
						.await?;
					}
				}
				let title = decision["title"].as_str().unwrap().to_owned();
				let project_id = project.as_ref().map(|p| p.id);
				let plan_json = bounded(&decision)?;
				if let Some(saved) = &mut row {
					saved.title = title;
					saved.project_id = project_id;
					saved.plan_json = plan_json;
					saved.revision += 1;
					saved.save(&tx).await?;
				} else {
					row = Some(
						NewPurchaseDecision {
							user_id: owner,
							entity_id: budget,
							title,
							project_id,
							selected_plan: None,
							plan_json,
							revision: 1,
						}
						.insert(&tx)
						.await?,
					);
				}
			}
		}
		Err(e) if action == "open" || removing => out["comparisonIssue"] = json!(e.message()),
		Err(e) => return Err(e.into()),
	}
	let has_included = selected.as_ref().is_some_and(|p| !p.included.is_empty());
	if action == "select" {
		let draft = project
			.as_mut()
			.filter(|p| Some(p.revision) == revision(&req["projectRevision"]))
			.ok_or_else(|| invalid("Project missing or changed. Reopen before editing."))?;
		let saved = row.as_mut().unwrap();
		let choice = req["planId"].as_str();
		if let Some(plan_id) = choice {
			let option=out["report"]["options"].as_array().unwrap().iter().find(|p|p["planId"]==plan_id)
                .filter(|p|p["flows"].is_array()&&p["historical"]!=true&&!has_included)
                .ok_or_else(||invalid("Choose a complete, unexpired schedule starting at or after opening. Review included payments first."))?;
			links.insert(
				saved.id.to_string(),
				Link {
					plan_id: plan_id.to_owned(),
					offer_id: option["offerId"].as_str().unwrap().to_owned(),
					flows: option["flows"].as_array().unwrap().clone(),
					included: Default::default(),
				},
			);
		}
		saved.selected_plan = choice.map(str::to_owned);
		saved.revision += 1;
		draft.plan_json = encode_snapshot(original.unwrap(), &links)?;
		draft.revision += 1;
		draft.save(&tx).await?;
		saved.save(&tx).await?;
	}
	if let Some(saved) = &row {
		out["decisionId"] = json!(saved.id.to_string());
		out["revision"] = json!(saved.revision);
		out["selectedPlan"] = json!(saved.selected_plan);
	}
	if let Some(draft) = project {
		out["projectRevision"] = json!(draft.revision);
	}
	if action == "open" && has_included {
		out["hasIncludedPayments"] = json!(true);
	}
	tx.commit().await?;
	Ok(out)
}
