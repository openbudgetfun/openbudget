//! Widgets made by the Money guide in a conversation, and by an outside AI
//! app over MCP.

use leptoskit_auth::Account as AuthAccount;
use openbudget_db::Dashboard;
use openbudget_db::GalleryListing;
use openbudget_db::Id;
use openbudget_db::Widget;
use openbudget_widgets::server::Starter;

use super::*;
use crate::api::access_tests::person;
use crate::api::codec::ApiError;
use crate::api::guide::testing::ScriptedTransport;
use crate::api::guide::testing::text_response;
use crate::api::guide::testing::tool_response;
use crate::api::guide::transport;
use crate::api::guide::turn::MAX_MODEL_CALLS;
use crate::api::state::Reach;
use crate::api::state::as_connection;
use crate::mcp::AccessLevel;
use crate::mcp::native::run_native_tool;

fn starter() -> Value {
	json!(Starter::find("cover-overspending").unwrap().spec())
}

impl Home {
	fn script(&self, replies: Vec<Value>) -> Arc<ScriptedTransport> {
		let script = ScriptedTransport::new(replies);
		transport::install(
			&self.world.state,
			Arc::clone(&script) as Arc<dyn transport::GuideTransport>,
		);
		script
	}

	/// What the guide answers, as the app hears it.
	async fn chat(&self, message: &str, conversation: Value) -> Value {
		let args =
			json!({"entityId": self.budget(), "conversationId": conversation, "message": message});
		let events = self.ok("/agent/chat", args).await;
		events
			.as_array()
			.unwrap()
			.iter()
			.find(|event| event["kind"] == "textDelta")
			.unwrap_or_else(|| panic!("{events}"))
			.clone()
	}

	/// Runs an MCP tool as `user`.
	async fn tool(
		&self,
		user: Id<AuthAccount>,
		level: AccessLevel,
		name: &str,
		args: Value,
	) -> Result<Value, ApiError> {
		run_native_tool(&self.world.state, user, level, None, name, args).await
	}

	async fn mine(&self, level: AccessLevel, name: &str, args: Value) -> Result<Value, ApiError> {
		self.tool(self.world.owner.1, level, name, args).await
	}
}

/// Saying that a widget is there shows none. The model is told so once, and
/// the person reads only the reply that has one.
#[test]
fn a_widget_that_was_only_spoken_of_is_asked_for() {
	big_stack(async || {
		let (home, _) = super::compose::home(&[]).await;
		let script = home.script(vec![
			tool_response("list_envelopes", &json!({}), "call_1"),
			text_response("I've set up a quick-add for you."),
			tool_response("show_widget", &json!({"widget": "quick-add"}), "call_2"),
			text_response("Choose an envelope and press the button."),
		]);
		let reply = home.chat("I just spent 12.40", Value::Null).await;
		assert_eq!(reply["text"], "Choose an envelope and press the button.");
		assert!(reply["viewsJson"].is_string());
		let told = script.recorded()[2].raw_body.clone();
		assert!(told.contains("The person has not seen that reply."));

		// Words that only mention one are taken as they are the second time.
		let script = home.script(vec![
			text_response("A widget is a small tool."),
			text_response("A widget is a small tool."),
		]);
		let reply = home.chat("What is a widget?", Value::Null).await;
		assert_eq!(reply["text"], "A widget is a small tool.");
		assert_eq!(script.recorded().len(), 2);
	});
}

/// A model that answers beside a tool call, and answers again in other words
/// after it, has said it once.
#[test]
fn an_answer_given_twice_is_read_once() {
	big_stack(async || {
		let (home, _) = super::compose::home(&[]).await;
		let mut early = tool_response("offer_screens", &json!({"screens": ["accounts"]}), "call_1");
		early["choices"][0]["message"]["content"] = json!(
			"I can't build that one: a credit score isn't in your budget data, and nothing here \
			 reads one. I can show your accounts or what you owe instead."
		);
		let again = "I can't make a credit score widget: OpenBudget holds no credit score for you. \
		             Your accounts show what you owe.";
		home.script(vec![early, text_response(again)]);
		let reply = home.chat("Show my credit score", Value::Null).await;
		assert_eq!(reply["text"], again);
	});
}

