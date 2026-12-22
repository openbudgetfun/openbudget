//! Bringing a budget over from another app: YNAB through its API, or the
//! files YNAB, Monarch, Copilot, Mint, Rocket Money, Lunch Money,
//! Goodbudget, Xero and other apps export.
//!
//! Nothing is written until the person has seen what the server found.
//! Applying runs one server step at a time, each committed on its own, so a
//! stopped import continues from where it got to, and running the same
//! import again adds only what is new. A YNAB token is held on this screen
//! only until the plan is read; the server never keeps it.

use base64::Engine as _;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use crate::remember_keyed;
use leptoskit_router::Route;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_api::DATA_IMPORT_MAX_FILES;
use openbudget_api::DATA_IMPORT_PART_BYTES;
use openbudget_api::DataImport;
use openbudget_api::DataImportProgress;
use openbudget_api::DataImportSource;
use openbudget_api::DataImportStatus;
use openbudget_api::DataImportSummary;
use openbudget_api::YnabPlanChoice;

use super::index::More;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::calm::Unavailable;
use crate::components::intake;
use crate::components::sketch::SketchButton;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::labeled_editor;
use crate::navigation;
use leptoskit_skribble::ink::tone_class;
use crate::routes::Accounts;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Route as AppRoute;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::intake::Incoming;
use crate::services::intake::READ_LIMIT;
use crate::services::session;
use crate::services::session::SessionError;
use crate::services::tasks;
use crate::theme::*;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct AppImport {
	pub entity_id: String,
}

/// The apps on offer, in the order a person is most likely to be leaving
/// them.
const SOURCES: [DataImportSource; 10] = [
	DataImportSource::YnabApi,
	DataImportSource::YnabExport,
	DataImportSource::Monarch,
	DataImportSource::Copilot,
	DataImportSource::RocketMoney,
	DataImportSource::LunchMoney,
	DataImportSource::Goodbudget,
	DataImportSource::Mint,
	DataImportSource::Xero,
	DataImportSource::OtherCsv,
];

/// Countries whose files write dates month first, as the server assumes.
const MONTH_FIRST: [&str; 6] = ["US", "PH", "FM", "MH", "PW", "BZ"];

fn app_name(source: DataImportSource) -> String {
	match source {
		DataImportSource::YnabApi => En.data_import_ynab().to_owned(),
		DataImportSource::YnabExport => En.data_import_ynab_export().to_owned(),
		DataImportSource::Monarch => En.data_import_monarch().to_owned(),
		DataImportSource::Copilot => En.data_import_copilot().to_owned(),
		DataImportSource::Mint => En.data_import_mint().to_owned(),
		DataImportSource::RocketMoney => En.data_import_rocket_money().to_owned(),
		DataImportSource::LunchMoney => En.data_import_lunch_money().to_owned(),
		DataImportSource::Goodbudget => En.data_import_goodbudget().to_owned(),
		DataImportSource::Xero => En.data_import_xero().to_owned(),
		DataImportSource::OtherCsv => En.data_import_other().to_owned(),
	}
}

