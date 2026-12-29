//! Setting up a budget in three steps: the budget, the money in its first
//! account, and the categories it starts with. The first run after signing
//! up and "New budget" both come here.
//!
//! Every answer lives in the session's setup memory, so going back, leaving
//! and coming back, or signing in again after the session expires keeps what
//! was typed. The address names the step.
use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_router::Route;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::EntityKind;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::Sign;

use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::nest::small_mark;
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::number_field::Pad;
use crate::components::sketch::HandButton;
use crate::components::sketch::NumberLook;
use crate::components::sketch::labeled_editor;
use crate::components::sketch::long_sticker;
use crate::components::sketch::ruled_editor;
use crate::components::tax::countries as tax_countries;
use crate::navigation;
use crate::routes::Budgets;
use crate::routes::Goals;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::routes::index::entry_page_in;
use crate::routes::index::entry_title;
use crate::services::session;
use crate::services::session::Session;
use crate::services::setup;
use crate::services::setup::CategoryDraft;
use crate::services::setup::CurrencyOf;
use crate::services::setup::Field;
use crate::services::setup::GroupDraft;
use crate::services::setup::SetupDraft;
use crate::services::setup::SetupMemory;
use crate::services::setup::Starter;
use crate::services::setup::Step;
use crate::services::tasks;
use crate::theme::*;

/// Setup's address. Steps replace one another in history, so Back in the
/// browser leaves setup rather than stepping through it, and a finished
/// setup is never a step back from the goals it opens on.
#[derive(Route, Clone, Debug, PartialEq)]
pub struct Create {
	/// The step: `money` or `categories`; the first step when absent.
	pub step: Option<String>,
	/// `return` when Hosted Link brings the person back to the money step.
	pub bank: Option<String>,
}

impl Create {
	/// Setup at its first step, or wherever an unfinished setup stopped.
	pub fn new() -> Self {
		Self {
			step: None,
			bank: None,
		}
	}

	pub(crate) fn at(step: Step) -> Self {
		Self {
			step: step.query(),
			bank: None,
		}
	}

	/// The money step as Hosted Link comes back to it, which the server
	/// names in `createLinkToken`.
	pub(crate) fn bank_return() -> Self {
		Self {
			step: Step::Money.query(),
			bank: Some("return".into()),
		}
	}

	/// Whether this is the address Hosted Link came back to.
	pub(crate) fn from_bank(&self) -> bool {
		*self == Self::bank_return()
	}
}

impl Default for Create {
	fn default() -> Self {
		Self::new()
	}
}

/// Focus for each answer a problem can be about.
#[derive(Clone, Copy)]
struct Focus {
	name: FocusRequest,
	currency: FocusRequest,
	account_currency: FocusRequest,
	tax: FocusRequest,
	zone: FocusRequest,
	account_name: FocusRequest,
	balance: FocusRequest,
	categories: FocusRequest,
}

impl Focus {
	fn new() -> Self {
		Self {
			name: FocusRequest::new(),
			currency: FocusRequest::new(),
			account_currency: FocusRequest::new(),
			tax: FocusRequest::new(),
			zone: FocusRequest::new(),
			account_name: FocusRequest::new(),
			balance: FocusRequest::new(),
			categories: FocusRequest::new(),
		}
	}

	fn of(self, field: Field) -> FocusRequest {
		match field {
			Field::Name => self.name,
			Field::Currency => self.currency,
			Field::AccountCurrency => self.account_currency,
			Field::Tax => self.tax,
			Field::Year | Field::Zone => self.zone,
			Field::AccountName => self.account_name,
			Field::Balance => self.balance,
		}
	}
}

#[component]
pub fn Page(route: &Create, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};
	let memory = session.setup();

	if !session.is_signed_in() {
		let navigation = navigation.clone();
		let sentence = if memory.draft_untracked().is_some() {
			"Sign in to carry on setting up your budget. Everything you typed is kept."
		} else {
			"Sign in to set up a budget."
		};
		// A title says where this is, and Home is a way out, as on every
		// signed-out page.
		let back = calm::back(&navigation, "Home", crate::routes::Home);
		return calm::page(
			Some(back),
			None,
			"Set up your budget",
			View().class("gap-5").child(Text(sentence)).child(
				HandButton::builder()
					.label("Sign in")
					.theme(OPENBUDGET)
					.variant(ButtonVariant::Primary)
					.class(BODY)
					.on_press(move || navigation.navigate(Login))
					.build(),
			),
		)
		.class(GUTTER);
	}

	let generation = session.generation();
	{
		let memory = memory.clone();
		let session = session.clone();
		remember_keyed(&generation, move || {
			memory.resume(&session);
			if memory.draft_untracked().is_none() {
				let sketch = memory.sketch.get_untracked();
				let mut draft = setup::suggested(sketch.as_ref());
				let known = session.remembered_entity_ids();
				draft.first_run = known.is_empty();
				draft.progress.known_entities = known;
				memory.start(draft);
			}
		});
	}
	let Some(draft) = memory.draft() else {
		return calm::status("Getting setup ready…");
	};
	let running = memory.running.get();
	let step = match Step::from_query(route.step.as_deref()) {
		_ if draft.progress.started => Step::Categories,
		// Linking a bank made the budget: its own answers are fixed.
		Step::Budget if draft.budget_fixed() || memory.linking().is_some() => Step::Money,
		step => step,
	};
	let focus = Focus::new();
	// A problem shows once Continue has been pressed on its step, so
	// nothing is marked wrong before the person has finished typing.
	let tried_on = |step: Step| remember_keyed(&(generation, step.number()), || false);
	let tried = tried_on(step);
	let more = remember_keyed(&generation, || false);
	// Whether each step's search for another currency is open.
	let other_currency = [CurrencyOf::Budget, CurrencyOf::Account]
		.map(|of| remember_keyed(&(generation, of), || false));
	let sketch = memory.sketch.get();

	let intro = intro(step, &draft);
	let (main, footer) = if draft.progress.started {
		(making(&session, &memory, navigation, &draft, running), None)
	} else {
		let context = Context {
			session: session.clone(),
			memory: memory.clone(),
			navigation: navigation.clone(),
			focus,
			tried,
			budget_tried: if step == Step::Budget {
				tried
			} else {
				tried_on(Step::Budget)
			},
		};
		let (body, actions) = match step {
			Step::Budget => budget_step(&context, &draft, more, other_currency[0], sketch.as_ref()),
			Step::Money => money_step(&context, &draft, other_currency[1], route.from_bank()),
			Step::Categories => categories_step(&context, &draft, sketch.as_ref()),
		};
		if navigation::table_width() {
			(body.child(actions.in_flow()), None)
		} else {
			(body, Some(actions.pinned()))
		}
	};
	// A long step scrolls under its title rather than centring it.
	let page = entry_page_in(
		step_hue(step),
		intro.class("pt-5 md:self-start md:pt-10"),
		main.test_id("setup-step"),
		None,
	);
	match footer {
		// The step's action stays under the thumb on a phone, however long
		// the step is.
		Some(footer) => {
			View()
				.class("h-screen w-full")
				.class(paper_ground())
				.child(page.class("min-h-0 flex-1"))
				.child(footer)
		}
		None => page,
	}
}

