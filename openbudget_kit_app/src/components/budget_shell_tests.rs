use leptoskit::native::Frame;
use leptoskit::native::tailwind::StyleContext;
use leptoskit::yoga::Size;
use leptoskit_skribble::ink::color;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_api::Client;
use openbudget_api::Environment;

use super::*;

fn fixture() -> (Session, Navigation, Entity, Vec<Account>) {
	let session = Session::new(Client::new_json(Environment::Dev, Some("http://127.0.0.1:1/")).unwrap());
	let navigation = Navigation::new(Plan::new("studio"));
	let entity = serde_json::from_value(serde_json::json!({
		"id": "studio", "name": "Test studio", "ownerId": "owner", "kind": "company",
		"countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London",
		"accountingMode": "ledger", "fiscalYearEndMonth": 12, "fiscalYearEndDay": 31,
		"includeInNetWorth": true, "sortOrder": 0, "createdAt": "now", "updatedAt": "now"
	}))
	.unwrap();
	let account = |id: &str, name: &str, code: &str, balance_minor| {
		Account {
			id: Some(id.to_owned()),
			entity_id: "studio".into(),
			name: name.to_owned(),
			kind: "checking".into(),
			currency_code: code.to_owned(),
			balance_source: "transactions".into(),
			balance_minor,
			on_budget: true,
			closed_at: None,
			ledger_account_id: None,
		}
	};
	let accounts = vec![
		account("current", "Current account", "GBP", 12345),
		account("savings", "Savings account", "GBP", 6789),
		account("travel", "Travel account", "JPY", 1200),
	];
	(session, navigation, entity, accounts)
}

fn screen(
	session: &Session,
	navigation: &Navigation,
	entity: &Entity,
	accounts: Vec<Account>,
) -> Element {
	Shell {
		navigation,
		route: &navigation.current(),
		entity_id: "studio",
		entity: Some(entity),
		accounts: AccountsState::Ready(accounts),
		session,
	}
	.render(
		Fragment::new().with(
			ScrollView()
				.test_id("sample-scroll")
				.class("h-screen w-full shrink-0")
				.child(
					View()
						.test_id("sample-page")
						.class("w-full max-w-md self-center")
						.child(Text("Budget content"))
						.child(View().class("h-[2000px]")),
				),
		),
	)
}

fn mount(width: f32) -> (WidgetTester, Navigation) {
	let (session, navigation, entity, accounts) = fixture();
	let nav = navigation.clone();
	let owner = leptoskit::reactive::Owner::new();
	let state = owner.with(leptoskit::remember::ScreenState::new);
	let tester = WidgetTester::new(
		move || {
			owner.with(|| {
				state.provide();
				state.build(|| screen(&session, &nav, &entity, accounts.clone()))
			})
		},
		width,
		844.0,
	)
	.unwrap();
	(tester, navigation)
}

fn mount_at(route: impl Into<Route>, width: f32) -> (WidgetTester, Navigation) {
	mount_named("Test studio", route, width)
}

fn mount_named(name: &str, route: impl Into<Route>, width: f32) -> (WidgetTester, Navigation) {
	let (session, navigation, mut entity, accounts) = fixture();
	session.slot::<crate::services::unread::Unread>().set(12);
	entity.name = name.to_owned();
	navigation.replace(route);
	let nav = navigation.clone();
	let owner = leptoskit::reactive::Owner::new();
	let state = owner.with(leptoskit::remember::ScreenState::new);
	let tester = WidgetTester::new(
		move || {
			owner.with(|| {
				state.provide();
				state.build(|| screen(&session, &nav, &entity, accounts.clone()))
			})
		},
		width,
		844.0,
	)
	.unwrap();
	(tester, navigation)
}