fn app_hint(source: DataImportSource) -> String {
	match source {
		DataImportSource::YnabApi => En.data_import_ynab_hint().to_owned(),
		DataImportSource::YnabExport => En.data_import_ynab_export_hint().to_owned(),
		DataImportSource::Mint => En.data_import_mint_hint().to_owned(),
		DataImportSource::Goodbudget => En.data_import_goodbudget_hint().to_owned(),
		DataImportSource::Xero => En.data_import_xero_hint().to_owned(),
		DataImportSource::OtherCsv => En.data_import_other_hint().to_owned(),
		other => En.data_import_csv_hint(&app_name(other)),
	}
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Step {
	#[default]
	Choose,
	Ynab,
	Files,
	Preview,
	Applying,
	Done,
}

#[derive(Clone, Default)]
struct State {
	step: Step,
	source: Option<DataImportSource>,
	import: Option<DataImport>,
	/// The YNAB token as typed. Cleared once the plan is read.
	token: String,
	plans: Option<Vec<YnabPlanChoice>>,
	/// Names of the files sent so far.
	files: Vec<String>,
	/// How the last read was asked to take dates; `None` lets the server
	/// decide from the budget's country.
	day_first: Option<bool>,
	/// What is happening now; controls wait while it is set.
	busy: Option<String>,
	error: Option<String>,
	history: Vec<DataImport>,
}

#[derive(Clone)]
struct Screen {
	route: AppImport,
	navigation: Navigation,
	session: session::Session,
	generation: u64,
	state: RwSignal<State>,
	/// The account list the sidebar and Accounts share, taken while the
	/// screen builds, where it is remembered.
	accounts: BudgetAccounts,
}

impl Screen {
	fn active(&self) -> bool {
		self.session.generation() == self.generation
			&& self.navigation.current() == AppRoute::AppImport(self.route.clone())
			&& self.state.try_with_untracked(|_| ()).is_some()
	}

	/// Whether the reply still belongs on screen. A signed-out session
	/// goes to sign-in.
	fn current(&self) -> bool {
		if !self.active() {
			return false;
		}
		if !self.session.is_signed_in() {
			navigation::session_ended(&self.navigation, &self.session, Login);
			return false;
		}
		true
	}

	fn entity_id(&self) -> String {
		self.route.entity_id.clone()
	}

	/// Starts work if nothing else is running, saying `busy` meanwhile.
	fn begin(&self, busy: String) -> bool {
		self.state
			.try_update(|state| {
				if state.busy.is_some() {
					return false;
				}
				state.busy = Some(busy);
				state.error = None;
				true
			})
			.unwrap_or(false)
	}

	fn finish(&self, error: Option<String>) {
		self.state.update(|state| {
			state.busy = None;
			state.error = error;
		});
	}

	fn load_history(&self) {
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let entity_id = screen.entity_id();
					async move { client.data_imports(&token, &entity_id).await }
				})
				.await;
			if !screen.active() {
				return;
			}
			if let Ok(imports) = result {
				screen.state.update(|state| {
					state.history = imports
						.into_iter()
						.filter(|import| import.status != DataImportStatus::Discarded)
						.collect();
				});
			}
		});
	}

	fn choose(&self, source: DataImportSource) {
		self.state.update(|state| {
			*state = State {
				step: if source == DataImportSource::YnabApi {
					Step::Ynab
				} else {
					Step::Files
				},
				source: Some(source),
				history: std::mem::take(&mut state.history),
				..State::default()
			};
		});
	}

	/// Back to the list of apps, throwing away an import that has not
	/// written anything.
	fn start_again(&self) {
		let unwritten = self.state.with_untracked(|state| {
			state
				.import
				.as_ref()
				.filter(|import| {
					matches!(
						import.status,
						DataImportStatus::Collecting | DataImportStatus::Previewed
					)
				})
				.map(|import| import.id.clone())
		});
		self.state.update(|state| {
			*state = State {
				history: std::mem::take(&mut state.history),
				..State::default()
			};
		});
		let screen = self.clone();
		tasks::spawn(async move {
			if let Some(id) = unwritten {
				let _ = screen
					.session
					.request(|client, token| {
						let id = id.clone();
						async move { client.discard_data_import(&token, &id).await }
					})
					.await;
			}
			if screen.active() {
				screen.load_history();
			}
		});
	}

	/// The import this flow writes to, started on first use.
	async fn import_id(&self) -> Result<String, String> {
		if let Some(id) = self
			.state
			.with_untracked(|state| state.import.as_ref().map(|import| import.id.clone()))
		{
			return Ok(id);
		}
		let source = self
			.state
			.with_untracked(|state| state.source)
			.ok_or_else(|| En.data_import_refused().to_owned())?;
		let started = self
			.session
			.request(|client, token| {
				let entity_id = self.entity_id();
				async move { client.start_data_import(&token, &entity_id, source).await }
			})
			.await
			.map_err(failure)?;
		let id = started.id.clone();
		self.state.update(|state| state.import = Some(started));
		Ok(id)
	}

	fn find_plans(&self) {
		let token = self
			.state
			.with_untracked(|state| state.token.trim().to_owned());
		if token.is_empty() {
			self.state
				.update(|state| state.error = Some(En.data_import_ynab_token_missing().to_owned()));
			return;
		}
		if !self.begin(En.data_import_ynab_finding().to_owned()) {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, session_token| {
					let token = token.clone();
					async move { client.ynab_plans(&session_token, &token).await }
				})
				.await;
			if !screen.current() {
				return;
			}
			match result {
				Ok(list) => {
					let error = list.error.clone().or_else(|| {
						list.plans
							.is_empty()
							.then(|| En.data_import_ynab_no_plans().to_owned())
					});
					screen.state.update(|state| {
						state.plans = (!list.plans.is_empty()).then_some(list.plans);
					});
					screen.finish(error);
				}
				Err(error) => screen.finish(Some(failure(error))),
			}
		});
	}

	fn read_plan(&self, plan: YnabPlanChoice) {
		if !self.begin(En.data_import_ynab_reading(&plan.name)) {
			return;
		}
		let token = self
			.state
			.with_untracked(|state| state.token.trim().to_owned());
		let screen = self.clone();
		tasks::spawn(async move {
			let result = async {
				let id = screen.import_id().await?;
				screen
					.session
					.request(|client, session_token| {
						let (id, token, plan_id) = (id.clone(), token.clone(), plan.id.clone());
						async move {
							client
								.preview_ynab_plan(&session_token, &id, &token, &plan_id)
								.await
						}
					})
					.await
					.map_err(failure)
			}
			.await;
			if !screen.current() {
				return;
			}
			screen.previewed(result);
		});
	}

	/// Takes a preview's reply: a summary moves on; a read the server could
	/// not make stays here and says why.
	fn previewed(&self, result: Result<DataImport, String>) {
		match result {
			Ok(import) if import.error.is_none() && import.summary.is_some() => {
				self.state.update(|state| {
					state.import = Some(import);
					state.step = Step::Preview;
					state.token.clear();
					state.plans = None;
				});
				self.finish(None);
			}
			Ok(import) => {
				let error = import
					.error
					.clone()
					.unwrap_or_else(|| En.data_import_refused().to_owned());
				self.state.update(|state| state.import = Some(import));
				self.finish(Some(error));
			}
			Err(error) => self.finish(Some(error)),
		}
	}

	fn add_file(&self) {
		if self.state.with_untracked(|state| {
			state.busy.is_some() || state.files.len() >= DATA_IMPORT_MAX_FILES
		}) {
			return;
		}
		// The chooser opens now, while the press still counts as the
		// person's, as a browser requires.
		let picked = intake::pick_source(intake::Source::File);
		let screen = self.clone();
		tasks::spawn(async move {
			let file = match picked.await {
				Ok(Some(Incoming::File(file))) => file,
				Ok(_) => return,
				Err(message) => {
					if screen.active() {
						screen
							.state
							.update(|state| state.error = Some(message.to_owned()));
					}
					return;
				}
			};
			if !screen.active() {
				return;
			}
			let Some(bytes) = file.bytes.clone() else {
				let error = if file.size > READ_LIMIT {
					En.data_import_file_too_large(&file.name)
				} else {
					En.data_import_file_unreadable(&file.name)
				};
				screen.state.update(|state| state.error = Some(error));
				return;
			};
			if !screen.begin(En.data_import_sending(&file.name)) {
				return;
			}
			let result = screen.send_file(&file.name, &bytes).await;
			if !screen.current() {
				return;
			}
			match result {
				Ok(import) => {
					screen.state.update(|state| {
						state.import = Some(import);
						state.files.push(file.name.clone());
					});
					screen.finish(None);
				}
				Err(error) => screen.finish(Some(error)),
			}
		});
	}

	async fn send_file(&self, name: &str, bytes: &[u8]) -> Result<DataImport, String> {
		let id = self.import_id().await?;
		let parts: Vec<&[u8]> = if bytes.is_empty() {
			vec![&[]]
		} else {
			bytes.chunks(DATA_IMPORT_PART_BYTES).collect()
		};
		let mut last = None;
		for (index, part) in parts.into_iter().enumerate() {
			let encoded = base64::engine::general_purpose::STANDARD.encode(part);
			let import = self
				.session
				.request(|client, token| {
					let (id, name, encoded) = (id.clone(), name.to_owned(), encoded.clone());
					async move {
						client
							.add_data_import_file_part(&token, &id, &name, index, &encoded)
							.await
					}
				})
				.await
				.map_err(failure)?;
			if !self.active() {
				return Err(En.data_import_refused().to_owned());
			}
			last = Some(import);
		}
		last.ok_or_else(|| En.data_import_refused().to_owned())
	}

	fn read_files(&self, day_first: Option<bool>) {
		let Some(id) = self
			.state
			.with_untracked(|state| state.import.as_ref().map(|import| import.id.clone()))
		else {
			self.state
				.update(|state| state.error = Some(En.data_import_no_files().to_owned()));
			return;
		};
		if !self.begin(En.data_import_reading().to_owned()) {
			return;
		}
		self.state.update(|state| state.day_first = day_first);
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let id = id.clone();
					async move { client.preview_data_import(&token, &id, day_first).await }
				})
				.await
				.map_err(failure);
			if !screen.current() {
				return;
			}
			screen.previewed(result);
		});
	}

	/// Whether the last read took dates day first.
	fn read_day_first(&self, day_first: Option<bool>) -> bool {
		day_first.unwrap_or_else(|| {
			let country = self
				.session
				.budget_entity(&self.route.entity_id)
				.map(|entity| entity.country_code.to_ascii_uppercase())
				.unwrap_or_default();
			!MONTH_FIRST.contains(&country.as_str())
		})
	}

	/// Writes the import step by step until it is done or stops.
	fn apply(&self) {
		let Some(id) = self
			.state
			.with_untracked(|state| state.import.as_ref().map(|import| import.id.clone()))
		else {
			return;
		};
		if !self.begin(String::new()) {
			return;
		}
		self.state.update(|state| state.step = Step::Applying);
		let screen = self.clone();
		tasks::spawn(async move {
			loop {
				let result = screen
					.session
					.request(|client, token| {
						let id = id.clone();
						async move { client.apply_data_import_step(&token, &id).await }
					})
					.await;
				if !screen.current() {
					return;
				}
				match result {
					Ok(import) => {
						let status = import.status;
						let reason = import.error.clone();
						screen.state.update(|state| state.import = Some(import));
						match status {
							DataImportStatus::Applying => continue,
							DataImportStatus::Applied => {
								// The sidebar, Accounts and Plan read the
								// budget again for what came over.
								screen
									.accounts
									.refresh(&screen.session, &screen.route.entity_id);
								screen.session.jot().money_changed();
								screen.state.update(|state| state.step = Step::Done);
								screen.finish(None);
								screen.load_history();
							}
							_ => {
								screen.finish(Some(match reason {
									Some(reason) => {
										format!("{} {reason}", En.data_import_stopped().to_owned())
									}
									None => En.data_import_stopped().to_owned(),
								}));
							}
						}
						return;
					}
					Err(_) => {
						screen.finish(Some(En.data_import_stopped().to_owned()));
						return;
					}
				}
			}
		});
	}

	/// Picks up an earlier import where it got to.
	fn resume(&self, import: DataImport) {
		let step = match import.status {
			DataImportStatus::Previewed => Step::Preview,
			DataImportStatus::Applying | DataImportStatus::Failed => Step::Applying,
			DataImportStatus::Applied => Step::Done,
			_ => return,
		};
		let applying = step == Step::Applying;
		self.state.update(|state| {
			*state = State {
				step,
				source: Some(import.source),
				import: Some(import),
				history: std::mem::take(&mut state.history),
				..State::default()
			};
		});
		if applying {
			self.apply();
		}
	}
}