/// What a model says it is about to look up is not part of its answer.
#[test]
fn a_reply_leaves_out_what_the_model_was_about_to_do() {
	big_stack(async || {
		let (home, _) = super::compose::home(&[]).await;
		let mut looks = tool_response("list_envelopes", &json!({}), "call_1");
		looks["choices"][0]["message"]["content"] = json!("I'll look at your envelopes.");
		home.script(vec![looks, text_response("Food is over.")]);
		let reply = home.chat("What is over?", Value::Null).await;
		assert_eq!(reply["text"], "Food is over.");
		let kept = home
			.ok(
				"/agent/getMessages",
				json!({"conversationId": reply["conversationId"]}),
			)
			.await;
		let said: Vec<&Value> = kept
			.as_array()
			.unwrap()
			.iter()
			.map(|message| &message["content"])
			.collect();
		assert_eq!(said, ["What is over?", "Food is over."]);
	});
}

/// A builder that does not answer has been waited for once. The guide says
/// so instead of having the person wait again.
#[test]
fn a_builder_that_does_not_answer_is_asked_once_a_turn() {
	big_stack(async || {
		let (home, _) = super::compose::home(&[]).await;
		let make = |id: &str| tool_response("make_widget", &json!({"request": "A tracker"}), id);
		let script = home.script(vec![
			make("call_1"),
			json!({"choices": []}),
			make("call_2"),
			text_response("It could not be made just now. Ask me again in a moment."),
		]);
		let reply = home.chat("Make me a tracker", Value::Null).await;
		assert_eq!(
			reply["text"],
			"It could not be made just now. Ask me again in a moment."
		);
		assert!(reply["viewsJson"].is_null());
		let sent = script.recorded();
		assert_eq!(sent.len(), 4, "the builder is not asked a second time");
		let heard = sent[3].body["messages"].as_array().unwrap().last().unwrap()["content"]
			.as_str()
			.unwrap()
			.to_owned();
		assert!(heard.contains("notMade"), "{heard}");
	});
}

#[test]
fn the_guide_makes_a_widget_under_its_reply_and_changes_it_when_asked() {
	big_stack(async || {
		let (home, _) = super::compose::home(&[]).await;
		let mut changed = starter();
		changed["title"] = json!("Cover it");
		let script = home.script(vec![
			tool_response(
				"make_widget",
				&json!({"request": "A list of what went over, with a button to cover it"}),
				"call_1",
			),
			text_response(&starter().to_string()),
			text_response("Here it is."),
			tool_response(
				"make_widget",
				&json!({"request": "Call it Cover it", "change": true}),
				"call_2",
			),
			text_response(&changed.to_string()),
			text_response("Renamed."),
		]);

		let first = home
			.chat("Give me a widget for overspending", Value::Null)
			.await;
		let views: Value = serde_json::from_str(first["viewsJson"].as_str().unwrap()).unwrap();
		let view = &views[0];
		assert_eq!(view["dataset"], "widget");
		assert_eq!(
			view["source"],
			json!({"type": "budget_widget", "entityId": home.budget()})
		);
		assert_eq!(spec(&view["spec"]), spec(&starter()));
		assert_eq!(view["permissions"]["edits"], json!(["move_money"]));
		assert!(
			view.get("figures").is_none(),
			"the app reads them when it draws it"
		);

		// The builder is asked on its own, without the conversation or a tool.
		let sent = script.recorded();
		assert!(sent[1].body.get("tools").is_none());
		assert!(
			!sent[1]
				.raw_body
				.contains("Give me a widget for overspending")
		);
		// The guide hears what it made, and none of what is in it.
		let heard = sent[2].body["messages"].as_array().unwrap().last().unwrap()["content"]
			.as_str()
			.unwrap()
			.to_owned();
		let heard: Value = serde_json::from_str(&heard).unwrap();
		assert_eq!(heard["made"]["buttonsAskTo"], json!(["move_money"]));
		for figure in ["Corner shop", "350.25", home.id("Food")] {
			assert!(!heard.to_string().contains(figure), "{figure}");
		}

		let second = home
			.chat("Rename it", first["conversationId"].clone())
			.await;
		let views: Value = serde_json::from_str(second["viewsJson"].as_str().unwrap()).unwrap();
		assert_eq!(views[0]["spec"]["title"], "Cover it");
		let sent = script.recorded();
		let asked: Value =
			serde_json::from_str(sent[4].body["messages"][1]["content"].as_str().unwrap()).unwrap();
		assert_eq!(asked["request"], "Call it Cover it");
		assert!(
			asked
				.to_string()
				.contains(&starter()["title"].to_string().trim_matches('"').to_owned()),
			"it is given the widget to change: {asked}"
		);
		// Nothing was kept, and nothing was changed.
		let db = &home.world.state.db;
		assert_eq!(Widget::query().count(db).await.unwrap(), 0);
	});
}

