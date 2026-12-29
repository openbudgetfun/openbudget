//! Setting up a budget: the answers to the three setup steps, the
//! categories offered to start with, and the calls that create it all.
//!
//! The server has no single call that creates a budget with its account and
//! categories, so setup is a sequence of creates. Each one is recorded as it
//! succeeds. A failure stops the sequence, says what was made, and keeps
//! every answer, so "Create the rest" carries on from the first thing that
//! is missing. Before carrying on, setup reads back what exists, because a
//! create whose reply was lost may still have happened: anything found by
//! name is adopted instead of being made twice.

pub(crate) mod bank;
pub(crate) mod location;
mod suggest;
pub(crate) mod trip;
use openbudget_messages::Messages;
use openbudget_messages::En;
use openbudget_money::Sign;
use openbudget_money::evaluate_input;
use openbudget_money::parse_money_input;
use openbudget_api::AccountBalanceSource;
use openbudget_api::AccountKind;
use openbudget_api::CreateAccount;
use openbudget_api::CreateEntity;
use openbudget_api::CreateEnvelope;
use openbudget_api::EntityKind;
use openbudget_api::EnvelopeGoalKind;
use openbudget_api::Error;
use openbudget_api::ServerException;
use openbudget_api::TaxCountryAnswer;
use leptoskit::reactive::ArcRwSignal;
use leptoskit::reactive::GetUntracked;
use leptoskit::reactive::Set;
use leptoskit::reactive::Update;

use crate::services::session::Session;
use crate::services::session::SessionError;

/// The three setup steps, in order. The address names the current one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
	Budget,
	Money,
	Categories,
}

impl Step {
	pub(crate) const ALL: [Self; 3] = [Self::Budget, Self::Money, Self::Categories];

	/// The step an address names; the first step for anything else.
	pub(crate) fn from_query(value: Option<&str>) -> Self {
		match value {
			Some("money") => Self::Money,
			Some("categories") => Self::Categories,
			_ => Self::Budget,
		}
	}

	/// The value in the address, or nothing for the first step.
	pub(crate) fn query(self) -> Option<String> {
		match self {
			Self::Budget => None,
			Self::Money => Some("money".into()),
			Self::Categories => Some("categories".into()),
		}
	}

	pub(crate) fn number(self) -> usize {
		match self {
			Self::Budget => 1,
			Self::Money => 2,
			Self::Categories => 3,
		}
	}

	/// The short name of the step in the step list.
	pub(crate) fn label(self) -> &'static str {
		match self {
			Self::Budget => "Budget",
			Self::Money => "Money",
			Self::Categories => "Categories",
		}
	}
}

/// What was played on the welcome sketch before signing up: the envelopes
/// the visitor gave money to, in the sketch's order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SketchPlay {
	pub(crate) envelopes: Vec<String>,
}

/// The ready-made categories to start from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Starter {
	/// The envelopes filled on the welcome sketch. The sketch's amounts
	/// are play money, so they are not offered as targets.
	Sketch,
	/// A full household: bills, everyday spending and saving.
	Household,
	/// A short list to grow from.
	Basics,
	/// A business's running costs and the tax it sets aside.
	Business,
}

impl Starter {
	pub(crate) fn label(self) -> &'static str {
		match self {
			Self::Sketch => "From your sketch",
			Self::Household => "A full household",
			Self::Basics => "Just the basics",
			Self::Business => "Business basics",
		}
	}

	/// What the starter holds, in a sentence.
	pub(crate) fn detail(self, sketch: Option<&SketchPlay>) -> String {
		match self {
			Self::Sketch => {
				let names = sketch
					.map(|sketch| sketch.envelopes.as_slice())
					.unwrap_or_default();
				format!("{}, as you filled them, and a rainy day fund.", list(names))
			}
			Self::Household => "Bills, everyday spending and saving: 10 categories.".into(),
			Self::Basics => "Six categories to grow from.".into(),
			Self::Business => "Running costs and money set aside for tax: 6 categories.".into(),
		}
	}

	/// The starters offered for a kind of budget.
	pub(crate) fn offered(kind: EntityKind, sketch: Option<&SketchPlay>) -> Vec<Self> {
		let played = sketch.is_some_and(|sketch| !sketch.envelopes.is_empty());
		match kind {
			EntityKind::Individual if played => vec![Self::Sketch, Self::Household, Self::Basics],
			EntityKind::Individual => vec![Self::Household, Self::Basics],
			_ => vec![Self::Business, Self::Basics],
		}
	}

	/// The groups and categories this starter offers. The sketch's are made
	/// from what was played.
	pub(crate) fn groups(self, sketch: Option<&SketchPlay>) -> Vec<GroupDraft> {
		let group = |name: &str, categories: &[&str]| {
			GroupDraft {
				name: name.to_owned(),
				categories: categories
					.iter()
					.map(|name| CategoryDraft::new(name))
					.collect(),
			}
		};
		match self {
			Self::Sketch => {
				let Some(sketch) = sketch else {
					return Self::Basics.groups(None);
				};
				vec![
					GroupDraft {
						name: "From your sketch".into(),
						categories: sketch
							.envelopes
							.iter()
							.map(|name| CategoryDraft::new(name))
							.collect(),
					},
					group("Saving", &["Rainy day fund"]),
				]
			}
			Self::Household => {
				vec![
					group(
						"Bills",
						&[
							"Rent or mortgage",
							"Energy",
							"Water",
							"Council tax",
							"Phone and internet",
						],
					),
					group("Everyday", &["Groceries", "Transport", "Eating out"]),
					group("Saving", &["Rainy day fund", "Holidays"]),
				]
			}
			Self::Basics => {
				vec![
					group("Bills", &["Rent", "Bills"]),
					group("Everyday", &["Food", "Transport", "Fun"]),
					group("Saving", &["Rainy day fund"]),
				]
			}
			Self::Business => {
				vec![
					group(
						"Running costs",
						&["Software", "Equipment", "Travel", "Marketing"],
					),
					group("Set aside", &["Tax", "Rainy day fund"]),
				]
			}
		}
	}
}