/// What to say when a request fails. The client never carries the
/// server's own words, so a refusal is said in general terms; reads the
/// server can explain come back as data instead.
fn failure(error: SessionError) -> String {
	match error {
		SessionError::Request(openbudget_api::Error::Server {
			status: 400..=499,
			..
		}) => En.data_import_refused().to_owned(),
		_ => En.data_import_unreachable().to_owned(),
	}
}

#[component]
pub fn Page(route: &AppImport, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class(GUTTER);
	};
	if !session.is_signed_in() && !session.credentials_expired() {
		navigation.replace(Login);
		return View();
	}
	let generation = session.generation();
	let key = (&route.entity_id, generation, "data-import");
	let screen = Screen {
		route: route.clone(),
		navigation: navigation.clone(),
		session: session.clone(),
		generation,
		state: remember_keyed(&key, State::default),
		accounts: BudgetAccounts::for_budget(&session, &route.entity_id),
	};
	let initial = screen.clone();
	remember_keyed(&key, move || initial.load_history());
	let state = screen.state.get();

	let back = {
		let navigation = navigation.clone();
		let entity_id = route.entity_id.clone();
		calm::back_action(&En.data_import_more_label().to_owned()).on_press(move || {
			navigation::return_to(
				&navigation,
				More {
					entity_id: entity_id.clone(),
				},
			)
		})
	};
	let body = match state.step {
		Step::Choose => choose(&screen, &state),
		Step::Ynab => ynab(&screen, &state),
		Step::Files => files(&screen, &state),
		Step::Preview => preview(&screen, &state),
		Step::Applying => applying(&screen, &state),
		Step::Done => done(&screen, &state),
	};
	ScrollView().class("h-full w-full shrink-0").child(
		calm::column("max-w-[44rem]")
			.class(GUTTER)
			.class("gap-4")
			.child(calm::page_head(
				Some(back),
				calm::title(&En.data_import_title().to_owned()),
			))
			.child(body),
	)
}