/// A page with nothing docked gets the full sidebar from 1200 points. Plan,
/// which docks its inspector from 1260, takes the rail there until the
/// sidebar and the inspector both fit beside its table's minimum at 1432
/// (`widths`).
#[test]
fn chrome_adapts_and_gives_the_page_the_remaining_width() {
	chrome_fits(
		Reflect::new("studio"),
		[
			(390.0, 844.0, true, false, false, 0.0),
			(599.0, 844.0, true, false, false, 0.0),
			(600.0, 844.0, false, true, false, 84.0),
			(700.0, 1000.0, false, true, false, 84.0),
			(1024.0, 768.0, false, true, false, 84.0),
			(1199.0, 768.0, false, true, false, 84.0),
			(1200.0, 900.0, false, false, true, 256.0),
			(1440.0, 900.0, false, false, true, 256.0),
			(1920.0, 1080.0, false, false, true, 272.0),
		],
	);
	chrome_fits(
		Plan::new("studio"),
		[
			(390.0, 844.0, true, false, false, 0.0),
			(599.0, 844.0, true, false, false, 0.0),
			(600.0, 844.0, false, true, false, 84.0),
			(1024.0, 768.0, false, true, false, 84.0),
			(1210.0, 834.0, false, false, true, 256.0),
			(1280.0, 800.0, false, true, false, 84.0),
			(1431.0, 900.0, false, true, false, 84.0),
			(1432.0, 900.0, false, false, true, 256.0),
			(1920.0, 1080.0, false, false, true, 272.0),
		],
	);
}

fn chrome_fits(route: impl Into<Route>, cases: [(f32, f32, bool, bool, bool, f32); 9]) {
	let (mut tester, _) = mount_at(route, 390.0);
	for (width, height, tabs, rail, sidebar, reserved) in cases {
		tester.resize(width, height).unwrap();
		let present = |id| tester.query(&Finder::test_id(id)).unwrap().is_some();
		assert_eq!(present("budget-tabs"), tabs, "{width}");
		assert_eq!(present("budget-header"), tabs, "{width}");
		assert_eq!(present("budget-rail"), rail, "{width}");
		assert_eq!(present("budget-sidebar"), sidebar, "{width}");
		let main = tester.get(&Finder::test_id("budget-main")).unwrap().frame;
		let page = tester.get(&Finder::test_id("sample-page")).unwrap().frame;
		assert_eq!(main.x, reserved, "{width}: {main:?}");
		assert_eq!(main.width + main.x, width, "{width}: {main:?}");
		assert_eq!(page.width + page.x, width, "{width}: {page:?}");
		if tabs {
			let tab_bar = tester.get(&Finder::test_id("budget-tabs")).unwrap().frame;
			assert!((main.y + main.height - tab_bar.y).abs() < 0.5);
			assert!((tab_bar.y + tab_bar.height - height).abs() < 0.5);
		} else {
			assert_eq!(main.height, height, "{width}: {main:?}");
		}
	}
}

#[test]
fn account_settings_stays_by_sign_out_in_the_sidebar_and_rail() {
	for (width, collapse) in [(1440.0, false), (1440.0, true), (800.0, false)] {
		let (mut tester, navigation) = mount(width);
		if collapse {
			tester
				.tap(&Finder::aria_role(Role::Button, "Collapse sidebar"))
				.unwrap();
		}
		let entry = Finder::aria_role(Role::Link, "Account settings");
		let sign_out = Finder::aria_role(Role::Button, "Sign out");
		let link = tester.get(&entry).unwrap();
		assert_eq!(link.props.href(), Some("/budgets/studio/more/account"));
		assert!(link.frame.height >= 44.0);
		assert!(link.frame.y + link.frame.height <= tester.get(&sign_out).unwrap().frame.y);
		tester.tap(&entry).unwrap();
		assert_eq!(navigation.current(), AccountSettings::new("studio").into());
		assert_eq!(
			tester.get(&entry).unwrap().props.aria().current,
			Some(Current::Page)
		);
		tester.resize(390.0, 844.0).unwrap();
		let more = Finder::aria_role(Role::Link, "More");
		assert_eq!(
			tester.get(&more).unwrap().props.aria().current,
			Some(Current::Location)
		);
	}
}

