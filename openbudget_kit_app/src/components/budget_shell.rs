//! Persistent navigation around the current budget route.

use std::collections::BTreeMap;
use std::hash::Hash;

use leptoskit::native::Current;
use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::NativeEvent;
use leptoskit::native::NativeEventSlot;
use leptoskit::native::NativeKind;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_router::Routable;
use leptoskit_skribble::FillStyle;
use leptoskit_skribble::FocusOutline;
use leptoskit_skribble::Tone;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::Canvas;
use leptoskit_skribble::skribble_core::Ink;
use leptoskit_skribble::skribble_core::InkShape;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::format_minor_for_code;
use openbudget_money::format_minor_total_for_code;
use openbudget_api::Account;
use openbudget_api::Entity;
use openbudget_api::EntityKind;

use crate::components::budget_navigation::books_available;
use crate::components::budget_navigation::on_sign_out;
use crate::components::calm;
use crate::components::intake;
use crate::components::jot;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::nest;
use crate::components::widths;
use crate::routes::*;
use crate::services::budget_accounts::AccountsState;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::session::Session;
use crate::theme::*;

const PHONE: &str = "min-[600px]:hidden";

thread_local! {
	/// Whether the phone tab bar's Add takes focus in the next build: the
	/// add sheet it opened has closed. The sheet asks before the route
	/// changes, and the tab bar after it is built for the new route.
	static FOCUS_ADD_TAB: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Gives focus back to the phone tab bar's Add once the add sheet closes.
/// Wider windows hide the tab bar, and the request does nothing there.
pub(crate) fn focus_add_tab() {
	FOCUS_ADD_TAB.set(true);
}
const SIDE: &str = "max-[600px]:hidden";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Section {
	Plan,
	Accounts,
	Add,
	Reflect,
	Recurring,
	Guide,
	YourAi,
	Books,
	Invoices,
	Taxes,
	More,
	AccountSettings,
}

impl Section {
	fn current(route: &Route) -> Option<Self> {
		Some(match route {
			Route::Plan(_) => Self::Plan,
			Route::Accounts(route) if route.sheet.as_deref() == Some("add") => Self::Add,
			Route::Accounts(_) | Route::Import(_) | Route::Transfer(_) => Self::Accounts,
			Route::Spending(_) => Self::Add,
			Route::Reflect(_) => Self::Reflect,
			Route::Recurring(_) | Route::RecurringCalendar(_) => Self::Recurring,
			Route::Assistant(_) => Self::Guide,
			Route::YourAi(_) => Self::YourAi,
			Route::Books(_)
			| Route::Journals(_)
			| Route::JournalDetail(_)
			| Route::JournalEdit(_)
			| Route::JournalNew(_)
			| Route::JournalManual(_)
			| Route::JournalBank(_)
			| Route::JournalReceipt(_)
			| Route::Receipts(_) => Self::Books,
			Route::Invoices(_) => Self::Invoices,
			Route::Tax(_) | Route::TaxProfile(_) => Self::Taxes,
			Route::AccountSettings(_) | Route::DeleteAccount(_) => Self::AccountSettings,
			Route::More(_)
			| Route::InboxReceipts(_)
			| Route::CutSpending(_)
			| Route::Dashboards(_)
			| Route::Widget(_)
			| Route::Gallery(_)
			| Route::FinesAndFees(_)
			| Route::Payees(_)
			| Route::Plans(_)
			| Route::Rules(_)
			| Route::Post(_)
			| Route::Notifications(_)
			| Route::AppImport(_)
			| Route::Goals(_)
			| Route::WhatIf(_)
			| Route::Imagine(_) => Self::More,
			_ => return None,
		})
	}

	/// The section's colour: its icon in the navigation, the tint behind it
	/// when it is current, and the sticker beside its page title.
	pub(crate) const fn hue(self) -> Hue {
		match self {
			Self::Plan => PINK,
			Self::Accounts => MINT,
			Self::Add => GRAPE,
			Self::Reflect => GRAPE,
			Self::Recurring => SUN,
			Self::Guide => SKY,
			Self::YourAi => MAGENTA,
			Self::Books => TEAL,
			Self::Invoices => INDIGO,
			Self::Taxes => ORANGE,
			Self::More | Self::AccountSettings => GRAPE,
		}
	}

	fn item(self, entity_id: &str) -> (Route, &'static str, Icon) {
		let entity_id = entity_id.to_owned();
		match self {
			Self::Plan => (Plan::new(entity_id).into(), "Plan", Icon::Plan),
			Self::Accounts => (Accounts::new(entity_id).into(), "Accounts", Icon::Accounts),
			Self::Add => {
				(
					Accounts::new(entity_id).with_sheet("add").into(),
					"Add",
					Icon::Add,
				)
			}
			Self::Reflect => (Reflect::new(entity_id).into(), "Reflect", Icon::Reflect),
			Self::Recurring => {
				(
					Recurring::new(entity_id).into(),
					"Recurring",
					Icon::Recurring,
				)
			}
			Self::Guide => (Assistant { entity_id }.into(), "Money Guide", Icon::Guide),
			Self::YourAi => (YourAi::new(entity_id).into(), En.your_ai_title(), Icon::Pen),
			Self::Books => (Books::new(entity_id).into(), "Books", Icon::Books),
			Self::Invoices => {
				(
					Invoices {
						entity_id,
						invoice: None,
						view: None,
					}
					.into(),
					"Invoices",
					Icon::Invoice,
				)
			}
			Self::Taxes => (Tax { entity_id }.into(), "Taxes", Icon::Taxes),
			Self::More => (More { entity_id }.into(), "More", Icon::More),
			Self::AccountSettings => (
				AccountSettings::new(entity_id).into(),
				En.account_life_settings_title(),
				Icon::Settings,
			),
		}
	}
}

pub(crate) struct Shell<'a> {
	pub(crate) navigation: &'a Navigation,
	pub(crate) route: &'a Route,
	pub(crate) entity_id: &'a str,
	pub(crate) entity: Option<&'a Entity>,
	pub(crate) session: &'a Session,
	pub(crate) accounts: AccountsState,
}