fn hint(text: String) -> Element {
	Text(text).class("text-sm").class(crate::theme::TEXT_INK_2)
}

/// What is happening, or what went wrong, under the controls.
fn progress_line(state: &State) -> Option<Element> {
	match (&state.busy, &state.error) {
		(Some(busy), _) if !busy.is_empty() => Some(calm::status(busy.clone())),
		(_, Some(error)) => Some(
			Alert(error.clone())
				.class("text-base")
				.class(crate::theme::TEXT_OVERSPENT_PEN),
		),
		_ => None,
	}
}

fn busy_reason(state: &State) -> Option<String> {
	state.busy.clone().filter(|busy| !busy.is_empty())
}

fn choice_row(
	name: String,
	detail: Option<String>,
	on_press: impl Fn() + Send + Sync + 'static,
) -> Element {
	Pressable(name.clone())
		.class(BODY)
		.class("relative min-h-11 flex-row items-center gap-3 py-2.5")
		.child(calm::row_rule(Rule::Light))
		.child(
			View()
				.class("min-w-0 flex-1 gap-0.5")
				.child(Text(name).class("text-base font-semibold"))
				.children(detail.map(hint)),
		)
		.child(calm::chevron())
		.on_press(on_press)
}

/// One app to move from, as a sticker in the colour of how it comes over
/// (a direct link, an export file, any CSV): its first letter on a tile in
/// its own hue, its name, what it takes, and the one line that says how.
fn source_card(
	source: DataImportSource,
	seed: i64,
	on_press: impl Fn() + Send + Sync + 'static,
) -> Element {
	let name = app_name(source);
	let (fill, ink) = crate::theme::hue_for(&name).badge();
	let (kind, method) = match source {
		DataImportSource::YnabApi => (En.data_import_kind_link(), crate::theme::MINT),
		DataImportSource::OtherCsv => (En.data_import_kind_csv(), crate::theme::SUN),
		_ => (En.data_import_kind_file(), crate::theme::SKY),
	};
	let initial = name.chars().next().map(|c| c.to_string()).unwrap_or_default();
	let face = View()
		.class("min-h-24 w-full flex-row items-start gap-3 px-3 py-3")
		.child(
			View()
				.aria_hidden(true)
				.class("size-10 shrink-0 items-center justify-center rounded-lg")
				.class(tone_class("bg", fill))
				.child(Text(initial).class("text-lg font-bold").class(tone_class("text", ink))),
		)
		.child(
			View()
				.class("min-w-0 flex-1 gap-1")
				.child(
					View()
						.class("w-full flex-row flex-wrap items-center gap-1.5")
						.child(Text(name.clone()).class("text-base font-bold"))
						.child(
							Text(kind)
								.class("rounded-md border px-1.5 py-0.5 text-[0.8125rem] font-semibold")
								.class(crate::theme::BG_PAPER)
								.class(tone_class("border", method.pen))
								.class(tone_class("text", method.pen)),
						),
				)
				.child(hint(app_hint(source))),
		)
		.child(calm::chevron());
	Pressable(name)
		.class(BODY)
		.class("w-full min-[600px]:w-[48%] min-[600px]:grow min-[1100px]:w-[31%]")
		.child(crate::components::sketch::tall_sticker(method, seed, face))
		.on_press(on_press)
}

