//! UK fines and fees: fee text classification and the fines-and-fees savings
//! review. A tracked notice's dates and stages are worked out with its other
//! facts in the server's `api/planning/notices.rs`.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use chrono::NaiveDate;
use serde::Deserialize;
use serde::Serialize;

/// 50% council PCN reduced share (5000 bps).
const PCN_REDUCED_BPS: i64 = 5_000;
/// 60% private parking reduced share (40% off within 14 days).
const PRIVATE_REDUCED_BPS: i64 = 6_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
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

impl NoticeKind {
	pub fn parse(s: &str) -> Self {
		match s {
			"councilPcn" | "council_pcn" => Self::CouncilPcn,
			"privateParkingCharge" | "private_parking_charge" => Self::PrivateParkingCharge,
			"speedingNotice" | "speeding_notice" => Self::SpeedingNotice,
			"fixedPenalty" | "fixed_penalty" => Self::FixedPenalty,
			"courtFine" | "court_fine" => Self::CourtFine,
			"latePaymentFee" | "late_payment_fee" => Self::LatePaymentFee,
			"overdraftCharge" | "overdraft_charge" => Self::OverdraftCharge,
			"bankCharge" | "bank_charge" => Self::BankCharge,
			_ => Self::Other,
		}
	}

	pub const fn as_camel(self) -> &'static str {
		match self {
			Self::CouncilPcn => "councilPcn",
			Self::PrivateParkingCharge => "privateParkingCharge",
			Self::SpeedingNotice => "speedingNotice",
			Self::FixedPenalty => "fixedPenalty",
			Self::CourtFine => "courtFine",
			Self::LatePaymentFee => "latePaymentFee",
			Self::OverdraftCharge => "overdraftCharge",
			Self::BankCharge => "bankCharge",
			Self::Other => "other",
		}
	}
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NoticeStatus {
	Open,
	Challenged,
	Paid,
	Cancelled,
	Closed,
}

impl NoticeStatus {
	pub fn parse(s: &str) -> Self {
		match s {
			"challenged" => Self::Challenged,
			"paid" => Self::Paid,
			"cancelled" => Self::Cancelled,
			"closed" => Self::Closed,
			_ => Self::Open,
		}
	}
}

const FEE_KINDS: [NoticeKind; 7] = [
	NoticeKind::PrivateParkingCharge,
	NoticeKind::CouncilPcn,
	NoticeKind::FixedPenalty,
	NoticeKind::CourtFine,
	NoticeKind::OverdraftCharge,
	NoticeKind::LatePaymentFee,
	NoticeKind::BankCharge,
];

const FEE_PATTERN_STRS: [&str; 7] = [
	r"parking ?eye|euro ?car ?parks|horizon parking|smart parking|parking control management|\bukpc\b|uk parking control|excel parking|civil enforcement ltd|vehicle control services|premier park|met parking|highview parking|now parking|\bapcoa\b.*charge|parking charge notice|private parking",
	r"\bpcns?\b|penalty charge|parking (fine|penalty|services)|bus lane|traffic enforcement|moving traffic|congestion charge|\bulez\b|low emission|dart ?charge|london tribunals|council.*parking|parking.*council",
	r"fixed penalty|\bfpn\b|speeding|speed awareness|\bndors\b|penaltynotice|police.*penalty",
	r"\bhmcts\b|magistrates|court fine|courts? service",
	r"overdraft|\bo/?d (interest|fee|charge)|unarranged",
	r"late (payment )?(fee|charge)|late payment|default (fee|charge)|missed payment|over ?limit (fee|charge)",
	r"(refused|unpaid|returned|bounced) (payment|item|transaction|direct debit|dd)s? (fee|charge)|(paid|unpaid) item (fee|charge)|returned (direct debit|dd|cheque)",
];

static FEE_PATTERN_SET: LazyLock<regex::bytes::RegexSet> = LazyLock::new(|| {
	regex::bytes::RegexSetBuilder::new(FEE_PATTERN_STRS)
		.unicode(false)
		.case_insensitive(true)
		.build()
		.unwrap()
});

#[inline]
fn needs_whitespace_collapse(text: &str) -> bool {
	let mut prev_space = false;
	for &b in text.as_bytes() {
		if b == b' ' {
			if prev_space {
				return true;
			}
			prev_space = true;
		} else if b.is_ascii_whitespace() || b >= 0x80 {
			return true;
		} else {
			prev_space = false;
		}
	}
	false
}

fn collapse_whitespace(text: &str) -> String {
	let mut out = String::with_capacity(text.len());
	let mut in_ws = false;
	for ch in text.chars() {
		if ch.is_whitespace() {
			if !in_ws {
				out.push(' ');
				in_ws = true;
			}
		} else {
			out.push(ch);
			in_ws = false;
		}
	}
	out
}

