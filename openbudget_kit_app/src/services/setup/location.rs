//! Servable country defaults from the earlier country catalogue. Columns are
//! code, name, currencies, zones, personal and company ends (MM-DD), aliases.
use chrono::Datelike;
use chrono::NaiveDate;
use leptoskit::prelude::*;
use openbudget_api::EntityKind;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::CurrencyOf;
use super::SetupDraft;
use super::SetupMemory;
use crate::components::calm;
use crate::components::sketch::labeled_editor;
use crate::remember_keyed;

#[derive(Clone, Copy)]
pub(super) struct Country {
	pub(super) code: &'static str,
	name: &'static str,
	currencies: &'static str,
	pub(super) zones: &'static str,
	personal: &'static str,
	company: &'static str,
	aliases: &'static str,
}

impl Country {
	/// Whether its name, code or other name holds `query`, in lower case.
	fn holds(self, query: &str) -> bool {
		format!("{} {} {}", self.name, self.code, self.aliases)
			.to_lowercase()
			.contains(query)
	}
}

pub(super) fn countries() -> impl Iterator<Item = Country> {
	include_str!("countries.tsv").lines().map(|line| {
		let mut fields = line.split('\t');
		let mut next = || fields.next().expect("country column");
		Country {
			code: next(),
			name: next(),
			currencies: next(),
			zones: next(),
			personal: next(),
			company: next(),
			aliases: fields.next().unwrap_or_default(),
		}
	})
}

/// The country with this ISO code, in any case, when OpenBudget serves it.
pub(super) fn find(code: &str) -> Option<Country> {
	countries().find(|c| c.code.eq_ignore_ascii_case(code.trim()))
}

/// The English name of the country with this ISO code, or the code itself.
pub(crate) fn country_name(code: &str) -> String {
	find(code).map_or_else(|| code.trim().to_ascii_uppercase(), |c| c.name.to_owned())
}

/// Every served country whose name, code or other name holds `query`, the
/// ones with tax rules built in first, as code and name.
pub(crate) fn matching(query: &str) -> Vec<(&'static str, &'static str)> {
	let query = query.trim().to_lowercase();
	countries()
		.filter(|c| c.holds(&query))
		.map(|c| (c.code, c.name))
		.collect()
}

/// The time zones a budget in `country` can keep, as at setup, with
/// `current` kept first when the catalogue does not list it.
pub(crate) fn zones_for(country: &str, current: &str) -> Vec<String> {
	let mut zones: Vec<String> = find(country)
		.map_or("UTC", |c| c.zones)
		.split(',')
		.filter(|zone| !zone.is_empty())
		.map(str::to_owned)
		.collect();
	if !zones.iter().any(|zone| zone == "UTC") {
		zones.push("UTC".to_owned());
	}
	if !zones.iter().any(|zone| zone == current) {
		zones.insert(0, current.to_owned());
	}
	zones
}

impl SetupDraft {
	fn location(&self) -> Option<Country> {
		find(&self.country)
	}
	pub(super) fn select(&mut self, c: Country) {
		self.country = c.code.into();
		self.currency = c
			.currencies
			.split(',')
			.find(|code| openbudget_money::currency_for_code(code).is_some())
			.unwrap_or("USD")
			.into();
		if !self.own_zone {
			self.zone = c.zones.split(',').next().unwrap_or("UTC").into();
		}
		self.year_end = None;
	}
	pub(crate) fn fiscal_end(&self) -> Option<(i32, i32)> {
		let c = self.location()?;
		let end = if self.kind == EntityKind::Company {
			self.year_end.as_deref().unwrap_or(c.company)
		} else {
			c.personal
		};
		let (month, day) = if end.is_empty() && self.year_end.is_none() {
			("12", "31")
		} else {
			end.split_once('-')?
		};
		let date = NaiveDate::from_ymd_opt(2000, month.parse().ok()?, day.parse().ok()?)?;
		Some((date.month() as i32, date.day() as i32))
	}
}

