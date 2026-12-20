//! Tracked fine, penalty and fee notices, and the review of what fines and
//! fees cost.
//!
//! Dates are civil dates encoded at UTC midnight
//! (`YYYY-MM-DDT00:00:00.000Z`). Nothing here pays or submits anything.

use serde::Deserialize;
use serde::Serialize;
use serde_json::json;

use crate::Client;
use crate::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeKind {
	CouncilPcn,
	PrivateParkingCharge,
	SpeedingNotice,
	FixedPenalty,
	CourtFine,
	LatePaymentFee,
	OverdraftCharge,
	BankCharge,
	Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeStatus {
	Open,
	Challenged,
	Paid,
	Cancelled,
	Closed,
}

/// A dated action on a notice. Same-day actions sort in this order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeAction {
	PayReduced,
	Challenge,
	Appeal,
	NameDriver,
	Respond,
	Complain,
	Ombudsman,
	Pay,
}

/// What the notice costs until a date; the last stage has no end.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeStage {
	pub amount_minor: i64,
	pub until: Option<String>,
	/// Whether the amount is a ceiling ("up to").
	#[serde(default)]
	pub up_to: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeDeadline {
	pub action: NoticeAction,
	pub due_on: String,
	/// Whether the date was printed on the letter rather than worked out.
	#[serde(default)]
	pub from_letter: bool,
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notice {
	pub id: Option<String>,
	pub entity_id: String,
	pub kind: NoticeKind,
	pub status: NoticeStatus,
	pub issuer: String,
	pub reference: Option<String>,
	pub currency_code: String,
	pub full_amount_minor: i64,
	pub issued_on: String,
	pub offence_on: Option<String>,
	#[serde(default)]
	pub stages: Vec<NoticeStage>,
	#[serde(default)]
	pub deadlines: Vec<NoticeDeadline>,
	pub appeal_to: Option<String>,
	#[serde(default)]
	pub steps: Option<Vec<String>>,
	pub paid_minor: Option<i64>,
	pub paid_on: Option<String>,
	#[serde(default)]
	pub remind_by_email: bool,
	pub note: Option<String>,
}

/// The facts read from a letter (or typed), before the server fills in the
/// deadlines the letter does not print.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NoticeDraft {
	pub kind: NoticeKind,
	pub issuer: String,
	pub reference: Option<String>,
	pub currency_code: String,
	pub full_amount_minor: i64,
	pub reduced_amount_minor: Option<i64>,
	pub issued_on: String,
	pub offence_on: Option<String>,
	pub by_post: bool,
	pub stages: Vec<NoticeStage>,
	pub deadlines: Vec<NoticeDeadline>,
	pub appeal_to: Option<String>,
	pub steps: Option<Vec<String>>,
	pub remind_by_email: bool,
	pub note: Option<String>,
}

/// What happened to a notice. Unset fields are left as they are.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct UpdateNotice {
	pub status: Option<NoticeStatus>,
	pub paid_minor: Option<i64>,
	pub paid_on: Option<String>,
	pub remind_by_email: Option<bool>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FineReviewLine {
	pub kind: NoticeKind,
	pub count: i64,
	pub spent_minor: i64,
	pub assumption: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FineReviewCurrency {
	pub currency_code: String,
	pub spent_minor: i64,
	pub could_have_saved_up_to_minor: i64,
	pub has_saved_minor: i64,
	pub monthly_up_to_minor: i64,
	#[serde(default)]
	pub lines: Vec<FineReviewLine>,
}

/// What fines and fees cost over a window, per currency, never summed
/// across currencies.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FineReview {
	pub from: String,
	pub to: String,
	pub months: i64,
	#[serde(default)]
	pub currencies: Vec<FineReviewCurrency>,
	#[serde(default)]
	pub assumptions: Vec<String>,
}

impl Client {
	pub async fn set_notice_note(
		&self,
		token: &str,
		notice_id: &str,
		note: Option<&str>,
	) -> Result<Notice, Error> {
		self.call(
			"notice",
			"update",
			&json!({"noticeId":notice_id,"note":note,"clearNote":note.is_none()}),
			Some(token),
		)
		.await
	}

	/// Open and challenged notices, soonest deadline first; with
	/// `include_closed`, the rest after them.
	pub async fn list_notices(
		&self,
		token: &str,
		entity_id: &str,
		include_closed: bool,
	) -> Result<Vec<Notice>, Error> {
		self.call(
			"notice",
			"list",
			&json!({"entityId": entity_id, "includeClosed": include_closed}),
			Some(token),
		)
		.await
	}