/// Classifies a transaction description / payee into a fine or fee kind.
#[must_use]
pub fn classify_fee_text(text: &str) -> Option<NoticeKind> {
	if !needs_whitespace_collapse(text) {
		return FEE_PATTERN_SET
			.matches(text.as_bytes())
			.iter()
			.next()
			.map(|idx| FEE_KINDS[idx]);
	}
	let flat = collapse_whitespace(text);
	FEE_PATTERN_SET
		.matches(flat.as_bytes())
		.iter()
		.next()
		.map(|idx| FEE_KINDS[idx])
}

#[must_use]
pub const fn fee_saving_assumption(kind: NoticeKind) -> &'static str {
	match kind {
		NoticeKind::CouncilPcn => {
			"Council penalty charges are halved when paid within 14 days (21 by post). Up to half of each one paid at the full charge."
		}
		NoticeKind::PrivateParkingCharge => {
			"Private parking charges are reduced by 40% when paid within 14 days. Up to 40% of each one paid at the full charge."
		}
		NoticeKind::LatePaymentFee => {
			"A late, missed or over-limit fee is avoided by paying on time, so the whole fee counts."
		}
		NoticeKind::BankCharge => {
			"A refused or unpaid payment fee is avoided by having the money in the account on the day, so the whole fee counts."
		}
		NoticeKind::FixedPenalty => {
			"A fixed penalty is a set amount. Only the 50% added after 28 days unpaid could have been kept, which a payment alone does not show."
		}
		NoticeKind::SpeedingNotice
		| NoticeKind::CourtFine
		| NoticeKind::OverdraftCharge
		| NoticeKind::Other => "No saving can be read from the payments alone.",
	}
}

const fn saving_basis_points(kind: NoticeKind) -> Option<i64> {
	match kind {
		NoticeKind::CouncilPcn => Some(10_000 - PCN_REDUCED_BPS),
		NoticeKind::PrivateParkingCharge => Some(10_000 - PRIVATE_REDUCED_BPS),
		NoticeKind::LatePaymentFee | NoticeKind::BankCharge => Some(10_000),
		_ => None,
	}
}

#[derive(Clone, Debug)]
pub struct FeePayment {
	pub date: NaiveDate,
	pub amount_minor: i64,
	pub currency_code: String,
	pub text: String,
}