fn choose(screen: &Screen, state: &State) -> Element {
	let card = |source: DataImportSource| {
		let screen = screen.clone();
		let seed = 70 + SOURCES.iter().position(|s| *s == source).unwrap_or(0) as i64;
		source_card(source, seed, move || screen.choose(source))
	};
	let apps = View()
		.class("w-full gap-5")
		.child(
			View()
				.role(Role::List)
				.aria_label(En.data_import_choose_heading().to_owned())
				.class("w-full flex-row flex-wrap gap-3")
				.children(
					SOURCES
						.into_iter()
						.filter(|source| *source != DataImportSource::Xero)
						.map(card),
				),
		)
		.child(
			View()
				.class("w-full gap-2")
				.child(calm::section_heading(En.data_import_business_heading()))
				.child(
					View()
						.role(Role::List)
						.aria_label(En.data_import_business_heading().to_owned())
						.class("w-full flex-row flex-wrap gap-3")
						.child(card(DataImportSource::Xero)),
				),
		);
	let earlier = (!state.history.is_empty()).then(|| {
		View()
			.class("gap-1")
			.child(calm::section_heading(
				&En.data_import_history_heading().to_owned(),
			))
			.child(
				View()
					.role(Role::List)
					.aria_label(En.data_import_history_heading().to_owned())
					.children(
						state
							.history
							.iter()
							.map(|import| history_row(screen, import)),
					),
			)
	});
	View()
		.class("gap-6")
		.child(Text(En.data_import_intro().to_owned()).class("text-base"))
		.child(
			View()
				.class("gap-1")
				.child(calm::section_heading(
					&En.data_import_choose_heading().to_owned(),
				))
				.child(apps),
		)
		.children(earlier)
}