/// Names joined as a sentence would: "Rent, Food and Fun".
fn list(names: &[String]) -> String {
	match names {
		[] => String::new(),
		[only] => only.clone(),
		[rest @ .., last] => format!("{} and {last}", rest.join(", ")),
	}
}

/// The answer a setup problem is about, so the message sits beside it and
/// focus can go to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Field {
	Name,
	Currency,
	AccountCurrency,
	/// Where tax is paid.
	Tax,
	Zone,
	Year,
	AccountName,
	Balance,
}

/// A group of categories, as it will be created.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GroupDraft {
	pub(crate) name: String,
	pub(crate) categories: Vec<CategoryDraft>,
}

/// A category, whether it is kept, and the monthly target typed for it, if
/// any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CategoryDraft {
	pub(crate) name: String,
	pub(crate) keep: bool,
	/// The monthly target as typed; empty for none.
	pub(crate) target: String,
}

impl CategoryDraft {
	pub(crate) fn new(name: &str) -> Self {
		Self {
			name: name.to_owned(),
			keep: true,
			target: String::new(),
		}
	}
}

/// The kinds of account offered for the first account.
pub(crate) const ACCOUNT_KINDS: [(AccountKind, &str); 4] = [
	(AccountKind::Checking, "Current account"),
	(AccountKind::Savings, "Savings"),
	(AccountKind::Cash, "Cash"),
	(AccountKind::CreditCard, "Credit card"),
];

/// The kinds of budget, with what each is for.
pub(crate) const BUDGET_KINDS: [(EntityKind, &str, &str); 3] = [
	(
		EntityKind::Individual,
		"Me or my household",
		"Plan what comes in and what goes out at home.",
	),
	(
		EntityKind::SoleTrader,
		"My business, as a sole trader",
		"Keep the business’s money apart, with its books and tax.",
	),
	(
		EntityKind::Company,
		"My limited company",
		"A company’s money, books and tax, apart from yours.",
	),
];

/// The currencies offered first; any other is found by its code.
pub(crate) const COMMON_CURRENCIES: [&str; 6] = ["GBP", "EUR", "USD", "NGN", "JPY", "CAD"];

/// The time zone the browser reports, such as `Europe/London`. Native hosts
/// and the server answer `None`, and setup offers London to change.
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(crate) fn host_zone() -> Option<String> {
	let intl = js_sys::Reflect::get(&js_sys::global(), &"Intl".into()).ok()?;
	let format = js_sys::Reflect::get(&intl, &"DateTimeFormat".into()).ok()?;
	let format: js_sys::Function = format.into();
	let formatter = format.call0(&intl).ok()?;
	let resolved = js_sys::Reflect::get(&formatter, &"resolvedOptions".into()).ok()?;
	let resolved: js_sys::Function = resolved.into();
	let options = resolved.call0(&formatter).ok()?;
	js_sys::Reflect::get(&options, &"timeZone".into())
		.ok()?
		.as_string()
}

#[cfg(all(not(all(target_arch = "wasm32", feature = "web")), not(test)))]
pub(crate) fn host_zone() -> Option<String> {
	None
}

#[cfg(test)]
thread_local! {
	/// The time zone a test's host reports: London, or `None` for a native
	/// host, which names none.
	pub(crate) static HOST_ZONE: std::cell::Cell<Option<&'static str>> =
		const { std::cell::Cell::new(Some("Europe/London")) };
}

#[cfg(test)]
pub(crate) fn host_zone() -> Option<String> {
	HOST_ZONE.get().map(str::to_owned)
}

/// The region the browser's language names, such as `GB`.
#[cfg(all(target_arch = "wasm32", feature = "web"))]
pub(crate) fn host_region() -> Option<String> {
	crate::components::envelope_demo::host_region()
}

#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
pub(crate) fn host_region() -> Option<String> {
	None
}

/// A new setup suggested from what the host exposes: the country the
/// browser's time zone is in, with its currency.
pub(crate) fn suggested(sketch: Option<&SketchPlay>) -> SetupDraft {
	SetupDraft::suggested(host_zone().as_deref(), host_region().as_deref(), sketch)
}

/// The two currencies setup asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum CurrencyOf {
	/// The main currency, which the budget's totals show in.
	Budget,
	/// The first account's own.
	Account,
}

impl CurrencyOf {
	pub(crate) fn field(self) -> Field {
		match self {
			Self::Budget => Field::Currency,
			Self::Account => Field::AccountCurrency,
		}
	}
}

/// Everything typed during setup, kept for the session so leaving and
/// coming back resumes where the person was.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SetupDraft {
	pub(crate) name: String,
	pub(crate) kind: EntityKind,
	/// The budget's main currency, which its totals show in.
	pub(crate) currency: String,
	/// Where the budget is set up: the main country tax is paid in, or the
	/// suggestion while that is not said.
	pub(crate) country: String,
	/// Where tax is paid, the main country first; only what the person chose.
	pub(crate) tax: Vec<TaxCountryAnswer>,
	/// The country the browser points to, offered and never taken as said.
	pub(crate) tax_hint: Option<&'static str>,
	/// Whether the person will say where tax is paid later.
	pub(crate) tax_later: bool,
	pub(crate) zone: String,
	/// Whether the browser named the zone, so a country does not move it: a
	/// person can pay tax in one country and live in another.
	own_zone: bool,
	year_end: Option<String>,
	pub(crate) account_name: String,
	pub(crate) account_kind: AccountKind,
	/// The account's own currency once chosen; it is the main one until then.
	account_currency: Option<String>,
	/// The balance as typed, without symbol or grouping.
	pub(crate) balance: String,
	pub(crate) skip_account: bool,
	pub(crate) starter: Starter,
	pub(crate) groups: Vec<GroupDraft>,
	/// Whether the person has no budget yet: the first run.
	pub(crate) first_run: bool,
	/// The banks linked on the money step, with the accounts each brought
	/// in. Any at all stand in for the account typed by hand.
	pub(crate) banks: Vec<bank::LinkedBank>,
	pub(crate) progress: Progress,
}