impl Shell<'_> {
	pub(crate) fn render(self, children: Children) -> Element {
		let collapsed = self.session.sidebar_collapsed.get();
		let navigation = self.navigation.clone();
		let add = Accounts::new(self.entity_id).with_sheet("add");
		let new_entry = crate::routes::JournalNew {
			entity_id: self.entity_id.to_owned(),
		};
		use_shortcut(Shortcut::key("n").unless_typing(), move || {
			match navigation.current() {
				// In the books, N starts a book entry rather than a transaction.
				Route::Books(_)
				| Route::Journals(_)
				| Route::JournalDetail(_)
				| Route::Receipts(_) => {
					navigation.navigate(new_entry.clone());
				}
				Route::Accounts(active) if active.sheet.is_none() => {
					navigation.navigate(active.with_sheet("add"));
				}
				Route::Accounts(_) => {}
				Route::Plan(active) if active.sheet.is_some() => {}
				_ => navigation.navigate(add.clone()),
			}
		});
		let mut sheets = Vec::new();
		// Whether the page has scrolled under the fixed header, which then
		// draws a hairline along its bottom edge.
		let scrolled = remember_keyed(&format!("{}#scrolled", self.route.href()), || false);
		let mut own_header = false;
		// Another page starts at its top: without its own key it would take
		// over the last page's scroll view, and where that was scrolled to.
		// A sheet or a filter, after the `?`, is still the same page.
		let href = self.route.href().to_string();
		let place = href.split('?').next().unwrap_or_default();
		let mut pages: Vec<Element> = children
			.into_iter()
			.enumerate()
			.map(|(index, page)| {
				let mut page = watch_scroll(fit_page(page), scrolled, &mut own_header);
				lift_sheets(&mut page, &mut sheets);
				page.key((place, index))
			})
			.collect();
		lift_notices(&mut pages, &mut sheets);
		// Jot opens with ⌘K anywhere, or / where nothing is being typed.
		{
			let session = self.session.clone();
			let navigation = self.navigation.clone();
			use_shortcut(Shortcut::primary("k"), move || {
				jot::toggle(&session, &navigation)
			});
			let session = self.session.clone();
			let navigation = self.navigation.clone();
			use_shortcut(Shortcut::key("/").unless_typing(), move || {
				jot::open(&session, &navigation, "", None)
			});
			// The Mac's menu opens it directly, not as a key: the native
			// guest cannot tell which modifier the Mac pressed.
			#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
			{
				let session = self.session.clone();
				let navigation = self.navigation.clone();
				crate::navigation::on_search(move || jot::open(&session, &navigation, "", None));
			}
		}
		let accounts = BudgetAccounts::for_budget(self.session, self.entity_id);
		let mut floating = None;
		match jot::pad(
			self.session,
			self.navigation,
			self.entity_id,
			accounts,
			self.route,
		) {
			Some(jot::Shown::Floating(pad)) => floating = Some(pad),
			Some(jot::Shown::Sheet(sheet)) => sheets.push(drawn_in_app(sheet)),
			None => {}
		}
		// The file door opens above whatever was open, which keeps its
		// draft beneath.
		let place = intake::Place::new(self.entity, &self.accounts, self.route, self.entity_id);
		sheets.extend(
			intake::panel(self.session, self.navigation, self.entity_id, place).map(drawn_in_app),
		);
		// A browser draws an open sheet in its top layer, above the page's
		// drop overlay, so the topmost sheet carries one of its own.
		if cfg!(feature = "web")
			&& let Some(top) = sheets.last_mut()
		{
			top.children
				.extend(intake::overlay(self.session, self.navigation));
		}
		let main = View()
			.test_id("budget-main")
			.role(Role::Main)
			.class("relative h-full min-h-0 min-w-0 flex-1 overflow-hidden")
			.children(pages)
			.child(jot::toast(self.session, self.navigation, accounts))
			.children(floating);
		let full_height_add =
			matches!(self.route, Route::Accounts(route) if route.sheet.as_deref() == Some("add"));
		let add_tab = FocusRequest::new();
		if !full_height_add && FOCUS_ADD_TAB.replace(false) {
			add_tab.request();
		}

		View()
			.test_id("budget-shell")
			.class("h-screen w-full overflow-hidden")
			.child(self.phone_header(scrolled.get() && !own_header))
			.child(
				View()
					.class("min-h-0 min-w-0 flex-1 flex-row")
					.child(self.rail(collapsed))
					.children((!collapsed).then(|| self.sidebar()))
					.child(main),
			)
			.children((!full_height_add).then(|| self.tab_bar(add_tab)))
			.children(sheets)
	}

	fn selected(&self, section: Section, phone: bool) -> Option<Current> {
		let current = Section::current(self.route)?;
		if phone
			&& matches!(
				current,
				Section::Recurring
					| Section::Guide
					| Section::YourAi
					| Section::Books
					| Section::Invoices
					| Section::Taxes
					| Section::AccountSettings
			) {
			return (section == Section::More).then_some(Current::Location);
		}
		// Off the phone there is no Add tab: adding a transaction to an
		// account still happens in Accounts, so Accounts stays marked.
		if !phone
			&& current == Section::Add
			&& matches!(self.route, Route::Accounts(_))
			&& section == Section::Accounts
		{
			return Some(Current::Location);
		}
		if section != current {
			return None;
		}
		let (root, ..) = section.item(self.entity_id);
		Some(if &root == self.route {
			Current::Page
		} else {
			Current::Location
		})
	}

	fn link(&self, section: Section, mode: NavMode) -> Element {
		let (mut route, label, icon) = section.item(self.entity_id);
		if section == Section::Add
			&& let Route::Accounts(active) = self.route
		{
			route = active.clone().with_sheet("add").into();
		}
		let current = self.selected(section, mode == NavMode::Tab);
		let selected = current.is_some();
		// Every section wears its own colour, so the navigation reads at a
		// glance and each page has an identity.
		let hue = section.hue();
		let icon_ink = hue.pen;
		let size = if mode == NavMode::Sidebar {
			"size-5"
		} else {
			"size-[22px]"
		};
		let mut link = navigation_link(self.navigation, route, label)
			.class(if selected && mode == NavMode::Tab { CURRENT_TAB } else { mode.classes() })
			.class(if selected { TEXT_INK } else { TEXT_INK_2 });

		let key = (mode, label);
		if let Some(current) = current {
			link = link.aria_current(current);
		}
		// The current section is framed in the sidebar and rail, and that
		// frame holds its colour and shows its focus; a tab, or a section not
		// current, draws a frame only for focus.
		link = if selected && mode != NavMode::Tab {
			framed_link(link, hue.pen, Some(hue.wash), 11, key)
		} else {
			if selected {
				link = link.class(tone_class("bg", hue.wash)).class("rounded-lg");
			}
			focus_framed(link.class(HOVER_BG_MIST_2), 11, key)
		};

		let weight = if selected { "font-bold" } else { "font-semibold" };
		link.child(icon.draw(size, icon_ink)).child(match mode {
			NavMode::Sidebar => Text(label).class("text-sm").class(weight),
			NavMode::Rail => small_label(label, weight),
			NavMode::Tab if selected => small_label(label, weight).class("shrink-0"),
			NavMode::Tab => tab_label(label, weight),
		})
	}

	/// Jot in the rail and the tab bar: the primary action, a drawn
	/// brand-blue disc with a pen.
	fn jot_item(&self, mode: NavMode, opener: FocusRequest) -> Element {
		let id = if mode == NavMode::Tab {
			"jot-tab"
		} else {
			"jot-rail"
		};
		let has_draft = self.session.register_memory().has_draft(self.entity_id);
		let session = self.session.clone();
		let navigation = self.navigation.clone();
		let item = Pressable(En.jot_name())
			.test_id(id)
			.focus_on(opener)
			.aria_expanded(self.session.jot().is_open())
			.class(mode.classes())
			.class(TEXT_INK)
			.class(HOVER_BG_MIST_2)
			// The primary action keeps its neighbours' icon box, so it shares
			// their centre line and label baseline. A drawn brand-blue disc,
			// inked like the app's other primary buttons, spills a little
			// past the box without moving anything or reaching the bar's rule.
			.child(
				View()
					// On the phone's tab bar Jot is the centrepiece: a bigger
					// disc raised above its neighbours' icons, the label still
					// on their baseline.
					.class(if mode == NavMode::Tab {
						"relative -top-3 size-[22px] items-center justify-center"
					} else {
						"relative size-[22px] items-center justify-center"
					})
					.test_id("jot-mark")
					.children((mode == NavMode::Tab).then(|| {
						// Knockout halo in the page surface so the tab bar's
						// top rule breaks cleanly around the raised Jot disc.
						View()
							.class("absolute -inset-[15px]")
							.aria_hidden(true)
							.child(disc(PAPER, PAPER, 40))
					}))
					.child(
						View()
							.class(if mode == NavMode::Tab {
								"absolute -inset-3"
							} else {
								"absolute -inset-1"
							})
							.child(disc(PRIMARY_OUTLINE, BRAND, 41)),
					)
					.child(Icon::Pen.draw(
						if mode == NavMode::Tab {
							"size-[20px]"
						} else {
							"size-[16px]"
						},
						OPENBUDGET.on(BRAND),
					))
					.children(has_draft.then(|| {
						// A saved draft: a dot on the disc's rim, ringed in
						// paper so it reads against the blue.
						View()
							.class("absolute -right-1 -top-1 size-2.5 rounded-[5px] border-2")
							.aria_hidden(true)
							.class(BG_BALLPOINT)
							.class(tone_class("border", PAPER))
					})),
			)
			.child(if mode == NavMode::Tab {
				tab_label(En.jot_name(), "font-bold")
			} else {
				small_label(En.jot_name(), "font-bold")
			})
			.on_press(move || jot::capture(&session, &navigation, opener));
		jot::draws_focus(id, item, InkShape::Rectangle, 19)
	}

	fn switcher(&self, mode: NavMode) -> Element {
		let (name, detail) = match self.entity {
			Some(entity) => {
				let kind = match entity.kind {
					EntityKind::Individual => "Personal",
					EntityKind::SoleTrader => "Sole trader",
					EntityKind::Company => "Company",
				};
				(
					entity.name.as_str(),
					Some(format!("{kind} · {}", entity.base_currency_code)),
				)
			}
			None => ("Budget", None),
		};
		// The picker marks this budget and keeps this screen when another
		// is chosen.
		let picker = Budgets {
			from: Some(self.entity_id.to_owned()),
			to: crate::components::budget_picker::section_of(self.route).map(str::to_owned),
		};
		let link = navigation_link(self.navigation, picker, &format!("Switch budget: {name}"));
		match mode {
			NavMode::Sidebar => {
				framed_link(
					link.class("relative min-h-12 flex-row items-center gap-2 px-3 py-2"),
					CONTROL,
					Some(PAPER),
					15,
					(NavMode::Sidebar, name),
				)
				.child(
					View()
						.class("min-w-0 flex-1")
						.child(Text(name.to_owned()).class("truncate text-sm font-bold"))
						.children(detail.map(|detail| {
							Text(detail)
								.class("text-[0.8125rem]")
								.class(TEXT_INK_3)
						})),
				)
				.child(Icon::Down.draw("size-4", INK_2))
			}
			NavMode::Rail => {
				// The rail is too narrow for a name: the budget's initials
				// stand for it, and the accessible name says which it is.
				let ink = frame_ink(OPENBUDGET.ink(), Some(SELECT), 15);
				let focus = nav_focus(&ink, 15, (NavMode::Rail, name));
				focus
					.control(link.class("min-h-11 gap-1 items-center justify-center px-1 py-2"))
					.child(
						View()
							.aria_hidden(true)
							.class("relative size-10 items-center justify-center")
							.child(layer(&ink.drawing()))
							.child(focus.indicator())
							.child(Text(monogram(name)).class("text-sm leading-5 font-bold")),
					)
					.child(Icon::Down.draw("size-3", INK_2))
			}
			NavMode::Tab => {
				focus_framed(
					link.class("relative min-h-[44px] min-w-0 shrink grow basis-1/2 flex-row items-center gap-1.5"),
					15,
					(NavMode::Tab, name),
				)
				.child(nest::small_mark("size-[28px]"))
				.child(calm::name_line(name, &format!("font-bold {TEXT_INK}")))
				.child(Icon::Down.draw("size-[16px] shrink-0", INK_2))
			}
		}
	}

	/// The way to the person's notifications, with how many are new.
	fn bell(&self, mode: NavMode) -> Element {
		let (name, bell) = crate::components::notifications::bell(self.session);
		let mut link = navigation_link(self.navigation, Notifications::new(self.entity_id), &name)
			.class("relative size-[44px] shrink-0 items-center justify-center rounded-lg")
			.class(HOVER_BG_MIST_2)
			.child(bell);
		if matches!(self.route, Route::Notifications(_)) {
			link = link.aria_current(Current::Page).class(BG_SELECT);
		}
		focus_framed(link, 38, (mode, "Notifications"))
	}

	fn phone_header(&self, scrolled: bool) -> Element {
		View()
			.test_id("budget-header")
			.role(Role::Banner)
			.class(PHONE)
			.class("relative shrink-0 px-[16px] pt-safe")
			.class(paper_ground())
			.children(
				scrolled.then(|| calm::row_rule(calm::Rule::Light).test_id("budget-header-rule")),
			)
			.child(
				View()
					.class("flex-row items-start")
					.child(
						// The action sits beside the budget while that leaves the
						// budget half the line. Larger text sends it to a line of
						// its own, in words, rather than over the name.
						View()
							.class("min-w-0 flex-1 flex-row flex-wrap items-center")
							.child(self.switcher(NavMode::Tab))
							.child(
								crate::services::display::toggle()
									.class("max-w-full min-h-[44px]! -mx-[8px]! px-[8px]!"),
							),
					)
					.child(self.bell(NavMode::Tab).class("ml-[4px]")),
			)
	}

	fn tab_bar(&self, add_tab: FocusRequest) -> Element {
		View()
			.test_id("budget-tabs")
			.role(Role::Navigation)
			.aria_label("Budget tabs")
			.class(PHONE)
			.class("shrink-0 px-[8px] pt-1 pb-safe-offset-1")
			.child(calm::rule(calm::Rule::Light).class("absolute left-0 top-0"))
			.class(paper_ground())
			.child(View().class("flex-row items-end").children([
				self.link(Section::Plan, NavMode::Tab),
				self.link(Section::Accounts, NavMode::Tab),
				self.jot_item(NavMode::Tab, add_tab),
				self.link(Section::Reflect, NavMode::Tab),
				self.link(Section::More, NavMode::Tab),
			]))
	}

	/// Whether this page docks an inspector beside its table when the window
	/// is wide enough: Plan always (its glance or a category), the register
	/// while a transaction is selected, Reflect while a category is open and
	/// Recurring while a schedule is open.
	fn docks_inspector(&self) -> bool {
		match self.route {
			Route::Plan(_) => true,
			Route::Reflect(route) => route.cat.is_some(),
			Route::Books(route) => route.account.is_some(),
			Route::JournalDetail(_) => true,
			Route::Recurring(route) => route.id.is_some(),
			Route::Accounts(route) => {
				route.txn.is_some() && !matches!(route.sheet.as_deref(), Some("add"))
			}
			_ => false,
		}
	}

	/// The full sidebar yields to the rail where it and a docked inspector
	/// would squeeze the table below its minimum ([`widths`]).
	fn sidebar_classes(&self) -> &'static str {
		if self.docks_inspector() {
			widths::SIDEBAR_WITH_INSPECTOR
		} else {
			widths::SIDEBAR_ALONE
		}
	}

	fn rail_classes(&self) -> &'static str {
		if self.docks_inspector() {
			widths::RAIL_WITH_INSPECTOR
		} else {
			widths::RAIL_ALONE
		}
	}

	fn sections(&self) -> impl Iterator<Item = Section> + use<> {
		let books = self.entity.is_some_and(books_available);
		[
			Section::Plan,
			Section::Accounts,
			Section::Reflect,
			Section::Recurring,
			Section::Guide,
			Section::YourAi,
			Section::Books,
			Section::Invoices,
			Section::Taxes,
		]
		.into_iter()
		.filter(move |section| {
			!matches!(section, Section::Books | Section::Invoices) || books
		})
	}

	fn section_links(&self, mode: NavMode) -> impl Iterator<Item = Element> + '_ {
		self.sections().map(move |section| self.link(section, mode))
	}

	fn rail(&self, collapsed: bool) -> Element {
		View()
			.test_id("budget-rail")
			.class(SIDE)
			.class(if collapsed { "" } else { self.rail_classes() })
			.class("h-full w-[84px] shrink-0 gap-2 px-1 pt-4")
			.class(BG_SIDEBAR)
			.child(calm::column_rule(calm::Rule::Light))
			.child(nest::small_mark("size-9 self-center"))
			.child(self.bell(NavMode::Rail).class("self-center"))
			.child(self.switcher(NavMode::Rail))
			.child(self.jot_item(NavMode::Rail, FocusRequest::new()))
			.child(
				ScrollView()
					.role(Role::Navigation)
					.aria_label("Budget navigation")
					.class("min-h-0 flex-1")
					.child(
						View()
							.class("gap-1")
							.children(self.section_links(NavMode::Rail)),
					),
			)
			.child(self.footer(NavMode::Rail, collapsed))
	}

	fn sidebar(&self) -> Element {
		View()
			.test_id("budget-sidebar")
			.class("h-full w-[256px] shrink-0 gap-3 pt-4 min-[1600px]:w-[272px]")
			.class(self.sidebar_classes())
			.class(BG_SIDEBAR)
			.child(calm::column_rule(calm::Rule::Light))
			.child(
				View()
					.class("flex-row items-center justify-between pl-3.5 pr-1.5")
					.child(nest::small_lockup())
					.child(self.bell(NavMode::Sidebar)),
			)
			.child(
				ScrollView()
					.role(Role::Navigation)
					.aria_label("Budget navigation")
					.class("min-h-0 flex-1")
					.child(
						View()
							.class("shrink-0 gap-3 px-3 pb-3")
							.child(self.switcher(NavMode::Sidebar))
							.child(crate::services::display::toggle())
							.child(jot::line(self.session, self.navigation, jot::Line::Sidebar))
							.child(
								View()
									.class("gap-0.5")
									.children(self.section_links(NavMode::Sidebar)),
							)
							.child(self.account_balances()),
					),
			)
			.child(self.footer(NavMode::Sidebar, false))
	}

	fn account_balances(&self) -> Element {
		let header = Text("ACCOUNTS")
			.class("px-2 text-[0.8125rem] font-bold tracking-wider")
			.class(TEXT_INK_3);
		let list = View()
			.test_id("budget-sidebar-accounts")
			.class("gap-2")
			.child(header);
		match &self.accounts {
			AccountsState::Initial | AccountsState::Loading => {
				list.child(
					Text("Loading accounts…")
						.class("px-2 text-[0.8125rem]")
						.role(Role::Status),
				)
			}
			AccountsState::Failed => {
				list.child(Text("Could not load accounts.").class("px-2 text-[0.8125rem]"))
			}
			AccountsState::Ready(accounts) => {
				let mut in_budget = BTreeMap::<&str, Vec<&Account>>::new();
				let mut outside = Vec::<&Account>::new();
				for account in accounts.iter().filter(|account| {
					account.entity_id == self.entity_id
						&& account.id.is_some()
						&& account.closed_at.is_none()
						&& !crate::services::register::is_watched_wallet(account)
				}) {
					if account.on_budget {
						in_budget
							.entry(account.currency_code.as_str())
							.or_default()
							.push(account);
					} else {
						outside.push(account);
					}
				}
				let outside_section = (!outside.is_empty()).then(|| {
					View()
						.class("gap-0.5 pt-1")
						.child(
							Text("OUTSIDE BUDGET")
								.class("px-2 text-[0.8125rem] font-bold tracking-wider")
								.class(TEXT_INK_3),
						)
						.children(
							outside
								.into_iter()
								.map(|account| self.account_link(account)),
						)
				});
				list.children(in_budget.into_iter().map(|(currency, accounts)| {
					let subtotal = accounts
						.iter()
						.map(|account| i128::from(account.balance_minor))
						.sum();
					View()
						.class("gap-0.5")
						.child(
							Text(currency.to_owned())
								.class("px-2 text-[0.8125rem] font-bold")
								.class(TEXT_INK_3),
						)
						.children(
							accounts
								.into_iter()
								.map(|account| self.account_link(account)),
						)
						.child(
							View()
								.test_id("budget-currency-subtotal")
								.class(
									"mt-0.5 flex-row items-center justify-between gap-2 pl-2 pr-3 py-1.5",
								)
								.child(calm::rule(calm::Rule::Light).class("absolute left-0 top-0"))
								.child(
									Text(format!("{currency} subtotal"))
										.class("text-[0.8125rem]")
										.class(TEXT_INK_2),
								)
								.child(
									Text(format_minor_total_for_code(subtotal, currency))
										.class(FIGURES)
										.class("text-sm")
										.class(balance_ink(subtotal)),
								),
						)
				}))
				.children(outside_section)
				.child(self.wallets(accounts))
			}
		}
	}

	/// The budget's watched wallets, apart from the accounts it spends from,
	/// and the way to watch another.
	fn wallets(&self, accounts: &[Account]) -> Element {
		let wallets = accounts.iter().filter(|account| {
			account.entity_id == self.entity_id
				&& account.id.is_some()
				&& account.closed_at.is_none()
				&& crate::services::register::is_watched_wallet(account)
		});
		let opener = FocusRequest::new();
		let session = self.session.clone();
		let navigation = self.navigation.clone();
		View()
			.test_id("budget-sidebar-wallets")
			.class("gap-0.5 pt-1")
			.child(
				View()
					.class("flex-row items-center justify-between gap-2 px-2")
					.child(
						Text("WALLETS")
							.class("text-[0.8125rem] font-bold tracking-wider")
							.class(TEXT_INK_3),
					)
					.child(
						Text("Outside budget")
							.class("text-[0.8125rem]")
							.class(TEXT_INK_2),
					),
			)
			.children(wallets.map(|account| self.wallet_link(account)))
			.child(focus_framed(
				Pressable("Watch a wallet")
					.test_id("budget-watch-wallet")
					.focus_on(opener)
					.class("relative min-h-9 flex-row items-center gap-1.5 rounded-lg px-2 py-1")
					.class(HOVER_BG_MIST_2)
					.child(Icon::Add.draw("size-4", BALLPOINT))
					.child(
						Text("Watch a wallet")
							.class("text-sm")
							.class(TEXT_BALLPOINT),
					)
					.on_press(move || intake::watch_wallet(&session, &navigation, Some(opener))),
				29,
				"Watch a wallet",
			))
	}

	/// A watched wallet: its name and value, in its own currency, which
	/// says it when the symbol alone would not.
	fn wallet_link(&self, account: &Account) -> Element {
		let value = crate::components::balances::named_amount(
			account.balance_minor,
			&account.currency_code,
		);
		let route = Accounts::for_account(self.entity_id.to_owned(), account.id.clone());
		let current = matches!(self.route, Route::Accounts(active) if active.initial_account_id == account.id);
		let mut item = navigation_link(
			self.navigation,
			route,
			&format!("{}, watched wallet, {value}", account.name),
		)
		.class(HOVER_BG_MIST_2)
		.class("relative min-h-9 flex-row items-center justify-between gap-1.5 pl-2 pr-3 py-1");
		if current {
			item = framed_link(
				item.aria_current(Current::Page)
					.class(BG_SELECT),
				BALLPOINT,
				None,
				28,
				("wallet", &account.id),
			);
		} else {
			item = focus_framed(item, 28, ("wallet", &account.id));
		}
		item.child(
			View()
				.class("min-w-0 flex-1 flex-row items-center gap-1.5")
				.child(Icon::Wallet.draw("size-4", INK_3))
				.child(Text(account.name.clone()).class("min-w-0 flex-1 truncate text-sm")),
		)
		.child(
			Text(value)
				.class(FIGURES)
				.class("shrink-0 text-sm")
				.class(TEXT_INK_2),
		)
	}

	fn account_link(&self, account: &Account) -> Element {
		let spoken_balance = crate::components::balances::owed_or(
			&account.kind,
			account.balance_minor,
			&account.currency_code,
			|minor, code| format_minor_for_code(minor, code),
		);
		// Keep every sidebar figure aligned on one vertical currency spine
		// (negative balances in overspent red with leading minus) while screen
		// readers still announce "owed" for credit cards.
		let shown_balance = format_minor_for_code(account.balance_minor, &account.currency_code);
		let route = Accounts::for_account(self.entity_id.to_owned(), account.id.clone());
		let current = matches!(self.route, Route::Accounts(active) if active.initial_account_id == account.id);
		let link = crate::services::register::is_writable(account, self.entity_id);
		let mut item = if link {
			// The name carries the balance, so the link reads as the row does.
			navigation_link(
				self.navigation,
				route,
				&format!(
					"{}, {}",
					account.name,
					crate::components::calm::spoken_amount(&spoken_balance)
				),
			)
			.class(HOVER_BG_MIST_2)
		} else {
			View()
		}
		// A little more room on the right than the left, so the drawn frame
		// round the open account never touches its balance.
		.class("relative min-h-9 flex-row items-center justify-between gap-1.5 pl-2 pr-3 py-1");
		if current {
			item = item
				.aria_current(Current::Page)
				.class(BG_SELECT);
			item = framed_link(item, BALLPOINT, None, 28, ("account", &account.id));
		} else if link {
			item = focus_framed(item, 28, ("account", &account.id));
		}
		if let Some(description) =
			crate::components::calm::overdrawn(account.balance_minor, &account.currency_code)
		{
			item = item.aria_description(description);
		}
		item.child(Text(account.name.clone()).class("min-w-0 flex-1 truncate text-sm"))
			.child(
				Text(shown_balance)
					.class(FIGURES)
					.class("shrink-0 text-sm")
					.class(balance_ink(i128::from(account.balance_minor))),
			)
	}

	fn footer(&self, mode: NavMode, collapsed: bool) -> Element {
		let (more, ..) = Section::More.item(self.entity_id);
		// More stays marked on every page it leads to, such as Goals or
		// Documents, so the sidebar always says where the person is. It has
		// the phone tab's name, so a page has one name on every screen.
		let current = if self.route == &more {
			Some(Current::Page)
		} else {
			(Section::current(self.route) == Some(Section::More)).then_some(Current::Location)
		};
		let mut settings = navigation_link(self.navigation, more, "More").class(mode.classes());
		if let Some(current) = current {
			settings = framed_link(
				settings
					.aria_current(current)
					.class(BG_SELECT)
					.class("rounded-lg"),
				BALLPOINT,
				None,
				35,
				(mode, "More"),
			);
		} else {
			settings = focus_framed(settings, 35, (mode, "More"));
		}
		let settings = settings
			.child(Icon::More.draw("size-4", INK_2))
			.child(Text("More").class("text-[0.8125rem] font-semibold"));

		let sign_out = on_sign_out(
			focus_framed(
				Pressable("Sign out")
					.class(mode.classes())
					.child(Icon::SignOut.draw("size-4", INK_2))
					.child(Text("Sign out").class("text-[0.8125rem] font-semibold")),
				36,
				(mode, "Sign out"),
			),
			self.navigation,
			self.session.clone(),
		);
		let toggle = (collapsed || mode == NavMode::Sidebar).then(|| {
			let state = self.session.sidebar_collapsed.clone();
			let (label, icon) = if collapsed {
				("Expand sidebar", Icon::Expand)
			} else {
				("Collapse sidebar", Icon::Collapse)
			};
			focus_framed(
				Pressable(label)
					.test_id("budget-sidebar-toggle")
					.class(format!(
						"relative size-11 shrink-0 items-center justify-center {}",
						if collapsed {
							self.sidebar_classes()
						} else {
							""
						}
					))
					.aria_expanded(!collapsed)
					.child(icon.draw("size-5", INK_2))
					.on_press(move || state.set(!collapsed)),
				37,
				(mode, "sidebar toggle"),
			)
		});

		// The footer keeps a full touch target even in the compact sidebar.
		let account = self
			.link(Section::AccountSettings, mode)
			.class("min-h-[44px]! shrink-0");
		let controls = View()
			.class(if mode == NavMode::Sidebar {
				"flex-row items-center justify-between gap-1"
			} else {
				"items-center"
			})
			.child(settings)
			.child(sign_out)
			.children(toggle);
		View()
			.class(if mode == NavMode::Sidebar {
				"shrink-0 px-3 py-2.5"
			} else {
				"shrink-0 p-1"
			})
			.child(calm::rule(calm::Rule::Light).class("absolute left-0 top-0"))
			.child(account)
			.child(controls)
	}
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum NavMode {
	Tab,
	Rail,
	Sidebar,
}

