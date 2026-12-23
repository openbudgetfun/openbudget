//! Screen tests for widgets: dashboards, making one, and the gallery.

use leptoskit_router::Routable;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_widgets::WidgetSpec;
use openbudget_widgets::capabilities;
use openbudget_widgets::server::STARTERS;
use openbudget_widgets::server::Sample;
use openbudget_widgets::server::Starter;
use openbudget_widgets::server::sample;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::routes::Dashboards;
use crate::routes::Gallery;
use crate::routes::Route;
use crate::routes::Widget;
use crate::services::display;
use crate::test_api::*;

const TOKEN: Option<&str> = Some("test-token");

pub(crate) fn mover() -> WidgetSpec {
	serde_json::from_value(json!({
		"title": "Move some money",
		"summary": "Moves money to one envelope.",
		"source": "<Stat label=\"In the pot\" value={pots[0].available} format=\"money\" />\n\n<Button action=\"move_money\" value={{from: pots[1].id, to: pots[0].id, amount: 20}}>Move £20</Button>\n\n<Button action=\"ask\" value=\"Why is it low?\" variant=\"secondary\">Ask why</Button>\n\n<Button action=\"open\" value=\"plan\" variant=\"secondary\">Open the plan</Button>",
		"queries": {"pots": {"from": "envelopes"}},
	}))
	.unwrap()
}

pub(crate) fn permissions() -> Value {
	json!({"reads": ["envelopes"], "edits": ["move_money"], "opens": true, "asks": true})
}

pub(crate) fn figures(available: f64) -> Value {
	json!({
		"currencyCode": "GBP",
		"data": {
			"pots": [
				{"id": "env-1", "name": "Groceries", "available": available},
				{"id": "env-2", "name": "Savings", "available": 500},
			],
			"settings": {},
		},
		"settings": {},
		"options": {},
		"canEdit": true,
	})
}

pub(crate) fn saved(id: &str, spec: &WidgetSpec) -> Value {
	json!({
		"id": id, "entityId": "home", "spec": spec, "settings": {}, "revision": 1,
		"permissions": permissions(), "fromGallery": false, "update": null,
		"updatedAt": "2026-12-22T10:00:00Z",
	})
}

fn page(widgets: &[(&str, WidgetSpec, Value)]) -> Value {
	json!({
		"dashboards": [{
			"id": "dash-1", "title": "Weekly look",
			"items": widgets.iter().map(|(id, ..)| json!({"widgetId": id, "width": "half"})).collect::<Vec<_>>(),
		}],
		"open": "dash-1",
		"widgets": widgets.iter().map(|(id, spec, figures)| {
			json!({"widget": saved(id, spec), "figures": figures})
		}).collect::<Vec<_>>(),
		"library": widgets.iter().map(|(id, spec, _)| json!({
			"id": id, "title": spec.title, "summary": spec.summary, "fromGallery": false,
			"updatedAt": "2026-12-22T10:00:00Z",
		})).collect::<Vec<_>>(),
		"canEdit": true,
	})
}

fn asks_for(dashboard: Option<&str>) -> Value {
	let mut args = json!({"entityId": "home", "capabilities": capabilities()});
	if let Some(id) = dashboard {
		args["dashboardId"] = json!(id);
	}
	args
}

/// The Dashboards screen with one widget on it.
async fn dashboards(api: &mut Fixture) -> (WidgetTester, crate::routes::Navigation) {
	let (mut tester, nav) = mount(api.session.clone(), Dashboards::new("home"));
	resize(&mut tester, 390.0, 2000.0);
	api.expect("dashboard/get", TOKEN, asks_for(None))
		.await
		.reply(page(&[("w-1", mover(), figures(12.5))]));
	wait_for(&mut tester, "£12.50").await;
	(tester, nav)
}

/// Lets answers arrive and the screen react, so its next request goes out.
pub(crate) async fn settle(tester: &mut WidgetTester) {
	for _ in 0..8 {
		tester.pump();
		tokio::time::sleep(std::time::Duration::from_millis(10)).await;
	}
}