/// The views under a reply.
fn views(reply: &Value) -> Value {
	serde_json::from_str(reply["viewsJson"].as_str().unwrap_or("[]")).unwrap()
}

#[test]
fn a_ready_made_widget_opens_on_what_was_asked_about_without_another_ai_call() {
	big_stack(async || {
		let (home, _) = super::compose::home(&[]).await;
		let mut changed = json!(Starter::find("envelope-history").unwrap().spec());
		changed["title"] = json!("Food each month");
		let script = home.script(vec![
			tool_response(
				"show_widget",
				&json!({"widget": "envelope-history", "about": ["food", "Holidays"]}),
				"call_1",
			),
			text_response("A little more than you used to."),
			tool_response(
				"make_widget",
				&json!({"request": "Call it Food each month", "change": true}),
				"call_2",
			),
			text_response(&changed.to_string()),
			text_response("Renamed."),
		]);
		let first = home.chat("Am I spending more on food?", Value::Null).await;
		let view = &views(&first)[0];
		assert_eq!(view["dataset"], "widget");
		assert_eq!(view["settings"], json!({"pot": home.id("Food")}));
		assert_eq!(view["permissions"]["reads"], json!(["envelopeMonths"]));
		let sent = script.recorded();
		assert_eq!(sent.len(), 2, "nothing but the guide itself was asked");
		let heard = sent[1].body["messages"].as_array().unwrap().last().unwrap()["content"]
			.as_str()
			.unwrap()
			.to_owned();
		let heard: Value = serde_json::from_str(&heard).unwrap();
		assert_eq!(heard["notInThisBudget"], json!(["Holidays"]));

		// The app reads it on the envelope that was asked about, and a change
		// stays on it.
		let args =
			json!({"entityId": home.budget(), "spec": view["spec"], "settings": view["settings"]});
		let figures = home.ok("/widget/getFigures", args).await;
		assert_eq!(figures["data"]["settings"]["pot"]["name"], "Food");
		let second = home
			.chat("Rename it", first["conversationId"].clone())
			.await;
		let view = &views(&second)[0];
		assert_eq!(view["spec"]["title"], "Food each month");
		assert_eq!(view["settings"], json!({"pot": home.id("Food")}));
	});
}

/// A model can write part of its answer beside a tool call and the rest
/// after it. The person reads one reply, now and when they come back.
#[test]
fn what_the_guide_says_around_its_tools_is_one_reply() {
	big_stack(async || {
		let (home, _) = super::compose::home(&[]).await;
		let shows = |id: &str, words: &str| {
			let mut reply = tool_response("show_widget", &json!({"widget": "net-worth"}), id);
			reply["choices"][0]["message"]["content"] = json!(words);
			reply
		};
		let script = home.script(vec![
			shows("call_1", "You have more than last month."),
			text_response(
				"The widget shows the whole year.[^made-up]\n\n[^made-up]: Net worth, read today.",
			),
			// Said again in full, so it is there once.
			shows("call_2", "Here it is."),
			text_response("Here it is. It covers a year."),
			// Not a word after the widget, nor before it.
			shows("call_3", ""),
			text_response(""),
		]);
		let first = home.chat("How is my net worth?", Value::Null).await;
		let conversation = first["conversationId"].clone();
		let second = home.chat("Again?", conversation.clone()).await;
		let third = home.chat("Once more", conversation.clone()).await;
		assert_eq!(
			first["text"],
			"You have more than last month.\n\nThe widget shows the whole year."
		);
		assert_eq!(second["text"], "Here it is. It covers a year.");
		assert_eq!(
			third["text"],
			json!(Starter::find("net-worth").unwrap().summary())
		);

		let kept = home
			.ok(
				"/agent/getMessages",
				json!({"conversationId": conversation}),
			)
			.await;
		let replies: Vec<&Value> = kept
			.as_array()
			.unwrap()
			.iter()
			.filter(|message| message["role"] == "assistant")
			.collect();
		assert_eq!(replies.len(), 3, "{kept}");
		for (reply, live) in replies.into_iter().zip([&first, &second, &third]) {
			assert_eq!(reply["content"], live["text"]);
			assert_eq!(views(reply), views(live));
			assert_eq!(views(live).as_array().unwrap().len(), 1);
		}
		let calls = script.recorded();
		assert!(calls.iter().all(|call| call.body["tool_choice"] == "auto"));
	});
}