impl SetupDraft {
	/// A new setup with the defaults Enter accepts: a household budget in
	/// `currency`, a current account, and the sketch's categories when one
	/// was played, a full household otherwise.
	pub(crate) fn new(
		currency: &str,
		region: Option<&str>,
		zone: Option<&str>,
		sketch: Option<&SketchPlay>,
	) -> Self {
		let starter = if sketch.is_some_and(|sketch| !sketch.envelopes.is_empty()) {
			Starter::Sketch
		} else {
			Starter::Household
		};
		Self {
			name: "Household".into(),
			kind: EntityKind::Individual,
			currency: currency.to_owned(),
			country: region.unwrap_or("GB").to_ascii_uppercase(),
			tax: Vec::new(),
			tax_hint: None,
			tax_later: false,
			year_end: None,
			zone: zone.unwrap_or("Europe/London").to_owned(),
			own_zone: false,
			account_name: "Current account".into(),
			account_kind: AccountKind::Checking,
			account_currency: None,
			balance: String::new(),
			skip_account: false,
			starter,
			groups: starter.groups(sketch),
			first_run: true,
			banks: Vec::new(),
			progress: Progress::default(),
		}
	}

	pub(crate) fn currency_of(&self, of: CurrencyOf) -> &str {
		match of {
			CurrencyOf::Budget => &self.currency,
			CurrencyOf::Account => self.account_currency.as_deref().unwrap_or(&self.currency),
		}
	}

	/// Chooses a currency. The account's follows the budget's until it is
	/// chosen itself.
	pub(crate) fn set_currency(&mut self, of: CurrencyOf, code: String) {
		match of {
			CurrencyOf::Budget => self.currency = code,
			CurrencyOf::Account => self.account_currency = Some(code),
		}
	}

	/// The problem with a currency, when it is not one.
	fn currency_problem(&self, of: CurrencyOf) -> Option<(Field, &'static str)> {
		openbudget_money::currency_for_code(self.currency_of(of))
			.is_none()
			.then_some((
				of.field(),
				"Choose a currency, or type a code such as GBP, USD or JPY.",
			))
	}

	/// A new setup in the country the browser's `zone` and its language's
	/// `region` point to, and in that country's currency; pounds and London
	/// when they name none. A zone that is one keeps the time either way.
	///
	/// A country they do point to is offered as an answer to where tax is
	/// paid. It counts only once the person presses it.
	fn suggested(zone: Option<&str>, region: Option<&str>, sketch: Option<&SketchPlay>) -> Self {
		let zone = zone.filter(|zone| crate::services::is_valid_iana_zone(zone));
		let mut draft = Self::new("GBP", None, None, sketch);
		if let Some(zone) = zone {
			zone.clone_into(&mut draft.zone);
			draft.own_zone = true;
		}
		if let Some(country) = suggest::country(zone, region) {
			draft.select(country);
			draft.tax_hint = Some(country.code);
		}
		draft
	}

	/// Records where tax is paid. A new main country is the budget's own, and
	/// presets its currency and year; adding another changes neither.
	pub(crate) fn set_tax(&mut self, answers: Vec<TaxCountryAnswer>) {
		if let Some(main) = answers.first().and_then(|a| location::find(&a.country_code))
			&& main.code != self.country
		{
			self.select(main);
		}
		self.tax = answers;
		self.tax_later = false;
	}

	/// Leaves where tax is paid unsaid. The country suggested or chosen so far
	/// still sets the time zone and the year.
	pub(crate) fn say_tax_later(&mut self) {
		self.tax.clear();
		self.tax_later = true;
	}

	/// The first problem with the budget step, as a sentence that says what
	/// to do.
	pub(crate) fn budget_problem(&self) -> Option<(Field, &'static str)> {
		if self.name.trim().is_empty() {
			return Some((
				Field::Name,
				"Give the budget a name, for example Household.",
			));
		}
		if let Some(problem) = self.currency_problem(CurrencyOf::Budget) {
			return Some(problem);
		}
		if self.tax.is_empty() && !self.tax_later {
			return Some((Field::Tax, En.tax_where_missing()));
		}
		if self.fiscal_end().is_none() {
			return Some((Field::Year, En.prefs_invalid()));
		}
		if !crate::services::is_valid_iana_zone(self.zone.trim()) {
			return Some((Field::Zone, "Type a time zone such as Europe/London."));
		}
		None
	}

	/// Changes the kind of budget, and offers the categories that suit it
	/// unless the person has already changed them.
	pub(crate) fn set_kind(&mut self, kind: EntityKind, sketch: Option<&SketchPlay>) {
		self.kind = kind;
		self.year_end = None;
		let offered = Starter::offered(kind, sketch);
		if !offered.contains(&self.starter) && self.groups == self.starter.groups(sketch) {
			self.starter = offered[0];
			self.groups = self.starter.groups(sketch);
		}
	}

