//! Editable project snapshots. The app only converts display units. Every
//! balance, including every scenario switch, comes from the server report.
use crate::components::{calm, calm_forms, entry_form};
use crate::services::{session::Session, tasks};
use crate::theme::{BG_BRAND, CORAL, FIGURES, GRAPE, INK_2, MINT, TEXT_PAPER};
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_money::{
	currency_decimals_for_code, format_minor_for_code, format_minor_units, parse_money_input,
};
use serde_json::{Value, json};

#[derive(Clone, Default)]
struct State {
	plan: Value,
	saved: Value,
	list: Vec<Value>,
	report: Value,
	path: String,
	editing: Option<usize>,
	pending: bool,
	message: String,
}

fn text(v: &Value) -> &str {
	v.as_str().unwrap_or_default()
}
fn items(v: &Value) -> &[Value] {
	v.as_array().map(Vec::as_slice).unwrap_or_default()
}
fn note(s: impl Into<String>) -> Element {
	Text(s.into())
		.class("text-sm")
		.class(tone_class("text", INK_2))
}
fn row() -> Element {
	View().class("w-full gap-3 min-[600px]:flex-row")
}
fn actions() -> Element {
	View().class("w-full flex-row flex-wrap items-center gap-x-3")
}
fn col() -> Element {
	View().class("min-w-0 min-[600px]:flex-1 gap-1")
}

// Monetary inputs remain strings until submission so partially typed
// decimals and blanks survive rerenders. Never coerce invalid input to zero.
fn wire(mut plan: Value) -> Option<Value> {
	let digits = currency_decimals_for_code(text(&plan["currency"]));
	let money = |v: &Value, negative| parse_money_input(text(v), digits, negative);
	plan["openingMinor"] = json!(money(&plan["openingMinor"], true)?);
	plan["bufferMinor"] = json!(money(&plan["bufferMinor"], false)?);
	for flow in plan["flows"].as_array_mut()? {
		flow["amountMinor"] = json!(money(&flow["amountMinor"], false)?);
		flow["months"] = json!(text(&flow["months"]).parse::<u32>().ok()?);
	}
	if let Some(terms) = plan.get_mut("deferred").and_then(Value::as_object_mut) {
		terms.retain(|_, v| !text(v).is_empty());
		if let Some(fee) = terms.get_mut("feeMinor") {
			*fee = json!(money(fee, false)?);
		}
		if let Some(rate) = terms.get_mut("lateBps") {
			*rate = json!(text(rate).parse::<u32>().ok()?);
		}
	}
	Some(plan)
}

fn editable(mut plan: Value) -> Value {
	let digits = currency_decimals_for_code(text(&plan["currency"]));
	let display = |v: &mut Value| {
		if let Some(n) = v.as_i64() {
			*v = json!(format_minor_units(n, digits))
		}
	};
	display(&mut plan["openingMinor"]);
	display(&mut plan["bufferMinor"]);
	if let Some(flows) = plan["flows"].as_array_mut() {
		for flow in flows {
			display(&mut flow["amountMinor"]);
			flow["months"] = json!(flow["months"].to_string());
		}
	}
	if let Some(terms) = plan.get_mut("deferred").and_then(Value::as_object_mut) {
		if let Some(fee) = terms.get_mut("feeMinor") {
			display(fee);
		}
		if let Some(rate) = terms.get_mut("lateBps") {
			*rate = json!(rate.to_string());
		}
	}
	plan
}

#[derive(Clone)]
pub(crate) struct Editor {
	session: Session,
	entity: String,
	state: RwSignal<State>,
}

impl Editor {
	pub fn new(session: &Session, entity: &str) -> Self {
		Self {
			session: session.clone(),
			entity: entity.into(),
			state: remember_keyed(&(entity, session.generation()), State::default),
		}
	}

	fn request(&self, action: &'static str, id: Value) {
		let mut s = self.state.get_untracked();
		if s.pending {
			return;
		}
		let operation = match action {
			"new" | "refresh" | "list" => "baseline",
			_ => action,
		};
		let request = match operation {
			"baseline" => json!({}),
			"open" => json!({"projectId":id}),
			_ => {
				let Some(plan) = wire(s.plan.take()) else {
					self.state.update(|s| {
						s.message = "Check amounts, months and interest.".into();
					});
					return;
				};
				let mut req = if action == "save" && !s.saved.is_null() {
					s.saved
				} else {
					json!({})
				};
				req["plan"] = plan;
				req
			}
		};
		self.state.update(|s| {
			s.pending = true;
			s.message.clear()
		});
		let this = self.clone();
		tasks::spawn(async move {
			let args =
				json!({"entityId":this.entity,"operation":operation,"request":request.to_string()});
			let result = this
				.session
				.request(|client, token| {
					let args = args.clone();
					async move {
						client
							.call::<_, String>("project", "forecast", &args, Some(&token))
							.await
					}
				})
				.await;
			if this.state.try_with_untracked(|_| ()).is_none() {
				return;
			}
			this.state.update(|s| {
				s.pending = false;
				let data = result
					.ok()
					.and_then(|v| serde_json::from_str::<Value>(&v).ok());
				if let Some(data) = data {
					s.accept(action, data);
				} else {
					s.message =
						"Couldn’t load or save. Check the connection or reopen this draft.".into();
				}
			});
		});
	}