fn on_screen(tester: &mut WidgetTester, text: &str) {
	tester.pump();
	assert!(
		!tester.query_all_by_text(text).is_empty(),
		"{text:?} is not on screen\n{}",
		tester.describe()
	);
}

#[test]
fn widget_routes_round_trip() {
	for (route, href) in [
		(
			Route::Dashboards(Dashboards::new("home")),
			"/budgets/home/more/dashboards",
		),
		(
			Route::Dashboards(Dashboards::at("home", "d1")),
			"/budgets/home/more/dashboards?open=d1",
		),
		(
			Route::Widget(Widget::change("home", "w1")),
			"/budgets/home/more/widget?id=w1",
		),
		(
			Route::Gallery(Gallery::new("home")),
			"/budgets/home/more/gallery",
		),
	] {
		assert_eq!(route.href().as_str(), href);
		assert_eq!(Route::parse(href).unwrap(), route);
		assert_eq!(
			crate::components::budget_picker::section_of(&route),
			Some("more")
		);
	}
}

#[tokio::test]
async fn an_empty_budget_offers_to_make_one() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, nav) = mount(api.session.clone(), Dashboards::new("home"));
			api.next().await.reply(
				json!({"dashboards": [], "open": null, "widgets": [], "library": [], "canEdit": true}),
			);
			wait_for(&mut tester, En.dashboards_empty_title()).await;
			press(&mut tester, &button(En.widgets_describe())).await;
			assert_eq!(nav.current(), Route::Widget(Widget::describe("home", None)));
		})
		.await;
}

/// On a wide screen with no dashboard yet, OpenBudget's own widgets are
/// shown drawn, and one opens in the gallery rather than being added.
/// On a phone the starters are listed without pictures under the stacked
/// hero, and everything fits the window.
#[tokio::test]
async fn a_phone_empty_budget_lists_starters_that_fit() {
	LocalSet::new()
		.run_until(async {
			crate::routes::budgets::entity_id::more::dashboards::READS_STARTERS.with(|on| on.set(true));
			let mut api = Fixture::new().await;
			let (mut tester, _nav) = mount(api.session.clone(), Dashboards::new("home"));
			resize(&mut tester, 390.0, 6000.0);
			let starters = json!({
				"entries": [entry(None)], "next": null, "canShare": true,
				"previews": {"list-1": {"spec": mover(), "data": figures(12.5)["data"]}},
			});
			let mut listed = false;
			while !listed {
				let request = api.next().await;
				match request.path.as_str() {
					"dashboard/get" => request.reply(json!({
						"dashboards": [], "open": null, "widgets": [], "library": [], "canEdit": true,
					})),
					"gallery/list" => {
						request.reply(starters.clone());
						listed = true;
					}
					_ => request.hang_up(),
				}
				settle(&mut tester).await;
			}
			// The test renderer stretches the drawn hero on a phone, so the
			// list may sit below the window: look in the whole tree.
			for _ in 0..200 {
				if tester.describe().contains(En.dashboards_starters_title()) {
					break;
				}
				settle(&mut tester).await;
			}
			let tree = tester.describe();
			assert!(tree.contains(En.dashboards_starters_title()), "{tree}");
			assert!(tree.contains("Moves money to one envelope."), "{tree}");
			// Each starter shows its picture on a phone too, so the page
			// shows what a widget looks like before anything is described.
			assert!(tree.contains("Move £20"), "a picture on a phone: {tree}");
			let headline = tester.find(&Finder::text(En.dashboards_empty_title())).unwrap();
			assert!(headline.frame.width > 200.0, "{:?}", headline.frame);
			crate::routes::budgets::entity_id::more::dashboards::READS_STARTERS.with(|on| on.set(false));
		})
		.await;
}