	pub async fn create_notice(
		&self,
		token: &str,
		entity_id: &str,
		draft: &NoticeDraft,
	) -> Result<Notice, Error> {
		self.call(
			"notice",
			"create",
			&json!({"entityId": entity_id, "draft": draft}),
			Some(token),
		)
		.await
	}

	pub async fn update_notice(
		&self,
		token: &str,
		notice_id: &str,
		update: &UpdateNotice,
	) -> Result<Notice, Error> {
		self.call(
			"notice",
			"update",
			&json!({
				"noticeId": notice_id,
				"status": update.status,
				"paidMinor": update.paid_minor,
				"paidOn": update.paid_on,
				"remindByEmail": update.remind_by_email,
			}),
			Some(token),
		)
		.await
	}

	pub async fn delete_notice(&self, token: &str, notice_id: &str) -> Result<Notice, Error> {
		self.call(
			"notice",
			"delete",
			&json!({"noticeId": notice_id}),
			Some(token),
		)
		.await
	}

	/// What fines and fees cost over the last `months` months.
	pub async fn review_fines_and_fees(
		&self,
		token: &str,
		entity_id: &str,
		months: i64,
	) -> Result<FineReview, Error> {
		self.call(
			"notice",
			"review",
			&json!({"entityId": entity_id, "months": months}),
			Some(token),
		)
		.await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn notices_use_camel_case_and_civil_dates() {
		let notice: Notice = serde_json::from_str(
			r#"{"id":"n1","entityId":"e1","kind":"councilPcn","status":"open","issuer":"Hackney","reference":"HK1","currencyCode":"GBP","fullAmountMinor":8000,"issuedOn":"2026-12-01T00:00:00.000Z","stages":[{"amountMinor":4000,"until":"2026-12-14T00:00:00.000Z","upTo":false},{"amountMinor":8000}],"deadlines":[{"action":"payReduced","dueOn":"2026-12-14T00:00:00.000Z","fromLetter":true}],"steps":["Pay online."],"remindByEmail":true}"#,
		)
		.unwrap();
		assert_eq!(notice.kind, NoticeKind::CouncilPcn);
		assert_eq!(notice.stages[1].until, None);
		assert_eq!(notice.deadlines[0].action, NoticeAction::PayReduced);
		assert_eq!(
			notice.steps.as_deref(),
			Some(&["Pay online.".to_owned()][..])
		);

		let draft = NoticeDraft {
			kind: NoticeKind::SpeedingNotice,
			issuer: "Police".into(),
			reference: None,
			currency_code: "GBP".into(),
			full_amount_minor: 0,
			reduced_amount_minor: None,
			issued_on: "2026-12-01T00:00:00.000Z".into(),
			offence_on: None,
			by_post: true,
			stages: Vec::new(),
			deadlines: vec![NoticeDeadline {
				action: NoticeAction::NameDriver,
				due_on: "2026-12-28T00:00:00.000Z".into(),
				from_letter: true,
			}],
			appeal_to: None,
			steps: None,
			remind_by_email: true,
			note: None,
		};
		let wire = serde_json::to_value(&draft).unwrap();
		assert_eq!(wire["kind"], "speedingNotice");
		assert_eq!(wire["deadlines"][0]["action"], "nameDriver");
		assert_eq!(wire["byPost"], true);
	}

	#[test]
	fn a_review_keeps_each_currency_apart() {
		let review: FineReview = serde_json::from_str(
			r#"{"from":"2025-12-07T00:00:00.000Z","to":"2026-12-06T00:00:00.000Z","months":12,"currencies":[{"currencyCode":"GBP","spentMinor":24500,"couldHaveSavedUpToMinor":7000,"hasSavedMinor":4000,"monthlyUpToMinor":583,"lines":[{"kind":"councilPcn","count":2,"spentMinor":14000,"savingUpToMinor":7000,"assumption":"Half off."}]},{"currencyCode":"EUR","spentMinor":1200,"couldHaveSavedUpToMinor":0,"hasSavedMinor":0,"monthlyUpToMinor":0,"lines":[]}],"assumptions":["a"],"disclaimerKey":"guidance.general"}"#,
		)
		.unwrap();
		assert_eq!(review.currencies.len(), 2);
		assert_eq!(review.currencies[0].lines[0].spent_minor, 14000);
	}
}