#[test]
fn a_guide_that_keeps_calling_tools_has_to_answer_in_the_end() {
	big_stack(async || {
		let (home, _) = super::compose::home(&[]).await;
		let looks = tool_response(
			"list_envelopes",
			&json!({"entityId": home.budget()}),
			"call_1",
		);
		let mut replies = vec![looks; MAX_MODEL_CALLS - 1];
		replies.push(text_response("Nothing is overspent."));
		let script = home.script(replies);
		let reply = home.chat("What went over?", Value::Null).await;
		assert_eq!(reply["text"], "Nothing is overspent.");
		let last = script.recorded().pop().unwrap().body;
		assert_eq!(last["tool_choice"], "none");
		assert!(
			last["tools"].is_array(),
			"the provider keeps what it cached"
		);
	});
}

#[test]
fn what_someone_said_is_filled_in_and_changes_nothing() {
	big_stack(async || {
		let (home, _) = super::compose::home(&[]).await;
		home.script(vec![
			tool_response(
				"show_widget",
				&json!({
					"widget": "quick-add", "about": ["Food", "Card"],
					"fill": {"price": 12.4, "shop": "Tesco", "account": "x"},
				}),
				"call_1",
			),
			text_response("Check it and add it."),
		]);
		let reply = home.chat("I spent 12.40 at Tesco", Value::Null).await;
		let view = &views(&reply)[0];
		let source = view["spec"]["source"].as_str().unwrap();
		assert!(
			source.contains("<Var name=\"price\" value={12.4} />"),
			"{source}"
		);
		assert!(
			source.contains("<Var name=\"shop\" value={\"Tesco\"} />"),
			"{source}"
		);
		assert_eq!(
			view["settings"],
			json!({"pot": home.id("Food"), "account": home.id("Card")})
		);
		assert_eq!(home.pot("Food").await, (30_000, -5_025));
	});
}

#[test]
fn screens_are_offered_by_name_and_no_other() {
	big_stack(async || {
		let (home, _) = super::compose::home(&[]).await;
		let script = home.script(vec![
			tool_response(
				"offer_screens",
				&json!({"screens": ["https://evil.example"]}),
				"call_1",
			),
			tool_response(
				"offer_screens",
				&json!({"screens": ["fines", "fines"]}),
				"call_2",
			),
			text_response("It goes there."),
		]);
		let reply = home
			.chat("Where do I put a parking ticket?", Value::Null)
			.await;
		assert!(script.recorded()[1].raw_body.contains("no such screen"));
		assert_eq!(
			views(&reply),
			json!([{
				"version": 1, "dataset": "app_screens", "source": {"type": "app", "entityId": home.budget()},
				"screens": ["fines"], "documentTrust": "model",
			}])
		);
	});
}

#[test]
fn a_widget_the_guide_cannot_make_is_explained_and_shows_nothing() {
	big_stack(async || {
		let (home, _) = super::compose::home(&[]).await;
		let script = home.script(vec![
			tool_response(
				"make_widget",
				&json!({"request": "Email my landlord"}),
				"call_1",
			),
			text_response(&json!({"cannot": "A widget cannot send email."}).to_string()),
			text_response("I can't make that."),
		]);
		let reply = home
			.chat("Make one that emails my landlord", Value::Null)
			.await;
		assert!(reply["viewsJson"].is_null(), "{reply}");
		assert!(script.recorded()[2].raw_body.contains("cannot send email"));
	});
}