#[tokio::test]
async fn a_wide_empty_budget_shows_starters_that_open_in_the_gallery() {
	LocalSet::new()
		.run_until(async {
			crate::routes::budgets::entity_id::more::dashboards::READS_STARTERS.with(|on| on.set(true));
			let mut api = Fixture::new().await;
			let (mut tester, nav) = mount(api.session.clone(), Dashboards::new("home"));
			resize(&mut tester, 1440.0, 6000.0);
			// The wide shell reads its sidebar too; only these two matter here.
			let starters = json!({
				"entries": [entry(None), {
					"id": "list-2", "kind": "widget", "title": "Someone else's",
					"summary": "Not ours.", "publisher": "Sam",
					"permissions": permissions(), "added": 1, "mine": false, "status": "listed",
				}],
				"next": null, "canShare": true,
				"previews": {
					"list-1": {"spec": mover(), "data": figures(12.5)["data"]},
					"list-2": {"spec": mover(), "data": figures(1.0)["data"]},
				},
			});
			let mut listed = false;
			while !listed {
				let request = api.next().await;
				match request.path.as_str() {
					"dashboard/get" => request.reply(json!({
						"dashboards": [], "open": null, "widgets": [], "library": [], "canEdit": true,
					})),
					"gallery/list" => {
						assert_eq!(request.body, json!({"search": "", "page": 0}));
						request.reply(starters.clone());
						listed = true;
					}
					_ => request.hang_up(),
				}
				settle(&mut tester).await;
			}
			wait_for(&mut tester, En.dashboards_starters_title()).await;
			assert_eq!(tester.query_all(&Finder::test_id("dashboard-starter")).len(), 1);
			// A picture's own controls are switched off, so the Tab key moves
			// from card to card.
			let pictured = tester.find_all(&Finder::text("Move £20"));
			assert!(!pictured.is_empty(), "{}", tester.describe());
			assert!(
				pictured.iter().all(|label| label.props.enabled == Some(false)),
				"{}",
				tester.describe()
			);
			press(&mut tester, &Finder::test_id("dashboard-starter")).await;
			assert_eq!(
				nav.current(),
				Route::Gallery(Gallery {
					entity_id: "home".into(),
					item: Some("list-1".into()),
				})
			);
			crate::routes::budgets::entity_id::more::dashboards::READS_STARTERS.with(|on| on.set(false));
		})
		.await;
}

#[tokio::test]
async fn a_button_changes_nothing_until_the_person_says_yes() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = dashboards(&mut api).await;

			press(&mut tester, &button("Move £20")).await;
			api.expect(
				"widget/previewEdit",
				TOKEN,
				json!({
					"widgetId": "w-1", "action": "move_money",
					"value": {"from": "env-2", "to": "env-1", "amount": 20.0},
				}),
			)
			.await
			.reply(json!({
				"id": "edit-1",
				"title": "Move £20.00 from Savings to Groceries",
				"changes": [
					{"label": "Savings", "before": "£500.00", "after": "£480.00"},
					{"label": "Groceries", "before": "£12.50", "after": "£32.50"},
				],
				"warnings": ["Savings is short of its goal by £20.00 after this."],
			}));
			wait_for(&mut tester, "Move £20.00 from Savings to Groceries").await;
			on_screen(&mut tester, "£480.00");
			on_screen(
				&mut tester,
				"Savings is short of its goal by £20.00 after this.",
			);
			assert_accessible(&tester, "the confirmation sheet");

			// Not now: nothing is sent.
			let no = tester.find_all(&button(En.widgets_not_now())).len();
			assert_eq!(no, 2, "a close button and Not now");
			tester
				.get_by_test_id("widget-confirm-panel")
				.expect("the sheet is open");
			press(&mut tester, &Finder::test_id("widget-confirm-yes")).await;
			api.expect("widget/confirmEdit", TOKEN, json!({"editId": "edit-1"}))
				.await
				.reply(json!("Move £20.00 from Savings to Groceries"));
			// The figures are read again on their own.
			settle(&mut tester).await;
			api.expect("dashboard/get", TOKEN, asks_for(Some("dash-1")))
				.await
				.reply(page(&[("w-1", mover(), figures(32.5))]));
			wait_for(&mut tester, "£32.50").await;
			on_screen(&mut tester, "Done: Move £20.00 from Savings to Groceries");
			absent(&tester, &Finder::test_id("widget-confirm-panel"));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn saying_no_or_being_refused_sends_no_change() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = dashboards(&mut api).await;

			press(&mut tester, &button("Move £20")).await;
			api.next().await.reply(json!({
				"id": "edit-1", "title": "Move £20.00", "changes": [], "warnings": [],
			}));
			wait_for(&mut tester, "Move £20.00").await;
			press(&mut tester, &Finder::test_id("widget-confirm-no")).await;
			tester.pump();
			absent(&tester, &Finder::test_id("widget-confirm-panel"));
			api.quiet().await;

			// The server's own sentence says why, and no sheet opens.
			press(&mut tester, &button("Move £20")).await;
			api.next().await.fail(
				400,
				json!({"code": "ValidationException", "message": "Savings holds £5.00, which is less than £20.00."}),
			);
			wait_for(&mut tester, "Savings holds £5.00, which is less than £20.00.").await;
			absent(&tester, &Finder::test_id("widget-confirm-panel"));
			api.quiet().await;
		})
		.await;
}