impl NavMode {
	fn classes(self) -> &'static str {
		match self {
			// The extra room on top keeps Add's disc clear of the focus ring.
			Self::Tab => {
				"relative min-h-[44px] min-w-[44px] flex-1 items-center justify-center gap-0.5 pt-2 pb-1"
			}
			// No room at the sides: "Recurring" fills the rail in a Mac's text.
			Self::Rail => "relative min-h-11 w-full items-center justify-center gap-0.5 py-1.5",
			Self::Sidebar => "relative min-h-9 flex-row items-center gap-2 px-2 py-1.5",
		}
	}
}

/// [`NavMode::Tab`] for the current tab: a fifth of the bar like the others,
/// or as wide as its label, which it always keeps. Sizes in the phone's two
/// bars are in points where growing with the text would only take room from
/// the words.
const CURRENT_TAB: &str =
	"relative min-h-[44px] min-w-[20%] shrink-0 items-center justify-center gap-0.5 pt-2 pb-1";

/// The words under an icon in the rail and the tab bar.
fn small_label(label: &str, weight: &str) -> Element {
	Text(label.to_owned())
		.class("text-[0.8125rem] text-center leading-4")
		.class(weight)
}

/// The words under a tab that is not the current one. They show while the
/// longest label fits a tab, so when larger text leaves no room for all five
/// they give way together and leave the icons. A tab keeps its spoken name.
///
/// No host tells the app how large the text is, so the layout decides: words
/// that do not fit beside the empty first item move to a second line, which
/// is clipped.
fn tab_label(label: &str, weight: &str) -> Element {
	/// The longest label in the tab bar.
	const LONGEST: &str = "Accounts";
	View()
		.class("relative self-stretch")
		// Unseen, and as tall as one line of the reader's text.
		.child(small_label("x", weight).aria_hidden(true).class("w-0 overflow-hidden"))
		.child(
			View()
				.class("absolute inset-0 flex-row flex-wrap content-start justify-center overflow-hidden")
				.child(View().class("h-full w-0"))
				.child(
					View()
						.class("shrink-0 items-center")
						.child(small_label(label, weight))
						.child(
							View()
								.class("h-0 overflow-hidden")
								.aria_hidden(true)
								.child(small_label(LONGEST, weight)),
						),
				),
		)
}