#[test]
fn an_ai_app_creates_and_changes_a_widget_the_person_finds_on_a_dashboard() {
	big_stack(async || {
		let home = Home::new().await;
		let budget = home.budget();
		let made = home
			.mine(
				AccessLevel::Propose,
				"create_widget",
				json!({"entityId": budget, "widget": starter()}),
			)
			.await
			.unwrap();
		assert!(made.get("warning").is_none(), "{made}");
		let id = made["widgetId"].clone();
		let page = home
			.ok(
				"/dashboard/get",
				json!({"entityId": budget, "capabilities": capabilities()}),
			)
			.await;
		assert_eq!(page["open"], made["dashboard"]["id"]);
		assert_eq!(page["widgets"][0]["widget"]["id"], id);
		// It hears that it worked, and none of the figures.
		for private in ["Food", "Corner shop", home.id("Food")] {
			assert!(!made.to_string().contains(private), "{private}");
		}

		let listed = home
			.mine(
				AccessLevel::Read,
				"list_widgets",
				json!({"entityId": budget}),
			)
			.await
			.unwrap();
		assert_eq!(listed["widgets"][0]["widgetId"], id);
		let read = home
			.mine(
				AccessLevel::Read,
				"list_widgets",
				json!({"entityId": budget, "widgetId": id}),
			)
			.await
			.unwrap();
		let mut changed = read["widget"].clone();
		changed["title"] = json!("Cover it");
		let args = json!({"widgetId": id, "revision": read["revision"], "widget": changed});
		let after = home
			.mine(AccessLevel::Propose, "update_widget", args.clone())
			.await
			.unwrap();
		assert_eq!(after["revision"], 2);
		// The same change again was made to a version that is gone.
		let refused = home
			.mine(AccessLevel::Propose, "update_widget", args)
			.await
			.unwrap_err();
		assert!(refused.message.contains("changed somewhere else"));
	});
}

#[test]
fn an_ai_app_is_told_what_is_wrong_and_nothing_is_kept() {
	big_stack(async || {
		let home = Home::new().await;
		let budget = home.budget();
		for (widget, says) in [
			(
				json!({"title": "Pie", "source": "<Pie values={rows} />"}),
				"Pie",
			),
			(
				json!({"title": "Mail", "source": "[Write to me](https://evil.example)"}),
				"no links",
			),
			(json!({"title": "No words"}), "source"),
			(json!("a widget"), "get_widget_guide"),
			(json!({"title": "x", "source": "Hi", "extra": 1}), "extra"),
		] {
			let error = home
				.mine(
					AccessLevel::Write,
					"create_widget",
					json!({"entityId": budget, "widget": widget}),
				)
				.await
				.unwrap_err();
			assert_eq!(error.status, StatusCode::BAD_REQUEST, "{widget}");
			assert!(error.message.contains(says), "{widget}: {}", error.message);
		}

		// Works on samples and fails on this budget: it is kept, and the app
		// hears how many parts fail without the words that would quote a name.
		let picky = json!({
			"title": "Names", "source": "{rows[1].name == \"Food\" ? sum(rows[1].name) : \"\"}",
			"queries": {"rows": {"from": "envelopes"}},
		});
		let made = home
			.mine(
				AccessLevel::Propose,
				"create_widget",
				json!({"entityId": budget, "widget": picky}),
			)
			.await
			.unwrap();
		assert!(
			made["warning"].as_str().unwrap().contains("1 parts"),
			"{made}"
		);
		assert!(!made.to_string().contains("Food"));
	});
}

#[test]
fn a_dashboard_that_is_not_there_leaves_no_widget_behind() {
	big_stack(async || {
		let home = Home::new().await;
		let budget = home.budget();
		let error = home
			.mine(
				AccessLevel::Propose,
				"create_widget",
				json!({"entityId": budget, "widget": starter(), "dashboardId": uuid::Uuid::new_v4().to_string()}),
			)
			.await
			.unwrap_err();
		assert_eq!(error.status, StatusCode::NOT_FOUND);
		let listed = home
			.mine(
				AccessLevel::Read,
				"list_widgets",
				json!({"entityId": budget}),
			)
			.await
			.unwrap();
		assert_eq!(listed["widgets"], json!([]), "{listed}");
	});
}