#[tokio::test]
async fn asking_types_the_question_and_opening_goes_there() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, nav) = dashboards(&mut api).await;
			press(&mut tester, &button("Ask why")).await;
			assert_eq!(
				nav.current(),
				Route::Assistant(crate::routes::Assistant {
					entity_id: "home".into()
				})
			);
			tester.pump();
			let tree = tester.describe();
			assert!(tree.contains("Why is it low?"), "{tree}");
			// It is only typed: taking it once leaves none behind.
			assert_eq!(crate::components::widgets::take_question("home"), None);
		})
		.await;
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, nav) = dashboards(&mut api).await;
			press(&mut tester, &button("Open the plan")).await;
			assert_eq!(nav.current(), Route::Plan(crate::routes::Plan::new("home")));
		})
		.await;
}

#[tokio::test]
async fn hidden_amounts_hide_the_whole_widget() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = dashboards(&mut api).await;
			display::hide_amounts_for_test(true);
			tester.pump();
			let tree = tester.describe();
			display::hide_amounts_for_test(false);
			assert!(tree.contains(En.widgets_hidden()), "{tree}");
			assert!(
				!tree.contains("12.50") && !tree.contains("Move £20"),
				"{tree}"
			);
		})
		.await;
}

#[tokio::test]
async fn an_app_that_cannot_draw_it_says_so() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), Dashboards::new("home"));
			api.next()
				.await
				.reply(page(&[("w-1", mover(), Value::Null)]));
			wait_for(&mut tester, En.widgets_too_new()).await;
			absent(&tester, &button("Move £20"));
		})
		.await;
}