/// Up to two initials for a budget's name: "Plan QA household" is "PQ".
fn monogram(name: &str) -> String {
	let initials: String = name
		.split_whitespace()
		.filter_map(|word| word.chars().find(|c| c.is_alphanumeric()))
		.take(2)
		.flat_map(char::to_uppercase)
		.collect();
	if initials.is_empty() {
		"B".into()
	} else {
		initials
	}
}

fn navigation_link(navigation: &Navigation, route: impl Into<Route>, label: &str) -> Element {
	navigation
		.link(route, label)
		.role(Role::Link)
		.test_id("budget-nav-link")
}

/// A hand-drawn disc in `fill`, outlined in `pen`, filling its parent.
fn disc(pen: Tone, fill: Tone, seed: i64) -> Element {
	let ink = Ink::outline(InkShape::Ellipse, Canvas::new(40.0, 40.0), seed, OPENBUDGET)
		.outlined(pen)
		.filled(FillStyle::Solid, fill);
	layer(&ink.drawing())
}

/// A drawn frame around a navigation item in `pen`, filled with `fill` when
/// one is given.
fn frame_ink(pen: Tone, fill: Option<Tone>, seed: i64) -> Ink {
	let ink = Ink::outline(
		InkShape::Rectangle,
		Canvas::new(120.0, 40.0),
		seed,
		OPENBUDGET,
	)
	.outlined(pen);
	match fill {
		Some(fill) => ink.filled(FillStyle::Solid, fill),
		None => ink,
	}
}