	/// The opening balance in the account currency's minor units, or why it
	/// cannot be read.
	pub(crate) fn balance_minor(&self) -> Result<i64, &'static str> {
		let decimals =
			openbudget_money::currency_decimals_for_code(self.currency_of(CurrencyOf::Account));
		if self.balance.trim().is_empty() {
			return Err("Type the balance, for example 2400.");
		}
		let minor = evaluate_input(&self.balance, decimals, Sign::Signed, 0)
			.ok()
			.filter(|minor| minor.unsigned_abs() <= openbudget_money::MAX_SAFE_MINOR as u64)
			.ok_or("That isn’t an amount. Type digits, for example 2400 or 2400.50.")?;
		if minor == 0 {
			return Err("Type the balance, for example 2400.");
		}
		Ok(minor)
	}

	/// The first problem with the money step.
	pub(crate) fn money_problem(&self) -> Option<(Field, &'static str)> {
		if self.skip_account || !self.banks.is_empty() {
			return None;
		}
		if self.account_name.trim().is_empty() {
			return Some((
				Field::AccountName,
				"Name the account, for example Current account.",
			));
		}
		if let Some(problem) = self.currency_problem(CurrencyOf::Account) {
			return Some(problem);
		}
		self.balance_minor()
			.err()
			.map(|problem| (Field::Balance, problem))
	}

	/// Whether the budget is made, or may be: it was asked for and the reply
	/// was lost. Its answers are then fixed, so it is found and not made twice.
	pub(crate) fn budget_fixed(&self) -> bool {
		self.progress.entity_id.is_some() || self.progress.failed == Some((Create::Budget, true))
	}

	/// The categories that will be created, by group.
	pub(crate) fn kept(&self) -> impl Iterator<Item = (usize, &GroupDraft, Vec<usize>)> {
		self.groups.iter().enumerate().filter_map(|(index, group)| {
			let categories: Vec<_> = group
				.categories
				.iter()
				.enumerate()
				.filter(|(_, category)| category.keep && !category.name.trim().is_empty())
				.map(|(index, _)| index)
				.collect();
			(!categories.is_empty() && !group.name.trim().is_empty())
				.then_some((index, group, categories))
		})
	}

	/// How many categories will be created.
	pub(crate) fn kept_count(&self) -> usize {
		self.kept().map(|(_, _, categories)| categories.len()).sum()
	}

	/// The monthly target of a category in minor units: `Ok(None)` when
	/// none is typed, `Err` when what is typed is not an amount.
	pub(crate) fn target_minor(&self, group: usize, category: usize) -> Result<Option<i64>, ()> {
		let typed = self.groups[group].categories[category].target.trim();
		if typed.is_empty() {
			return Ok(None);
		}
		let decimals = openbudget_money::currency_decimals_for_code(&self.currency);
		parse_money_input(typed, decimals, false)
			.filter(|minor| *minor > 0 && *minor <= openbudget_money::MAX_SAFE_MINOR)
			.map(Some)
			.ok_or(())
	}

	/// The first problem with the categories step.
	pub(crate) fn categories_problem(&self) -> Option<String> {
		if self.kept_count() == 0 {
			return Some("Keep at least one category, or add one.".into());
		}
		self.kept().find_map(|(group, draft, categories)| {
			categories.into_iter().find_map(|category| {
				self.target_minor(group, category).err().map(|()| {
					format!(
						"Type the target for {} as an amount, for example 400, or leave it empty.",
						draft.categories[category].name.trim()
					)
				})
			})
		})
	}

	/// Every create setup makes, in order, with those already done left out.
	pub(crate) fn pending(&self) -> Vec<Create> {
		let mut pending = Vec::new();
		let progress = &self.progress;
		if progress.entity_id.is_none() {
			pending.push(Create::Budget);
		}
		if !self.skip_account && self.banks.is_empty() && !progress.account {
			pending.push(Create::Account);
		}
		for (group, _, categories) in self.kept() {
			if progress.group(group).is_none() {
				pending.push(Create::Group(group));
			}
			for category in categories {
				if progress.category(group, category).is_none() {
					pending.push(Create::Category(group, category));
				}
				let target = self.target_minor(group, category).ok().flatten();
				if target.is_some() && !progress.goal(group, category) {
					pending.push(Create::Target(group, category));
				}
			}
		}
		pending
	}

	/// What is made, and what is left, as a sentence.
	pub(crate) fn progress_sentence(&self) -> String {
		let total = self.kept_count();
		let made = self
			.kept()
			.flat_map(|(group, _, categories)| {
				categories
					.into_iter()
					.map(move |category| (group, category))
			})
			.filter(|(group, category)| self.progress.category(*group, *category).is_some())
			.count();
		format!("{made} of {total} categories made")
	}
}

/// What setup has created so far, by the index of each group and category
/// in the draft.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Progress {
	pub(crate) entity_id: Option<String>,
	pub(crate) account: bool,
	groups: Vec<(usize, String)>,
	categories: Vec<((usize, usize), String)>,
	goals: Vec<(usize, usize)>,
	/// The budgets that existed before setup began, so one found afterwards
	/// with the same name is known to be this setup's.
	pub(crate) known_entities: Vec<String>,
	/// Whether creating has started: the answers are then fixed.
	pub(crate) started: bool,
	/// The create that failed last, and whether its reply was lost (it may
	/// have happened) rather than refused.
	pub(crate) failed: Option<(Create, bool)>,
	/// Whether it failed for want of an exchange rate into the budget's main
	/// currency. The server makes nothing then, so no total is ever wrong.
	pub(crate) no_rate: bool,
}