#[test]
fn sidebar_retains_its_collapsed_state_through_navigation_and_resize() {
	let (mut tester, navigation) = mount(1440.0);
	tester
		.tap(&Finder::aria_role(Role::Button, "Collapse sidebar"))
		.unwrap();
	assert!(
		tester
			.query(&Finder::test_id("budget-sidebar"))
			.unwrap()
			.is_none()
	);
	let reflect = Finder::aria_role(Role::Link, "Reflect");
	tester.tap(&reflect).unwrap();
	assert_eq!(navigation.current(), Reflect::new("studio").into());
	assert_eq!(
		tester.get(&reflect).unwrap().props.aria().current,
		Some(Current::Page)
	);
	tester.resize(390.0, 844.0).unwrap();
	assert!(
		tester
			.query(&Finder::test_id("budget-rail"))
			.unwrap()
			.is_none()
	);
	tester.resize(1440.0, 900.0).unwrap();
	tester.get(&Finder::test_id("budget-rail")).unwrap();
	tester
		.tap(&Finder::aria_role(Role::Button, "Expand sidebar"))
		.unwrap();
	tester.get(&Finder::test_id("budget-sidebar")).unwrap();
}

#[tokio::test(flavor = "current_thread")]
async fn links_point_to_the_typed_routes_and_announce_the_current_section() {
	// Opening Jot reads the budget's names in the background.
	tokio::task::LocalSet::new()
		.run_until(async { links_point_to_the_typed_routes() })
		.await;
}

fn links_point_to_the_typed_routes() {
	let (mut tester, navigation) = mount(390.0);
	let link = |label| Finder::aria_role(Role::Link, label);
	for (label, path) in [
		("Plan", "plan"),
		("Accounts", "accounts"),
		("Reflect", "reflect"),
		("More", "more"),
	] {
		let props = tester.get(&link(label)).unwrap().props;
		assert_eq!(
			props.href(),
			Some(format!("/budgets/studio/{path}").as_str())
		);
		assert_eq!(
			props.aria().current,
			(label == "Plan").then_some(Current::Page)
		);
	}
	// The centre tab is Jot, which opens on the screen in view rather than
	// going anywhere.
	let jot = Finder::aria_role(Role::Button, "Jot");
	assert_eq!(tester.get(&jot).unwrap().props.test_id(), Some("jot-tab"));
	tester.tap(&jot).unwrap();
	assert_eq!(navigation.current(), Plan::new("studio").into());
	tester.get(&Finder::test_id("jot-capture")).unwrap();
	tester
		.tap(&Finder::aria_role(Role::Button, "Close Jot"))
		.unwrap();
	assert!(
		tester
			.query(&Finder::test_id("jot-capture"))
			.unwrap()
			.is_none()
	);
	tester.tap(&link("Accounts")).unwrap();
	assert!(matches!(navigation.current(), Route::Accounts(_)));
	tester.resize(1440.0, 900.0).unwrap();
	for (label, path) in [
		("Recurring", "more/recurring"),
		("Money Guide", "assistant"),
		("Your AI", "your-ai"),
		("Books", "books"),
		("Taxes", "tax"),
	] {
		assert_eq!(
			tester.get(&link(label)).unwrap().props.href(),
			Some(format!("/budgets/studio/{path}").as_str())
		);
	}
	assert_eq!(
		tester
			.get(&link("Switch budget: Test studio"))
			.unwrap()
			.props
			.href(),
		// The picker marks this budget and keeps this screen.
		Some("/budgets?from=studio&to=accounts")
	);
}

#[test]
fn sidebar_uses_account_balances_and_subtotals_in_their_own_currencies() {
	let (mut tester, _) = mount(1440.0);
	// Every account is in view without scrolling the sidebar.
	tester.resize(1440.0, 1000.0).unwrap();
	for (name, amount) in [
		("Current account", "£123.45"),
		("Savings account", "£67.89"),
		("Travel account", "¥1,200"),
	] {
		// The link is named with its balance, as the row reads.
		let link = tester
			.get_by_role(Role::Link, &format!("{name}, {amount}"))
			.unwrap();
		let matching = tester.query_all_by_text(amount);
		assert!(
			matching.iter().any(|text| {
				text.frame.y >= link.frame.y
					&& text.frame.y + text.frame.height <= link.frame.y + link.frame.height
			}),
			"{amount} on the row for {name}"
		);
	}
	assert_eq!(
		tester
			.find_all(&Finder::test_id("budget-currency-subtotal"))
			.len(),
		2
	);
	tester.get_by_text("GBP subtotal").unwrap();
	tester.get_by_text("JPY subtotal").unwrap();
	tester.get_by_text("£191.34").unwrap();
	assert!(tester.query_by_text("Total in GBP").unwrap().is_none());
	assert!(tester.query_by_text("£1,391.34").unwrap().is_none());
}