/// The focus outline of a navigation item's frame drawn with `ink`. `key`
/// names the item among every layout's items, since the sidebar, rail and
/// tab bar can all be built at once.
fn nav_focus(ink: &Ink, seed: i64, key: impl Hash) -> FocusOutline {
	FocusOutline::new(
		ink,
		BALLPOINT,
		FocusIndicator::WhileFocusVisible,
		(seed, key),
	)
}

/// `link` drawn around by a frame that is also its focus: the frame's
/// outline turns heavier and blue on keyboard focus, and the link draws no
/// focus ring of its own.
fn framed_link(link: Element, pen: Tone, fill: Option<Tone>, seed: i64, key: impl Hash) -> Element {
	let ink = frame_ink(pen, fill, seed);
	let focus = nav_focus(&ink, seed, key);
	focus.control(link.child(layer(&ink.drawing())).child(focus.indicator()))
}

/// `control`, which draws no frame at rest, with a frame drawn around it in
/// the ballpoint at the heavier focus stroke when the keyboard brings focus
/// there, in place of a ring the host or the theme would draw. `control`
/// must be positioned, as `relative` makes it.
fn focus_framed(control: Element, seed: i64, key: impl Hash) -> Element {
	crate::components::sketch::focus_drawn(control, InkShape::Rectangle, seed, ("nav", key))
}