fn import_title(import: &DataImport) -> String {
	import
		.summary
		.as_ref()
		.map(|summary| summary.title.clone())
		.or_else(|| import.file_names.first().cloned())
		.unwrap_or_else(|| app_name(import.source))
}

fn history_row(screen: &Screen, import: &DataImport) -> Element {
	let status = match import.status {
		DataImportStatus::Applied => En.data_import_status_applied().to_owned(),
		DataImportStatus::Applying | DataImportStatus::Failed => {
			En.data_import_status_stopped().to_owned()
		}
		DataImportStatus::Previewed => En.data_import_status_previewed().to_owned(),
		_ => En.data_import_status_collecting().to_owned(),
	};
	let title = import_title(import);
	let resumable = matches!(
		import.status,
		DataImportStatus::Previewed | DataImportStatus::Applying | DataImportStatus::Failed
	);
	let date = import.created_at.get(..10).unwrap_or_default().to_owned();
	let resume = resumable.then(|| {
		let screen = screen.clone();
		let import = import.clone();
		calm::action(En.data_import_continue().to_owned())
			.aria_label(En.data_import_continue_named(&title))
			.on_press(move || screen.resume(import.clone()))
	});
	View()
		.role(Role::ListItem)
		.class("relative flex-row flex-wrap items-center gap-x-3 py-2")
		.child(calm::row_rule(Rule::Light))
		.child(
			View()
				.class("min-w-0 flex-1 gap-0.5")
				.child(Text(title).class("text-base"))
				.child(hint(format!(
					"{} · {status} · {date}",
					app_name(import.source)
				))),
		)
		.children(resume)
}

fn change_app(screen: &Screen, state: &State) -> Element {
	let screen = screen.clone();
	calm::action(En.data_import_choose_another_app().to_owned())
		.class("self-start")
		.unavailable(busy_reason(state))
		.on_press(move || screen.start_again())
}

fn ynab(screen: &Screen, state: &State) -> Element {
	let field = {
		let screen = screen.clone();
		PasswordInput()
			.autocomplete("off")
			.value(state.token.clone())
			.on_change(move |text| {
				let text = text.to_owned();
				screen.state.update(|state| {
					state.token = text;
					state.error = None;
				});
			})
	};
	let find = {
		let screen = screen.clone();
		SketchPrimary(En.data_import_ynab_find_plans().to_owned())
			.class("self-start min-[600px]:w-auto")
			.unavailable(busy_reason(state))
			.on_press(move || screen.find_plans())
	};
	let plans = state.plans.as_ref().map(|plans| {
		View()
			.class("gap-1")
			.child(calm::section_heading(
				&En.data_import_ynab_plans_heading().to_owned(),
			))
			.child(
				View()
					.role(Role::List)
					.aria_label(En.data_import_ynab_plans_heading().to_owned())
					.children(plans.iter().map(|plan| {
						let screen = screen.clone();
						let chosen = plan.clone();
						let changed = plan
							.last_modified_on
							.as_deref()
							.and_then(|date| date.get(..10))
							.map(str::to_owned);
						choice_row(plan.name.clone(), changed, move || {
							screen.read_plan(chosen.clone())
						})
						.unavailable(busy_reason(state))
					})),
			)
	});
	View()
		.class("gap-4")
		.child(change_app(screen, state))
		.child(calm::section_heading(&En.data_import_ynab().to_owned()))
		.child(hint(En.data_import_ynab_token_help().to_owned()))
		.child(labeled_editor(
			&En.data_import_ynab_token_label().to_owned(),
			field,
			3,
		))
		.child(find)
		.children(progress_line(state))
		.children(plans)
}