impl Progress {
	pub(crate) fn group(&self, group: usize) -> Option<&str> {
		self.groups
			.iter()
			.find(|(index, _)| *index == group)
			.map(|(_, id)| id.as_str())
	}

	pub(crate) fn category(&self, group: usize, category: usize) -> Option<&str> {
		self.categories
			.iter()
			.find(|(index, _)| *index == (group, category))
			.map(|(_, id)| id.as_str())
	}

	pub(crate) fn goal(&self, group: usize, category: usize) -> bool {
		self.goals.contains(&(group, category))
	}
}

/// One create in the setup sequence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Create {
	Budget,
	Account,
	Group(usize),
	Category(usize, usize),
	Target(usize, usize),
}

impl Create {
	/// What this create makes, for the progress list and failure sentence.
	pub(crate) fn describe(self, draft: &SetupDraft) -> String {
		match self {
			Self::Budget => format!("the budget {}", draft.name.trim()),
			Self::Account => format!("the account {}", draft.account_name.trim()),
			Self::Group(group) => format!("the group {}", draft.groups[group].name.trim()),
			Self::Category(group, category) => {
				format!(
					"the category {}",
					draft.groups[group].categories[category].name.trim()
				)
			}
			Self::Target(group, category) => {
				format!(
					"the target for {}",
					draft.groups[group].categories[category].name.trim()
				)
			}
		}
	}
}

/// The setup answers for this session. Cleared when the person signs out or
/// another person signs in.
#[derive(Clone, Default)]
pub(crate) struct SetupMemory {
	draft: ArcRwSignal<Option<SetupDraft>>,
	/// What was played on the welcome sketch, offered as the first
	/// categories.
	pub(crate) sketch: ArcRwSignal<Option<SketchPlay>>,
	/// Whether the setup calls are running.
	pub(crate) running: ArcRwSignal<bool>,
	/// Where linking a bank on the money step stands.
	link: ArcRwSignal<bank::Linking>,
	/// The answers kept for a trip to the bank's page, until they are taken.
	carried: trip::Carried,
}

impl SetupMemory {
	pub(crate) fn draft(&self) -> Option<SetupDraft> {
		leptoskit::reactive::Get::get(&self.draft)
	}

	pub(crate) fn draft_untracked(&self) -> Option<SetupDraft> {
		self.draft.get_untracked()
	}

	pub(crate) fn start(&self, draft: SetupDraft) {
		self.draft.set(Some(draft));
	}

	/// Takes back the answers kept for a trip to the bank's page, unless
	/// this session already holds some.
	pub(crate) fn resume(&self, session: &Session) {
		if self.draft_untracked().is_none()
			&& let Some(draft) = self.carried.take(session)
		{
			self.start(draft);
		}
	}

	/// Takes the answers kept for a trip out of the tab's storage as the app
	/// opens, whichever page the person came back to.
	#[cfg(any(
		test,
		all(target_arch = "wasm32", feature = "web", not(feature = "extension"))
	))]
	pub(crate) fn open_after_trip(&self) {
		self.carried.collect();
		#[cfg(not(test))]
		trip::watch_back();
	}

	/// Changes the answers; nothing changes once creating has started, and
	/// the budget's own answers stay as it was made from them.
	pub(crate) fn edit(&self, change: impl FnOnce(&mut SetupDraft)) {
		let making = self.is_linking();
		self.draft.update(|draft| {
			if let Some(draft) = draft.as_mut()
				&& !draft.progress.started
			{
				let made = (making || draft.budget_fixed()).then(|| draft.clone());
				change(draft);
				if let Some(made) = made {
					draft.name = made.name;
					draft.kind = made.kind;
					draft.currency = made.currency;
					draft.country = made.country;
					draft.tax = made.tax;
					draft.tax_later = made.tax_later;
					draft.zone = made.zone;
					draft.year_end = made.year_end;
				}
			}
		});
	}

	fn record(&self, change: impl FnOnce(&mut Progress)) {
		self.draft.update(|draft| {
			if let Some(draft) = draft.as_mut() {
				change(&mut draft.progress);
			}
		});
	}

	/// Forgets the answers, as signing out does.
	pub(crate) fn clear(&self) {
		self.draft.set(None);
		self.running.set(false);
		self.link.set(bank::Linking::default());
		self.carried.clear();
		trip::forget();
	}

	/// Forgets a finished setup and any link it left unfinished, keeping the
	/// sketch for the next one.
	pub(crate) fn finish(&self, session: &Session) {
		if let Some(entity) = self
			.draft_untracked()
			.and_then(|draft| draft.progress.entity_id)
		{
			crate::services::bank_link::persist(session, &entity, None);
		}
		self.clear();
	}
}

impl crate::services::session::SessionSlot for SetupMemory {
	fn on_sign_out(&self) {
		self.clear();
	}

	fn on_accept(&self, switched: bool, _reauthenticated: bool) {
		if switched {
			self.clear();
		}
		// A link the ended session left waiting never reports back.
		self.link.update(bank::Linking::release);
	}
}

impl Session {
	/// The answers to an unfinished budget setup, and the welcome sketch.
	pub(crate) fn setup(&self) -> SetupMemory {
		self.slot()
	}
}

/// How a run of the setup calls ended.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Outcome {
	/// Everything is made; the new budget's ID.
	Done(String),
	/// A create failed; the answers and what was made are kept.
	Stopped,
	/// The session ended; signing in again carries on.
	SignedOut,
	/// Another person signed in, or the setup was abandoned.
	Abandoned,
}

/// Makes everything still pending, in order, recording each success.
/// When a previous run stopped, it first reads back what exists and adopts
/// it, so nothing is made twice.
pub(crate) async fn run(session: &Session, memory: &SetupMemory) -> Outcome {
	let generation = session.generation();
	memory.running.set(true);
	let outcome = run_pending(session, memory, generation).await;
	if session.generation() == generation {
		memory.running.set(false);
	}
	outcome
}