/// What a step's controls need.
struct Context {
	session: Session,
	memory: SetupMemory,
	navigation: Navigation,
	focus: Focus,
	tried: RwSignal<bool>,
	/// The first step's own, for linking a bank to send the person back to
	/// an answer it cannot make a budget from.
	budget_tried: RwSignal<bool>,
}

/// The colour of a step's card and of its place in the step list: what the
/// step makes, in the colour that part of the app wears. Accounts are mint
/// and the Plan is pink; the budget that holds them both starts on sky.
fn step_hue(step: Step) -> Hue {
	match step {
		Step::Budget => SKY,
		Step::Money => MINT,
		Step::Categories => PINK,
	}
}

/// The step list, the step's title and what it is for.
fn intro(step: Step, draft: &SetupDraft) -> Element {
	let (title, lead) = match step {
		Step::Budget if draft.first_run => {
			(
				"Set up your budget",
				"Three short steps, and every pound you have gets a job.",
			)
		}
		Step::Budget => {
			(
				"New budget",
				"Name it, say who it is for, and choose its main currency.",
			)
		}
		Step::Money if !draft.banks.is_empty() => ("Your money today", En.setup_bank_lead()),
		Step::Money => {
			(
				"Your money today",
				"The account you spend from most, as your bank shows it now.",
			)
		}
		Step::Categories => {
			(
				"What is your money for?",
				"Start from a ready-made set, then rename or untick any that don’t fit.",
			)
		}
	};
	let lead = if step == Step::Budget && draft.first_run {
		lead.replace(
			"pound",
			openbudget_money::currency_for_code(&draft.currency)
				.and_then(|currency| crate::components::envelope_demo::unit_name(currency.code))
				.unwrap_or("pound"),
		)
	} else {
		lead.to_owned()
	};
	View()
		.class("gap-2 md:gap-5")
		.child(
			View()
				.class("flex-row items-center gap-2.5")
				.child(small_mark("size-9"))
				.child(steps(step, draft.progress.started)),
		)
		.child(
			entry_title(title)
				.class("text-[1.75rem] md:text-4xl lg:text-5xl")
				.class(LARGE_LEADING),
		)
		.child(Text(lead).class("text-base md:text-lg"))
		.children((step == Step::Budget).then(|| preview(draft)))
}

/// The budget as it will look, drawn while it is named: its own colour,
/// name, kind and currency. Wide windows only, beside the form.
fn preview(draft: &SetupDraft) -> Element {
	let name = Some(draft.name.trim())
		.filter(|name| !name.is_empty())
		.unwrap_or("Your budget");
	let hue = crate::theme::hue_for(name);
	let (badge, words) = hue.badge();
	let on = crate::theme::OPENBUDGET.on(hue.wash);
	let initial: String = name
		.chars()
		.find(|c| c.is_alphanumeric())
		.map(|c| c.to_uppercase().collect())
		.unwrap_or_default();
	let currency = openbudget_money::currency_for_code(&draft.currency)
		.map_or_else(|| draft.currency.clone(), |currency| currency.display_name.to_owned());
	View()
		.aria_hidden(true)
		.test_id("setup-preview")
		.class("hidden w-[20rem] pt-4 md:flex")
		.child(crate::components::sketch::sticker(
			hue,
			44,
			View()
				.class("flex-row items-center gap-3 px-4 pt-4 pb-5")
				.child(
					View()
						.class("size-12 shrink-0 items-center justify-center rounded-2xl border-2")
						.class(tone_class("bg", badge))
						.class(tone_class("border", hue.pen))
						.child(
							Text(initial)
								.class("text-xl font-bold")
								.class(tone_class("text", words)),
						),
				)
				.child(
					View()
						.class("min-w-0 flex-1 gap-0.5")
						.child(
							calm::one_line(
								name,
								calm::Line::Body,
								&format!("font-bold {}", tone_class("text", on)),
							),
						)
						.child(
							Text(format!(
								"{} · {currency}",
								crate::components::budget_picker::kind_name(draft.kind)
							))
							.class("text-sm")
							.class(tone_class("text", on)),
						),
				),
		))
}