#[test]
fn the_system_appearance_changes_the_sidebar_and_primary_fill() {
	let (session, navigation, entity, accounts) = fixture();
	let owner = leptoskit::reactive::Owner::new();
	for dark in [false, true] {
		let tree = owner.with(|| screen(&session, &navigation, &entity, accounts.clone()));
		let resolved = tree.resolved(&StyleContext {
			viewport: Size {
				width: 1440.0,
				height: 900.0,
			},
			dark,
			..StyleContext::default()
		});
		let sidebar = resolved.children[1]
			.children
			.iter()
			.find(|child| child.props.test_id() == Some("budget-sidebar"))
			.unwrap();
		assert_eq!(
			sidebar.props.background,
			Some(color(if dark { SIDEBAR.dark } else { SIDEBAR.light }))
		);
		// The prominent Add tab is filled with the brand violet in both
		// appearances, never an ink or paper-white slab.
		let primary =
			layer(&frame_ink(OPENBUDGET.ink(), Some(BRAND), 3).drawing()).resolved(&StyleContext {
				dark,
				..StyleContext::default()
			});
		let fill = primary
			.children
			.first()
			.map_or(primary.props.color, |fill| fill.props.color);
		assert_eq!(
			fill,
			Some(color(if dark { BRAND.dark } else { BRAND.light }))
		);
	}
}

/// The tab bar's Jot stays the primary action but keeps the row's rhythm:
/// its mark fills the same icon box as its neighbours' icons, on their centre
/// line, its label shares their baseline, and no tab rises above the others
/// towards the bar's top rule.
#[test]
fn the_tab_bar_jot_keeps_the_row_rhythm() {
	for width in [320.0, 390.0, 430.0] {
		let (tester, _) = mount(width);
		let surface = tester.surface();
		let mut pending: Vec<_> = surface.root().into_iter().collect();
		let mut bar = None;
		while let Some(id) = pending.pop() {
			if surface.props(id).test_id() == Some("budget-tabs") {
				bar = Some(id);
				break;
			}
			pending.extend(surface.children(id).iter().copied());
		}
		let bar = bar.expect("the phone tab bar");
		// Frames are kept relative to their parents.
		let on_screen = |id| {
			let mut frame = surface.frame(id).unwrap();
			let mut parent = surface.parent(id);
			while let Some(above) = parent {
				let offset = surface.frame(above).unwrap();
				frame.x += offset.x;
				frame.y += offset.y;
				parent = surface.parent(above);
			}
			frame
		};
		let bar_frame = on_screen(bar);
		let mut tabs = Vec::new();
		let mut pending = vec![bar];
		while let Some(id) = pending.pop() {
			let props = surface.props(id);
			// Jot, the centre tab, is a button: it opens rather than goes.
			if props.href().is_some() || props.test_id() == Some("jot-tab") {
				// A tab's drawn focus outline covers it and is not part of
				// its row.
				let children: Vec<_> = surface
					.children(id)
					.iter()
					.copied()
					.filter(|&child| surface.props(child).focus_indicator().is_none())
					.collect();
				let mark = on_screen(children[0]);
				let label = on_screen(*children.last().unwrap());
				let link = on_screen(id);
				tabs.push((
					props.accessibility_label.clone().unwrap(),
					link,
					mark,
					label,
				));
			} else {
				pending.extend(surface.children(id).iter().copied());
			}
		}
		assert_eq!(tabs.len(), 5, "{width}");
		let (_, plan_link, plan_icon, plan_label) = tabs
			.iter()
			.find(|(name, ..)| name == "Plan")
			.cloned()
			.unwrap();
		for (name, link, mark, label) in &tabs {
			let case = format!("{name} at {width}: {mark:?} against {plan_icon:?}");
			assert_eq!(link.y, plan_link.y, "{case}");
			assert!(link.y >= bar_frame.y, "{case}");
			assert_eq!(
				(mark.width, mark.height),
				(plan_icon.width, plan_icon.height),
				"{case}"
			);
			// Jot, the centrepiece, sits raised above the other icons; its
			// label still shares their baseline.
			if name == "Jot" {
				assert!(mark.y < plan_icon.y, "{case}");
			} else {
				assert_eq!(mark.y, plan_icon.y, "{case}");
			}
			assert_eq!(
				label.y + label.height,
				plan_label.y + plan_label.height,
				"{case}"
			);
		}
	}
}