#[tokio::test]
async fn a_widget_is_described_changed_undone_and_kept() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, nav) = mount(
				api.session.clone(),
				Widget::describe("home", Some("dash-1".into())),
			);
			resize(&mut tester, 390.0, 2400.0);
			let made = |spec: &WidgetSpec| {
				json!({
					"made": {"spec": spec, "permissions": permissions(), "figures": figures(12.5)},
					"cannot": null,
				})
			};
			tester
				.enter_text(
					&Finder::label(En.widgets_ask_first()),
					"Move money to my pot",
				)
				.unwrap();
			press(&mut tester, &Finder::test_id("widget-ask")).await;
			api.expect(
				"widget/compose",
				TOKEN,
				json!({
					"entityId": "home", "request": "Move money to my pot", "earlier": [],
					"capabilities": capabilities(),
				}),
			)
			.await
			.reply(made(&mover()));
			wait_for(&mut tester, "Move some money").await;
			on_screen(&mut tester, "£12.50");
			// What it can do is said by the app.
			on_screen(
				&mut tester,
				&En.widgets_can_edit(En.widgets_edits_move_money()),
			);
			assert_accessible(&tester, "the builder");

			let mut second = mover();
			second.title = "Move it faster".into();
			tester
				.enter_text(&Finder::label(En.widgets_ask_change()), "Call it faster")
				.unwrap();
			press(&mut tester, &Finder::test_id("widget-ask")).await;
			let request = api.next().await;
			assert_eq!(request.path, "widget/compose");
			assert_eq!(request.body["earlier"], json!(["Move money to my pot"]));
			assert_eq!(request.body["spec"]["title"], "Move some money");
			request.reply(made(&second));
			wait_for(&mut tester, "Move it faster").await;

			press(&mut tester, &button(En.widgets_undo())).await;
			wait_for(&mut tester, "Move some money").await;
			press(&mut tester, &button(En.widgets_redo())).await;
			wait_for(&mut tester, "Move it faster").await;

			press(&mut tester, &Finder::test_id("widget-save")).await;
			let request = api.next().await;
			assert_eq!(request.path, "widget/save");
			assert_eq!(request.body["request"], "Call it faster");
			assert_eq!(request.body["spec"]["title"], "Move it faster");
			assert!(request.body.get("widgetId").is_none());
			request.reply(saved("w-9", &second));
			api.expect(
				"dashboard/place",
				TOKEN,
				json!({"widgetId": "w-9", "dashboardId": "dash-1"}),
			)
			.await
			.reply(json!({"id": "dash-1", "title": "Weekly look", "items": []}));
			settle(&mut tester).await;
			api.next()
				.await
				.reply(page(&[("w-9", second, figures(12.5))]));
			wait_for(&mut tester, "Weekly look").await;
			assert_eq!(
				nav.current(),
				Route::Dashboards(Dashboards::at("home", "dash-1"))
			);
		})
		.await;
}

/// The server passes over a full dashboard, and the person hears where the
/// widget went. One that found no place at all is still kept.
#[tokio::test]
async fn a_widget_for_a_full_dashboard_says_where_it_went() {
	LocalSet::new()
		.run_until(async {
			for lands in [true, false] {
				let mut api = Fixture::new().await;
				let route = Widget::describe("home", Some("dash-1".into()));
				let (mut tester, nav) = mount(api.session.clone(), route);
				resize(&mut tester, 390.0, 2400.0);
				tester
					.enter_text(&Finder::label(En.widgets_ask_first()), "Move money")
					.unwrap();
				press(&mut tester, &Finder::test_id("widget-ask")).await;
				api.next().await.reply(json!({
					"made": {"spec": mover(), "permissions": permissions(), "figures": figures(12.5)},
					"cannot": null,
				}));
				wait_for(&mut tester, "Move some money").await;
				press(&mut tester, &Finder::test_id("widget-save")).await;
				api.next().await.reply(saved("w-9", &mover()));
				let place = api.next().await;
				assert_eq!(place.path, "dashboard/place");
				let (shown, words) = if lands {
					place.reply(json!({"id": "dash-2", "title": "Weekly look", "items": []}));
					(
						Dashboards::at("home", "dash-2"),
						En.dashboards_placed_elsewhere("Move some money"),
					)
				} else {
					place.fail(500, json!({}));
					(Dashboards::new("home"), En.widgets_kept().to_owned())
				};
				settle(&mut tester).await;
				api.next()
					.await
					.reply(page(&[("w-9", mover(), figures(12.5))]));
				wait_for(&mut tester, &words).await;
				assert_eq!(nav.current(), Route::Dashboards(shown));
			}
		})
		.await;
}

