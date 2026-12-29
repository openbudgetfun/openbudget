//! Where a budget pays tax: the question setup and Taxes ask, and what
//! Taxes says about the countries it does not work out.
//!
//! The person says how each country taxes them. The app explains that a
//! country has a residence test and never answers it.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::CountryProblem;
use openbudget_api::Entity;
use openbudget_api::EntityKind;
use openbudget_api::Error;
use openbudget_api::ServerException;
use openbudget_api::TaxBasis;
use openbudget_api::TaxCountryAnswer;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::country_finder;
use crate::components::ledger_icons::Icon;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::remember_keyed;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::setup::location::country_name;
use crate::services::tasks;
use crate::theme::BALLPOINT;

/// The question, for a person or for a company.
pub(crate) fn title(kind: EntityKind) -> &'static str {
	match kind {
		EntityKind::Company => En.tax_where_title_company(),
		_ => En.tax_where_title(),
	}
}

/// Names in one phrase: "Germany", "Germany and Kenya", "Germany, Kenya and
/// Nigeria".
pub(crate) fn names(codes: &[String]) -> String {
	let mut names: Vec<String> = codes.iter().map(|code| country_name(code)).collect();
	let Some(last) = names.pop() else {
		return String::new();
	};
	if names.is_empty() {
		return last;
	}
	En.tax_where_and(&names.join(", "), &last)
}

/// What the search for a country does with the one pressed.
#[derive(Clone, Copy, PartialEq)]
enum Finding {
	/// Takes the place of the only one.
	Instead,
	Another,
}

/// The countries chosen so far, the main one first, and ways to change
/// them. `key` keeps an open search; `change` gets the whole new answer.
/// `hint` is a country to offer in one tap while nothing is chosen.
///
/// One country needs nothing more. How tax is owed is asked once there are
/// two, since only then does the answer matter.
pub(crate) fn question(
	key: &'static str,
	answers: &[TaxCountryAnswer],
	hint: Option<&'static str>,
	busy: Option<&'static str>,
	change: impl Fn(Vec<TaxCountryAnswer>) + Clone + Send + Sync + 'static,
) -> Element {
	let finding = remember_keyed(&(key, "finding"), || None::<Finding>);
	let several = answers.len() > 1;
	let mut view = View()
		.role(Role::Group)
		.aria_label(En.tax_where_for())
		.test_id("tax-countries")
		.class("w-full gap-3");
	for index in 0..answers.len() {
		view = view.child(chosen(answers, index, busy, &change));
		if several {
			view = view.child(basis(answers, index, busy, &change));
		}
	}
	if several {
		view = view.child(quiet(En.tax_where_basis_hint()));
	}
	// The search waits to be asked for: with nothing chosen, the page names
	// no country until someone looks for one.
	let open = finding.get();
	let toggle = |which: Finding, label: &'static str| {
		calm::action(label)
			.aria_expanded(open == Some(which))
			.unavailable(busy)
			.on_press(move || finding.set((open != Some(which)).then_some(which)))
	};
	let toggles = match answers.len() {
		0 => vec![toggle(Finding::Another, En.tax_where_choose())],
		1 => vec![
			toggle(Finding::Instead, En.tax_where_change()),
			toggle(Finding::Another, En.tax_where_add()),
		],
		_ => vec![toggle(Finding::Another, En.tax_where_add())],
	};
	// The search lists every country, this one too, so it stands in for it.
	let offered = hint
		.filter(|_| answers.is_empty() && open.is_none())
		.map(|code| {
			let change = change.clone();
			SketchButton(country_name(code))
				.test_id("tax-country-hint")
				.unavailable(busy)
				.on_press(move || change(vec![TaxCountryAnswer::new(code)]))
		});
	view = view.child(
		View()
			.class("flex-row flex-wrap items-center gap-x-4 gap-y-2")
			.children(offered)
			.children(toggles),
	);
	view.children(open.map(|which| {
		let codes: Vec<String> = answers.iter().map(|a| a.country_code.clone()).collect();
		let answers = answers.to_vec();
		let change = change.clone();
		country_finder::finder(key, &codes, busy, move |code| {
			let mut next = if which == Finding::Instead {
				Vec::new()
			} else {
				answers.clone()
			};
			next.push(TaxCountryAnswer::new(code));
			finding.set(None);
			change(next);
		})
	}))
}