#[derive(Clone, Copy, PartialEq)]
enum Pick {
	Currency(CurrencyOf),
	Zone,
}

/// A search for each of `picks`, one open at a time.
fn finders(
	memory: &SetupMemory,
	draft: &SetupDraft,
	key: &'static str,
	picks: &[(Pick, &str)],
) -> Element {
	let active = remember_keyed(&(key, "pick"), || None::<Pick>);
	let query = remember_keyed(&(key, "query"), String::new);
	let mut panel = View().class("gap-2");
	let selected = draft.location();
	for &(pick, label) in picks {
		let open = active.get() == Some(pick);
		panel = panel.child(calm::action(label).aria_expanded(open).on_press(move || {
			active.set((!open).then_some(pick));
			query.set(String::new());
		}));
		if !open {
			continue;
		}
		panel = panel.child(labeled_editor(
			label,
			TextInput()
				.value(query.get())
				.on_change(move |s| query.set(s.to_owned())),
			44,
		));
		let q = query.get().trim().to_lowercase();
		let mut results = vec![];
		let mut row = |name: &str, code: &'static str, aliases: &str| {
			if !format!("{name} {code} {aliases}")
				.to_lowercase()
				.contains(&q)
			{
				return;
			}
			let memory = memory.clone();
			results.push(calm::action(name.to_owned()).on_press(move || {
				memory.edit(|d| {
					match pick {
						Pick::Currency(of) => d.set_currency(of, code.into()),
						Pick::Zone => d.zone = code.into(),
					}
				});
				active.set(None);
			}));
		};
		match pick {
			Pick::Currency(_) => {
				for c in openbudget_money::CURRENCIES {
					row(c.display_name, c.code, c.symbol);
				}
			}
			Pick::Zone => {
				for zone in selected.map_or("UTC", |c| c.zones).split(',') {
					row(zone, zone, "");
				}
			}
		}
		let count = results.len();
		panel = panel.child(Text(if count == 0 {
			En.prefs_empty().to_owned()
		} else {
			format!("{count} {}", En.prefs_results())
		}));
		panel = panel.child(ScrollView().class("max-h-64").children(results));
	}
	panel
}

/// Finding the budget's time zone, then its year.
pub(crate) fn picker(memory: &SetupMemory, draft: &SetupDraft) -> Element {
	let picks = [(Pick::Zone, En.prefs_zone())];
	let mut panel = finders(memory, draft, "location", &picks);
	let selected = draft.location();
	if let Some(c) = selected {
		if draft.kind == EntityKind::Company {
			let memory = memory.clone();
			panel = panel.child(labeled_editor(
				En.prefs_year(),
				TextInput()
					.value(
						draft
							.year_end
							.clone()
							.unwrap_or_else(|| c.company.to_owned()),
					)
					.placeholder(En.prefs_month_day())
					.on_change(move |s| memory.edit(|d| d.year_end = Some(s.to_owned()))),
				45,
			));
		} else if !c.personal.is_empty()
			&& let Some((m, d)) = draft.fiscal_end()
		{
			let end = NaiveDate::from_ymd_opt(2001, m as u32, d as u32).unwrap();
			panel = panel.child(
				Text(format!(
					"{} · {} – {}",
					En.prefs_start(),
					end.succ_opt().unwrap().format("%b %-d"),
					end.format("%b %-d")
				))
				.test_id("setup-tax-year"),
			);
		}
	}
	panel
}