	fn button(&self, label: &str, action: &'static str, id: Value) -> Element {
		let this = self.clone();
		let button = if action == "save" {
			Pressable(label.to_owned())
				.class("min-h-11 justify-center rounded-lg px-4")
				.class(BG_BRAND)
				.child(
					Text(label.to_owned())
						.class("text-base font-bold")
						.class(TEXT_PAPER),
				)
		} else {
			calm::action(label)
		};
		button.on_press(move || this.request(action, id.clone()))
	}

	fn field(&self, s: &State, label: &str, path: &str, seed: i64) -> Element {
		let signal = self.state;
		let value = s
			.plan
			.pointer(path)
			.and_then(Value::as_str)
			.unwrap_or_default();
		let (parent, key) = path.rsplit_once('/').unwrap();
		let (parent, key) = (parent.to_owned(), key.to_owned());
		let input = TextInput().value(value.to_owned()).on_change(move |v| {
			signal.update(|s| {
				if s.pending {
					return;
				}
				if parent == "/deferred" && s.plan["deferred"].is_null() {
					s.plan["deferred"] = json!({});
				}
				if let Some(obj) = s.plan.pointer_mut(&parent) {
					obj[&key] = json!(v);
				}
				s.changed();
			});
		});
		col().child(entry_form::field(label, input, None, seed))
	}

	pub fn render(&self) -> Element {
		let s = self.state.get();
		let signal = self.state;
		let p = &s.plan;
		let mut body = View()
			.class("w-full gap-4")
			.child(
				actions()
					.child(self.button("New project", "new", Value::Null))
					.child(self.button("Open saved drafts", "list", Value::Null)),
			)
			.children(s.list.iter().map(|d| {
				self.button(
					&format!("Open {} · v{}", text(&d["title"]), d["revision"]),
					"open",
					d["projectId"].clone(),
				)
			}))
			.children((!s.message.is_empty()).then(|| {
				Text(s.message.clone())
					.class("text-sm font-semibold")
					.class(tone_class("text", INK_2))
			}))
			.children(s.pending.then(|| note("Working…")));
		if p.is_null() {
			return body.child(note(
				"Plan a move, a build or a large purchase. Start with today’s cash and add dated payments. Drafts are private and leave the budget unchanged.",
			));
		}
		body = body
			.child(row().child(self.field(&s, "Project", "/title", 1)).child(self.field(&s, "Scenario", "/scenario", 2)))
			.child(
				row()
					.child(self.field(&s, "Opening date", "/start", 3))
					.child(self.field(&s, &format!("Cash ({})", text(&p["currency"])), "/openingMinor", 4))
					.child(self.field(&s, "Buffer", "/bufferMinor", 5)),
			)
			.child(note(
				"Refresh uses today’s date and on-budget cash, checking and savings. Enter future payments separately.",
			))
			.child(
				actions()
					.child(self.button("Refresh from budget", "refresh", Value::Null))
					.child(self.button("Compare", "simulate", Value::Null))
					.child(self.button("Save draft", "save", Value::Null)),
			);
		if !s.report.is_null() {
			body = body.child(self.report(&s));
		}
		body = body.child(calm::section_heading("Milestones & payments")).child(note(
			"Use positive amounts and YYYY-MM-DD dates. Enter refunds separately. Baseline skips scenario-only items.",
		));
		let flows = items(&p["flows"]);
		for (i, item) in flows.iter().enumerate() {
			let line = format!(
				"{}   ·   {} / {}   ·   {} {}{}",
				text(&item["date"]),
				text(&item["phase"]),
				text(&item["label"]),
				text(&item["kind"]),
				text(&item["amountMinor"]),
				if item["optional"] == true {
					"   ·   scenario only"
				} else {
					""
				}
			);
			body = body.child(calm::action(line).on_press(move || {
				signal.update(|s| s.editing = if s.editing == Some(i) { None } else { Some(i) })
			}));
			if s.editing != Some(i) {
				continue;
			}
			let field = |label, key, n| self.field(&s, label, &format!("/flows/{i}/{key}"), n);
			let kinds = ["cost", "income", "deposit", "refund", "stage"].map(|kind| {
				calm_forms::choice(kind, item["kind"] == kind).on_press(move || {
					signal.update(|s| {
						if s.pending {
							return;
						}
						s.plan["flows"][i]["kind"] = json!(kind);
						s.changed();
					})
				})
			});
			let scope = [("Both paths", false), ("Scenario only", true)].map(|(label, opt)| {
				calm_forms::choice(label, item["optional"] == opt).on_press(move || {
					signal.update(|s| {
						if s.pending {
							return;
						}
						s.plan["flows"][i]["optional"] = json!(opt);
						s.changed();
					})
				})
			});
			body = body
				.child(
					row()
						.child(field("Phase", "phase", 6))
						.child(field("Item", "label", 7)),
				)
				.child(
					row()
						.child(field("First date", "date", 8))
						.child(field("Amount", "amountMinor", 9))
						.child(field("Months (1 = once)", "months", 10)),
				)
				.child(calm_forms::choice_group("Cash flow", kinds))
				.child(calm_forms::choice_group("Include in", scope))
				.child(
					row()
						.child(
							calm::action("Done")
								.on_press(move || signal.update(|s| s.editing = None)),
						)
						.child(calm::action("Remove item").on_press(move || {
							signal.update(|s| {
								if s.pending {
									return;
								}
								if let Some(rows) = s.plan["flows"].as_array_mut() {
									rows.remove(i);
								}
								s.editing = None;
								s.changed();
							})
						})),
				);
		}
		body = body.child(calm::action("Add milestone").on_press(move || {
			signal.update(|s| {
				if s.pending {
					return;
				}
				let date = s.plan["start"].clone();
				if let Some(rows) = s.plan["flows"].as_array_mut() {
					s.editing = Some(rows.len());
					rows.push(json!({
						"label":"","phase":"","kind":"cost","date":date,
						"amountMinor":"","months":"1","optional":false
					}));
					s.changed();
				}
			})
		}));
		if flows.iter().any(|f| f["kind"] == "stage") {
			body = body
				.child(calm::section_heading("Deferred alternative"))
				.child(note(
					"All stages form one purchase. Compare cash at the first stage with one later payoff. Only enter known zeros.",
				))
				.child(
					row()
						.child(self.field(&s, "Due", "/deferred/due", 11))
						.child(self.field(&s, "Clears", "/deferred/clear", 12)),
				)
				.child(
					row()
						.child(self.field(&s, "Fee at payoff", "/deferred/feeMinor", 13))
						.child(self.field(&s, "Annual late bps (100 = 1%)", "/deferred/lateBps", 14)),
				);
		}
		body.child(self.button("Update forecast", "simulate", Value::Null))
			.child(note(
				"Guidance only. No money moves, no borrowing and no live budget changes.",
			))
	}

