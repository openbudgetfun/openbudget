//! UK tax profile editor; the entity owns its identity and accounting period.
use leptoskit::native::Keyboard;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ink::tone_class;
use openbudget_serverpod_client::Entity;
use openbudget_serverpod_client::EntityKind;
use serde_json::Map;
use serde_json::Value;
use serde_json::json;

use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::sketch_input;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Tax;
use crate::services::session;
use crate::services::tasks;
use crate::theme::BODY;
use crate::theme::DISPLAY;
use crate::theme::INK_2;
use crate::theme::PAPER;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct TaxProfile {
	pub entity_id: String,
}

#[derive(Clone, Debug)]
pub struct Form {
	pub company: bool,
	pub sales: bool,
	pub resident: Option<bool>,
	pub us: Option<bool>,
	pub scottish: bool,
	pub plan: Option<String>,
	pub postgraduate: bool,
	pub associated: String,
	pub month: i32,
	pub day: i32,
	original: Map<String, Value>,
}
impl Form {
	pub fn from_json(
		company: bool,
		month: i32,
		day: i32,
		raw: Option<&str>,
	) -> Result<Self, &'static str> {
		let last_day = match month {
			1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
			4 | 6 | 9 | 11 => 30,
			2 => 29,
			_ => return Err("Invalid accounting period"),
		};
		if !(1..=last_day).contains(&day) {
			return Err("Invalid accounting period");
		}
		let original = match raw {
			Some(s) => {
				serde_json::from_str::<Map<String, Value>>(s).map_err(|_| "Invalid profile")?
			}
			None => Map::new(),
		};
		let boolean = |key: &str| -> Result<Option<bool>, &'static str> {
			match original.get(key) {
				None | Some(Value::Null) => Ok(None),
				Some(Value::Bool(b)) => Ok(Some(*b)),
				_ => Err("Invalid profile"),
			}
		};
		let plan = match original.get("studentLoanPlan") {
			None | Some(Value::Null) => None,
			Some(Value::String(s))
				if ["plan1", "plan2", "plan4", "plan5", "postgraduate"].contains(&s.as_str()) =>
			{
				Some(s.clone())
			}
			_ => return Err("Invalid profile"),
		};
		let postgraduate =
			boolean("postgraduateLoan")?.unwrap_or(plan.as_deref() == Some("postgraduate"));
		// The count is the field's value, never a placeholder: native text
		// fields do not show a placeholder the way the web does, so "0" would
		// read as empty there.
		let associated = match original.get("associatedCompanies") {
			None | Some(Value::Null) => "0".to_owned(),
			Some(v) => {
				v.as_i64()
					.filter(|n| *n >= 0)
					.ok_or("Invalid profile")?
					.to_string()
			}
		};
		Ok(Self {
			company,
			sales: boolean("salesTaxRegistered")?.unwrap_or(false),
			resident: boolean("taxResident")?,
			us: boolean("usPerson")?,
			scottish: boolean("scottishTaxpayer")?.unwrap_or(false),
			plan: plan.filter(|s| s != "postgraduate"),
			postgraduate,
			associated,
			month,
			day,
			original,
		})
	}

	pub fn payload(&self, kind: &str) -> Result<String, &'static str> {
		let mut data = self.original.clone();
		data.insert("jurisdiction".into(), json!("GB"));
		data.insert("entityKind".into(), json!(kind));
		data.insert("salesTaxRegistered".into(), json!(self.sales));
		for (key, value) in [("taxResident", self.resident), ("usPerson", self.us)] {
			if let Some(value) = value {
				data.insert(key.into(), json!(value));
			} else {
				data.remove(key);
			}
		}
		data.insert("scottishTaxpayer".into(), json!(self.scottish));
		if let Some(plan) = &self.plan {
			data.insert("studentLoanPlan".into(), json!(plan));
		} else {
			data.remove("studentLoanPlan");
		}
		if self.postgraduate {
			data.insert("postgraduateLoan".into(), json!(true));
		} else {
			data.remove("postgraduateLoan");
		}
		if self.company {
			let count = if self.associated.trim().is_empty() {
				0
			} else {
				self.associated
					.trim()
					.parse::<i64>()
					.ok()
					.filter(|n| *n >= 0 && *n < i64::MAX)
					.ok_or(
						"Enter a supported whole number of zero or more for associated companies.",
					)?
			};
			if count == 0 {
				data.remove("associatedCompanies");
			} else {
				data.insert("associatedCompanies".into(), json!(count));
			}
		}
		for (key, value, default) in [
			("accountingPeriodEndMonth", self.month, 3),
			("accountingPeriodEndDay", self.day, 31),
		] {
			if value == default {
				data.remove(key);
			} else {
				data.insert(key.into(), json!(value));
			}
		}
		serde_json::to_string(&data).map_err(|_| "Could not prepare the profile.")
	}
}
#[track_caller]
fn choices(label: &str, options: impl IntoIterator<Item = calm_forms::Choice>) -> Element {
	hinted(label, None, options)
}