/// One chosen country: its name, whether it is the main one, and a way to
/// take it off.
fn chosen(
	answers: &[TaxCountryAnswer],
	index: usize,
	busy: Option<&'static str>,
	change: &(impl Fn(Vec<TaxCountryAnswer>) + Clone + Send + Sync + 'static),
) -> Element {
	let name = country_name(&answers[index].country_code);
	let several = answers.len() > 1;
	let remove = {
		let mut next = answers.to_vec();
		next.remove(index);
		let change = change.clone();
		crate::components::ledger_layout::icon_button(&En.tax_where_remove(&name), Icon::Close)
			.unavailable(busy)
			.on_press(move || change(next.clone()))
	};
	let main = several && index == 0;
	View()
		.role(Role::Group)
		.aria_label(if main {
			format!("{name}, {}", En.tax_where_main())
		} else {
			name.clone()
		})
		.test_id(format!("tax-country-{}", answers[index].country_code))
		.class("min-h-12 w-full flex-row items-center gap-2 rounded-xl border-2 px-3 py-1")
		.class(crate::theme::BORDER_BALLPOINT)
		.class(crate::theme::BG_SELECT)
		.child(Icon::Check.draw("size-5 shrink-0", BALLPOINT))
		.child(
			View()
				.class("min-w-0 flex-1 flex-row flex-wrap items-center gap-x-2")
				.child(Text(name.clone()).class("text-base font-semibold"))
				.children(main.then(|| {
					Text(En.tax_where_main())
						.class("text-sm")
						.class(crate::theme::TEXT_INK_2)
				})),
		)
		.child(remove)
}

/// How tax is owed in one of several countries, and a way to make it the
/// main one. Neither answer is chosen until the person chooses.
fn basis(
	answers: &[TaxCountryAnswer],
	index: usize,
	busy: Option<&'static str>,
	change: &(impl Fn(Vec<TaxCountryAnswer>) + Clone + Send + Sync + 'static),
) -> Element {
	let name = country_name(&answers[index].country_code);
	let options = [
		(TaxBasis::Resident, En.tax_where_resident()),
		(TaxBasis::Liable, En.tax_where_liable()),
	]
	.map(|(value, label)| {
		let mut next = answers.to_vec();
		let picked = next[index].basis == Some(value);
		next[index].basis = Some(value);
		let change = change.clone();
		calm_forms::choice_disabled(label, picked, busy.is_some())
			.aria_label(format!("{name}: {label}"))
			.on_press(move || change(next.clone()))
	});
	let make_main = (index > 0).then(|| {
		let mut next = answers.to_vec();
		let answer = next.remove(index);
		next.insert(0, answer);
		let change = change.clone();
		calm::action(En.tax_where_make_main(&name))
			.class("self-start")
			.unavailable(busy)
			.on_press(move || change(next.clone()))
	});
	View()
		.class("w-full gap-1 ps-3")
		.child(calm_forms::choice_group(&En.tax_where_how(&name), options))
		.children(make_main)
}

fn quiet(text: &str) -> Element {
	Text(text.to_owned())
		.class("w-full text-sm")
		.class(crate::theme::TEXT_INK_2)
}

/// Says that `others` are saved and not worked out, above any figure for
/// `main`; nothing when there are none.
pub(crate) fn not_worked_out(main: &str, others: &[String]) -> Option<Element> {
	(!others.is_empty()).then(|| {
		View()
			.role(Role::Note)
			.test_id("tax-other-countries")
			.class("w-full max-w-[60rem] gap-1 rounded-lg border-2 px-3.5 py-2.5")
			.class(crate::theme::BORDER_SUN_PEN)
			.class(crate::theme::BG_SUN_WASH)
			.child(
				Text(En.tax_others_title(&country_name(main)))
					.class("w-full text-base font-semibold")
					.class(crate::theme::TEXT_INK),
			)
			.child(
				Text(En.tax_others_message(&names(others)))
					.class("w-full text-sm")
					.class(crate::theme::TEXT_INK),
			)
	})
}

/// Why the main country cannot become another one, and what to do about it.
pub(crate) fn refusal(problem: CountryProblem, country: &str) -> String {
	match problem {
		CountryProblem::NotServed => En.budget_country_not_served().to_owned(),
		CountryProblem::TaxProfile => En.budget_country_tax_details(country),
		CountryProblem::Books => En.budget_country_books(country),
		CountryProblem::LinkedBudget => En.budget_country_linked(country),
		CountryProblem::TaxCategories => En.budget_country_categories(country),
	}
}

/// The question on the Taxes page: the countries being chosen, and saving
/// them.
#[derive(Clone)]
pub(crate) struct Asking {
	pub(crate) session: Session,
	pub(crate) entity_id: String,
	/// The answer so far; `None` while the question is not open.
	pub(crate) draft: RwSignal<Option<Vec<TaxCountryAnswer>>>,
	pub(crate) saving: RwSignal<bool>,
	pub(crate) problem: RwSignal<String>,
}

impl Asking {
	pub(crate) fn new(session: &Session, entity_id: &str) -> Self {
		Self {
			session: session.clone(),
			entity_id: entity_id.to_owned(),
			draft: remember_keyed(&(entity_id, "tax-countries"), || None),
			saving: remember_keyed(&(entity_id, "tax-countries-saving"), || false),
			problem: remember_keyed(&(entity_id, "tax-countries-problem"), String::new),
		}
	}

	/// Opens the question on what is saved.
	pub(crate) fn open(&self) {
		let asking = self.clone();
		self.problem.set(String::new());
		tasks::spawn(async move {
			let id = asking.entity_id.clone();
			let saved = asking
				.session
				.request(move |client, token| {
					let id = id.clone();
					async move { client.tax_countries(&token, &id).await }
				})
				.await;
			match saved {
				Ok(saved) => {
					asking
						.draft
						.try_set(Some(saved.countries.into_iter().map(Into::into).collect()));
				}
				Err(_) => {
					asking.problem.try_set(En.tax_where_load_error().to_owned());
				}
			}
		});
	}

	/// Saves the answer once, then hands over the budget as saved.
	fn save(&self, entity: &Entity, saved: impl Fn(Entity) + Send + Sync + 'static) {
		if self.saving.get_untracked() {
			return;
		}
		let answers = self.draft.get_untracked().unwrap_or_default();
		if answers.is_empty() {
			self.problem.set(En.tax_where_missing_here().to_owned());
			return;
		}
		self.saving.set(true);
		self.problem.set(String::new());
		let asking = self.clone();
		let country = country_name(&entity.country_code);
		tasks::spawn(async move {
			let id = asking.entity_id.clone();
			let generation = asking.session.generation();
			let result = asking
				.session
				.request_once(generation, move |client, token| async move {
					client.save_tax_countries(&token, &id, &answers).await
				})
				.await;
			if asking.session.generation() != generation
				|| asking.saving.try_get_untracked().is_none()
			{
				return;
			}
			asking.saving.set(false);
			match result {
				Ok(answer) => {
					asking.session.remember_entities([answer.entity.clone()]);
					asking.draft.set(None);
					saved(answer.entity);
				}
				Err(SessionError::Request(Error::Server {
					exception: Some(ServerException::Country(problem)),
					..
				})) => asking.problem.set(refusal(problem, &country)),
				Err(_) => asking.problem.set(En.tax_where_save_error().to_owned()),
			}
		});
	}

	/// The question for `entity`, with Save, and a way back when it already
	/// has an answer. Someone who does not own the budget is told who can.
	pub(crate) fn view(
		&self,
		entity: &Entity,
		saved: impl Fn(Entity) + Clone + Send + Sync + 'static,
	) -> Element {
		let head = View()
			.class("w-full gap-1")
			.child(calm::section_heading(title(entity.kind)))
			.child(Text(En.tax_where_why()).class("w-full max-w-[44rem]"));
		if !self.session.is_account(&entity.owner_id) {
			return card(head.child(Text(En.tax_where_owner()).class("w-full")));
		}
		let busy = self.saving.get().then(|| En.tax_saving());
		let answers = self.draft.get().unwrap_or_default();
		let draft = self.draft;
		let problem = self.problem.get();
		let said = self.problem;
		let save = {
			let asking = self.clone();
			let entity = entity.clone();
			SketchPrimary(En.tax_where_save())
				.class("max-w-xs")
				.unavailable(busy)
				.on_press(move || asking.save(&entity, saved.clone()))
		};
		card(
			head.class("gap-3")
				.child(quiet(En.tax_where_hint()))
				.child(question("taxes", &answers, None, busy, move |next| {
					said.set(String::new());
					draft.set(Some(next));
				}))
				.children((!problem.is_empty()).then(|| {
					Text(problem)
						.role(Role::Alert)
						.class("w-full text-sm")
						.class(crate::theme::TEXT_OVERSPENT_PEN)
				}))
				.child(
					View()
						.class("flex-row flex-wrap items-center gap-x-6 gap-y-2")
						.child(save)
						.children(entity.tax_country().is_some().then(|| {
							calm::action(En.tax_where_cancel())
								.unavailable(busy)
								.on_press(move || {
									said.set(String::new());
									draft.set(None);
								})
						})),
				),
		)
	}

	/// The country Taxes works out, and for the owner a way to change where
	/// the budget pays tax.
	pub(crate) fn paid_in(&self, entity: &Entity) -> Option<Element> {
		let country = entity.tax_country()?;
		let asking = self.clone();
		let problem = self.problem.get();
		Some(
			View()
				.class("w-full gap-1")
				.child(
					View()
						.class("w-full flex-row flex-wrap items-center gap-x-4")
						.child(
							Text(En.tax_where_paid(&country_name(country)))
								.class("text-sm")
								.class(crate::theme::TEXT_INK_2),
						)
						.children(self.session.is_account(&entity.owner_id).then(|| {
							calm::action(En.tax_where_edit()).on_press(move || asking.open())
						})),
				)
				.children((!problem.is_empty()).then(|| {
					Text(problem)
						.role(Role::Alert)
						.class("text-sm")
						.class(crate::theme::TEXT_OVERSPENT_PEN)
				})),
		)
	}
}

fn card(content: Element) -> Element {
	crate::components::sketch::sticker(
		crate::theme::ORANGE,
		29,
		View().class("w-full gap-3 p-5").child(content),
	)
}