/// Where the person is in setup: three named steps, the current one marked.
fn steps(current: Step, started: bool) -> Element {
	let items = Step::ALL.into_iter().map(|step| {
		let done = step.number() < current.number() || started;
		let here = step == current && !started;
		let hue = step_hue(step);
		// Each step is a tile in the colour of its card: filled once it is
		// reached, and an outline while it waits.
		let (tile, words) = if here || done { (hue.pen, OPENBUDGET.on(hue.pen)) } else { (TRANSPARENT, INK_2) };
		let marker = if done {
			Icon::Check.draw("size-4", words)
		} else {
			Text(step.number().to_string())
				.class(FIGURES)
				.class("text-sm leading-5")
				.class(tone_class("text", words))
		};
		View()
			.class("flex-row items-center gap-1.5 rounded-[0.75rem] py-1 pl-1 pr-2")
			.class(if here { tone_class("bg", hue.wash) } else { String::new() })
			.child(
				View()
					.class("size-6 items-center justify-center rounded-lg border-2")
					.class(tone_class("border", hue.pen))
					.class(tone_class("bg", tile))
					.child(marker),
			)
			.child(
				Text(step.label())
					.class("text-sm leading-5")
					.class(if here { "font-semibold" } else { "" })
					.class(tone_class("text", if here { INK } else { INK_2 })),
			)
	});
	View()
		.role(Role::Group)
		.aria_label(if started {
			"Making your budget".to_owned()
		} else {
			format!("Step {} of 3: {}", current.number(), current.label())
		})
		.test_id("setup-steps")
		.class("min-w-0 flex-row flex-wrap items-center gap-x-1 gap-y-1")
		.children(items.map(|item| item.aria_hidden(true)))
}

/// A problem with an answer, set under it.
fn problem(text: impl Into<String>) -> Element {
	Text(text.into())
		.role(Role::Alert)
		.class("text-sm")
		.class(crate::theme::TEXT_OVERSPENT_PEN)
}

/// A heading over a group of choices.
fn label(text: &str) -> Element {
	Text(text.to_owned()).class("text-base font-semibold")
}

/// A step's primary action and the way back.
struct Actions {
	primary: Element,
	back: Option<Element>,
}

impl Actions {
	/// Under the step's answers, as the table width shows them.
	fn in_flow(self) -> Element {
		View()
			.class("w-full flex-row flex-wrap items-center gap-x-6 gap-y-1 pt-2")
			.child(self.primary)
			.children(self.back)
	}

	/// Pinned to the foot of a phone screen: Back, then the primary across
	/// the rest of the width.
	fn pinned(self) -> Element {
		View()
			.class("w-full shrink-0 gap-2 px-5 pt-0 pb-safe-offset-3")
			.class(paper_ground())
			.test_id("setup-footer")
			.child(calm::rule(calm::Rule::Light))
			.child(
				View()
					.class("flex-row items-center gap-3")
					.children(self.back.map(|back| back.class("shrink-0")))
					.child(self.primary.class("min-w-0 flex-1")),
			)
	}
}

/// Actions where there is no step to return to, as when making stops.
fn actions(primary: Element, back: Option<Element>, extra: Option<Element>) -> Element {
	View()
		.class("w-full flex-row flex-wrap items-center gap-x-6 gap-y-1 pt-2")
		.child(primary)
		.children(extra)
		.children(back)
}

fn primary(label: &str, on_press: impl Fn() + Send + Sync + 'static) -> Element {
	primary_unless(None, label, on_press)
}

/// A step's primary action, which waits while there is a reason to.
fn primary_unless(
	reason: Option<&'static str>,
	label: &str,
	on_press: impl Fn() + Send + Sync + 'static,
) -> Element {
	crate::components::sketch::lifted(
		HandButton::builder()
			.label(label)
			.theme(OPENBUDGET)
			.variant(ButtonVariant::Primary)
			.class(format!("{BODY} min-h-11 md:px-10"))
			.on_press(on_press)
			.build()
			.unavailable(reason)
			.test_id("primary-action"),
		"",
	)
}