async fn run_pending(session: &Session, memory: &SetupMemory, generation: u64) -> Outcome {
	let Some(draft) = memory.draft_untracked() else {
		return Outcome::Abandoned;
	};
	if draft.progress.failed.is_some_and(|(_, lost)| lost) {
		match adopt(session, memory, &draft).await {
			Ok(()) => {}
			Err(SessionError::SignedOut) => return Outcome::SignedOut,
			Err(SessionError::Changed) => return Outcome::Abandoned,
			Err(SessionError::Request(_)) => return Outcome::Stopped,
		}
	}
	memory.record(|progress| {
		progress.started = true;
		progress.failed = None;
		progress.no_rate = false;
	});
	let Some(draft) = memory.draft_untracked() else {
		return Outcome::Abandoned;
	};
	for create in draft.pending() {
		if session.generation() != generation {
			return Outcome::Abandoned;
		}
		let Some(draft) = memory.draft_untracked() else {
			return Outcome::Abandoned;
		};
		match make(session, &draft, create).await {
			Ok(id) => {
				memory.record(|progress| {
					match create {
						Create::Budget => progress.entity_id = id,
						Create::Account => progress.account = true,
						Create::Group(group) => {
							progress.groups.push((group, id.unwrap_or_default()));
						}
						Create::Category(group, category) => {
							progress
								.categories
								.push(((group, category), id.unwrap_or_default()));
						}
						Create::Target(group, category) => progress.goals.push((group, category)),
					}
				});
			}
			Err(error) => {
				let no_rate = matches!(
					&error,
					SessionError::Request(Error::Server {
						exception: Some(ServerException::FxRateUnavailable),
						..
					})
				);
				memory.record(|progress| {
					progress.failed = Some((create, lost(&error)));
					progress.no_rate = no_rate;
				});
				return match error {
					SessionError::SignedOut => Outcome::SignedOut,
					SessionError::Changed => Outcome::Abandoned,
					SessionError::Request(_) => Outcome::Stopped,
				};
			}
		}
	}
	match memory
		.draft_untracked()
		.and_then(|draft| draft.progress.entity_id)
	{
		Some(entity_id) => Outcome::Done(entity_id),
		None => Outcome::Abandoned,
	}
}

/// Whether a request may have happened all the same: its reply was lost,
/// rather than a refusal.
fn lost(error: &SessionError) -> bool {
	matches!(
		error,
		SessionError::Request(
			Error::Transport | Error::InvalidPayload | Error::Server { status: 500.., .. }
		)
	)
}

/// Makes the budget ahead of the rest, for a bank to be linked to, and
/// returns its ID. It is recorded as the sequence records it, so the
/// sequence does not make another, and one made by a call whose reply was
/// lost is adopted.
async fn make_budget(session: &Session, memory: &SetupMemory) -> Result<String, SessionError> {
	let draft = || memory.draft_untracked().ok_or(SessionError::Changed);
	let mut answers = draft()?;
	if answers.progress.failed == Some((Create::Budget, true)) {
		adopt(session, memory, &answers).await?;
		answers = draft()?;
	}
	if let Some(id) = answers.progress.entity_id {
		return Ok(id);
	}
	match make(session, &answers, Create::Budget).await {
		Ok(id) => {
			let id = id.ok_or(Error::InvalidPayload)?;
			memory.record(|progress| {
				progress.entity_id = Some(id.clone());
				progress.failed = None;
			});
			Ok(id)
		}
		Err(error) => {
			memory.record(|progress| progress.failed = Some((Create::Budget, lost(&error))));
			Err(error)
		}
	}
}

