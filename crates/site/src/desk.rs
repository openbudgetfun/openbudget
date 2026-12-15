use leptoskit_web::html::*;
use serde::Serialize;
use serde_json::json;

#[derive(Serialize)]
pub struct Currency {
	code: &'static str,
	symbol: &'static str,
	pub word: &'static str,
	#[serde(skip)]
	name: &'static str,
	step: i32,
	targets: [i32; ENVELOPES.len()],
	start: [i32; ENVELOPES.len()],
}

const ENVELOPES: [(&str, &str, &str); 4] = [
	("groceries", "Groceries", "--height: 0.66; --tilt: -4.0deg"),
	("rent", "Rent", "--height: 1.0; --tilt: 1.0deg"),
	("savings", "Savings", "--height: 0.84; --tilt: 3.0deg"),
	("fun", "Fun", "--height: 0.52; --tilt: -2.0deg"),
];

pub const CURRENCIES: &[Currency] = &[
	Currency {
		code: "USD",
		symbol: "$",
		word: "dollar",
		name: "US dollars",
		step: 50,
		targets: [500, 1350, 900, 250],
		start: [300, 1350, 200, 100],
	},
	Currency {
		code: "GBP",
		symbol: "£",
		word: "pound",
		name: "British pounds",
		step: 50,
		targets: [400, 1150, 850, 200],
		start: [250, 1150, 150, 100],
	},
	Currency {
		code: "EUR",
		symbol: "€",
		word: "euro",
		name: "Euros",
		step: 50,
		targets: [450, 1200, 900, 250],
		start: [300, 1200, 200, 100],
	},
	Currency {
		code: "NGN",
		symbol: "₦",
		word: "naira",
		name: "Nigerian naira",
		step: 5000,
		targets: [180000, 300000, 300000, 70000],
		start: [120000, 300000, 50000, 30000],
	},
];

const HINT: &str = "Drag or tap an envelope to fill it.";
const VALUE_TEXT: &str = "{amount} of {target}";

impl Currency {
	fn format(&self, amount: i32) -> String {
		let mut digits = amount.unsigned_abs().to_string();
		for i in (1..digits.len()).rev().skip(2).step_by(3) {
			digits.insert(i, ',');
		}
		let sign = if amount < 0 { "-" } else { "" };
		format!("{sign}{}{digits}", self.symbol)
	}

	fn ready(&self) -> i32 {
		self.targets.iter().sum::<i32>() - self.start.iter().sum::<i32>()
	}

	fn option(&self) -> HtmlElement {
		label()
			.class("currency")
			.child(
				input()
					.attr("type", "radio")
					.attr("name", "currency")
					.attr("value", self.code)
					.attr("aria-label", self.name)
					.bool_attr("checked", self.code == CURRENCIES[0].code),
			)
			.child(
				span()
					.class("currency-face")
					.attr("aria-hidden", "true")
					.child(span().class("currency-symbol").text(self.symbol))
					.child(span().class("currency-code").text(self.code)),
			)
	}

	fn envelope(&self, index: usize) -> HtmlElement {
		let (id, name, style) = ENVELOPES[index];
		let control = format!("envelope-{id}");
		let amount = self.start[index];
		let target = self.targets[index];
		let fill = f64::from(amount) / f64::from(target);
		li().class("envelope")
			.attr("data-envelope", id)
			.bool_attr("data-sealed", amount == target)
			.attr("style", format!("--fill: {fill:.3}; {style}"))
			.child(
				label()
					.class("envelope-body")
					.attr("for", &control)
					.attr("data-envelope-body", "")
					.child(span().class("envelope-fill"))
					.child(RawHtml::trusted(include_str!("../art/envelope-flap.svg")))
					.child(span().class("envelope-seal")),
			)
			.child(
				input()
					.id(control)
					.class("envelope-input")
					.attr("type", "range")
					.attr("min", "0")
					.attr("max", target.to_string())
					.attr("step", self.step.to_string())
					.attr("value", amount.to_string())
					.attr("aria-label", name)
					.attr(
						"aria-valuetext",
						VALUE_TEXT
							.replace("{amount}", &self.format(amount))
							.replace("{target}", &self.format(target)),
					),
			)
			.child(span().class("envelope-name").text(name))
			.child(
				span()
					.class("envelope-amount")
					.attr("data-amount", "")
					.text(self.format(amount)),
			)
	}
}

pub fn view() -> HtmlElement {
	let currency = &CURRENCIES[0];
	let data = json!({
		"currencies":CURRENCIES,
		"envelopes": ENVELOPES.map(|(id,name,_)|json!({"id":id,"name":name})),
		"messages": {
			"hint":HINT,"left":"{amount} still needs an envelope.",
			"done":"Every {word} is in an envelope.","postmark":"All assigned",
			"sealed":"{name} is full, so it is sealed.","valueText":VALUE_TEXT
		}
	});
	div()
		.class("desk")
		.attr("role", "group")
		.attr("aria-labelledby", "desk-title")
		.attr("data-desk", "")
		.child(
			div()
				.class("desk-sheet")
				.child(
					div()
						.class("desk-head")
						.child(
							p().id("desk-title")
								.class("desk-title")
								.text("This month, in envelopes"),
						)
						.child(
							fieldset()
								.class("currencies")
								.child(legend().class("sr-only").text("Currency"))
								.children(CURRENCIES.iter().map(Currency::option)),
						),
				)
				.child(
					p().class("ready")
						.child(span().class("ready-label").text("Ready to assign"))
						.child(
							HtmlElement::new("output")
								.class("ready-amount")
								.attr("data-ready", "")
								.text(currency.format(currency.ready())),
						),
				)
				.child(
					ul().class("envelopes")
						.children((0..ENVELOPES.len()).map(|index| currency.envelope(index))),
				)
				.child(p().class("desk-status").attr("data-status", "").text(HINT))
				.child(
					p().class("sr-only")
						.attr("data-announce", "")
						.attr("aria-live", "polite"),
				),
		)
		.child(crate::json_script("application/json", data).id("desk-data"))
}

#[test]
fn every_budget_can_be_completed_in_whole_steps() {
	for currency in CURRENCIES {
		assert!(currency.ready() > 0);
		for (start, target) in currency.start.into_iter().zip(currency.targets) {
			assert!((0..=target).contains(&start));
			assert_eq!(start % currency.step, 0);
			assert_eq!(target % currency.step, 0);
		}
	}
	assert_eq!(CURRENCIES[0].format(CURRENCIES[0].ready()), "$1,050");
	assert_eq!(CURRENCIES[3].format(-1250000), "-₦1,250,000");
}
