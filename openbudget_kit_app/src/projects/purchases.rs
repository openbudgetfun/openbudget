//! Private purchase decisions. Viewing or editing a comparison can never
//! select a plan. Only a saved, unchanged decision can be applied.
use super::{actions, col, forecast, items, note, row, text};
use crate::components::number_field::NumberField;
use crate::components::number_field;
use crate::components::sketch::NumberLook;
use crate::components::{calm, calm_forms, entry_form};
use crate::services::{session::Session, tasks};
use crate::theme::{BG_BRAND, CORAL, FIGURES, GRAPE, MINT, TEXT_PAPER};
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_skribble::ink::tone_class;
use openbudget_money::{
	currency_decimals_for_code, format_minor_for_code, format_minor_units,
};
use serde_json::{Value, json};

#[derive(Clone, Default)]
struct State {
	decision: Value,
	saved: Value,
	report: Value,
	baseline: Value,
	list: Vec<Value>,
	pending: bool,
	message: String,
	choice: usize,
	editing: bool,
	dirty: bool,
}

fn payment(date: &Value) -> Value {
	json!({"kind":"payoff","due":date,"date":date})
}
fn plan(date: &Value) -> Value {
	json!({"planId":"","kind":"upfront","purchaseDate":date,"payments":[payment(date)]})
}
fn offer(base: &Value) -> Value {
	let now = crate::services::current_unix_ms();
	let id = now.map(|n| n.to_string()).unwrap_or_default();
	let captured = now
		.and_then(chrono::DateTime::from_timestamp_millis)
		.map(|stamp| stamp.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
		.unwrap_or_default();
	json!({"productId":id,"variantId":id,"offerId":id,"currency":base["currency"],
        "capturedAt":captured,"plans":[plan(&base["start"])]})
}

// Convert every monetary field at the wire boundary. In particular, a
// blank fee or interest cell stays absent, distinct from an explicit zero.
fn amounts(v: &mut Value, code: &str, to_wire: bool) -> Option<()> {
	let digits = currency_decimals_for_code(code);
	match v {
		Value::Object(obj) => {
			if to_wire {
				obj.retain(|_, v| v.as_str() != Some(""));
			}
			for (key, value) in obj {
				if key.ends_with("Minor") {
					*value = if to_wire {
						json!(number_field::amount(
							text(value),
							digits,
							key == "openingMinor"
						)?)
					} else {
						json!(format_minor_units(value.as_i64()?, digits))
					};
				} else {
					amounts(value, code, to_wire)?;
				}
			}
		}
		Value::Array(rows) => {
			for v in rows {
				amounts(v, code, to_wire)?;
			}
		}
		_ => {}
	}
	Some(())
}

impl State {
	fn body(&self, action: &str, arg: Value) -> Option<Value> {
		let mut body = if self.saved["decisionId"].is_string() {
			json!({"decisionId":self.saved["decisionId"],"revision":self.saved["revision"]})
		} else {
			json!({})
		};
		match action {
			"list" | "new" | "edit" => return Some(json!({})),
			"open" => return Some(json!({"decisionId":arg})),
			"select" => {
				if self.dirty || self.saved["projectRevision"].is_null() {
					return None;
				}
				body["planId"] = arg;
				body["projectRevision"] = self.saved["projectRevision"].clone();
			}
			_ => {
				let mut d = self.decision.clone();
				amounts(&mut d, text(&self.decision["currency"]), true)?;
				body["decision"] = d;
			}
		}
		Some(body)
	}
	fn accept(&mut self, action: &str, mut data: Value) {
		if let Some(err) = data["error"].as_str() {
			self.message = err.into();
			return;
		}
		match action {
			"list" => {
				self.list = items(&data["decisions"]).to_vec();
				if self.list.is_empty() {
					self.message = "No saved purchases yet.".into();
				}
			}
			"new" | "edit" => {
				if action == "new" {
					*self = Self {
						decision: json!({"currency":data["currency"],"start":data["start"],"openingMinor":data["openingMinor"],"bufferMinor":0,"offers":[offer(&data)]}),
						dirty: true,
						..Self::default()
					};
					let _ = amounts(&mut self.decision, text(&data["currency"]), false);
				}
				self.baseline = data;
				self.editing = true;
			}
			_ => {
				self.list.clear();
				self.decision = data["decision"].take();
				let currency = text(&self.decision["currency"]).to_owned();
				let _ = amounts(&mut self.decision, &currency, false);
				self.report = data["report"].take();
				self.editing = false;
				self.choice = items(&self.report["options"])
					.iter()
					.position(|o| o["planId"] == data["selectedPlan"])
					.unwrap_or_default();
				if action != "simulate" {
					self.message = if action == "select" {
						"Project updated. Reopen it to see the new forecast.".into()
					} else {
						format!("Private draft · revision {}", data["revision"])
					};
					self.saved = data;
					self.dirty = false;
				}
			}
		}
	}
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
	fn request(&self, action: &'static str, arg: Value) {
		let state = self.state;
		if state.with_untracked(|s| s.pending) {
			return;
		}
		let Some(req) = state.with_untracked(|s| s.body(action, arg)) else {
			state.update(|s| {
				s.message = "Check amounts and save any edits before selecting.".into()
			});
			return;
		};
		let op = if matches!(action, "new" | "edit") {
			"baseline".into()
		} else {
			format!("purchase.{action}")
		};
		let this = self.clone();
		state.update(|s| {
			s.pending = true;
			s.message.clear()
		});
		tasks::spawn(async move {
			let data = forecast(&this.session, &this.entity, &op, req).await;
			if state.try_with_untracked(|_| ()).is_none() {
				return;
			}
			state.update(|s| {
				s.pending = false;
				if let Some(data) = data {
					s.accept(action, data);
				} else {
					s.message = "Couldn’t load the draft. Check access and reopen it.".into();
				}
			});
		});
	}
	fn button(&self, label: &str, action: &'static str, arg: Value) -> Element {
		let this = self.clone();
		let control = if action == "save" {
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
		control.on_press(move || this.request(action, arg.clone()))
	}
	pub fn render(&self) -> Element {
		let s = self.state.get();
		let mut body = View()
			.class("w-full gap-3")
			.child(
				actions()
					.child(self.button("New purchase", "new", Value::Null))
					.child(self.button("Open purchases", "list", Value::Null)),
			)
			.children(s.list.iter().map(|d| {
				self.button(
					&format!("Open {} · v{}", text(&d["title"]), d["revision"]),
					"open",
					d["decisionId"].clone(),
				)
			}))
			.children((!s.message.is_empty()).then(|| note(&s.message)))
			.children(s.pending.then(|| note("Working…")));
		if s.decision.is_null() {
			return body.child(note("Start with a product and its exact variant. Add seller quotes and compare paying upfront, by card, with store credit or in instalments."));
		}
		if s.editing {
			body = body.child(self.form(&s));
		} else {
			body = body.child(self.report(&s));
		}
		body.child(note(
			"Illustration only. No purchase, credit application, payment or ledger entry is made.",
		))
	}
	fn report(&self, s: &State) -> Element {
		let d = &s.decision;
		let r = &s.report;
		let signal = self.state;
		let code = text(&d["currency"]);
		let money = |v: &Value| {
			v.as_i64()
				.map(|n| format_minor_for_code(n, code))
				.unwrap_or_else(|| "Unknown".into())
		};
		if let Some(issue) = s.saved["comparisonIssue"].as_str().filter(|_| r.is_null()) {
			let action = if s.saved["selectedPlan"].is_string() {
				self.button("Remove from project", "select", Value::Null)
			} else {
				self.button("Edit comparison", "edit", Value::Null)
			};
			return View()
				.class("gap-3")
				.child(calm::section_heading(text(&d["title"])))
				.child(note(format!("The project changed. {issue}")))
				.child(action);
		}
		let mut body = View()
			.class("w-full gap-3")
			.child(calm::section_heading(text(&d["title"])))
			.child(note(format!(
				"{} · {} · {} on {} · Buffer {} · {}",
				text(&r["projectTitle"]),
				text(&r["scenario"]),
				money(&r["openingMinor"]),
				text(&r["start"]),
				money(&r["bufferMinor"]),
				code
			)))
			.child(note(format!(
				"Without this purchase, cash falls to {} on {}.",
				money(&r["baseline"]["lowMinor"]),
				text(&r["baseline"]["lowDate"])
			)));
		let options = items(&r["options"]);
		let Some(option) = options.get(s.choice) else {
			return body;
		};
		let choices = options.iter().enumerate().map(|(i, o)| {
			let marked = if o["planId"] == s.saved["selectedPlan"] {
				" · In project"
			} else {
				""
			};
			calm_forms::choice(&format!("{}{marked}", text(&o["planId"])), s.choice == i)
				.on_press(move || signal.update(|s| s.choice = i))
		});
		body = body.child(calm_forms::radio_group(
			"Compare schedules",
			"flex-row flex-wrap gap-2",
			choices,
		));
		let Some(offer) = items(&d["offers"])
			.iter()
			.find(|o| o["offerId"] == option["offerId"])
		else {
			return body;
		};
		let Some(plan) = items(&offer["plans"])
			.iter()
			.find(|p| p["planId"] == option["planId"])
		else {
			return body;
		};
		let metric = |label: &str, value: &Value, hue: crate::theme::Hue| {
			col()
				.class("rounded-lg px-3 py-3")
				.class(tone_class("bg", hue.wash))
				.child(note(label))
				.child(
					Text(money(value))
						.class("text-2xl")
						.class(FIGURES)
						.class(tone_class("text", hue.pen)),
				)
		};
		if let Some(warning) = option["warning"].as_str() {
			body = body.child(entry_form::error_text(warning.to_owned()));
		} else {
			body = body.child(
				row()
					.child(metric("Upfront", &option["upfrontMinor"], GRAPE))
					.child(metric("Total cost", &option["totalMinor"], GRAPE))
					.child(metric(
						&format!("Low · {}", text(&option["lowDate"])),
						&option["lowMinor"],
						MINT,
					))
					.child(metric(
						"Buffer gap",
						&option["gapMinor"],
						if option["gapMinor"] == 0 { MINT } else { CORAL },
					)),
			);
		}
		if option["outstandingMinor"].is_number() {
			body = body.child(note(format!(
				"Outstanding {}",
				money(&option["outstandingMinor"])
			)));
		}
		if option["reviewOpening"] == true {
			body = body.child(note("Unconfirmed payments on or before opening count at opening. Review linked payments in Projects."));
		}
		if s.saved["hasIncludedPayments"] == true {
			body = body.child(note("Opening cash confirmations apply only to the linked schedule. Removing it clears those confirmations."));
		}
		if let Some(limit) = d["ceilingMinor"].as_str() {
			body = body.child(note(format!(
				"Ceiling {limit} {code} · Over by {}",
				money(&option["overMinor"])
			)));
		}
		body = body
			.child(
				Text(format!(
					"{} · {} · {} · {} · {}",
					text(&offer["product"]),
					text(&offer["model"]),
					text(&offer["size"]),
					text(&offer["colour"]),
					text(&offer["spec"])
				))
				.class("text-base font-semibold"),
			)
			.child(note(format!(
				"{} · {} + {} shipping · {} · {}",
				text(&offer["seller"]),
				text(&offer["priceMinor"]),
				text(&offer["shippingMinor"]),
				code,
				text(&offer["capturedAt"])
			)))
			.child(calm::one_line(
				text(&offer["url"]),
				calm::Line::Small,
				"text-sm",
			))
			.children(offer["availability"].as_str().map(note))
			.children(
				offer["expires"]
					.as_str()
					.map(|day| note(format!("Expires {day}"))),
			)
			.child(calm::rule(calm::Rule::Light))
			.child(
				Text(format!(
					"{} · Order {} · Next due {}",
					text(&plan["kind"]),
					text(&plan["purchaseDate"]),
					option["nextDue"].as_str().unwrap_or("None")
				))
				.class("font-semibold"),
			)
			.child(note(format!(
				"Unverified terms · {}",
				text(&option["terms"])
			)));
		if option["late"] == true {
			body = body.child(note("Payment after due date. Check late charges."));
		}
		if option["expired"] == true {
			body = body.child(note("Offer expires before purchase."));
		}
		for (index, payment) in items(&plan["payments"]).iter().enumerate() {
			let included = items(&option["includedPayments"])
				.iter()
				.any(|v| v.as_u64() == Some(index as u64));
			let amount = |key: &str| payment[key].as_str().unwrap_or("unknown").to_owned();
			body = body
				.child(
					row()
						.child(
							col()
								.child(Text(format!(
									"{} · Due {}",
									text(&payment["kind"]),
									text(&payment["due"])
								)))
								.child(note(if included {
									format!("In opening cash · {}", text(&payment["date"]))
								} else {
									format!("Cash date {}", text(&payment["date"]))
								})),
						)
						.child(
							col()
								.child(Text(format!(
									"{} {code} principal",
									amount("principalMinor")
								)))
								.child(note(format!(
									"Interest {} · Fees {}",
									amount("interestMinor"),
									amount("feeMinor")
								))),
						),
				)
				.child(calm::rule(calm::Rule::Light));
		}
		let mut controls = actions();
		if s.saved["selectedPlan"].is_null() {
			controls = controls.child(self.button("Edit comparison", "edit", Value::Null));
			if s.dirty {
				controls = controls.child(self.button("Save draft", "save", Value::Null));
			}
		} else {
			controls = controls.child(self.button("Remove from project", "select", Value::Null));
		}
		if !s.dirty
			&& !d["projectId"].is_null()
			&& option["flows"].is_array()
			&& option["historical"] != true
			&& s.saved["hasIncludedPayments"] != true
			&& s.saved["selectedPlan"] != option["planId"]
		{
			controls = controls.child(self.button(
				if s.saved["selectedPlan"].is_null() {
					"Add to project scenario"
				} else {
					"Replace project schedule"
				},
				"select",
				option["planId"].clone(),
			));
		}
		body.child(controls)
	}
	fn change(&self, label: &str, edit: impl Fn(&mut Value) + Send + Sync + 'static) -> Element {
		let signal = self.state;
		calm::action(label).on_press(move || {
			signal.update(|s| {
				if !s.pending {
					edit(&mut s.decision);
					s.dirty = true;
					s.message.clear();
				}
			})
		})
	}
	fn field(&self, s: &State, label: &str, path: &str, seed: i64) -> Element {
		let signal = self.state;
		let value = s
			.decision
			.pointer(path)
			.and_then(Value::as_str)
			.unwrap_or_default()
			.to_owned();
		let (parent, key) = path.rsplit_once('/').unwrap();
		let (parent, key) = (parent.to_owned(), key.to_owned());
		let kind = super::number_kind(&key, text(&s.decision["currency"]));
		let write = move |v: String| {
			signal.update(|s| {
				if !s.pending
					&& let Some(obj) = s.decision.pointer_mut(&parent)
				{
					obj[&key] = json!(v);
					s.dirty = true;
					s.message.clear();
				}
			})
		};
		col().child(match kind {
			Some(kind) => NumberField::of(&("purchase", path), kind, &value, write)
				.field(label, NumberLook::plain(seed), &value, "", None, None),
			None => {
				let input = TextInput()
					.value(value)
					.on_change(move |v| write(v.to_owned()));
				entry_form::field(label, input, None, seed)
			}
		})
	}
	fn remove(&self, path: &str, index: usize, label: &str) -> Element {
		let path = path.to_owned();
		self.change(label, move |d| {
			if let Some(values) = d.pointer_mut(&path).and_then(Value::as_array_mut)
				&& index < values.len()
			{
				values.remove(index);
			}
		})
	}
	fn chooser(&self, s: &State, path: &str, options: &[&'static str]) -> Element {
		let signal = self.state;
		let value = s.decision.pointer(path);
		let options = options.iter().map(|&k| {
			let path = path.to_owned();
			calm_forms::choice(k, value.is_some_and(|v| v == k)).on_press(move || {
				signal.update(|s| {
					if !s.pending
						&& let Some(item) = s.decision.pointer_mut(&path)
					{
						*item = json!(k);
						s.dirty = true;
					}
				})
			})
		});
		calm_forms::radio_group("Type", "flex-row flex-wrap gap-2", options)
	}
	fn form(&self, s: &State) -> Element {
		let d = &s.decision;
		let base = &s.baseline;
		let mut form = View()
			.class("w-full gap-3")
			.child(
				row()
					.child(self.field(s, "Purchase", "/title", 1))
					.child(self.field(s, "Spend ceiling (optional)", "/ceilingMinor", 2)),
			)
			.child(note(format!(
				"Amounts in {}. Use YYYY-MM-DD dates. Linking a project uses its full dated scenario.",
				text(&d["currency"])
			)));
		let snapshot = base.clone();
		let mut links = actions().child(self.change("Standalone", move |d| {
			let Some(fields) = d.as_object_mut() else {
				return;
			};
			if fields.remove("projectId").is_some() {
				fields.remove("phase");
				d["start"] = snapshot["start"].clone();
				d["openingMinor"] = json!(format_minor_units(
					snapshot["openingMinor"].as_i64().unwrap_or_default(),
					currency_decimals_for_code(text(&snapshot["currency"]))
				));
				d["bufferMinor"] = json!("0");
			}
		}));
		for p in items(&base["projects"]) {
			let id = p["projectId"].clone();
			let label = format!(
				"{} {}",
				if id == d["projectId"] {
					"Linked ·"
				} else {
					"Link"
				},
				text(&p["title"])
			);
			links = links.child(self.change(&label, move |d| {
				if let Some(fields) = d.as_object_mut() {
					for k in ["start", "openingMinor", "bufferMinor"] {
						fields.remove(k);
					}
					d["projectId"] = id.clone();
				}
			}));
		}
		form = form.child(links);
		if d["projectId"].is_null() {
			form = form.child(
				row()
					.child(self.field(s, "Opening date", "/start", 3))
					.child(self.field(s, "Opening cash", "/openingMinor", 4))
					.child(self.field(s, "Buffer", "/bufferMinor", 5)),
			);
		} else {
			form = form.child(self.field(s, "Project phase", "/phase", 6));
		}
		form=form.child(note("IDs are private and reusable. Keep them for the same product or variant. Give each new price snapshot a fresh offer ID."));
		for (i, offer) in items(&d["offers"]).iter().enumerate() {
			let path = format!("/offers/{i}");
			let f = |label, key, n| self.field(s, label, &format!("{path}/{key}"), n);
			form = form
				.child(calm::rule(calm::Rule::Light))
				.child(calm::section_heading(&format!("Offer {}", i + 1)))
				.child(
					row()
						.child(f("Product", "product", 7))
						.child(f("Product ID", "productId", 8))
						.child(f("Variant ID", "variantId", 9)),
				)
				.child(
					row()
						.child(f("Model", "model", 10))
						.child(f("Size", "size", 11))
						.child(f("Colour", "colour", 12))
						.child(f("Specification", "spec", 13)),
				)
				.child(
					row()
						.child(f("Seller", "seller", 14))
						.child(f("Offer ID", "offerId", 15)),
				)
				.child(f("Exact public offer URL", "url", 16))
				.child(
					row()
						.child(f("Captured (UTC)", "capturedAt", 17))
						.child(f("Expires (optional)", "expires", 18))
						.child(f("Availability (optional)", "availability", 19)),
				)
				.child(row().child(f("Item price", "priceMinor", 20)).child(f(
					"Shipping",
					"shippingMinor",
					21,
				)));
			for (j, p) in items(&offer["plans"]).iter().enumerate() {
				let prefix = format!("{path}/plans/{j}");
				form=form.child(calm::section_heading(&format!("Schedule {}",j+1)))
                    .child(row().child(self.field(s,"Plan ID",&format!("{prefix}/planId"),22)).child(self.field(s,"Purchase date",&format!("{prefix}/purchaseDate"),23)))
                    .child(self.chooser(s,&format!("{prefix}/kind"),&["upfront","card","storeCredit","instalments"]))
                    .child(self.field(s,"Terms or assumptions (unverified)",&format!("{prefix}/terms"),24))
                    .child(note("Principal must cover item and shipping. For upfront, enter one payoff on the purchase date. Use 0 for an explicit zero and leave unknown interest or fees blank."));
				for (k, _) in items(&p["payments"]).iter().enumerate() {
					let payment = format!("{prefix}/payments/{k}");
					let input =
						|label, key, n| self.field(s, label, &format!("{payment}/{key}"), n);
					form = form
						.child(self.chooser(
							s,
							&format!("{payment}/kind"),
							&["deposit", "instalment", "payoff", "charge"],
						))
						.child(row().child(input("Due", "due", 25)).child(input(
							"Cash date",
							"date",
							26,
						)))
						.child(
							row()
								.child(input("Principal", "principalMinor", 27))
								.child(input("Interest", "interestMinor", 28))
								.child(input("Fees", "feeMinor", 29)),
						);
					if items(&p["payments"]).len() > 1 {
						form = form.child(self.remove(
							&format!("{prefix}/payments"),
							k,
							"Remove payment",
						));
					}
				}
				let mut buttons = actions();
				if items(&p["payments"]).len() < 24 {
					buttons = buttons.child(self.change("Add payment", move |d| {
						let p = &mut d["offers"][i]["plans"][j];
						let payment = payment(&p["purchaseDate"]);
						if let Some(rows) = p["payments"].as_array_mut() {
							rows.push(payment);
						}
					}));
				}
				if items(&offer["plans"]).len() > 1 {
					buttons =
						buttons.child(self.remove(&format!("{path}/plans"), j, "Remove schedule"));
				}
				form = form.child(buttons);
			}
			let mut buttons = actions();
			if items(&d["offers"])
				.iter()
				.map(|o| items(&o["plans"]).len())
				.sum::<usize>()
				< 6
			{
				buttons = buttons.child(self.change("Add schedule", move |d| {
					let offer = &mut d["offers"][i];
					let plan = plan(&offer["plans"][0]["purchaseDate"]);
					if let Some(plans) = offer["plans"].as_array_mut() {
						plans.push(plan);
					}
				}));
			}
			if items(&d["offers"]).len() > 1 {
				buttons = buttons.child(self.remove("/offers", i, "Remove offer"));
			}
			form = form.child(buttons);
		}
		let base = base.clone();
		if items(&d["offers"]).len() < 6 {
			form = form.child(self.change("Add offer", move |d| {
				if let Some(offers) = d["offers"].as_array_mut() {
					offers.push(offer(&base));
				}
			}));
		}
		form.child(calm::rule(calm::Rule::Light))
			.children((!s.message.is_empty()).then(|| note(&s.message)))
			.child(
				actions()
					.child(self.button("Compare", "simulate", Value::Null))
					.child(self.button("Save draft", "save", Value::Null)),
			)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn explicit_zeros_survive_reopening_but_blanks_stay_unknown() {
		let mut d = json!({"currency":"GBP","ceilingMinor":"","offers":[{"priceMinor":"25.75","plans":[{"payments":[{"principalMinor":"25.75","feeMinor":"0","interestMinor":""}]}]}]});
		amounts(&mut d, "GBP", true).unwrap();
		let p = &d["offers"][0]["plans"][0]["payments"][0];
		assert_eq!(p["feeMinor"], 0);
		assert_eq!(p["principalMinor"], 2575);
		assert!(p.get("interestMinor").is_none());
		assert!(d.get("ceilingMinor").is_none());
		amounts(&mut d, "GBP", false).unwrap();
		assert_eq!(d["offers"][0]["priceMinor"], "25.75");
	}

	#[test]
	fn only_explicit_selection_sends_both_versions() {
		let mut s = State {
			saved: json!({"decisionId":"desk","revision":3,"projectRevision":4}),
			decision: json!({"currency":"GBP"}),
			..State::default()
		};
		assert_eq!(
			s.body("select", json!("cash")).unwrap(),
			json!({"decisionId":"desk","revision":3,"projectRevision":4,"planId":"cash"})
		);
		s.dirty = true;
		assert!(s.body("select", json!("cash")).is_none());
		assert!(s.body("save", Value::Null).unwrap().get("planId").is_none());
	}
}
