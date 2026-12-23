use openbudget_db::Dashboard;
use openbudget_db::Widget;
use openbudget_db::WidgetRevision;
use openbudget_widgets::limits;

use super::*;

impl Home {
	async fn dashboards(&self, open: Value) -> Value {
		self.ok(
			"/dashboard/get",
			json!({"entityId": self.budget(), "dashboardId": open, "capabilities": capabilities()}),
		)
		.await
	}
}

#[test]
fn a_widget_is_kept_changed_and_put_back() {
	big_stack(async || {
		let home = Home::new().await;
		let args = json!({"entityId": home.budget(), "spec": plain("One"), "request": "Say one"});
		let first = home.ok("/widget/save", args).await;
		assert_eq!(
			(&first["revision"], &first["fromGallery"]),
			(&json!(1), &json!(false))
		);
		let id = first["id"].clone();
		let mut two = plain("Two");
		two["title"] = json!("Second");
		let second = home
			.ok(
				"/widget/save",
				json!({"widgetId": id, "spec": two, "revision": 1, "request": "Say two"}),
			)
			.await;
		assert_eq!(
			(&second["revision"], &second["spec"]["source"]),
			(&json!(2), &json!("Two"))
		);

		// Made to the first version on another device, so nothing is lost.
		let answer = home
			.refused(
				"/widget/save",
				json!({"widgetId": id, "spec": plain("Three"), "revision": 1}),
			)
			.await;
		assert_eq!(answer, "This widget changed somewhere else. Open it again.");

		let versions = home
			.ok("/widget/listVersions", json!({"widgetId": id}))
			.await;
		let said: Vec<_> = versions
			.as_array()
			.unwrap()
			.iter()
			.map(|v| (&v["revision"], &v["title"], &v["request"]))
			.collect();
		assert_eq!(
			said,
			[
				(&json!(2), &json!("Second"), &json!("Say two")),
				(&json!(1), &json!("Notes"), &json!("Say one"))
			]
		);

		let back = home
			.ok("/widget/restore", json!({"widgetId": id, "revision": 1}))
			.await;
		assert_eq!(
			(&back["revision"], &back["spec"]["source"]),
			(&json!(3), &json!("One"))
		);
		let list = home
			.ok("/widget/list", json!({"entityId": home.budget()}))
			.await;
		assert_eq!(list.as_array().unwrap().len(), 1);

		for n in 0..25 {
			home.ok(
				"/widget/save",
				json!({"widgetId": id, "spec": plain(&format!("Again {n}"))}),
			)
			.await;
		}
		let versions = home
			.ok("/widget/listVersions", json!({"widgetId": id}))
			.await;
		assert_eq!(
			versions.as_array().unwrap().len(),
			20,
			"the oldest are let go"
		);
	});
}

