//! Persistent navigation around the current budget route.

use std::collections::BTreeMap;

use leptoskit::native::Current;
use leptoskit::native::EventOutcome;
use leptoskit::native::FocusRequest;
use leptoskit::native::NativeEvent;
use leptoskit::native::NativeEventSlot;
use leptoskit::native::NativeKind;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Routable;
use leptoskit_skribble::FillStyle;
use leptoskit_skribble::Tone;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::Canvas;
use leptoskit_skribble::skribble_core::Ink;
use leptoskit_skribble::skribble_core::InkShape;
use openbudget_money::format_minor_for_code;
use openbudget_money::format_minor_total_for_code;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::Entity;
use openbudget_serverpod_client::EntityKind;

use crate::components::budget_navigation::books_available;
use crate::components::budget_navigation::on_sign_out;
use crate::components::calm;
use crate::components::intake;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::widths;
use crate::routes::*;
use crate::services::budget_accounts::AccountsState;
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
	Books,
	Taxes,
	More,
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
			Route::Books(_)
			| Route::Journals(_)
			| Route::JournalDetail(_)
			| Route::JournalEdit(_)
			| Route::JournalNew(_)
			| Route::JournalManual(_)
			| Route::JournalBank(_)
			| Route::JournalReceipt(_)
			| Route::Receipts(_) => Self::Books,
			Route::Tax(_) | Route::TaxProfile(_) => Self::Taxes,
			Route::More(_) => Self::More,
			_ => return None,
		})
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
			Self::Books => (Books::new(entity_id).into(), "Books", Icon::Books),
			Self::Taxes => (Tax { entity_id }.into(), "Taxes", Icon::Taxes),
			Self::More => (More { entity_id }.into(), "More", Icon::More),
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
		let mut pages: Vec<Element> = children
			.into_iter()
			.map(|page| {
				let mut page = watch_scroll(fit_page(page), scrolled, &mut own_header);
				lift_sheets(&mut page, &mut sheets);
				page
			})
			.collect();
		lift_notices(&mut pages, &mut sheets);
		// The search palette sits above every other sheet, and is drawn the
		// same way they are.
		sheets.extend(self.palette().map(drawn_in_app));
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
			.class("h-full min-h-0 min-w-0 flex-1 overflow-hidden")
			.children(pages);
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
				Section::Recurring | Section::Guide | Section::Books | Section::Taxes
			) {
			return (section == Section::More).then_some(Current::Location);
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
		let prominent = mode == NavMode::Tab && section == Section::Add;
		let has_draft = prominent && self.session.register_memory.has_draft(self.entity_id);
		let ink = if selected { INK } else { INK_2 };
		let icon_ink = if selected { BALLPOINT } else { INK_2 };
		let size = if mode == NavMode::Sidebar {
			"size-5"
		} else {
			"size-[22px]"
		};
		let mut link = navigation_link(self.navigation, route, label)
			.class(mode.classes())
			.class(tone_class("text", ink))
			.class(tone_class("hover:bg", MIST_2));

		if let Some(current) = current {
			link = link
				.aria_current(current)
				.class(tone_class("bg", SELECT))
				.class("rounded-lg");
			if mode != NavMode::Tab {
				link = link.child(frame(BALLPOINT, None, 11));
			}
		}

		link.child(if prominent {
			// The primary action keeps its neighbours' icon box, so it shares
			// their centre line and label baseline. A drawn brand-blue disc,
			// inked like the app's other primary buttons, spills a little
			// past the box without moving anything or reaching the bar's rule.
			View()
				.class("relative items-center justify-center")
				.class(size)
				.test_id("budget-add-mark")
				.child(
					View()
						.class("absolute -inset-1")
						.child(disc(OPENBUDGET.ink(), BRAND, 41)),
				)
				.child(icon.draw("size-[18px]", OPENBUDGET.on(BRAND)))
				.children(has_draft.then(|| {
					// A saved draft: a dot on the disc's rim, ringed in paper
					// so it reads against the blue.
					View()
						.class("absolute -right-1 -top-1 size-2.5 rounded-[5px] border-2")
						.aria_hidden(true)
						.class(tone_class("bg", BALLPOINT))
						.class(tone_class("border", PAPER))
				}))
		} else {
			icon.draw(size, icon_ink)
		})
		.child(
			Text(label)
				.class(if mode == NavMode::Sidebar {
					"text-sm"
				} else {
					"text-xs text-center leading-4"
				})
				.class(if selected || prominent {
					"font-bold"
				} else {
					"font-semibold"
				}),
		)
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
				link.class("relative min-h-12 flex-row items-center gap-2 px-3 py-2")
					.class(tone_class("bg", PAPER))
					.child(frame(OPENBUDGET.ink(), None, 15))
					.child(
						View()
							.class("min-w-0 flex-1")
							.child(Text(name.to_owned()).class("truncate text-sm font-bold"))
							.children(detail.map(|detail| {
								Text(detail)
									.class("text-xs")
									.class(tone_class("text", INK_3))
							})),
					)
					.child(Icon::Down.draw("size-4", INK_2))
			}
			NavMode::Rail => {
				// The rail is too narrow for a name: the budget's initials
				// stand for it, and the accessible name says which it is.
				link.class("min-h-11 gap-1 items-center justify-center px-1 py-2")
					.child(
						View()
							.aria_hidden(true)
							.class("relative size-10 items-center justify-center")
							.child(frame(OPENBUDGET.ink(), Some(SELECT), 15))
							.child(Text(monogram(name)).class("text-sm leading-5 font-bold")),
					)
					.child(Icon::Down.draw("size-3", INK_2))
			}
			NavMode::Tab => {
				link.class("min-h-11 min-w-0 flex-1 flex-row items-center gap-1.5")
					.child(calm::one_line(
						name.to_owned(),
						calm::Line::Body,
						&format!("font-bold {}", tone_class("text", INK)),
					))
					.child(Icon::Down.draw("size-4 shrink-0", INK_2))
			}
		}
	}

	fn phone_header(&self, scrolled: bool) -> Element {
		let (route, _, icon) = Section::More.item(self.entity_id);
		let search = remember_keyed(&self.route.href(), || None::<String>);
		let to_search = remember(FocusRequest::new).get_untracked();
		let opened = search.with(Option::is_some);
		View()
			.test_id("budget-header")
			.role(Role::Banner)
			.class(PHONE)
			.class("relative shrink-0 px-4 pt-safe")
			.class(paper_ground())
			.children(
				scrolled.then(|| calm::row_rule(calm::Rule::Light).test_id("budget-header-rule")),
			)
			.child(
				View()
					.class("flex-row items-center")
					.child(self.switcher(NavMode::Tab))
					.child(
						Pressable("Search budget navigation")
							.test_id("budget-nav-link")
							.class("size-11 shrink-0 items-center justify-center")
							.aria_expanded(opened)
							.child(Icon::Search.draw("size-5", INK_2))
							.on_press(move || {
								if opened {
									search.set(None);
								} else {
									to_search.request();
									search.set(Some(String::new()));
								}
							}),
					)
					.child(
						navigation_link(self.navigation, route, "Budget options")
							.class("size-10 shrink-0 items-center justify-center")
							.child(icon.draw("size-5", INK_2)),
					),
			)
			.children(
				search
					.get()
					.map(|query| self.search(search, to_search, query)),
			)
	}

	fn search(
		&self,
		search: RwSignal<Option<String>>,
		focus: FocusRequest,
		query: String,
	) -> Element {
		let filter = query.trim().to_lowercase();
		let results = self
			.sections()
			.chain([Section::Add, Section::More])
			.filter(|section| {
				section
					.item(self.entity_id)
					.1
					.to_lowercase()
					.contains(&filter)
			})
			.map(|section| self.link(section, NavMode::Sidebar));
		View()
			.class("gap-1 pb-2")
			.child(
				TextInput()
					.aria_label("Search budget destinations")
					.placeholder("Search pages")
					.value(query)
					.focus_on(focus)
					.class("min-h-11 rounded-lg border px-3")
					.class(tone_class("border", CONTROL))
					.class(paper_ground())
					.on_change(move |query| search.set(Some(query.to_owned()))),
			)
			.child(
				ScrollView()
					.class("max-h-[176px]")
					.child(View().class("gap-0.5").children(results)),
			)
	}

	fn palette(&self) -> Option<Element> {
		let active = remember(|| None::<String>);
		use_shortcut(Shortcut::primary("k"), move || {
			active.set(Some(String::new()))
		});
		// The Mac's Go > Search… opens it directly, not as a key: the
		// native guest cannot tell which modifier the Mac pressed.
		#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
		crate::navigation::on_search(move || active.set(Some(String::new())));
		let query = active.get()?;
		let needle = query.trim().to_lowercase();
		let entity = (self.session.generation(), self.entity_id);
		let categories = remember_keyed(&entity, Vec::<(String, String)>::new);
		remember_keyed(&entity, || {
			let session = self.session.clone();
			let entity = self.entity_id.to_owned();
			crate::services::tasks::spawn(async move {
				let result = session
					.request(|client, token| {
						let entity = entity.clone();
						async move { client.list_envelopes(&token, &entity).await }
					})
					.await;
				if let Ok(entries) = result {
					let _ = categories.try_set(
						entries
							.into_iter()
							.filter_map(|item| Some((item.id?, item.name)))
							.collect(),
					);
				}
			});
			true
		});
		let pages = self
			.sections()
			.chain([Section::Add, Section::More])
			.filter(|section| {
				section
					.item(self.entity_id)
					.1
					.to_lowercase()
					.contains(&needle)
			})
			.map(|section| self.link(section, NavMode::Sidebar));
		let accounts = match &self.accounts {
			AccountsState::Ready(accounts) => accounts.as_slice(),
			_ => &[],
		};
		let account_links = accounts
			.iter()
			.filter(|row| row.name.to_lowercase().contains(&needle))
			.map(|row| {
				navigation_link(
					self.navigation,
					Accounts::for_account(self.entity_id, row.id.clone()),
					&row.name,
				)
				.class("min-h-11 justify-center px-2")
				.child(Text(row.name.clone()))
			});
		let category_links = categories
			.get()
			.into_iter()
			.filter(|(_, name)| name.to_lowercase().contains(&needle))
			.map(|(id, name)| {
				navigation_link(
					self.navigation,
					Plan {
						cat: Some(id),
						..Plan::new(self.entity_id)
					},
					&name,
				)
				.class("min-h-11 justify-center px-2")
				.child(Text(name))
			});
		let body = View()
			.class("gap-2")
			.child(
				View()
					.class("flex-row items-center justify-between")
					.child(crate::components::calm::sheet_title("Search budget"))
					.child(
						crate::components::ledger_layout::icon_button("Close search", Icon::Close)
							.on_press(move || active.set(None)),
					),
			)
			.child(
				TextInput()
					.id("budget-palette-search")
					.aria_label("Search pages, categories and accounts")
					.placeholder("Search pages, categories and accounts")
					.value(query)
					.class("min-h-11 rounded-lg border px-3")
					.class(tone_class("border", CONTROL))
					.on_change(move |value| active.set(Some(value.to_owned()))),
			)
			.children(
				pages
					.chain(account_links)
					.chain(category_links)
					.map(|link| link.on_press(move || active.set(None))),
			);
		Some(
			crate::components::ledger_layout::sheet(
				"Search budget",
				"budget-palette",
				ledger_layout::Form::Full,
				crate::components::ledger_layout::pane(body),
				move || active.set(None),
			)
			.initial_focus("budget-palette-search"),
		)
	}

	fn tab_bar(&self, add_tab: FocusRequest) -> Element {
		View()
			.test_id("budget-tabs")
			.role(Role::Navigation)
			.aria_label("Budget tabs")
			.class(PHONE)
			.class("shrink-0 px-1 pt-1 pb-safe-offset-1")
			.child(calm::rule(calm::Rule::Light).class("absolute left-0 top-0"))
			.class(paper_ground())
			.child(
				View().class("flex-row items-end").children(
					[
						Section::Plan,
						Section::Accounts,
						Section::Add,
						Section::Reflect,
						Section::More,
					]
					.map(|section| {
						let link = self.link(section, NavMode::Tab);
						if section == Section::Add {
							link.focus_on(add_tab)
						} else {
							link
						}
					}),
				),
			)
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
			Section::Books,
			Section::Taxes,
		]
		.into_iter()
		.filter(move |section| *section != Section::Books || books)
	}

	fn desktop_add(&self, mode: NavMode) -> Option<Element> {
		// The register has its own Add, so there only the file door's way
		// in stays.
		let link = (!matches!(self.route, Route::Accounts(_))).then(|| {
			let target = Accounts::new(self.entity_id).with_sheet("add");
			let label = if mode == NavMode::Rail {
				"Add"
			} else {
				"Add transaction"
			};
			navigation_link(self.navigation, target, "Add transaction")
				.class(mode.classes())
				.class(if mode == NavMode::Rail {
					""
				} else {
					"min-w-0 flex-1"
				})
				.class(tone_class("text", BALLPOINT))
				.class(tone_class("hover:bg", MIST_2))
				.child(Icon::Add.draw("size-5", BALLPOINT))
				.child(Text(label).class("text-sm font-semibold"))
		});
		let opener = FocusRequest::new();
		let session = self.session.clone();
		let navigation = self.navigation.clone();
		let file = ledger_layout::icon_button("Add from a file or photo", Icon::Import)
			.test_id("budget-add-file")
			.focus_on(opener)
			.on_press(move || intake::add_from_file(&session, &navigation, opener));
		Some(
			View()
				.class(if mode == NavMode::Rail {
					"items-center"
				} else {
					"flex-row items-center gap-1"
				})
				.children(link)
				.child(file),
		)
	}

	fn section_links(&self, mode: NavMode) -> impl Iterator<Item = Element> + '_ {
		self.sections().map(move |section| self.link(section, mode))
	}

	fn rail(&self, collapsed: bool) -> Element {
		View()
			.test_id("budget-rail")
			.class(SIDE)
			.class(if collapsed { "" } else { self.rail_classes() })
			.class("h-full w-[84px] shrink-0 gap-2 px-1.5 pt-2")
			.class(tone_class("bg", MIST))
			.child(calm::column_rule(calm::Rule::Light))
			.child(self.switcher(NavMode::Rail))
			.children(self.desktop_add(NavMode::Rail))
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
			.class("h-full w-[256px] shrink-0 gap-2 pt-2 min-[1600px]:w-[272px]")
			.class(self.sidebar_classes())
			.class(tone_class("bg", MIST))
			.child(calm::column_rule(calm::Rule::Light))
			.child(
				View()
					.class("flex-row items-center gap-2 px-3")
					.child(index::brand_mark("size-8"))
					.child(Text("OpenBudget").class(DISPLAY).class("text-xl leading-7")),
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
							.children(self.desktop_add(NavMode::Sidebar))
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
			.class("px-2 text-xs font-bold tracking-wider")
			.class(tone_class("text", INK_3));
		let list = View()
			.test_id("budget-sidebar-accounts")
			.class("gap-2")
			.child(header);
		match &self.accounts {
			AccountsState::Initial | AccountsState::Loading => {
				list.child(
					Text("Loading accounts…")
						.class("px-2 text-xs")
						.role(Role::Status),
				)
			}
			AccountsState::Failed => {
				list.child(Text("Could not load accounts.").class("px-2 text-xs"))
			}
			AccountsState::Ready(accounts) => {
				let mut groups = BTreeMap::<&str, Vec<&Account>>::new();
				for account in accounts.iter().filter(|account| {
					account.entity_id == self.entity_id
						&& account.id.is_some()
						&& account.closed_at.is_none()
						&& !crate::services::register::is_watched_wallet(account)
				}) {
					groups
						.entry(account.currency_code.as_str())
						.or_default()
						.push(account);
				}
				list.children(groups.into_iter().map(|(currency, accounts)| {
					let subtotal = accounts
						.iter()
						.map(|account| i128::from(account.balance_minor))
						.sum();
					View()
						.class("gap-0.5")
						.child(
							Text(currency.to_owned())
								.class("px-2 text-xs font-bold")
								.class(tone_class("text", INK_3)),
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
									"mt-0.5 flex-row items-center justify-between gap-2 px-2 py-1.5",
								)
								.child(calm::rule(calm::Rule::Light).class("absolute left-0 top-0"))
								.child(
									Text(format!("{currency} subtotal"))
										.class("text-xs")
										.class(tone_class("text", INK_3)),
								)
								.child(
									Text(format_minor_total_for_code(subtotal, currency))
										.class(FIGURES)
										.class("text-sm")
										.class(balance_ink(subtotal)),
								),
						)
				}))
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
							.class("text-xs font-bold tracking-wider")
							.class(tone_class("text", INK_3)),
					)
					.child(
						Text("Outside budget")
							.class("text-xs")
							.class(tone_class("text", INK_3)),
					),
			)
			.children(wallets.map(|account| self.wallet_link(account)))
			.child(
				Pressable("Watch a wallet")
					.test_id("budget-watch-wallet")
					.focus_on(opener)
					.class("min-h-9 flex-row items-center gap-1.5 rounded-lg px-2 py-1")
					.class(tone_class("hover:bg", MIST_2))
					.child(Icon::Add.draw("size-4", BALLPOINT))
					.child(
						Text("Watch a wallet")
							.class("text-sm")
							.class(tone_class("text", BALLPOINT)),
					)
					.on_press(move || intake::watch_wallet(&session, &navigation, Some(opener))),
			)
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
		.class(tone_class("hover:bg", MIST_2))
		.class("relative min-h-9 flex-row items-center justify-between gap-1.5 px-2 py-1");
		if current {
			item = item
				.aria_current(Current::Page)
				.class(tone_class("bg", SELECT))
				.child(frame(BALLPOINT, None, 28));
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
				.class(tone_class("text", INK_2)),
		)
	}

	fn account_link(&self, account: &Account) -> Element {
		let balance = format_minor_for_code(account.balance_minor, &account.currency_code);
		let route = Accounts::for_account(self.entity_id.to_owned(), account.id.clone());
		let current = matches!(self.route, Route::Accounts(active) if active.initial_account_id == account.id);
		let mut item = if crate::services::register::is_writable(account, self.entity_id) {
			// The name carries the balance, so the link reads as the row does.
			navigation_link(
				self.navigation,
				route,
				&format!(
					"{}, {}",
					account.name,
					crate::components::calm::spoken_amount(&balance)
				),
			)
			.class(tone_class("hover:bg", MIST_2))
		} else {
			View()
		}
		.class("relative min-h-9 flex-row items-center justify-between gap-1.5 px-2 py-1");
		if current {
			item = item
				.aria_current(Current::Page)
				.class(tone_class("bg", SELECT))
				.child(frame(BALLPOINT, None, 28));
		}
		if let Some(description) =
			crate::components::calm::overdrawn(account.balance_minor, &account.currency_code)
		{
			item = item.aria_description(description);
		}
		item.child(Text(account.name.clone()).class("min-w-0 flex-1 truncate text-sm"))
			.child(
				Text(balance)
					.class(FIGURES)
					.class("shrink-0 text-sm")
					.class(balance_ink(i128::from(account.balance_minor))),
			)
	}

	fn footer(&self, mode: NavMode, collapsed: bool) -> Element {
		let (more, ..) = Section::More.item(self.entity_id);
		let current = self.route == &more;
		let mut settings = navigation_link(self.navigation, more, "Settings").class(mode.classes());
		if current {
			settings = settings
				.aria_current(Current::Page)
				.class(tone_class("bg", SELECT))
				.class("rounded-lg")
				.child(frame(BALLPOINT, None, 35));
		}
		let settings = settings
			.child(Icon::Settings.draw("size-4", INK_2))
			.child(Text("Settings").class("text-xs font-semibold"));

		let sign_out = on_sign_out(
			Pressable("Sign out")
				.class(mode.classes())
				.child(Icon::SignOut.draw("size-4", INK_2))
				.child(Text("Sign out").class("text-xs font-semibold")),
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
			Pressable(label)
				.test_id("budget-sidebar-toggle")
				.class(format!(
					"size-11 shrink-0 items-center justify-center {}",
					if collapsed {
						self.sidebar_classes()
					} else {
						""
					}
				))
				.aria_expanded(!collapsed)
				.child(icon.draw("size-5", INK_2))
				.on_press(move || state.set(!collapsed))
		});

		View()
			.class("shrink-0 p-1")
			.class(if mode == NavMode::Sidebar {
				"flex-row items-center justify-between"
			} else {
				"items-center"
			})
			.child(calm::rule(calm::Rule::Light).class("absolute left-0 top-0"))
			.child(settings)
			.child(sign_out)
			.children(toggle)
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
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
				"relative min-h-11 min-w-0 flex-1 items-center justify-center gap-0.5 px-1 pt-2 pb-1"
			}
			Self::Rail => {
				"relative min-h-11 w-full items-center justify-center gap-0.5 px-0.5 py-1.5"
			}
			Self::Sidebar => "relative min-h-9 flex-row items-center gap-2 px-2 py-1.5",
		}
	}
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
fn frame(pen: Tone, fill: Option<Tone>, seed: i64) -> Element {
	let ink = Ink::outline(
		InkShape::Rectangle,
		Canvas::new(120.0, 40.0),
		seed,
		OPENBUDGET,
	)
	.outlined(pen);
	let ink = match fill {
		Some(fill) => ink.filled(FillStyle::Solid, fill),
		None => ink,
	};
	layer(&ink.drawing())
}

/// A balance below zero is written in the overspent pen as well as with its
/// minus sign.
pub(crate) fn balance_ink(minor: i128) -> String {
	if minor < 0 {
		tone_class("text", OVERSPENT_PEN)
	} else {
		String::new()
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
			*child = if child.kind == NativeKind::ScrollView {
				fit_scroll(child.clone())
			} else {
				with_page_gutters(child.clone()).class("max-w-full!")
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
	page.children[scroll] = watch(page.children[scroll].clone());
	if let Some(header) = scroll.checked_sub(1) {
		*own_header = true;
		if scrolled.get() {
			page.children[header] = page.children[header]
				.clone()
				.class("relative")
				.child(calm::row_rule(calm::Rule::Light).test_id("page-header-rule"));
		}
	}
	page
}

fn fit_scroll(mut page: Element) -> Element {
	for child in &mut page.children {
		*child = with_page_gutters(child.clone()).class("max-w-full!");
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