	fn report(&self, s: &State) -> Element {
		let signal = self.state;
		let report = &s.report;
		let p = &report[&s.path];
		let currency = text(&s.plan["currency"]);
		let money = |v: &Value| format_minor_for_code(v.as_i64().unwrap_or_default(), currency);
		let options = [
			("baseline", "Baseline"),
			("staged", text(&s.plan["scenario"])),
			("cash", "Cash now"),
			("deferred", "Deferred"),
		]
		.into_iter()
		.filter(|(key, _)| !report[key].is_null())
		.map(|(key, label)| {
			calm_forms::choice(label, s.path == key)
				.on_press(move || signal.update(|s| s.path = key.into()))
		});
		let metric = |caption: &str, v: &Value, hue: crate::theme::Hue| {
			col()
				.class("gap-1 rounded-lg px-3 py-3")
				.class(tone_class("bg", hue.wash))
				.child(note(caption))
				.child(
					Text(money(v))
						.class("text-2xl")
						.class(FIGURES)
						.class(tone_class("text", hue.pen)),
				)
		};
		let mut result = View()
			.class("w-full gap-3")
			.child(calm_forms::radio_group(
				"Compare cash paths",
				"flex-row flex-wrap gap-2",
				options,
			))
			.child(
				row()
					.child(metric(
						&format!("Low · {}", text(&p["lowDate"])),
						&p["lowMinor"],
						GRAPE,
					))
					.child(metric(
						"Buffer shortfall",
						&p["gapMinor"],
						if p["gapMinor"] == 0 { MINT } else { CORAL },
					))
					.child(metric(
						"Closing cash",
						&p["endMinor"],
						if p["endMinor"].as_i64().is_some_and(|n| n < 0) {
							CORAL
						} else {
							MINT
						},
					)),
			);
		if let Some(date) = p["firstBreach"].as_str() {
			result = result.child(
				Text(format!(
					"Bring in {} more or cut costs by that much before {}.",
					money(&p["gapMinor"]),
					calm_forms::display_date(date)
				))
				.class("text-base font-semibold"),
			);
		}
		if let Some(warning) = report["warning"].as_str() {
			result = result.child(note(warning));
		}
		if s.path == "deferred" {
			result = result.child(note(format!(
				"Payoff {} includes {} interest and {} {currency} fees.",
				money(&p["payoffMinor"]),
				money(&p["interestMinor"]),
				text(&s.plan["deferred"]["feeMinor"])
			)));
		}
		result = result.child(note(format!(
			"Baseline low {} · Scenario low {} · Costs clear before same-day receipts.",
			money(&report["baseline"]["lowMinor"]),
			money(&report["staged"]["lowMinor"])
		)));
		if let Some(closes) = p["closes"].as_object() {
			let summary = closes
				.iter()
				.map(|(month, cash)| format!("{month}   {}", money(cash)))
				.collect::<Vec<_>>()
				.join("     ·     ");
			result = result.child(note(format!("Month ends   {summary}")));
		}
		let buffer = parse_money_input(
			text(&s.plan["bufferMinor"]),
			currency_decimals_for_code(currency),
			false,
		)
		.unwrap_or_default();
		let line = |date: &str, label: &str, due: &str, balance: &str, low: bool| {
			let cash = Text(balance).class("text-sm w-24 text-end").class(FIGURES);
			View()
				.class("relative w-full flex-row items-center gap-2 pb-2")
				.child(calm::row_rule(calm::Rule::Light))
				.child(
					View()
						.class("min-w-0 flex-1 gap-1 min-[600px]:flex-row")
						.child(
							Text(date)
								.class("text-sm min-[600px]:w-28")
								.class(tone_class("text", INK_2)),
						)
						.child(Text(label).class("text-sm min-w-0 min-[600px]:flex-1")),
				)
				.child(Text(due).class("text-sm w-20 text-end tabular-nums"))
				.child(if low {
					cash.class(tone_class("text", CORAL.pen))
				} else {
					cash
				})
		};
		result = result.child(line("Date", "Milestone", "In / out", "Cash left", false));
		for f in items(&p["rows"]) {
			result = result.child(line(
				&calm_forms::display_date(text(&f["date"])),
				&format!("{} · {}", text(&f["phase"]), text(&f["label"])),
				&money(&f["deltaMinor"]),
				&money(&f["cashMinor"]),
				f["cashMinor"].as_i64().is_some_and(|cash| cash < buffer),
			));
		}
		result
	}
}
impl State {
	fn accept(&mut self, action: &str, data: Value) {
		if let Some(error) = data["error"].as_str() {
			self.message = error.to_owned();
			return;
		}
		match action {
			"new" | "refresh" => {
				let Some(opening) = data["openingMinor"].as_i64() else {
					self.message = "Starting cash unavailable.".into();
					return;
				};
				let digits = currency_decimals_for_code(text(&data["currency"]));
				if action == "new" {
					*self = State {
						plan: json!({
							"title":"", "currency":data["currency"], "scenario":"With extras",
							"bufferMinor":"0", "flows":[]
						}),
						..State::default()
					};
				} else {
					self.message =
						"Updated opening cash and date. Review earlier items before saving.".into();
				}
				self.plan["start"] = data["start"].clone();
				self.plan["openingMinor"] = json!(format_minor_units(opening, digits));
				self.report = Value::Null;
			}
			"list" => {
				self.list = items(&data["projects"]).to_vec();
				if self.list.is_empty() {
					self.message = "No private drafts yet.".into();
				}
			}
			_ => {
				if action != "simulate" {
					self.saved = json!({"projectId":data["projectId"],"revision":data["revision"]});
					self.message = format!("Private draft · revision {}", data["revision"]);
				}
				self.plan = editable(data["plan"].clone());
				self.report = data["report"].clone();
				self.path = "staged".into();
				self.editing = None;
				self.list.clear();
			}
		}
	}

	fn changed(&mut self) {
		self.report = Value::Null;
		self.message.clear();
		if !items(&self.plan["flows"])
			.iter()
			.any(|f| f["kind"] == "stage")
			&& let Some(obj) = self.plan.as_object_mut()
		{
			obj.remove("deferred");
		}
	}
}

#[test]
fn editing_a_cash_project_preserves_absent_payment_terms() {
	// IndexMut would add deferred:null to ordinary costs. Only a terms
	// object or an absent key is valid on the project API.
	let original = json!({"currency":"GBP","openingMinor":248790,"bufferMinor":0,
        "flows":[{"kind":"cost","amountMinor":250000,"months":1}]});
	let edit = editable(original.clone());
	assert!(edit.get("deferred").is_none());
	assert_eq!(wire(edit).unwrap(), original);
}