/// A question with a line under its label that says what it means.
#[track_caller]
fn hinted(label: &str, hint: Option<&str>, options: impl IntoIterator<Item = calm_forms::Choice>) -> Element {
	View()
		.class("w-full gap-1")
		.child(Text(label.to_owned()).class("w-full text-base font-semibold"))
		.children(hint.map(|hint| {
			Text(hint.to_owned())
				.class("w-full pb-1 text-sm")
				.class(tone_class("text", INK_2))
		}))
		.child(calm_forms::choice_group(label, options))
}
/// Whether the budget charges VAT, asked in the words of who files.
fn vat(f: &Form, form: RwSignal<Form>) -> Element {
	hinted(
		"VAT",
		Some(if f.company {
			"Yes if the company is registered with HMRC to charge VAT."
		} else {
			"Yes only if you trade on your own account and HMRC registered you for VAT."
		}),
		[("Yes", true), ("No", false)].map(|(label, value)| {
			calm_forms::choice(label, f.sales == value)
				.aria_label(format!("VAT: {label}"))
				.on_press(move || form.update(|f| f.sales = value))
		}),
	)
}

#[component]
pub fn Fields(form: RwSignal<Form>) -> Element {
	For(
		move || vec![form.get()],
		|f| format!("{f:?}"),
		move |f| {
			let mut view = View()
				.class("w-full gap-6")
				.child(
					View()
						.class("w-full gap-1")
						.child(Text("United Kingdom").class(DISPLAY).class("text-xl"))
						.child(
							Text(if f.company {
								"Filing as a company"
							} else {
								"Filing as an individual"
							})
							.class("text-sm")
							.class(tone_class("text", INK_2)),
						),
				)
				// A company is asked about VAT first; a person, who rarely
				// trades, is asked last and in their own terms.
				.children(f.company.then(|| vat(&f, form)))
				.child(hinted(
					"Tax resident",
					Some("Usually yes if you lived in the UK this tax year; HMRC’s residence test decides."),
					[
						("Yes", Some(true)),
						("No", Some(false)),
						("Not sure", None),
					]
					.map(|(label, value)| {
						calm_forms::choice(label, f.resident == value)
							.aria_label(format!("Tax resident: {label}"))
							.on_press(move || form.update(|f| f.resident = value))
					}),
				))
				.child(hinted(
					"US person",
					Some("Yes if you are a US citizen or green card holder, wherever you live."),
					[
						("Yes", Some(true)),
						("No", Some(false)),
						("Not sure", None),
					]
					.map(|(label, value)| {
						calm_forms::choice(label, f.us == value)
							.aria_label(format!("US person: {label}"))
							.on_press(move || form.update(|f| f.us = value))
					}),
				))
				.child(hinted(
					"Scottish taxpayer",
					Some("Yes if you live in Scotland; Scottish income tax bands then apply."),
					[("Yes", true), ("No", false)].map(|(label, value)| {
						calm_forms::choice(label, f.scottish == value)
							.aria_label(format!("Scottish taxpayer: {label}"))
							.on_press(move || form.update(|f| f.scottish = value))
					}),
				))
				.child(choices(
					"Student loan",
					[
						("No student loan", None),
						("Plan 1", Some("plan1")),
						("Plan 2", Some("plan2")),
						("Plan 4", Some("plan4")),
						("Plan 5", Some("plan5")),
					]
					.map(|(label, value)| {
						calm_forms::choice(label, f.plan.as_deref() == value)
							.aria_label(format!("Student loan: {label}"))
							.on_press(move || form.update(|f| f.plan = value.map(str::to_owned)))
					}),
				))
				.child(choices(
					"Postgraduate loan",
					[("Yes", true), ("No", false)].map(|(label, value)| {
						calm_forms::choice(label, f.postgraduate == value)
							.aria_label(format!("Postgraduate loan: {label}"))
							.on_press(move || form.update(|f| f.postgraduate = value))
					}),
				))
				.children((!f.company).then(|| vat(&f, form)));
			if f.company {
				view = view
					.child(Text(format!(
						"Accounting period end: {} (set on the entity)",
						day_month(f.day, f.month)
					)))
					.child(
						View()
							.class("w-full gap-1")
							.child(
								Text("Associated companies")
									.class("w-full text-base font-semibold"),
							)
							.child(
								Text("Other companies under common control.")
									.class("w-full text-sm")
									.class(tone_class("text", INK_2)),
							)
							.child(sketch_input(
								TextInput()
									.aria_label("Associated companies")
									.keyboard(Keyboard::Number)
									.value(f.associated)
									.on_change(move |v| {
										form.update(|f| f.associated = v.to_owned())
									}),
							)),
					);
			}
			view.child(
				Text(
					"Guidance only, not tax advice. Check figures with a qualified adviser before filing.",
				)
				.class("w-full text-sm")
				.class(tone_class("text", INK_2)),
			)
		},
	)
}
#[derive(Clone)]
enum State {
	Loading,
	Ready(Entity, Form),
	Unsupported,
	Error,
}
/// Where saving stands. The form stays on screen through all of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Save {
	Idle,
	Pending,
	Done,
}
fn current(nav: &Navigation, id: &str) -> bool {
	nav.current()
		== crate::routes::Route::TaxProfile(TaxProfile {
			entity_id: id.to_owned(),
		})
}
fn kind(entity: &Entity) -> &'static str {
	if matches!(entity.kind, EntityKind::Company) {
		"company"
	} else {
		"individual"
	}
}
/// Reads the entity and its profile. `saved` keeps what the server holds,
/// so the page can say when answers have changed since; before a profile
/// exists it holds the blank answers the page starts from.
fn load(
	session: session::Session,
	nav: Navigation,
	id: String,
	state: RwSignal<State>,
	form: RwSignal<Form>,
	saved: RwSignal<Option<String>>,
	request_generation: RwSignal<u64>,
) {
	let request_id = request_generation.get_untracked().wrapping_add(1);
	request_generation.set(request_id);
	state.set(State::Loading);
	let generation = session.generation();
	tasks::spawn(async move {
		let entity_id = id.clone();
		let result = session
			.request(move |client, token| {
				let id = entity_id.clone();
				async move {
					let entity = client.entity(&token, &id).await?;
					if entity.country_code != "GB"
						|| !matches!(entity.kind, EntityKind::Individual | EntityKind::Company)
					{
						return Ok((State::Unsupported, false));
					}
					let profile = client.tax_profile(&token, &id).await?;
					let data = Form::from_json(
						matches!(entity.kind, EntityKind::Company),
						entity.fiscal_year_end_month,
						entity.fiscal_year_end_day,
						profile.as_ref().map(|p| p.profile_json.as_str()),
					);
					Ok(match data {
						Ok(data) => (State::Ready(entity, data), profile.is_some()),
						Err(_) => (State::Error, false),
					})
				}
			})
			.await;
		if current(&nav, &id)
			&& session.generation() == generation
			&& request_generation.get() == request_id
		{
			let (result, _exists) = result.unwrap_or((State::Error, false));
			if let State::Ready(ref entity, ref data) = result {
				form.set(data.clone());
				// A budget with no profile yet starts from the blank answers, so
				// an untouched page has nothing waiting to be saved.
				saved.set(data.payload(kind(entity)).ok());
			}
			state.set(result);
		}
	});
}
#[component]
pub fn Page(route: &TaxProfile, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if session.signed_out() {
		let nav = navigation.clone();
		return View()
			.child(Text("Sign in to edit your tax profile."))
			.child(SketchButton("Sign in").on_press(move || nav.replace(Login)));
	}
	let state = remember_keyed(&route.entity_id, || State::Loading);
	let form = remember_keyed(&route.entity_id, || {
		Form::from_json(false, 3, 31, None).unwrap()
	});
	let error = remember_keyed(&route.entity_id, String::new);
	let saving = remember_keyed(&route.entity_id, || Save::Idle);
	let saved = remember_keyed(&route.entity_id, || None::<String>);
	let request_generation = remember_keyed(&route.entity_id, || 0_u64);
	let init_session = session.clone();
	let init_nav = navigation.clone();
	let init_id = route.entity_id.clone();
	let _started = remember_keyed(&route.entity_id, move || {
		load(
			init_session,
			init_nav,
			init_id,
			state,
			form,
			saved,
			request_generation,
		);
		true
	});
	let render_nav = navigation.clone();
	let render_id = route.entity_id.clone();
	let render_session = session.clone();
	let content = For(
		move || vec![state.get()],
		|s| {
			match s {
				State::Loading => 0,
				State::Ready(..) => 1,
				State::Unsupported => 2,
				State::Error => 3,
			}
		},
		move |current_state| {
			match current_state {
				State::Loading => calm::status("Loading tax profile…"),
				State::Unsupported => {
					Text(
						"Tax profile editing is available here for UK individual and company entities.",
					)
				}
				State::Error => {
					let s = render_session.clone();
					let nav = render_nav.clone();
					let id = render_id.clone();
					calm::error_retry("Could not load the tax profile.", move || {
						load(
							s.clone(),
							nav.clone(),
							id.clone(),
							state,
							form,
							saved,
							request_generation,
						)
					})
				}
				State::Ready(..) => Fields(form),
			}
		},
	);
	let footer_nav = navigation.clone();
	let footer_id = route.entity_id.clone();
	let footer = For(
		move || vec![matches!(state.get(), State::Ready(..))],
		|ready| *ready,
		move |ready| {
			let State::Ready(entity, _) = state.get_untracked() else {
				return View();
			};
			if !ready {
				return View();
			}
			let nav = footer_nav.clone();
			let id = footer_id.clone();
			let s = session.clone();
			let entity_kind = kind(&entity);
			// What the bar says: saving, a problem, saved, or changes waiting.
			let words = move || {
				let problem = error.get();
				if !problem.is_empty() {
					return problem;
				}
				let changed = form.with(|data| data.payload(entity_kind).ok()) != saved.get();
				match saving.get() {
					Save::Pending => "Saving tax profile…".to_owned(),
					Save::Done if !changed => "Tax profile saved.".to_owned(),
					_ if changed => "Changes not saved yet.".to_owned(),
					_ => String::new(),
				}
			};
			let save = SketchPrimary("Save")
				.class("w-full min-[600px]:w-auto")
				// Kept enabled so focus stays on it; a press while saving waits.
				.on_press(move || {
					if saving.get_untracked() == Save::Pending
						|| !matches!(state.get_untracked(), State::Ready(..))
					{
						return;
					}
					let data = form.get_untracked();
					let payload = match data.payload(entity_kind) {
						Ok(p) => p,
						Err(e) => {
							error.set(e.into());
							return;
						}
					};
					error.set(String::new());
					let request_id = request_generation.get_untracked().wrapping_add(1);
					request_generation.set(request_id);
					saving.set(Save::Pending);
					let nav = nav.clone();
					let id = id.clone();
					let session = s.clone();
					let generation = session.generation();
					tasks::spawn(async move {
						let entity_id = id.clone();
						let sent = payload.clone();
						let result = session
							.request(move |client, token| {
								let id = entity_id.clone();
								let payload = sent.clone();
								async move {
									client
										.save_tax_profile(&token, &id, "GB", entity_kind, &payload)
										.await
								}
							})
							.await;
						if !current(&nav, &id)
							|| session.generation() != generation
							|| request_generation.get() != request_id
						{
							return;
						}
						match result {
							Ok(_) => {
								saved.set(Some(payload));
								saving.set(Save::Done);
							}
							Err(_) => {
								error.set("Could not save the tax profile. Try again.".into());
								saving.set(Save::Idle);
							}
						}
					});
				});
			View()
				.test_id("tax-profile-save")
				.class("relative w-full shrink-0 py-3")
				.class(tone_class("bg", PAPER))
				.child(calm::rule(calm::Rule::Light).class("absolute top-0 left-0"))
				// The bar keeps to the form's column, so Save sits under it.
				.child(
					View()
						.class("w-full max-w-[36rem] gap-2 self-center min-[900px]:self-start min-[600px]:flex-row min-[600px]:items-center min-[600px]:justify-end min-[600px]:gap-4")
						.class(crate::theme::GUTTER)
						.child(
							Status(words)
								.class("w-full text-sm min-[600px]:w-auto min-[600px]:min-w-0 min-[600px]:shrink")
								.class(tone_class("text", INK_2)),
						)
						.child(save),
				)
		},
	);
	View()
		.class(BODY)
		.class("relative h-full min-h-0 w-full")
		.class(tone_class("bg", PAPER))
		.child(
			ScrollView().class("min-h-0 min-w-0 flex-1").child(
				calm::column("max-w-[36rem]")
					.class("gap-4")
					.child(calm::page_head(
						Some(calm::back(
							navigation,
							"Taxes",
							Tax {
								entity_id: route.entity_id.clone(),
							},
						)),
						calm::title_in("Tax profile", crate::theme::ORANGE),
					))
					.child(
						Text("Your answers decide which rules OpenBudget uses for your figures. Nothing changes until you save.")
							.class("text-sm")
							.class(tone_class("text", INK_2)),
					)
					.child(content),
			),
		)
		.child(footer)
}

