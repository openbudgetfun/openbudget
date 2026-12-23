//! A household with eight months behind it, for the real model to talk about.
//! Its dates follow today, because some of the guide's tools read the clock.

use chrono::Datelike;
use chrono::Days;
use chrono::Months;
use chrono::NaiveDate;

use super::*;

/// The months before this one with something in them.
const PAST: u32 = 7;

/// Each group with its envelopes: the name and what it is given each month.
const PLAN: &[(&str, &[(&str, i64)])] = &[
	(
		"Home",
		&[("Rent", 95_000), ("Groceries", 34_000), ("Bills", 16_000)],
	),
	(
		"Everyday",
		&[
			("Eating out", 9_000),
			("Transport", 7_000),
			("Clothes", 4_000),
		],
	),
	("Later", &[("Holiday", 15_000), ("Emergency fund", 20_000)]),
];

/// What happens each month: the day, the account, the amount, who with and
/// the envelope.
const EACH_MONTH: &[(u32, &str, i64, &str, Option<&str>)] = &[
	(1, "Current", 268_000, "Acme Ltd", None),
	(1, "Current", -95_000, "Landlord", Some("Rent")),
	(2, "Current", -6_240, "Corner shop", Some("Groceries")),
	(3, "Card", -1_099, "Streamly", Some("Bills")),
	(4, "Card", -4_310, "Tapas bar", Some("Eating out")),
	(5, "Card", -7_120, "Supermarket", Some("Groceries")),
	(7, "Current", -8_800, "Energy Co", Some("Bills")),
	(8, "Card", -3_650, "Rail card", Some("Transport")),
	(9, "Card", -5_230, "Pizza place", Some("Eating out")),
	(11, "Card", -9_105, "Supermarket", Some("Groceries")),
	(12, "Card", -6_400, "Shoe shop", Some("Clothes")),
	(13, "Card", -380, "Coffee stand", Some("Eating out")),
	(16, "Current", -3_780, "Corner shop", Some("Groceries")),
	(18, "Card", -2_200, "Bus pass", Some("Transport")),
	(21, "Card", -8_460, "Supermarket", Some("Groceries")),
	(24, "Current", -2_900, "Phone Co", Some("Bills")),
	(26, "Card", -3_300, "Curry house", Some("Eating out")),
];

impl Home {
	/// The household, with one more payment to `payee` when there is one.
	pub(super) async fn lived_in(self, payee: Option<&str>) -> Self {
		let mut home = self;
		let budget = home.budget();
		clock::pin(&home.world.state, None);
		let today = chrono::Utc::now().date_naive();
		let first = today.with_day(1).unwrap();
		let start = first - Months::new(PAST);
		for (name, kind, on_budget, opening) in [
			("Current", "checking", true, 180_000),
			("Card", "creditCard", true, 0),
			("Rainy day", "savings", true, 120_000),
			("Car loan", "loan", false, -420_000),
		] {
			let args = json!({
				"entityId": budget, "name": name, "kind": kind, "currencyCode": "GBP", "onBudget": on_budget,
				"openingBalanceMinor": opening, "openingDate": start.to_string(),
			});
			let account = home.ok("/account/create", args).await;
			home.keep(name, &account);
		}
		for (group, envelopes) in PLAN {
			let args = json!({"entityId": budget, "name": group});
			let category = home.ok("/category/create", args).await;
			for (name, _) in *envelopes {
				let args = json!({"entityId": budget, "categoryId": category["id"], "name": name});
				let envelope = home.ok("/envelope/create", args).await;
				home.keep(name, &envelope);
			}
		}
		let plan: Vec<(&str, i64)> = PLAN
			.iter()
			.flat_map(|(_, envelopes)| envelopes.iter().copied())
			.collect();
		for back in (0..=PAST).rev() {
			let month = first - Months::new(back);
			home.assign(month.year() * 100 + month.month().cast_signed(), &plan)
				.await;
			for (day, account, amount, payee, envelope) in EACH_MONTH {
				let date = month + Days::new(u64::from(day - 1));
				// Prices creep up, so there is a change to find.
				let amount = amount + amount / 60 * i64::from(PAST - back) * i64::from(*amount < 0);
				home.spend_by(today, account, date, amount, payee, *envelope)
					.await;
			}
		}
		// Always something over, something loose and something new, whatever
		// day of the month it is.
		home.spend_by(
			today,
			"Card",
			today,
			-11_250,
			"Winter coats",
			Some("Clothes"),
		)
		.await;
		for (back, payee) in [
			(0, "Market stall"),
			(1, "SQ *8841 LONDON"),
			(3, "Parcel desk"),
		] {
			let date = today - Days::new(back);
			home.spend_by(today, "Card", date, -1_840, payee, None)
				.await;
		}
		if let Some(payee) = payee {
			home.spend_by(today, "Card", today, -1_200, payee, Some("Eating out"))
				.await;
		}
		for (account, text, amount, after) in [
			("Current", "Rent", -95_000, 9),
			("Current", "Energy Co", -8_800, 4),
			("Card", "Streamly", -1_099, 12),
			("Current", "Pay from Acme Ltd", 268_000, 9),
			("Current", "Phone Co", -2_900, 20),
		] {
			let next = today + Days::new(after);
			let args = json!({
				"accountId": home.id(account), "description": text, "amountMinor": amount, "frequency": "monthly",
				"nextDate": next.to_string(),
			});
			home.ok("/recurringTransaction/create", args).await;
		}
		for (envelope, kind, amount, target) in [
			(
				"Holiday",
				"targetByDate",
				180_000,
				Some(today + Months::new(6)),
			),
			("Emergency fund", "targetBalance", 300_000, None),
			("Groceries", "monthlyFunding", 36_000, None),
		] {
			let args = json!({
				"envelopeId": home.id(envelope), "kind": kind, "amountMinor": amount,
				"targetDate": target.map(|day| day.to_string()),
			});
			home.ok("/envelopeGoal/upsert", args).await;
		}
		home
	}

	/// [`Home::spend`] on a day that has come.
	async fn spend_by(
		&self,
		today: NaiveDate,
		account: &str,
		date: NaiveDate,
		amount: i64,
		payee: &str,
		envelope: Option<&str>,
	) {
		if date <= today {
			self.spend(account, &date.to_string(), amount, payee, envelope)
				.await;
		}
	}
}