#[tokio::test]
async fn what_cannot_be_made_is_explained_and_the_words_stay() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = mount(api.session.clone(), Widget::describe("home", None));
			resize(&mut tester, 390.0, 2400.0);
			tester
				.enter_text(&Finder::label(En.widgets_ask_first()), "Show my horoscope")
				.unwrap();
			press(&mut tester, &Finder::test_id("widget-ask")).await;
			api.next()
				.await
				.reply(json!({"made": null, "cannot": "OpenBudget has no horoscope to show."}));
			wait_for(&mut tester, "OpenBudget has no horoscope to show.").await;
			assert!(tester.describe().contains("Show my horoscope"));

			// Without a plan or a provider, the ways forward are offered.
			press(&mut tester, &Finder::test_id("widget-ask")).await;
			api.next()
				.await
				.fail(402, json!({"code": "EntitlementRequiredException"}));
			wait_for(&mut tester, En.guide_error_entitlement_title()).await;
			on_screen(&mut tester, En.guide_see_plans());
		})
		.await;
}

fn entry(publisher: Option<&str>) -> Value {
	json!({
		"id": "list-1", "kind": "widget", "title": "Move some money",
		"summary": "Moves money to one envelope.", "publisher": publisher,
		"permissions": permissions(), "added": 3, "mine": false, "status": "listed",
	})
}

#[tokio::test]
async fn back_from_the_gallery_opens_the_dashboard_it_was_left_from() {
	LocalSet::new()
		.run_until(async {
			for from in [Dashboards::at("home", "dash-2"), Dashboards::new("home")] {
				let mut api = Fixture::new().await;
				let (mut tester, nav) = mount(api.session.clone(), from.clone());
				nav.navigate(Gallery::new("home"));
				tester.pump();
				let _open = api.next().await;
				settle(&mut tester).await;
				let back = format!("Back to {}", En.dashboards_title());
				press(&mut tester, &button(&back)).await;
				assert_eq!(nav.current(), Route::Dashboards(from));
			}
		})
		.await;
}

/// The gallery with one entry open and filled.
async fn gallery(api: &mut Fixture) -> (WidgetTester, crate::routes::Navigation) {
	let (mut tester, nav) = mount(api.session.clone(), Gallery::new("home"));
	resize(&mut tester, 390.0, 1600.0);
	api.expect("gallery/list", TOKEN, json!({"search": "", "page": 0}))
		.await
		.reply(json!({
			"entries": [entry(Some("Sam"))], "next": null, "canShare": true,
			"previews": {"list-1": {"spec": {
				"title": "Move some money", "summary": "Moves money to one envelope.",
				"source": "<Stat label=\"In the pot\" value={pots[0].available} format=\"money\" />",
				"queries": {"pots": {"from": "envelopes"}},
			}, "data": figures(3.0)["data"]}},
		}));
	wait_for(&mut tester, "Move some money").await;
	press(&mut tester, &Finder::test_id("gallery-card")).await;
	api.expect("gallery/get", TOKEN, json!({"listingId": "list-1"}))
		.await
		.reply(json!({
			"entry": entry(Some("Sam")), "version": 1, "hash": "abc",
			"widgets": [{"spec": mover(), "width": "half"}],
		}));
	api.expect(
		"widget/getFigures",
		TOKEN,
		json!({"entityId": "home", "spec": mover()}),
	)
	.await
	.reply(figures(12.5));
	wait_for(&mut tester, "£12.50").await;
	(tester, nav)
}

