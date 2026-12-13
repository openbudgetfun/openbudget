//! Planning, Goals, Purchase Planners, Preferences, Imagine Future, Notices &
//! Fines, Tax Reports, Wallets, and Institutions native LeptosKit API endpoints.

use axum::body::Bytes;
use axum::http::HeaderMap;
use axum::response::Response;
use chrono::Datelike;
use chrono::Duration;
use chrono::Utc;
use openbudget_core::notices::FeePayment;
use openbudget_core::notices::NoticeKind;
use openbudget_core::notices::NoticeStatus;
use openbudget_core::notices::TrackedNotice;
use openbudget_core::notices::default_notice_schedule;
use openbudget_core::notices::review_fines_and_fees;
use openbudget_core::planning::compute_goal_plan;
use openbudget_core::planning::estimate_monthly_take_home_minor;
use openbudget_core::planning::monthly_loan_payment_minor;
use openbudget_core::tax::TaxCategoryTotals;
use openbudget_core::tax::TaxProfileConfig;
use openbudget_core::tax::compute_tax_report;
use openbudget_db::Account;
use openbudget_db::Entity;
use openbudget_db::ImaginedScenario;
use openbudget_db::Institution;
use openbudget_db::Json;
use openbudget_db::LifeGoal;
use openbudget_db::LifePreference;
use openbudget_db::NewImaginedScenario;
use openbudget_db::NewLifeGoal;
use openbudget_db::NewLifePreference;
use openbudget_db::NewNotice;
use openbudget_db::NewTaxProfile;
use openbudget_db::NewWallet;
use openbudget_db::Notice;
use openbudget_db::TaxProfile;
use openbudget_db::Transaction;
use openbudget_db::TransactionLine;
use openbudget_db::Wallet;
use openbudget_db::WalletHolding;
use openbudget_db::WalletNetworkState;
use serde_json::Value;
use serde_json::json;

use crate::api::budget::parse_timestamp;
use crate::api::codec::ApiError;
use crate::api::codec::WireFormat;
use crate::api::codec::decode_body;
use crate::api::codec::encode_response;
use crate::api::state::BackendState;
use crate::api::state::RoleLevel;
use crate::api::state::parse_id;