#[derive(Clone, Debug)]
pub struct TrackedNotice {
	pub kind: NoticeKind,
	pub status: NoticeStatus,
	pub currency_code: String,
	pub full_amount_minor: i64,
	pub paid_minor: Option<i64>,
	pub issued_on: NaiveDate,
	pub paid_on: Option<NaiveDate>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeeLine {
	pub kind: NoticeKind,
	pub count: usize,
	pub spent_minor: i64,
	pub saving_up_to_minor: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FeeCurrencyReview {
	pub currency_code: String,
	pub lines: Vec<FeeLine>,
	pub spent_minor: i64,
	pub could_have_saved_up_to_minor: i64,
	pub has_saved_minor: i64,
}

impl FeeCurrencyReview {
	#[must_use]
	pub fn monthly_up_to_minor(&self, months: i64) -> i64 {
		if months <= 0 {
			0
		} else {
			self.could_have_saved_up_to_minor / months
		}
	}
}

#[must_use]
pub fn kept_by_notice(notice: &TrackedNotice) -> i64 {
	match notice.status {
		NoticeStatus::Cancelled => notice.full_amount_minor,
		NoticeStatus::Paid => notice
			.paid_minor
			.filter(|&paid| paid < notice.full_amount_minor)
			.map(|paid| notice.full_amount_minor - paid)
			.unwrap_or(0),
		NoticeStatus::Open | NoticeStatus::Challenged | NoticeStatus::Closed => 0,
	}
}

/// Reviews past fine/fee payments and tracked notices in `[from, to]`, strictly
/// grouped by currency (never summing across currencies) and rounding savings down.
#[must_use]
pub fn review_fines_and_fees(
	payments: &[FeePayment],
	notices: &[TrackedNotice],
	from: NaiveDate,
	to: NaiveDate,
) -> Vec<FeeCurrencyReview> {
	let in_window = |d: NaiveDate| d >= from && d <= to;
	let tracked: Vec<&TrackedNotice> = notices
		.iter()
		.filter(|n| in_window(n.paid_on.unwrap_or(n.issued_on)))
		.collect();
	let mut matched = vec![false; tracked.len()];

	struct Acc {
		lines: BTreeMap<NoticeKind, FeeLine>,
		has_saved_minor: i64,
	}
	let mut by_currency: BTreeMap<String, Acc> = BTreeMap::new();

	for payment in payments {
		if payment.amount_minor <= 0 || !in_window(payment.date) {
			continue;
		}
		let Some(kind) = classify_fee_text(&payment.text) else {
			continue;
		};

		let mut matched_idx = None;
		for (idx, notice) in tracked.iter().enumerate() {
			if matched[idx]
				|| notice.currency_code != payment.currency_code
				|| notice.paid_minor != Some(payment.amount_minor)
			{
				continue;
			}
			let days = (payment.date - notice.issued_on).num_days();
			if (0..=120).contains(&days) {
				matched_idx = Some(idx);
				break;
			}
		}
		if let Some(idx) = matched_idx {
			matched[idx] = true;
		}

		let saving = match saving_basis_points(kind) {
			None => None,
			Some(_) if matched_idx.is_some() => Some(0),
			Some(bps) => Some(((i128::from(payment.amount_minor) * i128::from(bps)) / 10_000) as i64),
		};

		let acc = by_currency
			.entry(payment.currency_code.clone())
			.or_insert_with(|| Acc {
				lines: BTreeMap::new(),
				has_saved_minor: 0,
			});
		let line = acc.lines.entry(kind).or_insert_with(|| FeeLine {
			kind,
			count: 0,
			spent_minor: 0,
			saving_up_to_minor: None,
		});
		line.count += 1;
		line.spent_minor += payment.amount_minor;
		if let Some(s) = saving {
			line.saving_up_to_minor = Some(line.saving_up_to_minor.unwrap_or(0) + s);
		}
	}

	for notice in tracked {
		let kept = kept_by_notice(notice);
		if kept > 0 {
			let acc = by_currency
				.entry(notice.currency_code.clone())
				.or_insert_with(|| Acc {
					lines: BTreeMap::new(),
					has_saved_minor: 0,
				});
			acc.has_saved_minor += kept;
		}
	}

	by_currency
		.into_iter()
		.map(|(currency_code, acc)| {
			let lines: Vec<FeeLine> = acc.lines.into_values().collect();
			let spent_minor = lines.iter().map(|l| l.spent_minor).sum();
			let could_have_saved_up_to_minor = lines
				.iter()
				.map(|l| l.saving_up_to_minor.unwrap_or(0))
				.sum();
			FeeCurrencyReview {
				currency_code,
				lines,
				spent_minor,
				could_have_saved_up_to_minor,
				has_saved_minor: acc.has_saved_minor,
			}
		})
		.collect()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn classifies_fees_and_computes_conservative_savings() {
		assert_eq!(
			classify_fee_text("PARKINGEYE LTD"),
			Some(NoticeKind::PrivateParkingCharge)
		);
		assert_eq!(
			classify_fee_text("Late payment fee - Visa"),
			Some(NoticeKind::LatePaymentFee)
		);
		assert_eq!(classify_fee_text("Tesco Express"), None);

		let reviews = review_fines_and_fees(
			&[
				FeePayment {
					date: NaiveDate::from_ymd_opt(2026, 11, 10).unwrap(),
					amount_minor: 10_000,
					currency_code: "GBP".into(),
					text: "ParkingEye".into(),
				},
				FeePayment {
					date: NaiveDate::from_ymd_opt(2026, 11, 15).unwrap(),
					amount_minor: 1_200,
					currency_code: "GBP".into(),
					text: "Late payment fee".into(),
				},
			],
			&[],
			NaiveDate::from_ymd_opt(2026, 9, 1).unwrap(),
			NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
		);
		assert_eq!(reviews.len(), 1);
		assert_eq!(reviews[0].spent_minor, 11_200);
		// 40% of £100 = £40 + 100% of £12 = £12 -> £52 (5200p)
		assert_eq!(reviews[0].could_have_saved_up_to_minor, 5_200);
	}

	#[test]
	fn classifies_collapsed_whitespace_and_respects_priority() {
		assert_eq!(
			classify_fee_text("Late\t payment\n  fee"),
			Some(NoticeKind::LatePaymentFee)
		);
		assert_eq!(
			classify_fee_text("PARKINGEYE\t  council PCN"),
			Some(NoticeKind::PrivateParkingCharge)
		);
		assert_eq!(
			classify_fee_text("TFL ULEZ charge"),
			Some(NoticeKind::CouncilPcn)
		);
		assert_eq!(
			classify_fee_text("Unarranged overdraft interest"),
			Some(NoticeKind::OverdraftCharge)
		);
		assert_eq!(
			classify_fee_text("Unpaid direct debit fee"),
			Some(NoticeKind::BankCharge)
		);
	}
}