/// The page scrolls in the region below the phone header, which draws a
/// hairline along its bottom edge once the page has left the top.
#[test]
fn the_phone_header_rules_itself_off_once_the_page_scrolls() {
	let (mut tester, _) = mount(390.0);
	let header = tester.get(&Finder::test_id("budget-header")).unwrap().frame;
	let scroll = tester.get(&Finder::test_id("sample-scroll")).unwrap().frame;
	assert_eq!(scroll.y, header.y + header.height);
	let rule = Finder::test_id("budget-header-rule");
	assert!(tester.query(&rule).unwrap().is_none());
	tester
		.scroll(&Finder::test_id("sample-scroll"), 0.0, 200.0)
		.unwrap();
	tester.pump();
	let line = tester.get(&rule).unwrap().frame;
	assert_eq!(line.y + line.height, header.y + header.height);
	assert_eq!(line.width, 390.0);
	tester
		.scroll(&Finder::test_id("sample-scroll"), 0.0, 0.0)
		.unwrap();
	tester.pump();
	assert!(tester.query(&rule).unwrap().is_none());
}

/// The phone header names the budget on one line inside the screen, and the
/// rail, too narrow for a name, shows its initials instead of a clipped
/// brand.
#[test]
fn the_switcher_names_the_budget_in_the_room_it_has() {
	let (mut tester, _) = mount(390.0);
	let header = tester.get(&Finder::test_id("budget-header")).unwrap().frame;
	let name = tester.get_by_text("Test studio").unwrap().frame;
	assert!(name.width > 0.0 && name.x >= header.x, "{name:?}");
	assert!(name.x + name.width <= header.x + header.width, "{name:?}");
	assert!(name.height < 30.0, "one line: {name:?}");

	tester.resize(700.0, 1000.0).unwrap();
	let rail = tester.get(&Finder::test_id("budget-rail")).unwrap().frame;
	let initials = tester.get_by_text("TS").unwrap().frame;
	assert!(initials.x >= rail.x && initials.x + initials.width <= rail.x + rail.width);
	assert!(tester.find_all(&Finder::label("OpenBudget")).is_empty());

	assert_eq!(monogram("Plan QA household"), "PQ");
	assert_eq!(monogram("  (my) budget"), "MB");
	assert_eq!(monogram(""), "B");
}

/// Every layout opens with the logo, clear of the budget it stands beside:
/// before the name on a phone, above the initials in the rail and above the
/// switcher in the sidebar.
#[test]
fn every_layout_opens_with_the_logo() {
	let (mut tester, _) = mount(390.0);
	let mark = Finder::test_id("brand-mark");
	let frame = |tester: &WidgetTester, finder: &Finder| tester.get(finder).unwrap().frame;

	let logo = frame(&tester, &mark);
	let name = tester.get_by_text("Test studio").unwrap().frame;
	assert_eq!((logo.width, logo.height), (28.0, 28.0));
	assert!(logo.x + logo.width < name.x, "{logo:?} {name:?}");

	tester.resize(700.0, 1000.0).unwrap();
	let logo = frame(&tester, &mark);
	let rail = frame(&tester, &Finder::test_id("budget-rail"));
	let initials = tester.get_by_text("TS").unwrap().frame;
	assert_eq!(logo.x + logo.width / 2.0, rail.x + rail.width / 2.0);
	assert!(logo.y + logo.height < initials.y, "{logo:?} {initials:?}");

	tester.resize(1440.0, 1000.0).unwrap();
	let logo = frame(&tester, &mark);
	let name = tester.get_by_text("Test studio").unwrap().frame;
	assert!(logo.y >= 16.0, "{logo:?}");
	assert!(logo.y + logo.height < name.y, "{logo:?} {name:?}");
}

