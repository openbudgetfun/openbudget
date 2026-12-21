//! Servable country defaults from the earlier country catalogue. Columns are
//! code, name, currencies, zones, personal and company ends (MM-DD), aliases.
use chrono::Datelike;
use chrono::NaiveDate;
use leptoskit::prelude::*;
use openbudget_api::EntityKind;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::SetupDraft;
use super::SetupMemory;
use crate::components::calm;
use crate::components::sketch::labeled_editor;
use crate::remember_keyed;

#[derive(Clone, Copy)]
struct Country {
	code: &'static str,
	name: &'static str,
	currencies: &'static str,
	zones: &'static str,
	personal: &'static str,
	company: &'static str,
	aliases: &'static str,
}

fn countries() -> impl Iterator<Item = Country> {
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

/// The time zones a budget in `country` can keep, as at setup, with
/// `current` kept first when the catalogue does not list it.
pub(crate) fn zones_for(country: &str, current: &str) -> Vec<String> {
	let mut zones: Vec<String> = countries()
		.find(|c| c.code.eq_ignore_ascii_case(country.trim()))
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
		countries().find(|c| c.code.eq_ignore_ascii_case(self.country.trim()))
	}
	pub(super) fn known_country(&self) -> bool {
		self.location().is_some()
	}
	fn select(&mut self, c: Country) {
		self.country = c.code.into();
		self.currency = c
			.currencies
			.split(',')
			.find(|code| openbudget_money::currency_for_code(code).is_some())
			.unwrap_or("USD")
			.into();
		self.zone = c.zones.split(',').next().unwrap_or("UTC").into();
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
	Country,
	Currency,
	Zone,
}

pub(crate) fn picker(memory: &SetupMemory, draft: &SetupDraft) -> Element {
	let active = remember_keyed(&"location", || None::<Pick>);
	let query = remember_keyed(&"query", String::new);
	let mut panel = View().class("gap-2");
	let selected = draft.location();
	for (pick, label) in [
		(Pick::Country, En.prefs_country()),
		(Pick::Currency, En.prefs_currency()),
		(Pick::Zone, En.prefs_zone()),
	] {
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
		let mut row = |name: &str, code: &'static str, aliases: &str, country: Option<Country>| {
			if !format!("{name} {code} {aliases}")
				.to_lowercase()
				.contains(&q)
			{
				return;
			}
			let memory = memory.clone();
			results.push(calm::action(name.to_owned()).on_press(move || {
				memory.edit(|d| match pick {
					Pick::Country => d.select(country.unwrap()),
					Pick::Currency => d.currency = code.into(),
					Pick::Zone => d.zone = code.into(),
				});
				active.set(None);
			}));
		};
		match pick {
			Pick::Country => {
				for c in countries() {
					row(c.name, c.code, c.aliases, Some(c));
				}
			}
			Pick::Currency => {
				for c in openbudget_money::CURRENCIES {
					row(c.display_name, c.code, c.symbol, None);
				}
			}
			Pick::Zone => {
				for zone in selected.map_or("UTC", |c| c.zones).split(',') {
					row(zone, zone, "", None);
				}
			}
		}
		let count = results.len();
		panel = panel.child(Text(if count == 0 {
			En.prefs_empty().to_owned()
		} else {
			format!("{count} {}", En.prefs_results())
		}));
		if pick == Pick::Country && q.is_empty() {
			results.insert(0, calm::section_heading(En.prefs_tax()));
			results.insert(5, calm::section_heading(En.prefs_all()));
		}
		panel = panel.child(ScrollView().class("max-h-64").children(results));
	}
	if let Some(c) = selected {
		panel = panel.child(Text(format!(
			"{} · {} · {}",
			c.name, draft.currency, draft.zone
		)));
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

#[cfg(test)]
mod tests {
	use super::*;
	use crate::routes::Create;
	use crate::test_api::*;
	use leptoskit_testing::Finder;
	use leptoskit_testing::WidgetTester;
	use tokio::task::LocalSet;

	async fn open() -> (Fixture, WidgetTester) {
		let api = Fixture::new().await;
		let (mut t, _) = mount(api.session.clone(), Create::new());
		resize(&mut t, 390., 3200.);
		press(&mut t, &button("Other currency or country")).await;
		t.pump();
		(api, t)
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
				let (_api, mut t) = open().await;
				press(&mut t, &button("Find a country")).await;
				t.pump();
				t.find(&Finder::text(format!("{} results", countries().count())))
					.unwrap();
				t.find(&Finder::text("With tax rules built in")).unwrap();
				let all = t.find(&Finder::text("All countries")).unwrap().frame.y;
				for country in ["Germany", "Nigeria", "United Kingdom", "United States"] {
					assert!(t.find(&button(country)).unwrap().frame.y < all);
				}
				t.enter_text(
					&Finder::aria_role(leptoskit::native::Role::TextBox, "Find a country"),
					"russia",
				)
				.unwrap();
				t.pump();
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
				let (_api, mut t) = open().await;
				press(&mut t, &button("Find a country")).await;
				t.pump();
				for (query, name) in [
					("KE", "Kenya"),
					("uk", "United Kingdom"),
					("ivory coast", "Côte d’Ivoire"),
				] {
					t.enter_text(
						&Finder::aria_role(leptoskit::native::Role::TextBox, "Find a country"),
						query,
					)
					.unwrap();
					t.pump();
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
					let (mut api, mut t) = open().await;
					if code != "GB" {
						search(&mut t, "Find a country", country).await;
						press(&mut t, &button(country)).await;
					}
					if currency == "USD" {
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
				search(&mut t, "Find a country", "kenya").await;
				press(&mut t, &button("Kenya")).await;
				let ke = draft();
				assert_eq!(
					(&*ke.country, &*ke.currency, &*ke.zone, ke.fiscal_end()),
					("KE", "KES", "Africa/Nairobi", Some((12, 31)))
				);
				search(&mut t, "Find a currency", "shilling").await;
				let currency = |code| {
					button(
						openbudget_money::currency_for_code(code)
							.unwrap()
							.display_name,
					)
				};
				t.find(&currency("KES")).unwrap();
				for code in ["KES", "USD"] {
					t.enter_text(
						&Finder::aria_role(leptoskit::native::Role::TextBox, "Find a currency"),
						code,
					)
					.unwrap();
					t.pump();
					t.find(&currency(code)).unwrap();
				}
				press(&mut t, &currency("USD")).await;
				assert_eq!(draft().country, "KE");
				assert_eq!(draft().currency, "USD");
			})
			.await;
	}

	#[tokio::test]
	async fn bulgaria_nepal_and_antarctica() {
		LocalSet::new()
			.run_until(async {
				let (api, mut t) = open().await;
				for (country, code) in
					[("Bulgaria", "EUR"), ("Nepal", "NPR"), ("Antarctica", "USD")]
				{
					search(&mut t, "Find a country", &country.to_lowercase()).await;
					press(&mut t, &button(country)).await;
					t.pump();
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
				search(&mut t, "Find a country", "australia").await;
				press(&mut t, &button("Australia")).await;
				t.pump();
				assert_eq!(draft().fiscal_end(), Some((6, 30)));
				t.enter_text(&Finder::label("Fiscal year end"), "02-31")
					.unwrap();
				assert!(draft().budget_problem().is_some());
			})
			.await;
	}
}