/// A balance below zero is written in the overspent pen as well as with its
/// minus sign.
pub(crate) fn balance_ink(minor: i128) -> &'static str {
	if minor < 0 {
		TEXT_OVERSPENT_PEN
	} else {
		""
	}
}

/// Fit the existing page viewport into the shell. Its content column fills
/// the allocated width in every layout.
fn fit_page(mut page: Element) -> Element {
	if page.kind == NativeKind::ScrollView {
		return with_page_gutters(fit_scroll(page)).class("h-full! min-h-0");
	}
	if page
		.classes()
		.classes()
		.split_whitespace()
		.any(|class| class == "h-screen")
	{
		for child in &mut page.children {
			let owned = std::mem::replace(child, View());
			*child = if owned.kind == NativeKind::ScrollView {
				fit_scroll(owned)
			} else {
				with_page_gutters(owned).class("max-w-full!")
			};
		}
		return page.class("h-full! min-h-0");
	}
	page
}

/// Takes a page's sheets out of `element`, so the shell can put them above
/// its header and tab bar, where they cover the screen.
fn lift_sheets(element: &mut Element, sheets: &mut Vec<Element>) {
	let children = std::mem::take(&mut element.children);
	for mut child in children {
		if ledger_layout::is_sheet(&child) {
			sheets.push(drawn_in_app(child));
			continue;
		}
		lift_sheets(&mut child, sheets);
		element.children.push(child);
	}
}