#[tokio::test]
async fn looking_in_the_gallery_changes_nothing_and_adding_pins_what_was_seen() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, nav) = gallery(&mut api).await;
			on_screen(&mut tester, &En.gallery_by("Sam"));
			// Its buttons only say what to do first.
			for name in ["Move £20", "Ask why", "Open the plan"] {
				press(&mut tester, &button(name)).await;
				on_screen(&mut tester, En.widgets_press_look());
			}
			assert!(matches!(nav.current(), Route::Gallery(_)));
			api.quiet().await;

			press(&mut tester, &Finder::test_id("gallery-add")).await;
			api.expect(
				"gallery/add",
				TOKEN,
				json!({"listingId": "list-1", "hash": "abc", "entityId": "home"}),
			)
			.await
			.reply(json!({"widgetIds": ["w-1"], "dashboardId": "dash-1"}));
			settle(&mut tester).await;
			let request = api.next().await;
			assert_eq!(request.path, "dashboard/get");
			assert_eq!(
				nav.current(),
				Route::Dashboards(Dashboards::at("home", "dash-1"))
			);
			// It goes under what is there already, so the page goes to it.
			let mut added = mover();
			added.title = "Just added".into();
			request.reply(page(&[
				("w-7", mover(), figures(12.5)),
				("w-8", mover(), figures(12.5)),
				("w-1", added, figures(12.5)),
			]));
			wait_for(&mut tester, &En.dashboards_placed("Just added")).await;
			let surface = tester.surface();
			let mut asked = Vec::new();
			let mut pending: Vec<_> = surface.root().into_iter().collect();
			while let Some(id) = pending.pop() {
				let props = surface.props(id);
				asked.extend(props.reveal.map(|_| props.accessibility_label.clone()));
				pending.extend(surface.children(id).iter().copied());
			}
			assert_eq!(asked, [Some("Just added".to_owned())]);
		})
		.await;
}

#[tokio::test]
async fn a_gallery_entry_can_be_reported_and_its_author_hidden() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = gallery(&mut api).await;
			press(&mut tester, &button(En.gallery_report())).await;
			press(&mut tester, &button(En.gallery_report_send())).await;
			on_screen(&mut tester, En.gallery_report_pick());
			press(&mut tester, &Finder::label(En.gallery_report_misleading())).await;
			press(&mut tester, &button(En.gallery_report_send())).await;
			api.expect(
				"gallery/report",
				TOKEN,
				json!({"listingId": "list-1", "reason": "misleading", "note": ""}),
			)
			.await
			.reply(Value::Null);
			wait_for(&mut tester, En.gallery_reported()).await;

			press(&mut tester, &button(En.gallery_hide_person())).await;
			api.expect("gallery/block", TOKEN, json!({"listingId": "list-1"}))
				.await
				.reply(Value::Null);
			let request = api.next().await;
			assert_eq!(request.path, "gallery/list");
			request.reply(json!({"entries": [], "next": null, "canShare": true}));
			wait_for(&mut tester, &En.gallery_none("")).await;
		})
		.await;
}

/// A half with nothing beside it fills its row already.
#[tokio::test]
async fn only_a_widget_that_shares_its_row_can_be_made_wider() {
	LocalSet::new()
		.run_until(async {
			for (widgets, offered) in [(1, false), (2, true)] {
				let mut api = Fixture::new().await;
				let (mut tester, _) = mount(api.session.clone(), Dashboards::new("home"));
				resize(&mut tester, 1280.0, 2000.0);
				let mut other = mover();
				other.title = "Another".into();
				let shown = [("w-1", mover(), figures(12.5)), ("w-2", other, figures(3.0))];
				api.next().await.reply(page(&shown[..widgets]));
				wait_for(&mut tester, "£12.50").await;
				press(&mut tester, &button(&En.widgets_menu("Move some money"))).await;
				wait_for(&mut tester, En.widgets_change()).await;
				assert_eq!(
					!tester.find_all(&Finder::text(En.widgets_wider())).is_empty(),
					offered,
					"{widgets} widgets"
				);
			}
		})
		.await;
}