/// Sends one create and returns the ID of what it made.
async fn make(
	session: &Session,
	draft: &SetupDraft,
	create: Create,
) -> Result<Option<String>, SessionError> {
	let entity_id = draft.progress.entity_id.clone().unwrap_or_default();
	match create {
		Create::Budget => {
			let (name, country, currency, zone) = (
				draft.name.trim().to_owned(),
				draft.country.trim().to_ascii_uppercase(),
				draft.currency.clone(),
				draft.zone.trim().to_owned(),
			);
			let kind = draft.kind;
			// Empty when the person will say later.
			let tax = draft.tax.clone();
			let (month, day) = draft.fiscal_end().ok_or(Error::InvalidPayload)?;
			let entity = session
				.request(move |client, token| {
					let (name, country, currency, zone, tax) = (
						name.clone(),
						country.clone(),
						currency.clone(),
						zone.clone(),
						tax.clone(),
					);
					async move {
						client
							.create_entity(
								&token,
								&CreateEntity {
									name: &name,
									kind,
									country_code: &country,
									base_currency_code: &currency,
									time_zone: &zone,
									fiscal_year_end_month: Some(month),
									fiscal_year_end_day: Some(day),
									linked_personal_entity_id: None,
									tax_countries: &tax,
								},
							)
							.await
					}
				})
				.await?;
			let id = entity.id.clone().ok_or(Error::InvalidPayload)?;
			session.remember_entities([entity]);
			Ok(Some(id))
		}
		Create::Account => {
			let balance = draft.balance_minor().ok();
			let (name, currency, kind) = (
				draft.account_name.trim().to_owned(),
				draft.currency_of(CurrencyOf::Account).to_owned(),
				draft.account_kind,
			);
			session
				.request(move |client, token| {
					let (entity_id, name, currency) =
						(entity_id.clone(), name.clone(), currency.clone());
					async move {
						client
							.create_account(
								&token,
								&CreateAccount {
									entity_id: &entity_id,
									name: &name,
									kind,
									currency_code: &currency,
									balance_source: Some(AccountBalanceSource::Transactions),
									on_budget: Some(true),
									opening_balance_minor: balance,
									opening_date: None,
									institution_id: None,
									note: None,
								},
							)
							.await
					}
				})
				.await?;
			Ok(None)
		}
		Create::Group(group) => {
			let name = draft.groups[group].name.trim().to_owned();
			let created = session
				.request(move |client, token| {
					let (entity_id, name) = (entity_id.clone(), name.clone());
					async move { client.create_category(&token, &entity_id, &name).await }
				})
				.await?;
			Ok(Some(created.id.ok_or(Error::InvalidPayload)?))
		}
		Create::Category(group, category) => {
			let group_id = draft
				.progress
				.group(group)
				.ok_or(Error::InvalidPayload)?
				.to_owned();
			let name = draft.groups[group].categories[category]
				.name
				.trim()
				.to_owned();
			let created = session
				.request(move |client, token| {
					let (group_id, name) = (group_id.clone(), name.clone());
					async move {
						client
							.create_envelope(
								&token,
								&CreateEnvelope {
									category_id: &group_id,
									name: &name,
									note: None,
									tax_category_code: None,
								},
							)
							.await
					}
				})
				.await?;
			Ok(Some(created.id.ok_or(Error::InvalidPayload)?))
		}
		Create::Target(group, category) => {
			let envelope_id = draft
				.progress
				.category(group, category)
				.ok_or(Error::InvalidPayload)?
				.to_owned();
			let amount = draft
				.target_minor(group, category)
				.ok()
				.flatten()
				.ok_or(Error::InvalidPayload)?;
			session
				.request(move |client, token| {
					let envelope_id = envelope_id.clone();
					async move {
						client
							.upsert_envelope_goal(
								&token,
								&envelope_id,
								EnvelopeGoalKind::MonthlyFunding,
								amount,
								None,
							)
							.await
					}
				})
				.await?;
			Ok(None)
		}
	}
}