pub async fn dispatch(
	state: &BackendState,
	endpoint: &str,
	method: &str,
	headers: &HeaderMap,
	body: &Bytes,
) -> Result<Option<Response>, ApiError> {
	let fmt = WireFormat::negotiate(headers);
	let user_id = state.authenticate(headers).await?;
	let db = &state.db;
	let v: Value = decode_body(headers, body)?;

	match (endpoint, method) {
		// ---- GOALS ----
		("goal", "templates") => {
			Ok(Some(encode_response(
				fmt,
				&json!([
					{"kind": "emergencyFund", "title": "Emergency fund", "defaultMonths": 12, "description": "3 to 6 months of essential monthly spending."},
					{"kind": "homeDeposit", "title": "Home deposit", "defaultMonths": 36, "description": "Deposit plus legal and moving costs."},
					{"kind": "car", "title": "Next car", "defaultMonths": 24, "description": "Cash fund for purchase and insurance."},
					{"kind": "travel", "title": "Big trip", "defaultMonths": 12, "description": "Flights, accommodation, and daily buffer."},
					{"kind": "custom", "title": "Custom goal", "defaultMonths": 12, "description": "Any target amount by a chosen date."}
				]),
			)))
		}
		("goal", "list") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let rows = LifeGoal::query().filter(|g| g.entity_id.eq(eid)).all(db).await?;
			let out: Vec<Value> = rows
				.into_iter()
				.map(|g| {
					json!({
						"id": g.id.to_string(),
						"entityId": g.entity_id.to_string(),
						"envelopeId": g.envelope_id.map(|id| id.to_string()),
						"kind": g.kind,
						"title": g.title,
						"targetMinor": g.target_minor,
						"currencyCode": g.currency_code,
						"targetDate": g.target_date.to_rfc3339(),
						"answersJson": g.answers_json,
						"growthBps": g.growth_bps,
					})
				})
				.collect();
			Ok(Some(encode_response(fmt, &out)))
		}
		("goal", "plan") => {
			let target_minor = v.get("targetMinor").and_then(Value::as_i64).unwrap_or(100_000);
			let saved_minor = v.get("currentSavedMinor").and_then(Value::as_i64).unwrap_or(0);
			let months = v.get("months").and_then(Value::as_i64).unwrap_or(12) as i32;
			let monthly_contrib = v.get("monthlyContributionMinor").and_then(Value::as_i64).unwrap_or(0);
			let growth_bps = v.get("growthBps").and_then(Value::as_i64).unwrap_or(0) as i32;
			let plan = compute_goal_plan(target_minor, saved_minor, months, monthly_contrib, growth_bps);
			Ok(Some(encode_response(fmt, &plan)))
		}
		("goal", "save" | "create") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let row = NewLifeGoal {
				entity_id: eid,
				envelope_id: None,
				kind: v.get("kind").and_then(Value::as_str).unwrap_or("custom").to_owned(),
				title: v.get("title").and_then(Value::as_str).unwrap_or("Goal").to_owned(),
				target_minor: v.get("targetMinor").and_then(Value::as_i64).unwrap_or(0),
				currency_code: entity.base_currency_code,
				target_date: v
					.get("targetDate")
					.and_then(Value::as_str)
					.map(parse_timestamp)
					.transpose()?
					.unwrap_or_else(|| leptoskit_db::now() + Duration::days(365)),
				answers_json: v.get("answersJson").and_then(Value::as_str).unwrap_or("{}").to_owned(),
				growth_bps: v.get("growthBps").and_then(Value::as_i64).unwrap_or(0) as i32,
			}
			.insert(db)
			.await?;
			Ok(Some(encode_response(
				fmt,
				&json!({
					"id": row.id.to_string(),
					"entityId": row.entity_id.to_string(),
					"kind": row.kind,
					"title": row.title,
					"targetMinor": row.target_minor,
					"currencyCode": row.currency_code,
					"targetDate": row.target_date.to_rfc3339(),
				}),
			)))
		}
		("goal", "delete") => {
			let gid = parse_id::<LifeGoal>(v.get("goalId").and_then(Value::as_str).unwrap_or(""), "goalId")?;
			let row = LifeGoal::query().filter(|g| g.id.eq(gid)).one(db).await?;
			let _ = state.require_entity(user_id, row.entity_id, RoleLevel::Editor).await?;
			row.destroy(db).await?;
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
		("goal", "incomeIdeas") => {
			Ok(Some(encode_response(
				fmt,
				&json!([
					{"id": "freelance-skill", "title": "Project-based consulting", "category": "services", "notes": "Uses existing skills on fixed-scope work."},
					{"id": "sell-unused", "title": "Declutter unused electronics & gear", "category": "oneOff", "notes": "Quick one-off cash without ongoing hours."},
					{"id": "salary-review", "title": "Structured pay review", "category": "employment", "notes": "Benchmark against current market pay data."}
				]),
			)))
		}
		// ---- PURCHASE & PREFERENCES ("Do you enjoy this?") ----
		("purchase", "planHome") => {
			let price = v.get("propertyPriceMinor").and_then(Value::as_i64).unwrap_or(30_000_000);
			let deposit = v.get("depositMinor").and_then(Value::as_i64).unwrap_or(3_000_000);
			let rate_bps = v.get("interestRateBps").and_then(Value::as_i64).unwrap_or(450) as i32;
			let years = v.get("termYears").and_then(Value::as_i64).unwrap_or(25) as i32;
			let principal = (price - deposit).max(0);
			let monthly = monthly_loan_payment_minor(principal, rate_bps, years * 12);
			Ok(Some(encode_response(
				fmt,
				&json!({
					"propertyPriceMinor": price,
					"depositMinor": deposit,
					"mortgagePrincipalMinor": principal,
					"monthlyMortgageMinor": monthly,
					"ltvBps": if price > 0 { (principal * 10_000) / price } else { 0 },
				}),
			)))
		}
		("purchase", "planCar") => {
			let price = v.get("carPriceMinor").and_then(Value::as_i64).unwrap_or(1_500_000);
			let deposit = v.get("depositMinor").and_then(Value::as_i64).unwrap_or(300_000);
			let rate_bps = v.get("aprBps").and_then(Value::as_i64).unwrap_or(690) as i32;
			let months = v.get("termMonths").and_then(Value::as_i64).unwrap_or(48) as i32;
			let financed = (price - deposit).max(0);
			let monthly = monthly_loan_payment_minor(financed, rate_bps, months);
			Ok(Some(encode_response(
				fmt,
				&json!({
					"carPriceMinor": price,
					"depositMinor": deposit,
					"financedMinor": financed,
					"monthlyPaymentMinor": monthly,
					"totalInterestMinor": (monthly * i64::from(months) - financed).max(0),
				}),
			)))
		}
		("purchase", "housePriceTrend") => {
			Ok(Some(encode_response(fmt, &json!({ "points": [], "note": "Local trend data unavailable offline." }))))
		}
		("purchase", "listPreferences") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let rows = LifePreference::query().filter(|p| p.entity_id.eq(eid)).all(db).await?;
			let out: Vec<Value> = rows
				.into_iter()
				.map(|p| {
					json!({
						"id": p.id.to_string(),
						"entityId": p.entity_id.to_string(),
						"topic": p.topic,
						"statement": p.statement,
						"importance": p.importance,
						"questionKey": p.question_key,
						"createdAt": p.created_at.to_rfc3339(),
						"updatedAt": p.updated_at.to_rfc3339(),
					})
				})
				.collect();
			Ok(Some(encode_response(fmt, &out)))
		}
		("purchase", "savePreference") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let topic = v.get("topic").and_then(Value::as_str).unwrap_or("spending").to_owned();
			let statement = v.get("statement").and_then(Value::as_str).unwrap_or("").trim().to_owned();
			let importance = v.get("importance").and_then(Value::as_i64).unwrap_or(3) as i32;
			let question_key = v.get("questionKey").and_then(Value::as_str).map(str::to_owned);

			let row = if let Some(ref qk) = question_key
				&& let Some(mut existing) = LifePreference::query()
					.filter(|p| p.entity_id.eq(eid) & p.question_key.eq(Some(qk.clone())))
					.first(db)
					.await?
			{
				existing.topic = topic;
				existing.statement = statement;
				existing.importance = importance;
				existing.save(db).await?;
				existing
			} else {
				NewLifePreference {
					entity_id: eid,
					topic,
					statement,
					importance,
					question_key,
				}
				.insert(db)
				.await?
			};
			Ok(Some(encode_response(
				fmt,
				&json!({
					"id": row.id.to_string(),
					"entityId": row.entity_id.to_string(),
					"topic": row.topic,
					"statement": row.statement,
					"importance": row.importance,
					"questionKey": row.question_key,
				}),
			)))
		}
		("purchase", "deletePreference") => {
			let pid = parse_id::<LifePreference>(v.get("preferenceId").and_then(Value::as_str).unwrap_or(""), "preferenceId")?;
			let row = LifePreference::query().filter(|p| p.id.eq(pid)).one(db).await?;
			let _ = state.require_entity(user_id, row.entity_id, RoleLevel::Editor).await?;
			row.destroy(db).await?;
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
		// ---- IMAGINE FUTURE ----
		("imagine", "ideas") => {
			Ok(Some(encode_response(
				fmt,
				&json!([
					{"id": "four-day-week", "title": "Four-day working week", "description": "Model 80% gross pay against current spending."},
					{"id": "sabbatical", "title": "6-month sabbatical", "description": "Check buffer needed at reduced monthly outgoings."},
					{"id": "role-step-up", "title": "Next career band", "description": "See marginal tax and net monthly take-home change."}
				]),
			)))
		}
		("imagine", "future" | "estimateTakeHome") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let annual_gross = v.get("annualGrossMinor").and_then(Value::as_i64).unwrap_or(5_000_000);
			let monthly_spend = v.get("monthlySpendMinor").and_then(Value::as_i64).unwrap_or(200_000);
			let take_home = estimate_monthly_take_home_minor(
				&entity.country_code,
				&entity.base_currency_code,
				annual_gross,
			);
			Ok(Some(encode_response(
				fmt,
				&json!({
					"currencyCode": entity.base_currency_code,
					"takeHomeMonthlyMinor": take_home,
					"leftOverMonthlyMinor": take_home - monthly_spend,
				}),
			)))
		}
		("imagine", "list") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let rows = ImaginedScenario::query().filter(|s| s.entity_id.eq(eid)).all(db).await?;
			let out: Vec<Value> = rows
				.into_iter()
				.map(|s| json!({"id": s.id.to_string(), "entityId": s.entity_id.to_string(), "title": s.title, "ideaId": s.idea_id, "takeHomeMonthlyMinor": s.take_home_monthly_minor, "leftOverMonthlyMinor": s.left_over_monthly_minor, "currencyCode": s.currency_code}))
				.collect();
			Ok(Some(encode_response(fmt, &out)))
		}
		("imagine", "save") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let row = NewImaginedScenario {
				entity_id: eid,
				title: v.get("title").and_then(Value::as_str).unwrap_or("Scenario").to_owned(),
				idea_id: v.get("ideaId").and_then(Value::as_str).map(str::to_owned),
				request_json: v.get("requestJson").and_then(Value::as_str).unwrap_or("{}").to_owned(),
				take_home_monthly_minor: v.get("takeHomeMonthlyMinor").and_then(Value::as_i64).unwrap_or(0),
				left_over_monthly_minor: v.get("leftOverMonthlyMinor").and_then(Value::as_i64).unwrap_or(0),
				currency_code: entity.base_currency_code,
			}
			.insert(db)
			.await?;
			Ok(Some(encode_response(fmt, &json!({"id": row.id.to_string(), "title": row.title}))))
		}
		("imagine", "delete") => {
			let sid = parse_id::<ImaginedScenario>(v.get("scenarioId").and_then(Value::as_str).unwrap_or(""), "scenarioId")?;
			let row = ImaginedScenario::query().filter(|s| s.id.eq(sid)).one(db).await?;
			let _ = state.require_entity(user_id, row.entity_id, RoleLevel::Editor).await?;
			row.destroy(db).await?;
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
		// ---- NOTICES & FINES ----
		("notice", "list") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let include_closed = v.get("includeClosed").and_then(Value::as_bool).unwrap_or(false);
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let mut rows = Notice::query().filter(|n| n.entity_id.eq(eid)).all(db).await?;
			if !include_closed {
				rows.retain(|n| n.status != "closed");
			}
			let out: Vec<Value> = rows
				.into_iter()
				.map(|n| {
					json!({
						"id": n.id.to_string(),
						"entityId": n.entity_id.to_string(),
						"kind": n.kind,
						"status": n.status,
						"issuer": n.issuer,
						"reference": n.reference,
						"currencyCode": n.currency_code,
						"fullAmountMinor": n.full_amount_minor,
						"issuedOn": n.issued_on.to_rfc3339(),
						"offenceOn": n.offence_on.map(|t| t.to_rfc3339()),
						"stages": n.stages.0,
						"deadlines": n.deadlines.0,
						"appealTo": n.appeal_to,
						"steps": n.steps.map(|s| s.0),
						"paidMinor": n.paid_minor,
						"paidOn": n.paid_on.map(|t| t.to_rfc3339()),
						"remindByEmail": n.remind_by_email,
						"note": n.note,
					})
				})
				.collect();
			Ok(Some(encode_response(fmt, &out)))
		}
		("notice", "create") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let kind_str = v.get("kind").and_then(Value::as_str).unwrap_or("councilPcn").to_owned();
			let full_amount = v.get("fullAmountMinor").and_then(Value::as_i64).unwrap_or(0);
			let issued_on = v
				.get("issuedOn")
				.and_then(Value::as_str)
				.map(parse_timestamp)
				.transpose()?
				.unwrap_or_else(leptoskit_db::now);
			let sched = default_notice_schedule(
				NoticeKind::parse(&kind_str),
				full_amount,
				issued_on.date_naive(),
				v.get("byPost").and_then(Value::as_bool).unwrap_or(false),
			);
			let row = NewNotice {
				entity_id: eid,
				kind: kind_str,
				status: "open".into(),
				issuer: v.get("issuer").and_then(Value::as_str).unwrap_or("Issuer").to_owned(),
				reference: v.get("reference").and_then(Value::as_str).map(str::to_owned),
				currency_code: v.get("currencyCode").and_then(Value::as_str).unwrap_or(&entity.base_currency_code).to_owned(),
				full_amount_minor: full_amount,
				issued_on,
				offence_on: v.get("offenceOn").and_then(Value::as_str).map(parse_timestamp).transpose()?,
				stages: Json(serde_json::to_value(&sched.stages).unwrap_or_default()),
				deadlines: Json(serde_json::to_value(&sched.deadlines).unwrap_or_default()),
				appeal_to: sched.appeal_to,
				steps: Some(Json(serde_json::to_value(&sched.steps).unwrap_or_default())),
				paid_minor: None,
				paid_on: None,
				remind_by_email: v.get("remindByEmail").and_then(Value::as_bool).unwrap_or(true),
				last_reminded_on: None,
				note: v.get("note").and_then(Value::as_str).map(str::to_owned),
			}
			.insert(db)
			.await?;
			Ok(Some(encode_response(fmt, &json!({"id": row.id.to_string(), "status": row.status}))))
		}
		("notice", "update") => {
			let nid = parse_id::<Notice>(v.get("noticeId").and_then(Value::as_str).unwrap_or(""), "noticeId")?;
			let mut row = Notice::query().filter(|n| n.id.eq(nid)).one(db).await?;
			let _ = state.require_entity(user_id, row.entity_id, RoleLevel::Editor).await?;
			let patch = v.get("update").unwrap_or(&v);
			if let Some(status) = patch.get("status").and_then(Value::as_str) {
				row.status = status.to_owned();
			}
			if let Some(pm) = patch.get("paidMinor").and_then(Value::as_i64) {
				row.paid_minor = Some(pm);
			}
			if let Some(po) = patch.get("paidOn").and_then(Value::as_str) {
				row.paid_on = Some(parse_timestamp(po)?);
			}
			if let Some(rem) = patch.get("remindByEmail").and_then(Value::as_bool) {
				row.remind_by_email = rem;
			}
			row.save(db).await?;
			Ok(Some(encode_response(fmt, &json!({"id": row.id.to_string(), "status": row.status}))))
		}
		("notice", "delete") => {
			let nid = parse_id::<Notice>(v.get("noticeId").and_then(Value::as_str).unwrap_or(""), "noticeId")?;
			let row = Notice::query().filter(|n| n.id.eq(nid)).one(db).await?;
			let _ = state.require_entity(user_id, row.entity_id, RoleLevel::Editor).await?;
			row.destroy(db).await?;
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
		("notice", "review") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let months = v.get("months").and_then(Value::as_i64).unwrap_or(12).clamp(1, 36);
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let to = Utc::now().date_naive();
			let from = to - Duration::days(months * 30);
			let (txs, notices) = tokio::try_join!(
				Transaction::query().filter(|t| t.entity_id.eq(eid)).all(db),
				Notice::query().filter(|n| n.entity_id.eq(eid)).all(db),
			)?;
			let payments: Vec<FeePayment> = txs
				.into_iter()
				.filter(|t| t.base_amount_minor < 0)
				.map(|t| FeePayment {
					date: t.date.date_naive(),
					amount_minor: t.base_amount_minor.abs(),
					currency_code: entity.base_currency_code.clone(),
					text: t.description,
				})
				.collect();
			let tracked: Vec<TrackedNotice> = notices
				.into_iter()
				.map(|n| TrackedNotice {
					kind: NoticeKind::parse(&n.kind),
					status: NoticeStatus::parse(&n.status),
					currency_code: n.currency_code,
					full_amount_minor: n.full_amount_minor,
					paid_minor: n.paid_minor,
					issued_on: n.issued_on.date_naive(),
					paid_on: n.paid_on.map(|d| d.date_naive()),
				})
				.collect();
			let by_currency = review_fines_and_fees(&payments, &tracked, from, to);
			Ok(Some(encode_response(fmt, &json!({ "months": months, "byCurrency": by_currency }))))
		}
		// ---- TAX ----
		("tax", "getProfile") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let row = TaxProfile::query().filter(|t| t.entity_id.eq(eid)).first(db).await?;
			let out = row.map(|r| json!({ "entityId": r.entity_id.to_string(), "profileJson": r.profile_json }));
			Ok(Some(encode_response(fmt, &out)))
		}
		("tax", "saveProfile") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let profile_json = v.get("profileJson").and_then(Value::as_str).unwrap_or("{}").to_owned();
			let row = if let Some(mut existing) = TaxProfile::query().filter(|t| t.entity_id.eq(eid)).first(db).await? {
				existing.profile_json = profile_json;
				existing.save(db).await?;
				existing
			} else {
				NewTaxProfile { entity_id: eid, profile_json }.insert(db).await?
			};
			Ok(Some(encode_response(fmt, &json!({ "entityId": row.entity_id.to_string(), "profileJson": row.profile_json }))))
		}
		("tax", "getReport") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let (entity, _) = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let start_year = v.get("startYear").and_then(Value::as_i64).map(|x| x as i32).unwrap_or_else(|| Utc::now().year());
			let (profile_row, txs) = tokio::try_join!(
				TaxProfile::query().filter(|t| t.entity_id.eq(eid)).first(db),
				Transaction::query().filter(|t| t.entity_id.eq(eid)).all(db),
			)?;
			let mut cfg: TaxProfileConfig = profile_row
				.and_then(|r| serde_json::from_str(&r.profile_json).ok())
				.unwrap_or_default();
			cfg.jurisdiction = entity.country_code.clone();
			cfg.entity_kind = entity.kind.clone();

			let mut totals = TaxCategoryTotals::default();
			let tx_ids: Vec<openbudget_db::Id<Transaction>> = txs.iter().map(|t| t.id).collect();
			for chunk in tx_ids.chunks(500) {
				let lines = TransactionLine::query().filter(|l| l.transaction_id.in_list(chunk.to_vec())).all(db).await?;
				for l in lines {
					match l.tax_category_code.as_deref() {
						Some(c) if c.contains("employment") || c.contains("salary") => totals.employment_income_minor += l.base_amount_minor.max(0),
						Some(c) if c.contains("revenue") || c.contains("turnover") || c.contains("income") => totals.self_employment_income_minor += l.base_amount_minor.max(0),
						Some(c) if c.contains("expense") => totals.self_employment_expenses_minor += l.base_amount_minor.abs(),
						Some(c) if c.contains("interest") => totals.savings_interest_minor += l.base_amount_minor.max(0),
						Some(c) if c.contains("dividend") => totals.dividend_income_minor += l.base_amount_minor.max(0),
						Some(c) if c.contains("pension") => totals.pension_contributions_minor += l.base_amount_minor.abs(),
						Some(c) if c.contains("rent") => totals.annual_rent_paid_minor += l.base_amount_minor.abs(),
						Some(c) if c.contains("tax_paid") => totals.tax_already_paid_minor += l.base_amount_minor.abs(),
						None => totals.uncategorized_count += 1,
						_ => {}
					}
				}
			}
			let report = compute_tax_report(&cfg, &entity.base_currency_code, start_year, &totals);
			Ok(Some(encode_response(fmt, &report)))
		}
		// ---- WALLETS ----
		("wallet", "list") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Viewer).await?;
			let rows = Wallet::query().filter(|w| w.entity_id.eq(eid)).all(db).await?;
			let out: Vec<Value> = rows
				.into_iter()
				.map(|w| json!({"id": w.id.to_string(), "entityId": w.entity_id.to_string(), "accountId": w.account_id.to_string(), "network": w.network, "address": w.address, "label": w.label, "syncStatus": w.sync_status}))
				.collect();
			Ok(Some(encode_response(fmt, &out)))
		}
		("wallet", "connect" | "create") => {
			let eid = parse_id::<Entity>(v.get("entityId").and_then(Value::as_str).unwrap_or(""), "entityId")?;
			let aid = parse_id::<Account>(v.get("accountId").and_then(Value::as_str).unwrap_or(""), "accountId")?;
			let _ = state.require_entity(user_id, eid, RoleLevel::Editor).await?;
			let w = NewWallet {
				entity_id: eid,
				account_id: aid,
				network: v.get("network").and_then(Value::as_str).unwrap_or("solanaMainnet").to_owned(),
				address: v.get("address").and_then(Value::as_str).unwrap_or("").trim().to_owned(),
				scan_networks: None,
				descriptor_ciphertext: None,
				descriptor_nonce: None,
				label: v.get("label").and_then(Value::as_str).map(str::to_owned),
				last_signature: None,
				sync_status: "synced".into(),
				last_synced_at: Some(leptoskit_db::now()),
				last_sync_error: None,
			}
			.insert(db)
			.await?;
			Ok(Some(encode_response(fmt, &json!({"id": w.id.to_string(), "address": w.address, "network": w.network}))))
		}
		("wallet", "preview") => {
			let network = v.get("network").and_then(Value::as_str).unwrap_or("solanaMainnet");
			Ok(Some(encode_response(fmt, &json!({"network": network, "networks": [{"network": network, "holdingCount": 0, "totalValueMinor": 0}]}))))
		}
		("wallet", "sync") => {
			let wid = parse_id::<Wallet>(v.get("walletId").and_then(Value::as_str).unwrap_or(""), "walletId")?;
			let mut w = Wallet::query().filter(|x| x.id.eq(wid)).one(db).await?;
			let _ = state.require_entity(user_id, w.entity_id, RoleLevel::Editor).await?;
			w.sync_status = "synced".into();
			w.last_synced_at = Some(leptoskit_db::now());
			w.save(db).await?;
			Ok(Some(encode_response(fmt, &json!({"walletId": wid.to_string(), "insertedTransactions": 0}))))
		}
		("wallet", "listHoldings") => {
			let wid = parse_id::<Wallet>(v.get("walletId").and_then(Value::as_str).unwrap_or(""), "walletId")?;
			let w = Wallet::query().filter(|x| x.id.eq(wid)).one(db).await?;
			let _ = state.require_entity(user_id, w.entity_id, RoleLevel::Viewer).await?;
			let holdings = WalletHolding::query().filter(|h| h.wallet_id.eq(wid)).all(db).await?;
			let out: Vec<Value> = holdings
				.into_iter()
				.map(|h| json!({"id": h.id.to_string(), "walletId": wid.to_string(), "network": h.network, "assetId": h.asset_id, "symbol": h.symbol, "name": h.name, "decimals": h.decimals, "quantityRaw": h.quantity_raw, "valueMinor": h.value_minor}))
				.collect();
			Ok(Some(encode_response(fmt, &out)))
		}
		("wallet", "listNetworkStates") => {
			let wid = parse_id::<Wallet>(v.get("walletId").and_then(Value::as_str).unwrap_or(""), "walletId")?;
			let w = Wallet::query().filter(|x| x.id.eq(wid)).one(db).await?;
			let _ = state.require_entity(user_id, w.entity_id, RoleLevel::Viewer).await?;
			let states = WalletNetworkState::query().filter(|s| s.wallet_id.eq(wid)).all(db).await?;
			let out: Vec<Value> = states
				.into_iter()
				.map(|s| json!({"id": s.id.to_string(), "walletId": wid.to_string(), "network": s.network, "lastReadAt": s.last_read_at.map(|t| t.to_rfc3339()), "lastError": s.last_error}))
				.collect();
			Ok(Some(encode_response(fmt, &out)))
		}
		("wallet", "disconnect") => {
			let wid = parse_id::<Wallet>(v.get("walletId").and_then(Value::as_str).unwrap_or(""), "walletId")?;
			let w = Wallet::query().filter(|x| x.id.eq(wid)).one(db).await?;
			let _ = state.require_entity(user_id, w.entity_id, RoleLevel::Editor).await?;
			w.destroy(db).await?;
			Ok(Some(encode_response(fmt, &json!({ "ok": true }))))
		}
		// ---- INSTITUTIONS ----
		("institution", "search" | "list") => {
			let q = v.get("query").and_then(Value::as_str).unwrap_or("").to_lowercase();
			let rows = Institution::query().order_by(|i| i.name.asc()).limit(100).all(db).await?;
			let out: Vec<Value> = rows
				.into_iter()
				.filter(|i| q.is_empty() || i.name.to_lowercase().contains(&q))
				.map(|i| json!({"id": i.id.to_string(), "slug": i.slug, "name": i.name, "website": i.website, "isDigitalBank": i.is_digital_bank}))
				.collect();
			Ok(Some(encode_response(fmt, &out)))
		}
		_ => Ok(None),
	}
}