#[test]
fn a_dashboard_shows_its_widgets_with_live_figures() {
	big_stack(async || {
		let home = Home::new().await;
		let empty = home.dashboards(Value::Null).await;
		assert_eq!(
			(&empty["open"], &empty["dashboards"]),
			(&Value::Null, &json!([]))
		);

		let mut spec = json!({
			"title": "Left", "summary": "What is left.", "source": "{money(rows[0].available)}",
			"queries": {"rows": {"from": "envelopes", "envelope": "$pot"}},
			"settings": [{"name": "pot", "label": "Which envelope?", "kind": "envelope"}],
		});
		let a = home.save(&spec).await["id"].clone();
		spec["title"] = json!("Other");
		let b = home.save(&spec).await["id"].clone();
		home.ok(
			"/widget/choose",
			json!({"widgetId": a, "settings": {"pot": home.id("Trips"), "extra": 1}}),
		)
		.await;
		let page = home.ok("/dashboard/place", json!({"widgetId": a})).await;
		assert_eq!(page["title"], "My dashboard");
		home.ok(
			"/dashboard/place",
			json!({"widgetId": b, "items": [{"widgetId": "", "width": "full"}]}),
		)
		.await;
		// Placing one twice keeps it once.
		home.ok("/dashboard/place", json!({"widgetId": b})).await;

		let open = home.dashboards(Value::Null).await;
		assert_eq!(
			open["dashboards"][0]["items"],
			json!([{"widgetId": a, "width": "half"}, {"widgetId": b, "width": "full"}])
		);
		let shown = open["widgets"].as_array().unwrap();
		assert_eq!(shown[0]["figures"]["data"]["rows"][0]["name"], "Trips");
		assert_eq!(
			shown[0]["widget"]["settings"],
			json!({"pot": home.id("Trips")}),
			"nothing the widget did not ask for"
		);
		assert_eq!(shown[1]["figures"]["data"]["rows"][0]["name"], "Rent");

		home.spend("Current", "2026-06-15", -1_000, "Ice cream", Some("Trips"))
			.await;
		let open = home.dashboards(page["id"].clone()).await;
		assert_eq!(
			open["widgets"][0]["figures"]["data"]["rows"][0]["available"],
			90.0
		);

		let items = json!([{"widgetId": b, "width": "half"}, {"widgetId": a, "width": "half"}]);
		let saved = home
			.ok(
				"/dashboard/save",
				json!({"entityId": home.budget(), "dashboardId": page["id"], "title": "June", "items": items}),
			)
			.await;
		assert_eq!((&saved["title"], &saved["items"]), (&json!("June"), &items));
		let second = home
			.ok(
				"/dashboard/save",
				json!({"entityId": home.budget(), "title": "Later", "items": []}),
			)
			.await;
		home.ok(
			"/dashboard/reorder",
			json!({"entityId": home.budget(), "dashboardIds": [second["id"], page["id"]]}),
		)
		.await;
		assert_eq!(home.dashboards(Value::Null).await["open"], second["id"]);

		home.ok("/widget/delete", json!({"widgetId": b})).await;
		let open = home.dashboards(page["id"].clone()).await;
		assert_eq!(
			open["dashboards"][1]["items"],
			json!([{"widgetId": a, "width": "half"}])
		);
		home.ok("/dashboard/delete", json!({"dashboardId": page["id"]}))
			.await;
		assert_eq!(
			home.ok("/widget/list", json!({"entityId": home.budget()}))
				.await
				.as_array()
				.unwrap()
				.len(),
			1,
			"its widgets stay"
		);
	});
}

#[test]
fn what_one_person_keeps_is_nobody_elses() {
	big_stack(async || {
		let home = Home::new().await;
		let member = &home.world.member.0;
		let widget = home.save(&plain("Mine")).await["id"].clone();
		let page = home
			.ok("/dashboard/place", json!({"widgetId": widget}))
			.await["id"]
			.clone();
		// The other person is on the same budget and still sees neither.
		assert_eq!(
			home.ok_as(member, "/widget/list", json!({"entityId": home.budget()}))
				.await,
			json!([])
		);
		let theirs = home
			.ok_as(
				member,
				"/dashboard/get",
				json!({"entityId": home.budget(), "dashboardId": page}),
			)
			.await;
		assert_eq!(
			(&theirs["open"], &theirs["library"]),
			(&Value::Null, &json!([]))
		);
		for (path, args) in [
			("/widget/get", json!({"widgetId": widget})),
			(
				"/widget/save",
				json!({"widgetId": widget, "spec": plain("Theirs")}),
			),
			(
				"/widget/choose",
				json!({"widgetId": widget, "settings": {}}),
			),
			("/widget/listVersions", json!({"widgetId": widget})),
			(
				"/widget/restore",
				json!({"widgetId": widget, "revision": 1}),
			),
			(
				"/widget/previewEdit",
				json!({"widgetId": widget, "action": "assign_money", "value": {}}),
			),
			("/widget/delete", json!({"widgetId": widget})),
			(
				"/dashboard/save",
				json!({"entityId": home.budget(), "dashboardId": page, "title": "Theirs"}),
			),
			(
				"/dashboard/save",
				json!({"entityId": home.budget(), "title": "Theirs", "items": [{"widgetId": widget}]}),
			),
			("/dashboard/place", json!({"widgetId": widget})),
			("/dashboard/delete", json!({"dashboardId": page})),
			(
				"/dashboard/reorder",
				json!({"entityId": home.budget(), "dashboardIds": [page]}),
			),
			(
				"/gallery/check",
				json!({"widgetId": widget, "publisher": "Someone"}),
			),
			(
				"/gallery/share",
				json!({"widgetId": widget, "publisher": "Someone"}),
			),
			(
				"/gallery/share",
				json!({"dashboardId": page, "publisher": "Someone", "summary": "Theirs"}),
			),
		] {
			let answer = home.refused_as(member, path, args).await;
			assert!(answer.contains("not found"), "{path}: {answer}");
		}
		assert_eq!(
			home.ok("/widget/get", json!({"widgetId": widget})).await["widget"]["spec"]["source"],
			"Mine"
		);

		// Someone taken off a budget loses what they kept of it.
		let kept = home
			.ok_as(
				member,
				"/widget/save",
				json!({"entityId": home.budget(), "spec": plain("Ours")}),
			)
			.await["id"]
			.clone();
		home.world.remove_member().await;
		home.world.state.invalidate_entity(home.world.entity);
		home.refused_as(member, "/widget/get", json!({"widgetId": kept}))
			.await;
	});
}