fn files(screen: &Screen, state: &State) -> Element {
	let source = state.source.unwrap_or(DataImportSource::OtherCsv);
	let full = state.files.len() >= DATA_IMPORT_MAX_FILES;
	let pick = {
		let screen = screen.clone();
		let label = if state.files.is_empty() {
			En.data_import_choose_file().to_owned()
		} else {
			En.data_import_add_file().to_owned()
		};
		SketchButton(label)
			.class("self-start min-[600px]:w-auto")
			.unavailable(
				busy_reason(state)
					.or_else(|| full.then(|| En.data_import_too_many_files().to_owned())),
			)
			.on_press(move || screen.add_file())
	};
	let read = {
		let screen = screen.clone();
		let reason = busy_reason(state).or_else(|| {
			state
				.files
				.is_empty()
				.then(|| En.data_import_no_files().to_owned())
		});
		calm::primary_with_reason(
			SketchPrimary(En.data_import_read_files().to_owned())
				.class("self-start min-[600px]:w-auto")
				.on_press(move || screen.read_files(None)),
			reason,
		)
	};
	let sent = (!state.files.is_empty()).then(|| {
		View()
			.role(Role::List)
			.aria_label(En.data_import_files_heading().to_owned())
			.children(state.files.iter().map(|name| {
				View()
					.role(Role::ListItem)
					.class("relative py-2")
					.child(calm::row_rule(Rule::Light))
					.child(Text(name.clone()).class("text-base"))
			}))
	});
	View()
		.class("gap-4")
		.child(change_app(screen, state))
		.child(calm::section_heading(&app_name(source)))
		.child(hint(app_hint(source)))
		.children(sent)
		.child(pick)
		.child(read)
		.children(progress_line(state))
}

fn count_row(label: String, count: i64) -> Option<Element> {
	(count > 0).then(|| calm::data_row(&label, None, &count.to_string()))
}

fn summary_rows(summary: &DataImportSummary) -> Element {
	let dates = summary
		.first_date
		.as_deref()
		.zip(summary.last_date.as_deref())
		.map(|(first, last)| {
			calm::data_row(
				&En.data_import_dates_label().to_owned(),
				None,
				&En.data_import_date_range(
					first.get(..10).unwrap_or(first),
					last.get(..10).unwrap_or(last),
				),
			)
		});
	View()
		.role(Role::List)
		.aria_label(En.data_import_preview_heading().to_owned())
		.children(count_row(
			En.data_import_transactions_label().to_owned(),
			summary.transaction_count,
		))
		.children(count_row(
			En.data_import_transfers_label().to_owned(),
			summary.transfer_count,
		))
		.children(dates)
		.children(count_row(
			En.data_import_categories_label().to_owned(),
			summary.category_count,
		))
		.children(count_row(
			En.data_import_envelopes_label().to_owned(),
			summary.envelope_count,
		))
		.children(count_row(
			En.data_import_assigned_label().to_owned(),
			summary.allocation_count,
		))
		.children(count_row(
			En.data_import_goals_label().to_owned(),
			summary.goal_count,
		))
		.children(count_row(
			En.data_import_contacts_label().to_owned(),
			summary.contact_count,
		))
		.children(count_row(
			En.data_import_invoices_label().to_owned(),
			summary.invoice_count,
		))
		.children(count_row(
			En.data_import_already_label().to_owned(),
			summary.already_imported_count,
		))
}