/// A page with its own fixed header, like the journal editor's, scrolls
/// below that header, which takes the hairline instead of the shell's.
#[test]
fn a_page_header_takes_the_hairline_over_its_own_scroll_region() {
	let (session, navigation, entity, accounts) = fixture();
	let owner = leptoskit::reactive::Owner::new();
	let state = owner.with(leptoskit::remember::ScreenState::new);
	let mut tester = WidgetTester::new(
		move || {
			owner.with(|| {
				state.provide();
				state.build(|| {
					Shell {
						navigation: &navigation,
						route: &navigation.current(),
						entity_id: "studio",
						entity: Some(&entity),
						accounts: AccountsState::Ready(accounts.clone()),
						session: &session,
					}
					.render(
						Fragment::new().with(
							View()
								.class("h-screen w-full shrink-0")
								.child(View().test_id("own-header").child(Text("Journal")))
								.child(
									ScrollView()
										.test_id("own-scroll")
										.class("min-h-0 flex-1")
										.child(View().class("h-[2000px]")),
								),
						),
					)
				})
			})
		},
		390.0,
		844.0,
	)
	.unwrap();
	let header = tester.get(&Finder::test_id("own-header")).unwrap().frame;
	let scroll = tester.get(&Finder::test_id("own-scroll")).unwrap().frame;
	assert_eq!(scroll.y, header.y + header.height);
	let page_rule = Finder::test_id("page-header-rule");
	assert!(tester.query(&page_rule).unwrap().is_none());
	tester
		.scroll(&Finder::test_id("own-scroll"), 0.0, 200.0)
		.unwrap();
	tester.pump();
	assert!(
		tester
			.query(&Finder::test_id("budget-header-rule"))
			.unwrap()
			.is_none()
	);
	let line = tester.get(&page_rule).unwrap().frame;
	assert_eq!(line.y + line.height, header.y + header.height);
}

#[test]
fn every_page_under_settings_keeps_settings_marked() {
	use crate::routes::Goals;
	for route in [
		Route::Goals(Goals {
			entity_id: "studio".into(),
			kind: None,
			welcome: None,
		}),
		Route::InboxReceipts(crate::routes::InboxReceipts {
			entity_id: "studio".into(),
		}),
	] {
		assert!(
			Section::current(&route) == Some(Section::More),
			"{route:?}"
		);
	}
}

/// A control in one of the phone's bars: its spoken name, where it is, and
/// each of its words that shows, whole and as much as is not clipped.
struct Control {
	name: String,
	frame: Frame,
	words: Vec<(String, Frame, Frame)>,
}

/// The controls in the bar `id`, as they are on screen.
fn controls(tester: &WidgetTester, id: &str) -> Vec<Control> {
	let surface = tester.surface();
	let everything = Frame {
		x: f32::MIN / 4.0,
		y: f32::MIN / 4.0,
		width: f32::MAX / 2.0,
		height: f32::MAX / 2.0,
	};
	let mut found: Vec<Control> = Vec::new();
	let mut pending = vec![(surface.root().unwrap(), 0.0, 0.0, everything, false, None)];
	while let Some((node, x, y, clip, inside, mut control)) = pending.pop() {
		let props = surface.props(node);
		let mut frame = surface.frame(node).unwrap();
		frame.x += x;
		frame.y += y;
		let inside = inside || props.test_id() == Some(id);
		if inside && surface.kind(node) == NativeKind::Pressable {
			control = Some(found.len());
			found.push(Control {
				name: props.accessibility_label.clone().unwrap_or_default(),
				frame,
				words: Vec::new(),
			});
		}
		let seen = overlap(frame, clip);
		if let (Some(control), Some(text)) = (control, props.text.as_deref())
			&& !text.trim().is_empty()
			&& seen.width > 0.5
			&& seen.height > 0.5
		{
			found[control].words.push((text.to_owned(), frame, seen));
		}
		let clip = if props.clip == Some(true) { seen } else { clip };
		pending.extend(
			surface
				.children(node)
				.iter()
				.rev()
				.map(|&child| (child, frame.x, frame.y, clip, inside, control)),
		);
	}
	found
}