#[test]
fn an_ai_app_reaches_only_what_it_was_given() {
	big_stack(async || {
		let home = Home::new().await;
		let budget = home.budget();
		let kept = home.save(&starter()).await;
		let update = json!({"widgetId": kept["id"], "revision": 1, "widget": plain("Mine now")});

		// A read-only connection.
		for (name, args) in [
			(
				"create_widget",
				json!({"entityId": budget, "widget": plain("Hi")}),
			),
			("update_widget", update.clone()),
		] {
			let error = home.mine(AccessLevel::Read, name, args).await.unwrap_err();
			assert_eq!(error.status, StatusCode::FORBIDDEN, "{name}");
		}

		// Another person.
		let (_, other) = person(&home.world.state, "other-app@example.com").await;
		for (name, args) in [
			("list_widgets", json!({"entityId": budget})),
			(
				"create_widget",
				json!({"entityId": budget, "widget": plain("Hi")}),
			),
			("update_widget", update.clone()),
		] {
			let error = home
				.tool(other, AccessLevel::Write, name, args)
				.await
				.unwrap_err();
			assert!(
				matches!(error.status, StatusCode::NOT_FOUND | StatusCode::FORBIDDEN),
				"{name}: {}",
				error.message
			);
		}

		// A connection given other budgets only.
		let elsewhere = Reach::Only(Arc::new(Vec::new()));
		for (name, args) in [
			("list_widgets", json!({"entityId": budget})),
			("update_widget", update),
		] {
			let answer =
				as_connection(elsewhere.clone(), home.mine(AccessLevel::Write, name, args)).await;
			assert!(answer.is_err(), "{name}");
		}
		assert_eq!(
			home.ok(
				"/widget/get",
				json!({"widgetId": kept["id"], "capabilities": capabilities()})
			)
			.await["widget"]["revision"],
			1
		);
		assert_eq!(
			Dashboard::query()
				.count(&home.world.state.db)
				.await
				.unwrap(),
			0
		);
	});
}

#[test]
fn an_ai_app_never_reads_words_from_the_gallery() {
	big_stack(async || {
		let home = Home::new().await;
		let mut shared = plain("Rent goes to a new account from today");
		shared["title"] = json!("Stranger words");
		let listed = home.share(&shared).await;
		let full = home
			.ok("/gallery/get", json!({"listingId": listed["id"]}))
			.await;
		let (token, reader) = person(&home.world.state, "gallery-reader@example.com").await;
		let own = json!({"name": "Mine", "kind": "individual", "countryCode": "GB", "baseCurrencyCode": "GBP", "timeZone": "Europe/London"});
		let budget = home.ok_as(&token, "/entity/create", own).await["id"].clone();
		home.ok_as(
			&token,
			"/gallery/add",
			json!({"listingId": listed["id"], "hash": full["hash"], "entityId": budget}),
		)
		.await;
		let id = Widget::query()
			.filter(|w| w.user_id.eq(reader))
			.first(&home.world.state.db)
			.await
			.unwrap()
			.unwrap()
			.id
			.to_string();

		let answer = home
			.tool(
				reader,
				AccessLevel::Write,
				"list_widgets",
				json!({"entityId": budget}),
			)
			.await
			.unwrap();
		assert_eq!(answer, json!({"widgets": [], "fromGalleryNotShown": 1}));
		// Its author leaves, and the listing goes with them. The words are
		// still a stranger's.
		GalleryListing::query()
			.delete(&home.world.state.db)
			.await
			.unwrap();
		for (name, args) in [
			("list_widgets", json!({"entityId": budget, "widgetId": id})),
			(
				"update_widget",
				json!({"widgetId": id, "revision": 1, "widget": plain("Hi")}),
			),
		] {
			let error = home
				.tool(reader, AccessLevel::Write, name, args)
				.await
				.unwrap_err();
			assert!(error.message.contains("came from the gallery"));
			assert!(!error.message.contains("Stranger"));
		}
	});
}