/// A day and month as "31 Mar", the app's date style.
fn day_month(day: i32, month: i32) -> String {
	const MONTHS: [&str; 12] = [
		"Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
	];
	let name = usize::try_from(month - 1)
		.ok()
		.and_then(|index| MONTHS.get(index));
	match name {
		Some(name) => format!("{day} {name}"),
		None => format!("{day}/{month}"),
	}
}

#[cfg(test)]
mod route_tests {
	use std::io::Read;
	use std::io::Write;
	use std::net::TcpListener;
	use std::time::Duration;

	use leptoskit::remember::ScreenState;
	use leptoskit_testing::Finder;
	use leptoskit_testing::Queries;
	use leptoskit_testing::WidgetTester;
	use openbudget_serverpod_client::Client;
	use openbudget_serverpod_client::Environment;
	use leptoskit::reactive::owner::Owner;
	use serde_json::Value;
	use serde_json::json;

	use super::*;

	#[tokio::test(flavor = "current_thread")]
	async fn profiles_save_and_reload_through_route() {
		for kind in ["individual", "company"] {
			let listener = TcpListener::bind("127.0.0.1:0").unwrap();
			let url = format!("http://{}/api", listener.local_addr().unwrap());
			let worker = std::thread::spawn(move || {
				let mut saved = String::new();
				for index in 0..5 {
					let (mut socket, _) = listener.accept().unwrap();
					let mut bytes = Vec::new();
					let end = loop {
						let mut buf = [0; 4096];
						let n = socket.read(&mut buf).unwrap();
						assert!(n > 0);
						bytes.extend_from_slice(&buf[..n]);
						if let Some(pos) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
							let end = pos + 4;
							let headers = String::from_utf8_lossy(&bytes[..end]);
							let length: usize = headers
								.lines()
								.find_map(|line| {
									let (name, value) = line.split_once(':')?;
									name.eq_ignore_ascii_case("content-length")
										.then(|| value.trim().parse().unwrap())
								})
								.unwrap();
							if bytes.len() >= end + length {
								break end;
							}
						}
					};
					let request = String::from_utf8_lossy(&bytes[..end]);
					let data: Value = serde_json::from_slice(&bytes[end..]).unwrap();
					assert_eq!(data["entityId"], "id");
					assert!(
						request
							.to_ascii_lowercase()
							.contains("authorization: bearer token")
					);
					let response = match index {
						0 | 3 => {
							assert!(request.starts_with("POST /api/entity/get "));
							json!({"id":"id","ownerId":"owner","name":"Test","kind":kind,"countryCode":"GB","baseCurrencyCode":"GBP","timeZone":"Europe/London","accountingMode":"envelope","fiscalYearEndMonth":12,"fiscalYearEndDay":31,"includeInNetWorth":true,"sortOrder":0,"createdAt":"now","updatedAt":"now"})
						}
						1 => {
							assert!(request.starts_with("POST /api/tax/getProfile "));
							Value::Null
						}
						2 => {
							assert!(request.starts_with("POST /api/tax/saveProfile "));
							assert_eq!(data["entityKind"], kind);
							saved = data["profileJson"].as_str().unwrap().to_owned();
							let profile: Value = serde_json::from_str(&saved).unwrap();
							assert_eq!(profile["taxResident"], true);
							json!({"entityId":"id", "profileJson":saved})
						}
						_ => {
							assert!(request.starts_with("POST /api/tax/getProfile "));
							json!({"entityId":"id", "profileJson":saved})
						}
					};
					let response = response.to_string();
					write!(
						socket,
						"HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
						response.len(),
						response
					)
					.unwrap();
				}
			});
			tokio::task::LocalSet::new()
				.run_until(async {
					let session =
						session::Session::new(Client::new(Environment::Dev, Some(&url)).unwrap());
					session.sign_in(
						serde_json::from_value(
							json!({"authStrategy":"jwt","token":"token","authUserId":"user","scopeNames":[]}),
						)
						.unwrap(),
					);
					for reload in [false, true] {
						let owner = Owner::new();
						let screen = owner.with(ScreenState::new);
						let route = TaxProfile {
							entity_id: "id".into(),
						};
						let nav = Navigation::new(crate::routes::Route::TaxProfile(route.clone()));
						let session = session.clone();
						let mut tester = WidgetTester::new(
							move || {
								owner.with(|| {
									screen.provide();
									session::install(Ok(session.clone()));
									screen.build(|| nav.render())
								})
							},
							390.0,
							1800.0,
						)
						.unwrap();
						let expected = if reload {
							"Tax resident: Yes, selected"
						} else {
							"Tax resident: Not sure, selected"
						};
						for _ in 0..200 {
							tokio::time::sleep(Duration::from_millis(10)).await;
							tester.pump();
							if tester.find(&Finder::label(expected)).is_ok() {
								break;
							}
						}
						assert_eq!(
							tester
								.find(&Finder::label(expected))
								.unwrap()
								.props
								.aria()
								.checked,
							Some(true.into())
						);
						if !reload {
							tester.tap(&Finder::label("Tax resident: Yes")).unwrap();
							tester.tap(&Finder::text("Save")).unwrap();
							for _ in 0..200 {
								tokio::time::sleep(Duration::from_millis(10)).await;
								tester.pump();
								if tester
									.query_by_text("Tax profile saved.")
									.unwrap()
									.is_some()
								{
									break;
								}
							}
							tester.get_by_text("Tax profile saved.").unwrap();
						}
					}
				})
				.await;
			worker.join().unwrap();
		}
	}
}