fn budget_step(
	context: &Context,
	draft: &SetupDraft,
	more: RwSignal<bool>,
	other_currency: RwSignal<bool>,
	sketch: Option<&setup::SketchPlay>,
) -> (Element, Actions) {
	let memory = context.memory.clone();
	let shown = context
		.tried
		.get()
		.then(|| draft.budget_problem())
		.flatten();
	let problem_for = |field: Field| {
		shown
			.filter(|(about, _)| *about == field)
			.map(|(_, text)| problem(text))
	};
	let next = {
		let memory = memory.clone();
		let navigation = context.navigation.clone();
		let focus = context.focus;
		let tried = context.tried;
		move || {
			let Some(draft) = memory.draft_untracked() else {
				return;
			};
			match draft.budget_problem() {
				Some((field, _)) => {
					tried.set(true);
					match field {
						Field::Year | Field::Zone => more.set(true),
						Field::Currency => other_currency.set(true),
						_ => {}
					}
					focus.of(field).request();
				}
				None => navigation.replace(Create::at(Step::Money)),
			}
		}
	};
	let next = std::sync::Arc::new(next);

	let name = {
		let memory = memory.clone();
		let next = next.clone();
		labeled_editor(
			"Budget name",
			calm_forms::submits(
				TextInput()
					.value(draft.name.clone())
					.focus_on(context.focus.name)
					.on_change(move |value| memory.edit(|draft| draft.name = value.to_owned())),
				move || next(),
			),
			2,
		)
	};

	let kinds = setup::BUDGET_KINDS
		.into_iter()
		.map(|(kind, title, detail)| {
			let memory = memory.clone();
			let sketch = sketch.cloned();
			// A phone shows the kinds alone so Continue stays in reach; the
			// table width has room for what each is for.
			let detail = if navigation::table_width() { detail } else { "" };
			let (icon, hue) = match kind {
				EntityKind::Individual => (Icon::HouseHeart, PINK),
				EntityKind::SoleTrader => (Icon::Hammer, TEAL),
				EntityKind::Company => (Icon::Books, INDIGO),
			};
			calm_forms::choice_card_edged(title, detail, icon, hue, draft.kind == kind)
				.on_press(move || {
					memory.edit(|draft| draft.set_kind(kind, sketch.as_ref()));
				})
		});

	let note = if openbudget_money::currency_for_code(&draft.currency).is_some() {
		"Your totals show in this currency. Each account can have its own."
	} else {
		"Choose your main currency."
	};
	let currency = currency_choice(
		context,
		draft,
		CurrencyOf::Budget,
		"Main currency",
		other_currency,
		Some(note.to_owned()),
		problem_for(Field::Currency),
		{
			let next = next.clone();
			move || next()
		},
	);

	let open = more.get();
	let detail_field = |label: &str,
	                    value: String,
	                    seed: i64,
	                    focus: FocusRequest,
	                    apply: fn(&mut SetupDraft, String)| {
		let memory = memory.clone();
		let next = next.clone();
		labeled_editor(
			label,
			calm_forms::submits(
				TextInput()
					.value(value)
					.focus_on(focus)
					.on_change(move |value| {
						let value = value.to_owned();
						memory.edit(|draft| apply(draft, value));
					}),
				move || next(),
			),
			seed,
		)
	};
	let details = open.then(|| {
		View()
			.class("gap-3")
			.child(detail_field(
				"Time zone",
				draft.zone.clone(),
				6,
				context.focus.zone,
				|draft, value| draft.zone = value,
			))
			.children(problem_for(Field::Zone))
			.child(setup::location::picker(&memory, draft))
			.children(problem_for(Field::Year))
	});

	// Setting up a first budget has nowhere to go back to, so its way out is
	// signing out: the wrong account, or not now.
	let back = Some(if draft.first_run {
		crate::components::budget_navigation::sign_out(&context.navigation, context.session.clone())
			.test_id("setup-sign-out")
	} else {
		calm::back(&context.navigation, "Budgets", Budgets::new())
	});
	let body = View()
		.class("gap-4 md:gap-5")
		.child(name)
		.children(problem_for(Field::Name))
		.child(
			View()
				.class("gap-2")
				.child(label("Who is it for?"))
				.child(calm_forms::radio_group("Who is it for?", "gap-2", kinds)),
		)
		.child(tax_choice(context, draft, problem_for(Field::Tax)))
		.child(currency)
		.child(
			ledger_layout::quiet_action(
				En.setup_zone_and_year(),
				if open { Icon::Up } else { Icon::Down },
			)
			.aria_expanded(open)
			.on_press(move || more.set(!open))
			.class("self-start"),
		)
		.children(details);
	(
		body,
		Actions {
			primary: primary("Continue", move || next()),
			back,
		},
	)
}

/// Where tax is paid, asked in plain view with nothing chosen. The country
/// the browser points to is one tap away, and saying later is an answer too.
fn tax_choice(context: &Context, draft: &SetupDraft, problem: Option<Element>) -> Element {
	let title = tax_countries::title(draft.kind);
	let memory = context.memory.clone();
	let part = View()
		.class("gap-2")
		.test_id("setup-tax")
		.child(label(title).focus_on(context.focus.tax));
	let quiet = |text: &'static str| {
		Text(text)
			.class("text-[0.8125rem]")
			.class(crate::theme::TEXT_INK_3)
	};
	if draft.tax_later {
		return part.child(quiet(En.tax_where_later_note())).child(
			calm::action(En.tax_where_now())
				.class("self-start")
				.on_press(move || memory.edit(|draft| draft.tax_later = false)),
		);
	}
	let later = context.memory.clone();
	part.child(tax_countries::question(
		"setup",
		&draft.tax,
		draft.tax_hint,
		None,
		move |answers| memory.edit(|draft| draft.set_tax(answers)),
	))
	.children(problem)
	.child(
		calm::action(En.tax_where_later())
			.class("self-start")
			.on_press(move || later.edit(SetupDraft::say_tax_later)),
	)
}

/// A currency's visible name: its code, then its symbol in brackets when the
/// symbol says something the code does not (`GBP (£)`, but `CHF`).
fn currency_label(currency: &openbudget_money::Currency) -> String {
	// Some symbols end in a no-break space (`zł\u{a0}`), and some are only
	// the code and one (`CHF\u{a0}`).
	let symbol = currency.symbol.trim();
	if symbol.is_empty() || symbol == currency.code {
		currency.code.to_owned()
	} else {
		format!("{} ({symbol})", currency.code)
	}
}