/// What two frames share, with no width or height where they are apart.
fn overlap(a: Frame, b: Frame) -> Frame {
	let (x, y) = (a.x.max(b.x), a.y.max(b.y));
	Frame {
		x,
		y,
		width: ((a.x + a.width).min(b.x + b.width) - x).max(0.0),
		height: ((a.y + a.height).min(b.y + b.height) - y).max(0.0),
	}
}

/// The phone's two bars at every text size a person is likely to choose, on
/// the narrowest phones and with a long name: every control stays on screen,
/// large enough to press and named, no words run into others, and only the
/// budget's name is ever cut, at its end. The tabs keep all their labels or
/// only the current one's.
#[test]
fn the_phone_bars_hold_larger_text() {
	const BUDGET: &str = "The Okonkwo-Bassett household budget";
	let tabs = ["Plan", "Accounts", "Jot", "Reflect", "More"];
	for hidden in [false, true] {
		crate::services::display::hide_amounts_for_test(hidden);
		let toggle = if hidden { En.prefs_show() } else { En.prefs_hide() };
		for current in [Section::Plan, Section::Accounts, Section::Reflect, Section::More] {
			let here = current.item("studio").1;
			for width in [320.0, 390.0] {
				for scale in [1.0, 1.3, 1.6, 2.0_f32] {
					let (mut tester, _) = mount_named(BUDGET, current.item("studio").0, width);
					tester.set_text_scale(scale);
					let case = format!("{here}, {width} wide, text at {scale}");

					let header = controls(&tester, "budget-header");
					let bar = controls(&tester, "budget-tabs");
					let names = |bar: &[Control]| bar.iter().map(|control| control.name.clone()).collect::<Vec<_>>();
					assert_eq!(
						names(&header),
						[format!("Switch budget: {BUDGET}").as_str(), toggle, "Notifications, 12 new"],
						"{case}"
					);
					assert_eq!(names(&bar), tabs, "{case}");

					for bar in [&header, &bar] {
						let mut before: Vec<&(String, Frame, Frame)> = Vec::new();
						for control in bar {
							let Frame { x, width: across, height, .. } = control.frame;
							let name = &control.name;
							assert!(x >= -0.5 && x + across <= width + 0.5, "{case}: {name} leaves the screen");
							assert!(across >= 43.5 && height >= 43.5, "{case}: {name} is {across} by {height}");
							for words in &control.words {
								let (text, whole, seen) = words;
								if text == BUDGET {
									assert!(seen.width >= 40.0, "{case}: no room for the name: {seen:?}");
									assert!(seen.height >= 19.5 * scale, "{case}: half a line: {seen:?}");
								} else {
									assert!(
										seen.width >= whole.width - 0.5 && seen.height >= whole.height - 0.5,
										"{case}: {text} is cut: {seen:?} of {whole:?}"
									);
								}
								assert!(
									seen.x >= -0.5 && seen.x + seen.width <= width + 0.5,
									"{case}: {text} leaves the screen"
								);
								for (other, _, taken) in &before {
									let shared = overlap(*seen, *taken);
									assert!(
										shared.width < 0.5 || shared.height < 0.5,
										"{case}: {text} runs into {other}"
									);
								}
								before.push(words);
							}
						}
					}

					let labelled: Vec<_> = bar
						.iter()
						.filter(|tab| !tab.words.is_empty())
						.map(|tab| tab.name.as_str())
						.collect();
					assert!(labelled == tabs || labelled == [here], "{case}: {labelled:?}");
					if scale == 1.0 {
						assert_eq!(labelled, tabs, "{case}");
						assert_eq!(header[0].frame.y, header[1].frame.y, "{case}: one line");
					}
				}
			}
		}
	}
	crate::services::display::hide_amounts_for_test(false);
}