fn preview(screen: &Screen, state: &State) -> Element {
	let Some(summary) = state
		.import
		.as_ref()
		.and_then(|import| import.summary.clone())
	else {
		return calm::status(En.data_import_reading().to_owned());
	};
	let accounts = (!summary.accounts.is_empty()).then(|| {
		View()
			.class("gap-1")
			.child(calm::section_heading(
				&En.data_import_accounts_heading().to_owned(),
			))
			.child(
				View()
					.role(Role::List)
					.aria_label(En.data_import_accounts_heading().to_owned())
					.children(summary.accounts.iter().map(|account| {
						let mut detail =
							vec![En.data_import_transaction_count(account.transaction_count)];
						if !account.on_budget {
							detail.push(En.data_import_off_budget().to_owned());
						}
						if account.closed {
							detail.push(En.data_import_closed().to_owned());
						}
						if account.already_imported {
							detail.push(En.data_import_already_here().to_owned());
						}
						calm::data_row(
							&account.name,
							Some(hint(detail.join(" · "))),
							&account.currency_code,
						)
					})),
			)
	});
	let notes = (!summary.notes.is_empty()).then(|| {
		View()
			.class("gap-2")
			.child(calm::section_heading(
				&En.data_import_notes_heading().to_owned(),
			))
			.children(
				summary
					.notes
					.iter()
					.map(|note| Text(note.message.clone()).class("text-base")),
			)
	});
	let source = state.source.unwrap_or(DataImportSource::OtherCsv);
	let dates = (source != DataImportSource::YnabApi && summary.transaction_count > 0).then(|| {
		let day_first = screen.read_day_first(state.day_first);
		let swap = {
			let screen = screen.clone();
			calm::action(En.data_import_swap_dates().to_owned())
				.unavailable(busy_reason(state))
				.on_press(move || screen.read_files(Some(!day_first)))
		};
		View()
			.class("flex-row flex-wrap items-center gap-x-3")
			.child(hint(if day_first {
				En.data_import_day_first().to_owned()
			} else {
				En.data_import_month_first().to_owned()
			}))
			.child(swap)
	});
	let nothing_new = summary.transaction_count + summary.transfer_count > 0
		&& summary.already_imported_count >= summary.transaction_count + summary.transfer_count;
	let apply = {
		let screen = screen.clone();
		calm::primary_with_reason(
			SketchPrimary(En.data_import_apply().to_owned())
				.class("self-start min-[600px]:w-auto")
				.on_press(move || screen.apply()),
			busy_reason(state),
		)
	};
	let again = {
		let screen = screen.clone();
		calm::action(En.data_import_start_again().to_owned())
			.class("self-start")
			.unavailable(busy_reason(state))
			.on_press(move || screen.start_again())
	};
	View()
		.class("gap-4")
		.child(calm::section_heading(
			&En.data_import_preview_heading().to_owned(),
		))
		.child(hint(summary.title.clone()))
		.child(summary_rows(&summary))
		.children(dates)
		.children(accounts)
		.children(notes)
		.children(
			nothing_new.then(|| Text(En.data_import_nothing_new().to_owned()).class("text-base")),
		)
		.child(apply)
		.child(again)
		.children(progress_line(state))
}

fn applying(screen: &Screen, state: &State) -> Element {
	let progress = state
		.import
		.as_ref()
		.and_then(|import| import.progress.clone());
	let (done, total) = progress
		.as_ref()
		.map(|progress| (progress.done, progress.total))
		.unwrap_or_default();
	let line = match &state.error {
		Some(error) => {
			let screen = screen.clone();
			calm::error_retry(error.clone(), move || screen.apply())
		}
		None => calm::status(En.data_import_applying(done, total)),
	};
	View().class("gap-4").child(line)
}

fn done(screen: &Screen, state: &State) -> Element {
	let progress: Option<DataImportProgress> = state
		.import
		.as_ref()
		.and_then(|import| import.progress.clone());
	let rows = progress.as_ref().map(|progress| {
		View()
			.role(Role::List)
			.aria_label(En.data_import_done().to_owned())
			.children(count_row(
				En.data_import_accounts_made().to_owned(),
				progress.accounts_created,
			))
			.children(count_row(
				En.data_import_envelopes_made().to_owned(),
				progress.envelopes_created,
			))
			.children(count_row(
				En.data_import_transactions_added().to_owned(),
				progress.transactions_created,
			))
			.children(count_row(
				En.data_import_transfers_added().to_owned(),
				progress.transfers_created,
			))
			.children(count_row(
				En.data_import_assigned_label().to_owned(),
				progress.allocations_created,
			))
			.children(count_row(
				En.data_import_goals_label().to_owned(),
				progress.goals_created,
			))
			.children(count_row(
				En.data_import_skipped().to_owned(),
				progress.skipped_duplicates,
			))
			.children(count_row(
				En.data_import_customers_label().to_owned(),
				progress.contacts_created,
			))
			.children(count_row(
				En.data_import_invoices_label().to_owned(),
				progress.invoices_created,
			))
	});
	let errors = progress
		.as_ref()
		.filter(|progress| progress.error_count > 0)
		.map(|progress| {
			View()
				.class("gap-2")
				.child(calm::section_heading(
					&En.data_import_errors_heading(progress.error_count),
				))
				.children(progress.errors.iter().map(|error| hint(error.clone())))
		});
	let open = {
		let navigation = screen.navigation.clone();
		let entity_id = screen.entity_id();
		SketchPrimary(En.data_import_open_accounts().to_owned())
			.class("self-start min-[600px]:w-auto")
			.on_press(move || navigation.navigate(Accounts::new(&entity_id)))
	};
	let another = {
		let screen = screen.clone();
		calm::action(En.data_import_another().to_owned())
			.class("self-start")
			.on_press(move || screen.start_again())
	};
	View()
		.class("gap-4")
		.child(Status(En.data_import_done().to_owned()).class("text-lg font-semibold"))
		.children(rows)
		.children(errors)
		.child(open)
		.child(another)
}