/// Choosing a currency: the common ones, then a way to any other.
#[allow(clippy::too_many_arguments)]
fn currency_choice(
	context: &Context,
	draft: &SetupDraft,
	of: CurrencyOf,
	name: &'static str,
	other: RwSignal<bool>,
	note: Option<String>,
	problem: Option<Element>,
	next: impl Fn() + Send + Sync + 'static,
) -> Element {
	let selected = draft.currency_of(of);
	let mut codes: Vec<&str> = setup::COMMON_CURRENCIES.to_vec();
	if let Some(currency) = openbudget_money::currency_for_code(selected)
		&& !codes.contains(&currency.code)
	{
		codes.push(currency.code);
	}
	let options = codes.into_iter().filter_map(|code| {
		let currency = openbudget_money::currency_for_code(code)?;
		let memory = context.memory.clone();
		Some(
			// Three to a row. A phone has no room for three equal columns, so
			// there each is as wide as its label, which then never wraps.
			calm_forms::choice(&currency_label(currency), selected == code)
				.class("basis-auto grow gap-x-1.5 pl-2 pr-2")
				.class("sm:basis-[30%] sm:gap-x-2 sm:pl-3 sm:pr-3")
				.aria_label(format!("{} ({code})", currency.display_name))
				.on_press(move || memory.edit(|draft| draft.set_currency(of, code.to_owned()))),
		)
	});
	let open = other.get();
	let (beside, problem) = if open {
		(None, problem)
	} else {
		(problem, None)
	};
	let details = open.then(|| {
		let memory = context.memory.clone();
		View()
			.class("gap-3")
			.child(labeled_editor(
				"Currency code",
				calm_forms::submits(
					TextInput()
						.value(selected.to_owned())
						.focus_on(context.focus.of(of.field()))
						.on_change(move |value| {
							let code = value.trim().to_ascii_uppercase();
							memory.edit(|draft| draft.set_currency(of, code));
						}),
					next,
				),
				4,
			))
			.children(problem)
			.child(setup::location::currency_picker(&context.memory, draft, of))
	});
	View()
		.class("gap-2")
		.child(label(name))
		.child(
			calm_forms::radio_group(
				name,
				"flex-row flex-wrap gap-x-2 gap-y-2 sm:gap-x-3",
				options,
			)
			.test_id("setup-currencies"),
		)
		.children(beside)
		.children(note.map(|note| {
			Text(note)
				.class("pt-1 text-[0.8125rem]")
				.class(crate::theme::TEXT_INK_3)
		}))
		.child(
			ledger_layout::quiet_action("Other currency", if open { Icon::Up } else { Icon::Down })
				.aria_expanded(open)
				.on_press(move || other.set(!open))
				.class("self-start"),
		)
		.children(details)
}

fn money_step(
	context: &Context,
	draft: &SetupDraft,
	other_currency: RwSignal<bool>,
	from_bank: bool,
) -> (Element, Actions) {
	let memory = context.memory.clone();
	let bank = setup::bank::section(
		&context.session,
		&memory,
		&context.navigation,
		draft,
		from_bank,
		{
			let session = context.session.clone();
			let memory = memory.clone();
			let navigation = context.navigation.clone();
			let budget_tried = context.budget_tried;
			move || {
				// The budget is made from the first step's answers.
				let problem = memory
					.draft_untracked()
					.and_then(|draft| draft.budget_problem());
				if problem.is_some() {
					budget_tried.set(true);
					navigation.replace(Create::at(Step::Budget));
				} else {
					setup::bank::start(&session, &memory);
				}
			}
		},
	);
	let waits = memory.linking();
	// A made budget's own answers are fixed, so there is no going back.
	let back = (!draft.budget_fixed()).then(|| {
		back_to(&context.navigation, Step::Budget).unavailable(waits)
	});
	let shown = context.tried.get().then(|| draft.money_problem()).flatten();
	let problem_for = |field: Field| {
		shown
			.filter(|(about, _)| *about == field)
			.map(|(_, text)| problem(text))
	};
	let field = {
		let (reads, writes) = (memory.clone(), memory.clone());
		NumberField::new(
			&"setup-balance",
			Kind::money(draft.currency_of(CurrencyOf::Account), Sign::Signed),
			move || reads.draft_untracked().map(|draft| draft.balance),
			move |text| writes.edit(|draft| draft.balance = text),
		)
	};
	let next = std::sync::Arc::new({
		let memory = memory.clone();
		let navigation = context.navigation.clone();
		let focus = context.focus;
		let tried = context.tried;
		let field = field.clone();
		move || {
			if memory.is_linking() {
				return;
			}
			// A linked bank hides the balance, so what is in it cannot stop them.
			let typed = memory
				.draft_untracked()
				.is_some_and(|draft| draft.banks.is_empty());
			if typed && !field.settle() {
				focus.of(Field::Balance).request();
				return;
			}
			memory.edit(|draft| draft.skip_account = false);
			let Some(draft) = memory.draft_untracked() else {
				return;
			};
			match draft.money_problem() {
				Some((field, _)) => {
					tried.set(true);
					if field == Field::AccountCurrency {
						other_currency.set(true);
					}
					focus.of(field).request();
				}
				None => navigation.replace(Create::at(Step::Categories)),
			}
		}
	});
	let skip = {
		let memory = memory.clone();
		let navigation = context.navigation.clone();
		move || {
			memory.edit(|draft| draft.skip_account = true);
			navigation.replace(Create::at(Step::Categories));
		}
	};

	let name = {
		let memory = memory.clone();
		let next = next.clone();
		labeled_editor(
			"Account name",
			calm_forms::submits(
				TextInput()
					.value(draft.account_name.clone())
					.focus_on(context.focus.account_name)
					.on_change(move |value| {
						memory.edit(|draft| draft.account_name = value.to_owned());
					}),
				move || next(),
			),
			2,
		)
	};
	let kinds = setup::ACCOUNT_KINDS.into_iter().map(|(kind, title)| {
		let memory = memory.clone();
		let (icon, hue) = calm_forms::account_kind_look(kind);
		calm_forms::choice_tile_edged(title, icon, hue, hue.pen, draft.account_kind == kind)
			.on_press(move || memory.edit(|draft| draft.account_kind = kind))
	});

	let currency = draft.currency_of(CurrencyOf::Account).to_owned();
	let chosen = openbudget_money::currency_for_code(&currency);
	let main = openbudget_money::currency_for_code(&draft.currency);
	let note = match (chosen, main) {
		(None, _) => Some("Choose a currency.".to_owned()),
		(Some(chosen), Some(main)) if chosen.code != main.code => {
			Some(format!(
				"Your totals still show in {}.",
				currency_label(main)
			))
		}
		_ => None,
	};
	let currencies = currency_choice(
		context,
		draft,
		CurrencyOf::Account,
		"Currency",
		other_currency,
		note,
		problem_for(Field::AccountCurrency),
		{
			let next = next.clone();
			move || next()
		},
	);
	let symbol = openbudget_money::currency_symbol_for_code(&currency);
	let enter = {
		let next = next.clone();
		move || next()
	};
	// The field itself says what is wrong with a sum.
	let balance_problem = || {
		field
			.sum_problem(&draft.balance)
			.is_none()
			.then(|| problem_for(Field::Balance))
			.flatten()
	};
	let balance = if navigation::table_width() {
		field.editor(
			"Balance right now",
			NumberLook {
				symbol: "",
				hero: false,
				seed: 3,
			},
			&draft.balance,
			None,
			|input| {
				calm_forms::submits(
					input
						.placeholder(format!("{symbol}0"))
						.focus_on(context.focus.balance),
					enter,
				)
			},
		)
	} else {
		View()
			.class("gap-2")
			.child(label("Balance right now").aria_hidden(true))
			// Above the keypad: under it, a phone would not show it.
			.children(balance_problem())
			.child(
				field
					.pad(
						Pad {
							label: "Balance right now",
							focus: Some(context.focus.balance),
							..Pad::default()
						},
						&draft.balance,
						enter,
						None,
					)
					.test_id("setup-balance-pad"),
			)
	};
	let primary = primary_unless(waits, "Continue", {
		let next = next.clone();
		move || next()
	});
	if !draft.banks.is_empty() {
		let body = View().class("gap-4 md:gap-5").children(bank);
		return (body, Actions { primary, back });
	}
	// While a code is being typed there may be no currency to name.
	let shows = chosen.map_or_else(String::new, |currency| {
		format!(", in {}", currency.symbol.trim())
	});

	let body = View()
		.class("gap-4 md:gap-5")
		.children(bank.map(|bank| bank.child(label(En.setup_bank_or()).class("pt-4"))))
		.child(name)
		.children(problem_for(Field::AccountName))
		.child(View().class("gap-2").child(label("Kind of account")).child(
			calm_forms::radio_group(
				"Kind of account",
				"flex-row flex-wrap gap-3",
				kinds,
			),
		))
		.child(currencies)
		.child(balance)
		.children(
			navigation::table_width()
				.then(balance_problem)
				.flatten(),
		)
		.child(
			Text(format!(
				"What your bank shows today{shows}. Owe money on a card? Make it a minus."
			))
			.class("text-sm")
			.class(crate::theme::TEXT_INK_2),
		)
		.child(
			calm::action("Skip, add accounts later")
				.unavailable(waits)
				.on_press(skip)
				.class("self-start"),
		);
	(body, Actions { primary, back })
}