/// Readies a sheet for the shell to draw. A sheet drawn in the app is a
/// view: the initial focus asked of a modal would make it a closed overlay,
/// which shows nothing.
fn drawn_in_app(mut sheet: Element) -> Element {
	if sheet.kind == NativeKind::View {
		sheet.props.overlay = None;
	}
	sheet
}

/// Moves the pages' notices into the topmost open sheet, under its header.
/// A sheet covers the page, so a notice left there would sit behind it,
/// with its Undo out of sight and out of reach.
fn lift_notices(pages: &mut [Element], sheets: &mut [Element]) {
	let Some(slot) = sheets
		.last_mut()
		.and_then(|sheet| find_test_id(sheet, ledger_layout::SHEET_NOTICE))
	else {
		return;
	};
	let mut notices = Vec::new();
	for page in pages {
		take_test_id(page, ledger_layout::NOTICE, &mut notices);
	}
	// Only a notice with something to say takes room in the sheet; an empty
	// one still carries the live region that announces the next change.
	let showing = notices
		.iter_mut()
		.any(|notice| find_test_id(notice, "plan-toast").is_some());
	let mut moved = std::mem::replace(slot, View());
	if showing {
		moved = moved.class("px-4 pt-3");
	}
	*slot = moved.children(notices);
}