#[test]
fn an_older_app_is_told_instead_of_shown_half_a_widget() {
	big_stack(async || {
		let home = Home::new().await;
		let gauge =
			json!({"title": "Gauge", "source": "<Gauge label=\"Left\" value={1} max={2} />"});
		let id = home.save(&gauge).await["id"].clone();
		let get = async |capabilities: String| {
			home.ok(
				"/widget/get",
				json!({"widgetId": id, "capabilities": capabilities}),
			)
			.await["figures"]
				.clone()
		};
		assert!(get(capabilities()).await.is_object());
		let older = capabilities().replace("Gauge", "Gouge");
		assert_eq!(get(older).await, Value::Null);
		assert_eq!(get(String::new()).await, Value::Null);
	});
}

#[test]
fn there_is_a_limit_to_everything() {
	big_stack(async || {
		let home = Home::new().await;
		let mut ids = Vec::new();
		for n in 0..100 {
			ids.push(home.save(&plain(&format!("Note {n}"))).await["id"].clone());
		}
		let args = json!({"entityId": home.budget(), "spec": plain("One more")});
		assert!(
			home.refused("/widget/save", args)
				.await
				.contains("100 widgets")
		);
		let items: Vec<Value> = ids
			.iter()
			.take(limits::ON_DASHBOARD + 1)
			.map(|id| json!({"widgetId": id}))
			.collect();
		let args = json!({"entityId": home.budget(), "title": "Full", "items": items});
		assert!(
			home.refused("/dashboard/save", args)
				.await
				.contains("holds 8")
		);
		// A full dashboard is passed over, not overfilled.
		for id in ids.iter().take(limits::ON_DASHBOARD + 1) {
			home.ok("/dashboard/place", json!({"widgetId": id})).await;
		}
		let open = home.dashboards(Value::Null).await;
		let sizes: Vec<usize> = open["dashboards"]
			.as_array()
			.unwrap()
			.iter()
			.map(|page| page["items"].as_array().unwrap().len())
			.collect();
		assert_eq!(sizes, [8, 1]);
		// Also when it is the one named: the answer says where the widget is.
		let (full, next) = (&open["dashboards"][0]["id"], &open["dashboards"][1]["id"]);
		let onto = |id: &Value| json!({"widgetId": id, "dashboardId": full});
		let page = home
			.ok("/dashboard/place", onto(&ids[limits::ON_DASHBOARD + 1]))
			.await;
		assert_eq!(&page["id"], next);
		// One that is there already stays.
		let page = home.ok("/dashboard/place", onto(&ids[0])).await;
		assert_eq!(&page["id"], full);
		for title in ["", "   ", "a\u{202e}b", &"x".repeat(61)] {
			home.refused(
				"/dashboard/save",
				json!({"entityId": home.budget(), "title": title}),
			)
			.await;
		}
		let twice = json!([{"widgetId": ids[0]}, {"widgetId": ids[0]}]);
		home.refused(
			"/dashboard/save",
			json!({"entityId": home.budget(), "title": "Twice", "items": twice}),
		)
		.await;
	});
}

#[test]
fn a_deleted_budget_takes_its_widgets_along() {
	big_stack(async || {
		let home = Home::new().await;
		let widget = home.save(&plain("Mine")).await["id"].clone();
		home.ok("/dashboard/place", json!({"widgetId": widget}))
			.await;
		home.ok(
			"/gallery/share",
			json!({"widgetId": widget, "publisher": "Ada"}),
		)
		.await;
		let db = &home.world.state.db;
		openbudget_db::Entity::query()
			.filter(|e| e.id.eq(home.world.entity))
			.first(db)
			.await
			.unwrap()
			.unwrap()
			.destroy(db)
			.await
			.unwrap();
		assert_eq!(Widget::query().count(db).await.unwrap(), 0);
		assert_eq!(WidgetRevision::query().count(db).await.unwrap(), 0);
		assert_eq!(Dashboard::query().count(db).await.unwrap(), 0);
	});
}
