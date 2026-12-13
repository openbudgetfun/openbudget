use super::*;
use chrono::{Days, Months};
fn advance(v: &mut V) -> Result<()> {
	let d = date(&v["nextDate"])?;
	let next = match text(&v["frequency"])? {
		"daily" => d.checked_add_days(Days::new(1)),
		"weekly" => d.checked_add_days(Days::new(7)),
		"biweekly" => d.checked_add_days(Days::new(14)),
		"monthly" => d.checked_add_months(Months::new(1)),
		"yearly" => d.checked_add_months(Months::new(12)),
		_ => return Err(INVALID),
	}
	.ok_or(INVALID)?;
	v["nextDate"] = format!("{next}T00:00:00.000Z").into();
	if !v["endDate"].is_null() && date(&v["endDate"])? < next {
		v["isActive"] = false.into()
	}
	Ok(())
}
impl Book {
	pub(super) fn recurring(&mut self, m: &str, a: &V) -> Result<V> {
		let k = "recurringTransaction";
		let key = a.get("recurringTransactionId").unwrap_or(&a["recurringId"]);
		if m == "list" {
			return Ok(self.list(k).cloned().collect());
		}
		if m == "get" {
			return self.get(k, key).cloned();
		}
		if m != "countDue" {
			self.editor()?
		}
		match m {
			"countDue" | "postDue" => {
				let zone: chrono_tz::Tz = text(&self.details["timeZone"])?
					.parse()
					.map_err(|_| INVALID)?;
				let today = Utc::now().with_timezone(&zone).date_naive();
				let mut count = 0;
				let schedules: Vec<_> = self.list(k).cloned().collect();
				for mut schedule in schedules {
					let mut changed = false;
					while schedule["isActive"] == true && date(&schedule["nextDate"])? <= today {
						count += 1;
						if count > 1000 {
							return Err(INVALID);
						}
						if m == "postDue" {
							let mut input = schedule.clone();
							input["date"] = schedule["nextDate"].clone();
							let mut t = self.post(&input, "standard", None)?;
							t["recurringTransactionId"] = schedule["id"].clone();
							self.put("transaction", t)?;
							changed = true;
						}
						advance(&mut schedule)?;
					}
					if changed {
						self.put(k, schedule)?;
					}
				}
				Ok(count.into())
			}
			"create" | "update" => {
				let mut v = if m == "create" {
					json!({"accountId":a["accountId"],"isActive":true})
				} else {
					self.get(k, key)?.clone()
				};
				for field in [
					"description",
					"amountMinor",
					"frequency",
					"nextDate",
					"payeeId",
					"envelopeId",
					"memo",
					"endDate",
				] {
					if !a[field].is_null() {
						v[field] = a[field].clone()
					}
				}
				for (field, flag) in [
					("payeeId", "clearPayee"),
					("envelopeId", "clearEnvelope"),
					("endDate", "clearEndDate"),
				] {
					if a[flag] == true {
						v[field] = V::Null
					}
				}
				for (kind, field) in [
					("account", "accountId"),
					("payee", "payeeId"),
					("envelope", "envelopeId"),
				] {
					if field == "accountId" || !v[field].is_null() {
						let parent = self.get(kind, &v[field])?;
						if field == "accountId" && parent["balanceSource"] == "valuations" {
							return Err(CONFLICT);
						}
					}
				}
				name(&v["description"])?;
				if amount(&v["amountMinor"])? == 0
					|| !v["endDate"].is_null() && date(&v["endDate"])? < date(&v["nextDate"])?
				{
					return Err(INVALID);
				}
				advance(&mut v.clone())?;
				self.put(k, v)
			}
			"delete" => self.remove(k, key),
			"skipOccurrence" => {
				let mut schedule = self.get(k, key)?.clone();
				if schedule["isActive"] != true
					|| date(&a["expectedOccurrenceDate"])? != date(&schedule["nextDate"])?
				{
					return Err(CONFLICT);
				}
				advance(&mut schedule)?;
				self.put(k, schedule)
			}
			_ => Err(UNSUPPORTED),
		}
	}
}