fn find_test_id<'a>(element: &'a mut Element, id: &str) -> Option<&'a mut Element> {
	if element.props.test_id() == Some(id) {
		return Some(element);
	}
	element
		.children
		.iter_mut()
		.find_map(|child| find_test_id(child, id))
}

fn take_test_id(element: &mut Element, id: &str, taken: &mut Vec<Element>) {
	let children = std::mem::take(&mut element.children);
	for mut child in children {
		if child.props.test_id() == Some(id) {
			taken.push(child);
			continue;
		}
		take_test_id(&mut child, id, taken);
		element.children.push(child);
	}
}

/// Reports whether the page's scroll view has left the top into `scrolled`,
/// only when that changes. A page with its own fixed header above its scroll
/// view, such as the journal editor's, draws the hairline under that header;
/// `own_header` says so, and the shell's phone header then draws none.
fn watch_scroll(mut page: Element, scrolled: RwSignal<bool>, own_header: &mut bool) -> Element {
	let watch = |view: Element| {
		view.on(NativeEventSlot::Scroll, move |event| {
			if let NativeEvent::Scroll { offset_y, .. } = event {
				let away = *offset_y > 0.5;
				if scrolled.get_untracked() != away {
					scrolled.set(away);
				}
			}
			EventOutcome::Handled
		})
	};
	if page.kind == NativeKind::ScrollView {
		return watch(page);
	}
	let Some(scroll) = page
		.children
		.iter()
		.position(|child| child.kind == NativeKind::ScrollView)
	else {
		return page;
	};
	let scroll_el = std::mem::replace(&mut page.children[scroll], View());
	page.children[scroll] = watch(scroll_el);
	if let Some(header) = scroll.checked_sub(1) {
		*own_header = true;
		if scrolled.get() {
			let header_el = std::mem::replace(&mut page.children[header], View());
			page.children[header] = header_el
				.class("relative")
				.child(calm::row_rule(calm::Rule::Light).test_id("page-header-rule"));
		}
	}
	page
}

fn fit_scroll(mut page: Element) -> Element {
	for child in &mut page.children {
		let owned = std::mem::replace(child, View());
		*child = with_page_gutters(owned).class("max-w-full!");
	}
	page
}

fn with_page_gutters(page: Element) -> Element {
	let classes = page.classes().classes();
	if classes.split_whitespace().any(|class| class == "px-6") {
		page.class("px-4! min-[600px]:px-5! min-[1200px]:px-6! pt-3! min-[600px]:pt-5!")
	} else {
		page
	}
}

#[cfg(test)]
#[path = "budget_shell_tests.rs"]
mod tests;