/// Reads back what a lost reply may have made, and records anything found
/// by name as made.
async fn adopt(
	session: &Session,
	memory: &SetupMemory,
	draft: &SetupDraft,
) -> Result<(), SessionError> {
	let Some((create, _)) = draft.progress.failed else {
		return Ok(());
	};
	match create {
		Create::Budget => {
			let entities = session
				.request(|client, token| async move { client.list_entities(&token, None).await })
				.await?;
			let found = entities.into_iter().find(|entity| {
				entity.id.as_ref().is_some_and(|id| {
					!draft.progress.known_entities.contains(id)
						&& entity.name == draft.name.trim()
						&& entity.kind == draft.kind
						&& entity.base_currency_code == draft.currency
				})
			});
			if let Some(entity) = found {
				let id = entity.id.clone();
				session.remember_entities([entity]);
				memory.record(|progress| progress.entity_id = id);
			}
		}
		Create::Account => {
			let entity_id = draft.progress.entity_id.clone().unwrap_or_default();
			let accounts = session
				.request(move |client, token| {
					let entity_id = entity_id.clone();
					async move { client.list_accounts(&token, &entity_id).await }
				})
				.await?;
			if accounts.iter().any(|account| {
				account.name == draft.account_name.trim()
					&& account.currency_code == draft.currency_of(CurrencyOf::Account)
			}) {
				memory.record(|progress| progress.account = true);
			}
		}
		Create::Group(group) => {
			let entity_id = draft.progress.entity_id.clone().unwrap_or_default();
			let groups = session
				.request(move |client, token| {
					let entity_id = entity_id.clone();
					async move { client.list_categories(&token, &entity_id).await }
				})
				.await?;
			let name = draft.groups[group].name.trim();
			if let Some(id) = groups
				.into_iter()
				.find(|found| found.name == name)
				.and_then(|found| found.id)
			{
				memory.record(|progress| progress.groups.push((group, id)));
			}
		}
		Create::Category(group, category) => {
			let entity_id = draft.progress.entity_id.clone().unwrap_or_default();
			let envelopes = session
				.request(move |client, token| {
					let entity_id = entity_id.clone();
					async move { client.list_envelopes(&token, &entity_id).await }
				})
				.await?;
			let name = draft.groups[group].categories[category].name.trim();
			if let Some(id) = envelopes
				.into_iter()
				.find(|found| found.name == name)
				.and_then(|found| found.id)
			{
				memory.record(|progress| progress.categories.push(((group, category), id)));
			}
		}
		// A target is set with an upsert: sending it again is safe.
		Create::Target(..) => {}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	fn sketch() -> SketchPlay {
		SketchPlay {
			envelopes: vec!["Rent".into(), "Food".into(), "Fun".into()],
		}
	}

	#[test]
	fn the_sketch_becomes_the_first_categories() {
		let draft = SetupDraft::new("GBP", None, None, Some(&sketch()));
		assert_eq!(draft.starter, Starter::Sketch);
		assert_eq!(draft.groups[0].name, "From your sketch");
		assert_eq!(
			draft.groups[0]
				.categories
				.iter()
				.map(|category| category.name.as_str())
				.collect::<Vec<_>>(),
			["Rent", "Food", "Fun"]
		);
		assert_eq!(
			Starter::Sketch.detail(Some(&sketch())),
			"Rent, Food and Fun, as you filled them, and a rainy day fund."
		);
		let mut plain = SetupDraft::new("GBP", None, None, None);
		assert_eq!(plain.starter, Starter::Household);
		assert_eq!(plain.kept_count(), 10);
		plain.set_kind(EntityKind::Company, None);
		assert_eq!(plain.starter, Starter::Business);
		assert_eq!(plain.kept_count(), 6);
		plain.groups[0].name = "Costs".into();
		plain.set_kind(EntityKind::Individual, None);
		assert_eq!(plain.starter, Starter::Business, "edits are kept");
	}

	#[test]
	fn pending_creates_run_in_order_and_skip_what_is_made() {
		let mut draft = SetupDraft::new("GBP", None, None, Some(&sketch()));
		draft.groups[0].categories[2].keep = false;
		draft.groups[0].categories[0].target = "900".into();
		draft.groups[0].categories[1].target = "350.50".into();
		assert_eq!(draft.target_minor(0, 1), Ok(Some(35050)));
		assert_eq!(
			draft.pending(),
			[
				Create::Budget,
				Create::Account,
				Create::Group(0),
				Create::Category(0, 0),
				Create::Target(0, 0),
				Create::Category(0, 1),
				Create::Target(0, 1),
				Create::Group(1),
				Create::Category(1, 0),
			]
		);
		draft.skip_account = true;
		draft.progress.entity_id = Some("home".into());
		draft.progress.groups.push((0, "g".into()));
		draft.progress.categories.push(((0, 0), "rent".into()));
		assert_eq!(
			draft.pending(),
			[
				Create::Target(0, 0),
				Create::Category(0, 1),
				Create::Target(0, 1),
				Create::Group(1),
				Create::Category(1, 0),
			]
		);
		assert_eq!(draft.progress_sentence(), "1 of 3 categories made");
	}

	/// The server got these answers, or may have: showing others would say
	/// something it was never told.
	#[test]
	fn the_budgets_own_answers_stay_once_it_may_be_made() {
		let made = Progress {
			entity_id: Some("home".into()),
			..Progress::default()
		};
		let maybe = Progress {
			failed: Some((Create::Budget, true)),
			..Progress::default()
		};
		for progress in [made, maybe] {
			for later in [false, true] {
				let mut draft = SetupDraft::suggested(Some("Europe/London"), None, None);
				if later {
					draft.say_tax_later();
				} else {
					draft.set_tax(vec![TaxCountryAnswer::new("GB")]);
				}
				draft.progress = progress.clone();
				let memory = SetupMemory::default();
				memory.start(draft.clone());
				memory.edit(|draft| {
					draft.set_tax(vec![
						TaxCountryAnswer::new("US"),
						TaxCountryAnswer::new("GB"),
					]);
				});
				assert_eq!(memory.draft_untracked(), Some(draft.clone()));
				memory.edit(SetupDraft::say_tax_later);
				memory.edit(|draft| draft.tax_later = false);
				memory.edit(|draft| {
					draft.name = "Other".into();
					draft.kind = EntityKind::Company;
					draft.zone = "America/New_York".into();
					draft.year_end = Some("06-30".into());
				});
				assert_eq!(memory.draft_untracked(), Some(draft.clone()));
				// The account's own answers are still the person's to change.
				memory.edit(|draft| draft.account_name = "Joint".into());
				assert_eq!(memory.draft_untracked().unwrap().account_name, "Joint");
			}
		}

		let memory = SetupMemory::default();
		memory.start(SetupDraft::suggested(Some("Europe/London"), None, None));
		memory.edit(|draft| draft.set_tax(vec![TaxCountryAnswer::new("US")]));
		let draft = memory.draft_untracked().unwrap();
		assert_eq!((&*draft.country, draft.tax.len()), ("US", 1));
	}

	#[test]
	fn each_step_says_what_to_fix() {
		let mut draft = SetupDraft::suggested(Some("Europe/London"), None, None);
		assert!(draft.budget_problem().is_some());
		draft.set_tax(vec![TaxCountryAnswer::new("GB")]);
		assert_eq!(draft.budget_problem(), None);
		draft.name = "  ".into();
		assert_eq!(
			draft.budget_problem(),
			Some((
				Field::Name,
				"Give the budget a name, for example Household."
			))
		);
		draft.name = "Home".into();
		let unknown = "Choose a currency, or type a code such as GBP, USD or JPY.";
		draft.currency = "XXX".into();
		assert_eq!(draft.budget_problem(), Some((Field::Currency, unknown)));
		draft.currency = "GBP".into();
		draft.set_currency(CurrencyOf::Account, "XXX".into());
		assert_eq!(draft.budget_problem(), None);
		assert_eq!(
			draft.money_problem(),
			Some((Field::AccountCurrency, unknown))
		);
		// The account's currency sets how its balance reads, not the budget's.
		draft.set_currency(CurrencyOf::Account, "JPY".into());
		assert_eq!(
			draft.money_problem(),
			Some((Field::Balance, "Type the balance, for example 2400."))
		);
		draft.balance = "12.5".into();
		assert_eq!(
			draft.money_problem(),
			Some((
				Field::Balance,
				"That isn’t an amount. Type digits, for example 2400 or 2400.50."
			))
		);
		draft.balance = "2400".into();
		assert_eq!(draft.balance_minor(), Ok(2400));
		draft.balance = "-120".into();
		assert_eq!(draft.balance_minor(), Ok(-120));
		draft.skip_account = true;
		draft.balance.clear();
		assert_eq!(draft.money_problem(), None);
		draft.groups[0].categories[0].target = "lots".into();
		assert_eq!(
			draft.categories_problem().as_deref(),
			Some(
				"Type the target for Rent or mortgage as an amount, for example 400, or leave it \
				 empty."
			)
		);
		for group in &mut draft.groups {
			for category in &mut group.categories {
				category.keep = false;
			}
		}
		assert_eq!(
			draft.categories_problem().as_deref(),
			Some("Keep at least one category, or add one.")
		);
	}
}