/// Back to an earlier step, keeping everything typed.
fn back_to(navigation: &Navigation, step: Step) -> Element {
	let navigation = navigation.clone();
	calm::back_action("Back")
		.aria_label(format!("Back to {}", step.label().to_lowercase()))
		.test_id("setup-back")
		.on_press(move || navigation.replace(Create::at(step)))
		.class("self-start")
}

fn categories_step(
	context: &Context,
	draft: &SetupDraft,
	sketch: Option<&setup::SketchPlay>,
) -> (Element, Actions) {
	let memory = context.memory.clone();
	let shown = context
		.tried
		.get()
		.then(|| draft.categories_problem())
		.flatten();
	let create = {
		let memory = memory.clone();
		let session = context.session.clone();
		let navigation = context.navigation.clone();
		let focus = context.focus;
		let tried = context.tried;
		move || {
			let Some(draft) = memory.draft_untracked() else {
				return;
			};
			if draft.categories_problem().is_some() {
				tried.set(true);
				focus.categories.request();
				return;
			}
			start(&session, &memory, &navigation);
		}
	};

	let starters = Starter::offered(draft.kind, sketch)
		.into_iter()
		.map(|starter| {
			let memory = memory.clone();
			let sketch = sketch.cloned();
			let groups = starter.groups(sketch.as_ref());
			calm_forms::choice_detail(
				starter.label(),
				&starter.detail(sketch.as_ref()),
				draft.starter == starter,
			)
			.child(swatches(&groups))
			.on_press(move || {
				memory.edit(|draft| {
					draft.starter = starter;
					draft.groups = starter.groups(sketch.as_ref());
				});
			})
		});

	let hues = plan_hues(&draft.groups);
	let groups = draft
		.groups
		.iter()
		.enumerate()
		.map(|(group, draft_group)| group_editor(&memory, &draft.currency, &hues, group, draft_group));
	let add_group = {
		let memory = memory.clone();
		ledger_layout::quiet_action("Add a group", Icon::Add)
			.on_press(move || {
				memory.edit(|draft| {
					draft.groups.push(GroupDraft {
						name: "New group".into(),
						categories: vec![CategoryDraft::new("")],
					});
				});
			})
			.class("self-start")
	};
	let count = draft.kept_count();
	let groups_kept = draft.kept().count();
	let summary = format!(
		"{count} {} in {groups_kept} {}. You can rename, move and add more on Plan whenever you \
		 like.",
		if count == 1 { "category" } else { "categories" },
		if groups_kept == 1 { "group" } else { "groups" },
	);
	let label_text = if count == 0 {
		"Create budget".to_owned()
	} else {
		format!(
			"Create budget with {count} {}",
			if count == 1 { "category" } else { "categories" }
		)
	};

	let body = View()
		.class("gap-4 md:gap-5")
		.child(
			View()
				.class("gap-1")
				.child(label("Start from"))
				.child(calm_forms::radio_group("Start from", "gap-2", starters)),
		)
		.child(
			View()
				.class("gap-4")
				.focus_on(context.focus.categories)
				.aria_label("Your categories")
				.role(Role::Group)
				.test_id("setup-categories")
				.children(groups)
				.child(add_group),
		)
		.child(
			Text(summary)
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
		.children(shown.map(problem));
	(
		body,
		Actions {
			primary: primary(&label_text, create),
			back: Some(back_to(&context.navigation, Step::Money)),
		},
	)
}

/// The hue each category will have on Plan, by name: dealt as Plan deals
/// them, over the categories that will be made.
fn plan_hues(groups: &[GroupDraft]) -> std::collections::BTreeMap<String, Hue> {
	category_hues(
		groups
			.iter()
			.filter(|group| !group.name.trim().is_empty())
			.flat_map(|group| &group.categories)
			.filter(|category| category.keep)
			.map(|category| category.name.trim())
			.filter(|name| !name.is_empty()),
	)
}

/// The categories a starter brings, as a patch of their colours.
fn swatches(groups: &[GroupDraft]) -> Element {
	let hues = plan_hues(groups);
	let rows = groups.iter().map(|group| {
		View()
			.class("flex-row gap-1")
			.children(group.categories.iter().filter_map(|category| hues.get(category.name.trim())).map(|hue| {
				View()
					.class("size-3 rounded-[4px]")
					.class(tone_class("bg", hue.fill))
			}))
	});
	View()
		.aria_hidden(true)
		.class("shrink-0 gap-1 self-center")
		.children(rows)
}

/// One group, on a sticker in the hue it has on Plan: its name, then each
/// category with whether it is kept, its name, and an optional monthly
/// target. A kept category wears its own hue; one left out has none.
fn group_editor(
	memory: &SetupMemory,
	currency: &str,
	hues: &std::collections::BTreeMap<String, Hue>,
	group: usize,
	draft: &GroupDraft,
) -> Element {
	let group_hue = hue_for(&draft.name);
	let rename = {
		let memory = memory.clone();
		ruled_editor(
			TextInput()
				.value(draft.name.clone())
				.aria_label("Group name")
				.class("text-lg font-bold")
				.class(crate::theme::TEXT_INK)
				.on_change(move |value| {
					memory.edit(|draft| draft.groups[group].name = value.to_owned());
				}),
			group_hue.pen,
			3,
			("group", group),
		)
	};
	let group_name = draft.name.trim().to_owned();
	let rows = draft.categories.iter().enumerate().map(|(category, item)| {
		let hue = hues.get(item.name.trim()).copied().unwrap_or(group_hue);
		let line = if item.keep { hue.pen } else { CONTROL };
		// What is kept stands on a strip of its own hue, or on paper where
		// its group's card already wears that hue and would hide it.
		let ground = match (item.keep, hue == group_hue) {
			(true, true) => PAPER,
			(true, false) => hue.wash,
			(false, _) => TRANSPARENT,
		};
		let keep = {
			let memory = memory.clone();
			let spoken = if item.name.trim().is_empty() {
				format!("Keep new category in {group_name}")
			} else {
				format!("Keep {}", item.name.trim())
			};
			calm_forms::check_in(hue, spoken, item.keep, move |keep| {
				memory.edit(|draft| draft.groups[group].categories[category].keep = keep);
			})
		};
		let name = {
			let memory = memory.clone();
			ruled_editor(
				TextInput()
					.value(item.name.clone())
					.aria_label(format!("Category name, in {group_name}"))
					.placeholder("Category name")
					.class("text-base")
					.class(if item.keep { "font-semibold" } else { "" })
					.class(tone_class("text", if item.keep { INK } else { INK_3 }))
					.on_change(move |value| {
						memory.edit(|draft| {
							draft.groups[group].categories[category].name = value.to_owned();
						});
					}),
				line,
				5,
				("name", group, category),
			)
			// Wide enough for a name: on a very narrow screen, with large text
			// or a long target on a phone, the target takes a line of its own.
			.class("grow basis-[10rem] min-[900px]:basis-[8.5rem]")
		};
		let target = {
			let memory = memory.clone();
			let spoken = if item.name.trim().is_empty() {
				"Monthly target".to_owned()
			} else {
				format!("Monthly target for {}", item.name.trim())
			};
			let field = NumberField::of(
				&("setup-target", group, category),
				Kind::money(currency, Sign::Unsigned),
				&item.target,
				move |text| {
					memory.edit(|draft| {
						draft.groups[group].categories[category].target = text;
					});
				},
			);
			let hint = format!(
				"{}/month",
				openbudget_money::currency_symbol_for_code(currency)
			);
			let pad = field.open_pad(&spoken, &item.target, None);
			// An open keypad shows the figure itself, so the tag makes way:
			// one that grew as it was typed would move the keys.
			let tag = pad.is_none().then(|| {
				View()
					.class("ml-auto min-w-[5.25rem] shrink-0 min-[900px]:w-36")
					.child(field.tag(&spoken, &item.target, &hint, line, ("target", group, category)))
			});
			(tag, pad)
		};
		let (target, pad) = target;
		View()
			.role(Role::ListItem)
			.class("gap-1 rounded-xl py-1 pr-1")
			.class(tone_class("bg", ground))
			.child(
				View()
					.class("flex-row flex-wrap items-center gap-x-1")
					.child(keep)
					.child(name)
					.children(target),
			)
			.children(pad.map(|pad| pad.class("pl-1")))
	});
	let add = {
		let memory = memory.clone();
		ledger_layout::quiet_action(&format!("Add a category to {group_name}"), Icon::Add)
			.on_press(move || {
				memory.edit(|draft| draft.groups[group].categories.push(CategoryDraft::new("")));
			})
			.class("self-start")
	};
	long_sticker(
		group_hue,
		21 + 2 * group as i64,
		View()
			.class("gap-2 px-1.5 pb-3 pt-3 md:px-4 md:pb-4")
			.child(rename.class("mx-1.5 md:mx-1"))
			.child(
				View()
					.role(Role::List)
					.aria_label(format!("Categories in {group_name}"))
					.class("gap-1.5")
					.children(rows),
			)
			.child(add),
	)
}

/// Starts making the budget, or carries on after a stop.
fn start(session: &Session, memory: &SetupMemory, navigation: &Navigation) {
	if memory.running.get_untracked() || memory.is_linking() {
		return;
	}
	let (session, memory, navigation) = (session.clone(), memory.clone(), navigation.clone());
	tasks::spawn(async move {
		let outcome = setup::run(&session, &memory).await;
		if let setup::Outcome::Done(entity_id) = outcome {
			memory.finish(&session);
			if matches!(navigation.current(), crate::routes::Route::Create(_)) {
				// The last step: what the person wants their money to do,
				// which they can skip straight to the plan.
				navigation.replace(Goals::welcome(entity_id));
			}
		}
	});
}

/// The budget being made: each thing in order, ticked as it is made, and
/// what to do when something could not be.
fn making(
	session: &Session,
	memory: &SetupMemory,
	navigation: &Navigation,
	draft: &SetupDraft,
	running: bool,
) -> Element {
	let mut fresh = draft.clone();
	fresh.progress = setup::Progress::default();
	let all = fresh.pending();
	let pending = draft.pending();
	let failed = draft.progress.failed;
	let current = running.then(|| pending.first().copied()).flatten();
	let rows = all.iter().map(|made| {
		let (icon, tone, state) = if !pending.contains(made) {
			(Some(Icon::Check), BALLPOINT, "made")
		} else if failed.is_some_and(|(stopped, _)| stopped == *made) {
			(Some(Icon::Alert), OVERSPENT_PEN, "not made")
		} else if current == Some(*made) {
			(None, BALLPOINT, "making now")
		} else {
			(None, INK_3, "waiting")
		};
		let what = made.describe(draft);
		let what = what.strip_prefix("the ").map_or(what.clone(), capitalise);
		View()
			.role(Role::ListItem)
			.aria_label(format!("{what}, {state}"))
			.class("min-h-9 flex-row items-center gap-2")
			.child(
				View()
					.aria_hidden(true)
					.class("size-5 items-center justify-center")
					.children(match icon {
						Some(icon) => Some(icon.draw("size-4", tone)),
						None if current == Some(*made) => {
							Some(ledger_layout::pencil_mark(
								"M4 14 C30 6 60 20 96 10",
								"h-3 w-5 animate-pulse",
							))
						}
						None => None,
					}),
			)
			.child(
				Text(what)
					.aria_hidden(true)
					.class("min-w-0 flex-1 text-base")
					.class(tone_class(
						"text",
						if state == "waiting" { INK_3 } else { INK },
					)),
			)
	});
	let list = ScrollView().class("max-h-[24rem] w-full").child(
		View()
			.role(Role::List)
			.aria_label("What is being made")
			.class("gap-0.5")
			.children(rows),
	);

	let mut body = View().class("gap-4");
	if running {
		body = body.child(calm::status(format!(
			"Making your budget… {}",
			draft.progress_sentence()
		)));
	} else if let Some((stopped, lost)) = failed {
		let what = stopped.describe(draft);
		let mut sentence = if draft.progress.no_rate {
			format!(
				"There is no exchange rate from {} to {} yet, so {what} was not made. Try again in \
				 a few minutes. Everything ticked is saved, and nothing you typed is lost.",
				draft.currency_of(CurrencyOf::Account),
				draft.currency,
			)
		} else {
			format!(
				"Could not make {what}. Everything ticked is saved, and nothing you typed is lost."
			)
		};
		if lost {
			sentence.push_str(" If it was made after all, it is found and kept, not made twice.");
		}
		let carry_on = {
			let (session, memory, navigation) =
				(session.clone(), memory.clone(), navigation.clone());
			move || start(&session, &memory, &navigation)
		};
		let open_as_is = draft.progress.entity_id.clone().map(|entity_id| {
			let session = session.clone();
			let memory = memory.clone();
			let navigation = navigation.clone();
			calm::action("Open the budget as it is")
				.on_press(move || {
					memory.finish(&session);
					navigation.replace(Plan::new(entity_id.clone()));
				})
				.class("self-start")
		});
		body = body
			.child(
				Text(sentence)
					.role(Role::Alert)
					.class("text-base")
					.class(crate::theme::TEXT_OVERSPENT_PEN),
			)
			.child(
				Text(draft.progress_sentence())
					.class("text-sm")
					.class(crate::theme::TEXT_INK_2),
			)
			.child(actions(
				primary("Create the rest", carry_on),
				None,
				open_as_is,
			));
	} else {
		// Started, not running, nothing failed: the session ended mid-way
		// or the page was left; carrying on picks up where it stopped.
		let carry_on = {
			let (session, memory, navigation) =
				(session.clone(), memory.clone(), navigation.clone());
			move || start(&session, &memory, &navigation)
		};
		body = body
			.child(Text(format!(
				"Setup stopped part way. {}.",
				draft.progress_sentence()
			)))
			.child(actions(primary("Create the rest", carry_on), None, None));
	}
	body.child(list)
}

fn capitalise(text: &str) -> String {
	let mut chars = text.chars();
	chars.next().map_or_else(String::new, |first| {
		first.to_uppercase().chain(chars).collect()
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	/// What is ticked in setup wears the hue Plan will deal it, and what is
	/// left out takes no part: Plan never hears of it.
	#[test]
	fn a_kept_category_wears_the_hue_it_will_have_on_plan() {
		let mut groups = Starter::Household.groups(None);
		groups[0].categories[1].keep = false;
		groups[1].categories[0].name = " Groceries ".into();
		let hues = plan_hues(&groups);
		let made = [
			"Rent or mortgage", "Water", "Council tax", "Phone and internet", "Groceries", "Transport", "Eating out",
			"Rainy day fund", "Holidays",
		];
		assert_eq!(hues, category_hues(made));
		assert!(!hues.contains_key("Energy"));
	}
}