/// Finding any currency, for the budget or for its first account.
pub(crate) fn currency_picker(memory: &SetupMemory, draft: &SetupDraft, of: CurrencyOf) -> Element {
	let key = match of {
		CurrencyOf::Budget => "main currency",
		CurrencyOf::Account => "account currency",
	};
	finders(
		memory,
		draft,
		key,
		&[(Pick::Currency(of), En.prefs_currency())],
	)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::routes::Create;
	use crate::test_api::*;
	use leptoskit_router::Routable as _;
	use leptoskit_testing::Finder;
	use leptoskit_testing::WidgetTester;
	use openbudget_api::TaxCountryAnswer;
	use tokio::task::LocalSet;

	async fn open() -> (Fixture, WidgetTester) {
		let api = Fixture::new().await;
		let (mut t, _) = mount(api.session.clone(), Create::new());
		resize(&mut t, 390., 3200.);
		press(&mut t, &button("Time zone and tax year")).await;
		t.pump();
		(api, t)
	}

	/// As [`open`], on a native host, which names no time zone.
	async fn open_without_hints() -> (Fixture, WidgetTester) {
		crate::services::setup::HOST_ZONE.set(None);
		open().await
	}

	/// Answers where tax is paid with one country, found by `query`, in place
	/// of the one chosen so far.
	async fn pay_tax_in(t: &mut WidgetTester, query: &str, name: &str) {
		let change = button("Change country");
		let first = button("Choose a country");
		let open = if t.find(&change).is_ok() { change } else { first };
		press(t, &open).await;
		t.pump();
		find_country(t, query);
		press(t, &button(name)).await;
		t.pump();
	}

	fn find_country(t: &mut WidgetTester, query: &str) {
		t.enter_text(
			&Finder::aria_role(leptoskit::native::Role::TextBox, "Find a country"),
			query,
		)
		.unwrap();
		t.pump();
	}

	async fn open_other_currency(t: &mut WidgetTester) {
		press(t, &button("Other currency")).await;
		t.pump();
	}

	/// Goes on to the money step, answering where tax is paid with the country
	/// offered when nothing has been said.
	async fn on_to_money(t: &mut WidgetTester) {
		let hint = Finder::test_id("tax-country-hint");
		if t.find(&hint).is_ok() {
			press(t, &hint).await;
			t.pump();
		}
		press(t, &button("Continue")).await;
		t.pump();
		t.find(&Finder::aria_role(
			leptoskit::native::Role::Heading,
			"Your money today",
		))
		.unwrap();
	}

	fn currency(name: &str) -> Finder {
		Finder::aria_role(leptoskit::native::Role::Radio, name)
	}

	async fn search(t: &mut WidgetTester, which: &str, query: &str) {
		press(t, &button(which)).await;
		t.pump();
		t.enter_text(
			&Finder::aria_role(leptoskit::native::Role::TextBox, which),
			query,
		)
		.unwrap();
		t.pump();
	}

	#[tokio::test]
	async fn only_servable_countries_and_packs_lead_the_list() {
		LocalSet::new()
			.run_until(async {
				let (_api, mut t) = open_without_hints().await;
				press(&mut t, &button("Choose a country")).await;
				t.pump();
				t.find(&Finder::text(format!("{} results", countries().count())))
					.unwrap();
				t.find(&Finder::text("With tax rules built in")).unwrap();
				let all = t.find(&Finder::text("All countries")).unwrap().frame.y;
				for country in ["Germany", "Nigeria", "United Kingdom", "United States"] {
					assert!(t.find(&button(country)).unwrap().frame.y < all);
				}
				find_country(&mut t, "russia");
				absent(&t, &button("Russia"));
				absent(&t, &button("RU"));
				t.find(&Finder::text("Nothing matches.")).unwrap();
			})
			.await;
	}

	#[tokio::test]
	async fn country_code_and_alias_search() {
		LocalSet::new()
			.run_until(async {
				let (_api, mut t) = open_without_hints().await;
				press(&mut t, &button("Choose a country")).await;
				t.pump();
				for (query, name) in [
					("KE", "Kenya"),
					("uk", "United Kingdom"),
					("ivory coast", "Côte d’Ivoire"),
				] {
					find_country(&mut t, query);
					t.find(&button(name)).unwrap();
				}
			})
			.await;
	}

	#[tokio::test]
	async fn created_individual_uses_the_selected_country_currency_zone_and_year_end() {
		LocalSet::new()
			.run_until(async {
				for (country, code, currency, zone, month, day) in [
					("United Kingdom", "GB", "GBP", "Europe/London", 4, 5),
					("Kenya", "KE", "KES", "Africa/Nairobi", 12, 31),
					("Kenya", "KE", "USD", "Africa/Nairobi", 12, 31),
					("Nepal", "NP", "NPR", "Asia/Kathmandu", 12, 31),
				] {
					let (mut api, mut t) = open_without_hints().await;
					pay_tax_in(&mut t, country, country).await;
					if currency == "USD" {
						open_other_currency(&mut t).await;
						search(&mut t, "Find a currency", "USD").await;
						press(
							&mut t,
							&button(
								openbudget_money::currency_for_code("USD")
									.unwrap()
									.display_name,
							),
						)
						.await;
					}
					let session = api.session.clone();
					let mut draft = session.setup().draft_untracked().unwrap();
					draft.name = "Family".into();
					let create = tokio::task::spawn_local(async move {
						super::super::make(&session, &draft, super::super::Create::Budget).await
					});
					let request = api.next().await;
					assert_eq!(request.path, "entity/create");
					let mut data = request.body.clone();
					assert_eq!(data["name"], "Family");
					assert_eq!(data["kind"], "individual");
					assert_eq!(data["countryCode"], code);
					assert_eq!(data["taxCountries"], serde_json::json!([{"countryCode": code}]));
					assert_eq!(data["baseCurrencyCode"], currency);
					assert_eq!(data["timeZone"], zone);
					assert_eq!(data["fiscalYearEndMonth"], month);
					assert_eq!(data["fiscalYearEndDay"], day);
					data["id"] = serde_json::json!("home");
					data["ownerId"] = serde_json::json!("test-user");
					data["accountingMode"] = serde_json::json!("envelope");
					request.reply(data);
					assert_eq!(
						create.await.unwrap().ok().flatten().as_deref(),
						Some("home")
					);
					api.quiet().await;
				}
			})
			.await;
	}

	#[tokio::test]
	async fn gb_and_kenya_individual_defaults_and_currency_override() {
		LocalSet::new()
			.run_until(async {
				let (api, mut t) = open().await;
				let draft = || api.session.setup().draft_untracked().unwrap();
				let gb = draft();
				assert_eq!(
					(&*gb.country, &*gb.currency, &*gb.zone, gb.fiscal_end()),
					("GB", "GBP", "Europe/London", Some((4, 5)))
				);
				t.find(&Finder::test_id("setup-tax-year")).unwrap();
				pay_tax_in(&mut t, "kenya", "Kenya").await;
				let ke = draft();
				// The browser said where they are, so paying tax elsewhere
				// does not move their time.
				assert_eq!(
					(&*ke.country, &*ke.currency, &*ke.zone, ke.fiscal_end()),
					("KE", "KES", "Europe/London", Some((12, 31)))
				);
				// The country presets the main currency, shown by its symbol.
				t.find(&currency("Kenyan Shilling (KES), selected"))
					.unwrap();
				t.find(&Finder::text("KES (KSh)")).unwrap();
				open_other_currency(&mut t).await;
				search(&mut t, "Find a currency", "shilling").await;
				let found = |code| {
					button(
						openbudget_money::currency_for_code(code)
							.unwrap()
							.display_name,
					)
				};
				t.find(&found("KES")).unwrap();
				for code in ["KES", "USD"] {
					t.enter_text(
						&Finder::aria_role(leptoskit::native::Role::TextBox, "Find a currency"),
						code,
					)
					.unwrap();
					t.pump();
					t.find(&found(code)).unwrap();
				}
				press(&mut t, &found("USD")).await;
				assert_eq!(draft().country, "KE");
				assert_eq!(draft().currency, "USD");
			})
			.await;
	}

	const TOTALS: &str = "Your totals show in this currency. Each account can have its own.";
	const UNKNOWN: &str = "Choose a currency, or type a code such as GBP, USD or JPY.";

	#[tokio::test]
	async fn a_currency_shows_its_symbol_unless_that_is_only_its_code() {
		LocalSet::new()
			.run_until(async {
				let (api, mut t) = open().await;
				t.find(&Finder::text("GBP (£)")).unwrap();
				t.find(&currency("British Pound (GBP), selected")).unwrap();
				t.find(&Finder::text(TOTALS)).unwrap();
				open_other_currency(&mut t).await;
				for (code, shown, not_shown) in [
					("CHF", "CHF", "CHF (CHF)"),
					("AED", "AED", "AED (AED)"),
					("PLN", "PLN (zł)", "PLN (zł\u{a0})"),
				] {
					let name = openbudget_money::currency_for_code(code)
						.unwrap()
						.display_name;
					search(&mut t, "Find a currency", code).await;
					press(&mut t, &button(name)).await;
					t.pump();
					assert_eq!(
						api.session.setup().draft_untracked().unwrap().currency,
						code
					);
					t.find(&currency(&format!("{name} ({code}), selected")))
						.unwrap();
					t.find(&Finder::text(shown)).unwrap();
					absent(&t, &Finder::text(not_shown));
				}
			})
			.await;
	}

	#[tokio::test]
	async fn an_unknown_code_is_reported_on_the_step_it_was_typed_on() {
		LocalSet::new()
			.run_until(async {
				let api = Fixture::new().await;
				let (mut t, navigation) = mount(api.session.clone(), Create::new());
				resize(&mut t, 390., 3200.);
				let address = || navigation.current().href().as_str().to_owned();
				let code = Finder::label("Currency code");
				open_other_currency(&mut t).await;
				t.enter_text(&code, "ZZZ").unwrap();
				t.pump();
				t.find(&Finder::text("Choose your main currency.")).unwrap();
				absent(&t, &Finder::text(TOTALS));
				absent(&t, &Finder::text(UNKNOWN));
				press(&mut t, &button("Continue")).await;
				t.pump();
				t.find(&Finder::text(UNKNOWN)).unwrap();
				assert_eq!(address(), "/entities/create");
				t.enter_text(&code, "gbp").unwrap();
				t.pump();
				absent(&t, &Finder::text(UNKNOWN));
				on_to_money(&mut t).await;

				open_other_currency(&mut t).await;
				t.enter_text(&code, "ZZZ").unwrap();
				t.pump();
				t.find(&Finder::text("Choose a currency.")).unwrap();
				press(&mut t, &button("Continue")).await;
				t.pump();
				t.find(&Finder::text(UNKNOWN)).unwrap();
				assert_eq!(address(), "/entities/create?step=money");
				// Without the account, only the main currency matters.
				press(&mut t, &button("Skip, add accounts later")).await;
				t.pump();
				assert_eq!(address(), "/entities/create?step=categories");
				let draft = api.session.setup().draft_untracked().unwrap();
				assert!(draft.skip_account);
				assert_eq!(draft.currency, "GBP");
			})
			.await;
	}

	#[tokio::test]
	async fn the_account_follows_the_main_currency_until_it_has_its_own() {
		LocalSet::new()
			.run_until(async {
				let (_api, mut t) = open().await;
				let differs = Finder::text("Your totals still show in EUR (€).");
				press(&mut t, &currency("Euro (EUR)")).await;
				t.pump();
				on_to_money(&mut t).await;
				t.find(&currency("Euro (EUR), selected")).unwrap();
				absent(&t, &differs);

				// Untouched, it moves with the main currency, a country's too.
				press(&mut t, &button("Back to budget")).await;
				t.pump();
				pay_tax_in(&mut t, "japan", "Japan").await;
				on_to_money(&mut t).await;
				t.find(&currency("Japanese Yen (JPY), selected")).unwrap();

				// Chosen, it stays, and the balance reads in it at once.
				press(&mut t, &currency("US Dollar (USD)")).await;
				t.pump();
				t.find(&Finder::text("Your totals still show in JPY (¥)."))
					.unwrap();
				t.find(&Finder::text(
					"What your bank shows today, in $. Owe money on a card? Make it a minus.",
				))
				.unwrap();
				press(&mut t, &button("Back to budget")).await;
				t.pump();
				press(&mut t, &currency("Euro (EUR)")).await;
				t.pump();
				on_to_money(&mut t).await;
				t.find(&currency("US Dollar (USD), selected")).unwrap();
				t.find(&differs).unwrap();
			})
			.await;
	}

	#[tokio::test]
	async fn bulgaria_nepal_and_antarctica() {
		LocalSet::new()
			.run_until(async {
				let (api, mut t) = open_without_hints().await;
				for (country, code) in
					[("Bulgaria", "EUR"), ("Nepal", "NPR"), ("Antarctica", "USD")]
				{
					pay_tax_in(&mut t, &country.to_lowercase(), country).await;
					let d = api.session.setup().draft_untracked().unwrap();
					assert_eq!(d.currency, code);
					if country == "Nepal" {
						absent(&t, &Finder::test_id("setup-tax-year"));
						assert_eq!(d.fiscal_end(), Some((12, 31)));
					}
					if country == "Antarctica" {
						assert_eq!(d.zone, "Antarctica/McMurdo");
					}
				}
			})
			.await;
	}

	#[tokio::test]
	async fn company_changes_year_end_and_rejects_invalid_dates() {
		LocalSet::new()
			.run_until(async {
				let (api, mut t) = open().await;
				press(
					&mut t,
					&Finder::aria_role(leptoskit::native::Role::Radio, "My limited company"),
				)
				.await;
				t.pump();
				absent(&t, &Finder::test_id("setup-tax-year"));
				let draft = || api.session.setup().draft_untracked().unwrap();
				assert_eq!(draft().fiscal_end(), Some((3, 31)));
				pay_tax_in(&mut t, "australia", "Australia").await;
				assert_eq!(draft().fiscal_end(), Some((6, 30)));
				t.enter_text(&Finder::label("Fiscal year end"), "02-31")
					.unwrap();
				assert!(draft().budget_problem().is_some());
			})
			.await;
	}

	/// A London browser presets pounds and London's time, and says nothing
	/// about tax: that waits for the person to press a country.
	#[tokio::test]
	async fn a_london_browser_saves_no_tax_country_unless_the_button_is_pressed() {
		LocalSet::new()
			.run_until(async {
				let mut api = Fixture::new().await;
				let (mut t, navigation) = mount(api.session.clone(), Create::new());
				resize(&mut t, 390., 3200.);
				let address = || navigation.current().href().as_str().to_owned();
				let session = api.session.clone();
				let draft = || session.setup().draft_untracked().unwrap();
				t.find(&Finder::text("Where do you pay tax?")).unwrap();
				absent(&t, &Finder::test_id("tax-country-GB"));
				assert!(draft().tax.is_empty());
				assert_eq!((&*draft().currency, &*draft().zone), ("GBP", "Europe/London"));

				// Going on without an answer asks for one, or for later.
				press(&mut t, &button("Continue")).await;
				t.pump();
				t.find(&Finder::text("Choose a country, or decide later.")).unwrap();
				assert_eq!(address(), "/entities/create");
				assert!(draft().tax.is_empty());

				// The country it points to is one tap away.
				press(&mut t, &button("United Kingdom")).await;
				t.pump();
				t.find(&Finder::test_id("tax-country-GB")).unwrap();
				absent(&t, &Finder::test_id("tax-country-hint"));
				absent(&t, &Finder::text("Choose a country, or decide later."));
				absent(&t, &Finder::text("Tax resident there"));
				assert_eq!(draft().tax, [TaxCountryAnswer::new("GB")]);

				// Taken off again, nothing is said and the offer is back.
				press(&mut t, &button("Remove United Kingdom")).await;
				t.pump();
				assert!(draft().tax.is_empty());
				t.find(&Finder::test_id("tax-country-hint")).unwrap();
				press(
					&mut t,
					&Finder::aria_role(leptoskit::native::Role::Radio, "My limited company"),
				)
				.await;
				t.pump();
				t.find(&Finder::text("Where does the company pay tax?")).unwrap();
				api.quiet().await;
			})
			.await;
	}

	/// A second country asks how tax is owed in each, and leaves the budget's
	/// own country and currency alone until it becomes the main one.
	#[tokio::test]
	async fn a_second_country_is_added_beside_the_first_and_sent_with_it() {
		LocalSet::new()
			.run_until(async {
				let (mut api, mut t) = open().await;
				press(&mut t, &button("United Kingdom")).await;
				t.pump();
				press(&mut t, &button("Add another country")).await;
				t.pump();
				find_country(&mut t, "usa");
				press(&mut t, &button("United States")).await;
				t.pump();
				let draft = || api.session.setup().draft_untracked().unwrap();
				assert_eq!((&*draft().country, &*draft().currency), ("GB", "GBP"));
				for (name, how) in [
					("United Kingdom", "Tax resident there"),
					("United States", "Not resident, but owes tax there"),
				] {
					let choice = Finder::aria_role(leptoskit::native::Role::Radio, format!("{name}: {how}"));
					press(&mut t, &choice).await;
					t.pump();
				}
				press(&mut t, &button("Make United States the main country")).await;
				t.pump();
				assert_eq!((&*draft().country, &*draft().currency), ("US", "USD"));
				assert_eq!(draft().zone, "Europe/London");
				press(&mut t, &button("Make United Kingdom the main country")).await;
				t.pump();

				let (session, draft) = (api.session.clone(), draft());
				let create = tokio::task::spawn_local(async move {
					super::super::make(&session, &draft, super::super::Create::Budget).await
				});
				let request = api.next().await;
				assert_eq!(request.body["countryCode"], "GB");
				assert_eq!(
					request.body["taxCountries"],
					serde_json::json!([
						{"countryCode": "GB", "basis": "resident"},
						{"countryCode": "US", "basis": "liable"},
					])
				);
				request.fail(500, serde_json::json!({}));
				assert!(create.await.unwrap().is_err());
			})
			.await;
	}

	/// Deciding later is an answer: setup goes on, the suggestion still sets
	/// the year, and nothing is sent about tax.
	#[tokio::test]
	async fn deciding_later_goes_on_and_says_nothing_about_tax() {
		LocalSet::new()
			.run_until(async {
				let (mut api, mut t) = open().await;
				press(&mut t, &button("I’ll decide later")).await;
				t.pump();
				absent(&t, &Finder::test_id("tax-country-GB"));
				t.find(&Finder::text(
					"You can answer this in Taxes whenever you’re ready. Until then, no country’s tax is shown.",
				))
				.unwrap();
				on_to_money(&mut t).await;
				let session = api.session.clone();
				let draft = session.setup().draft_untracked().unwrap();
				assert_eq!(draft.fiscal_end(), Some((4, 5)));
				let create = tokio::task::spawn_local(async move {
					super::super::make(&session, &draft, super::super::Create::Budget).await
				});
				let request = api.next().await;
				assert_eq!(request.body["countryCode"], "GB");
				assert!(request.body.get("taxCountries").is_none(), "{}", request.body);
				request.fail(500, serde_json::json!({}));
				assert!(create.await.unwrap().is_err());
			})
			.await;
	}

	/// A host that names no time zone offers no country either.
	#[tokio::test]
	async fn without_a_hint_no_country_is_offered() {
		LocalSet::new()
			.run_until(async {
				let (_api, mut t) = open_without_hints().await;
				absent(&t, &Finder::test_id("tax-country-hint"));
				press(&mut t, &button("Continue")).await;
				t.pump();
				t.find(&Finder::text("Choose a country, or decide later.")).unwrap();
				pay_tax_in(&mut t, "nigeria", "Nigeria").await;
				absent(&t, &Finder::text("Choose a country, or decide later."));
				on_to_money(&mut t).await;
			})
			.await;
	}
}