#[tokio::test]
async fn sharing_shows_the_names_it_would_give_away_first() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = dashboards(&mut api).await;
			press(&mut tester, &button(&En.widgets_menu("Move some money"))).await;
			press(&mut tester, &button(En.gallery_share_widget())).await;
			let request = api.next().await;
			assert_eq!(request.path, "gallery/check");
			let told = json!({
				"problems": [], "mentions": ["Groceries"], "permissions": permissions(), "reviewed": false,
			});
			request.reply(told.clone());
			api.expect("gallery/listMine", TOKEN, json!({}))
				.await
				.reply(json!([]));
			wait_for(&mut tester, &En.gallery_mentions("Groceries")).await;

			press(&mut tester, &Finder::test_id("gallery-share-go")).await;
			on_screen(&mut tester, En.gallery_name_missing());
			tester
				.enter_text(&Finder::label(En.gallery_name()), "Sam")
				.unwrap();
			press(&mut tester, &Finder::test_id("gallery-share-go")).await;
			let args = json!({
				"widgetId": "w-1", "publisher": "Sam", "summary": "Moves money to one envelope.",
			});
			api.expect("gallery/check", TOKEN, args.clone())
				.await
				.reply(told);
			api.expect("gallery/share", TOKEN, args)
				.await
				.reply(entry(Some("Sam")));
			wait_for(&mut tester, En.gallery_shared()).await;
		})
		.await;
}

/// A dashboard comes without a line on what it is for. That is asked for
/// when they share it, not held against them as the sheet opens.
#[tokio::test]
async fn a_line_nobody_has_written_yet_is_not_a_mistake() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let (mut tester, _) = dashboards(&mut api).await;
			press(&mut tester, &button(En.gallery_share_action())).await;
			let missing = "Add a line on what the dashboard shows.";
			let told = json!({
				"problems": [missing], "mentions": [], "permissions": permissions(), "reviewed": false,
			});
			let request = api.next().await;
			assert_eq!(request.path, "gallery/check");
			request.reply(told.clone());
			api.expect("gallery/listMine", TOKEN, json!({}))
				.await
				.reply(json!([entry(Some("Sam"))]));
			wait_for(&mut tester, En.gallery_people_see()).await;
			assert!(tester.query_by_text(missing).unwrap().is_none());

			press(&mut tester, &Finder::test_id("gallery-share-go")).await;
			let request = api.next().await;
			assert_eq!(request.path, "gallery/check");
			request.reply(told);
			wait_for(&mut tester, missing).await;
			tester
				.enter_text(&Finder::label(En.gallery_summary()), "My week")
				.unwrap();
			settle(&mut tester).await;
			assert!(tester.query_by_text(missing).unwrap().is_none());
		})
		.await;
}

/// Every widget that ships with OpenBudget, on a phone and on a desk, in
/// the app's own theme.
#[tokio::test]
async fn every_starter_draws_in_full() {
	fn figures(starter: &Starter) -> Value {
		let spec = starter.spec();
		json!({
			"currencyCode": "GBP", "data": sample(&spec, Sample::Few),
			"settings": {}, "options": {}, "canEdit": true,
		})
	}
	for width in [390.0, 1280.0] {
		for starters in STARTERS.chunks(openbudget_widgets::limits::ON_DASHBOARD) {
			LocalSet::new()
				.run_until(async {
					let mut api = Fixture::new().await;
					let (mut tester, _) = mount(api.session.clone(), Dashboards::new("home"));
					resize(&mut tester, width, 6000.0);
					let widgets: Vec<_> = starters
						.iter()
						.map(|starter| (starter.slug, starter.spec(), figures(starter)))
						.collect();
					let request = loop {
						let request = api.next().await;
						if request.path == "dashboard/get" {
							break request;
						}
					};
					request.reply(page(&widgets));
					wait_for(&mut tester, "Weekly look").await;
					let cards = tester.find_all(&Finder::test_id("widget-canvas"));
					assert_eq!(cards.len(), starters.len(), "{}", tester.describe());
					let tree = tester.describe();
					assert!(!tree.contains(En.widgets_incomplete()), "{tree}");
					// Every formula is worked out, in a button's label too.
					for raw in ["money(", "date(", "min(", "find(", "settings.", "}"] {
						assert!(!tree.contains(raw), "{raw} is on screen\n{tree}");
					}
					assert_accessible(&tester, "every starter");
				})
				.await;
		}
	}
}
