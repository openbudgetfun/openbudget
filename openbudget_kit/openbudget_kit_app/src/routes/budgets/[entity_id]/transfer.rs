//! Record linked transfers between eligible accounts owned by the signed-in user.

use chrono::Datelike;
use chrono::NaiveDate;
use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ButtonVariant;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::FxQuoteView;
use openbudget_serverpod_client::ServerException;
use openbudget_serverpod_client::TransferInput;
use openbudget_serverpod_client::TransferReceipt;

use crate::components::calendar::DatePicker;
use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::HandButton;
use crate::components::sketch::labeled_editor;
use crate::routes::Accounts;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::session;
use crate::services::tasks;
use crate::theme::BODY;
use crate::theme::FIGURES;
use crate::theme::OPENBUDGET;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Transfer {
	pub entity_id: String,
}

#[derive(Clone)]
struct AccountChoice {
	account: Account,
	id: String,
	entity_name: String,
}

#[derive(Clone)]
enum Choices {
	Loading,
	Unavailable,
	Ready(Vec<AccountChoice>),
}

#[derive(Clone)]
struct Draft {
	from: Option<String>,
	to: Option<String>,
	sent: String,
	received: String,
	received_from_quote: bool,
	quote_revision: u64,
	date: String,
	memo: String,
	envelope: Option<String>,
	envelopes: Option<Vec<(String, String)>>,
}

impl Default for Draft {
	fn default() -> Self {
		Self {
			from: None,
			to: None,
			sent: String::new(),
			received: String::new(),
			received_from_quote: false,
			quote_revision: 0,
			date: crate::services::initial_date(),
			memo: String::new(),
			envelope: None,
			envelopes: None,
		}
	}
}

impl Draft {
	fn clear_envelope(&mut self) {
		self.envelope = None;
		self.envelopes = None;
	}

	fn rate_inputs_changed(&mut self) {
		self.quote_revision = self.quote_revision.wrapping_add(1);
		if self.received_from_quote {
			self.received.clear();
			self.received_from_quote = false;
		}
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Work {
	Idle,
	LoadingEnvelopes,
	Saving,
	Unconfirmed,
}

#[derive(Clone)]
struct TransferScope {
	route: Transfer,
	navigation: Navigation,
	session: session::Session,
	generation: u64,
	budget_accounts: BudgetAccounts,
}

impl TransferScope {
	fn active(&self) -> bool {
		self.navigation.current() == self.route.clone().into()
			&& self.session.generation() == self.generation
	}

	fn accepts<T>(&self, result: &Result<T, session::SessionError>) -> bool {
		if self.navigation.current() != self.route.clone().into() {
			return false;
		}

		if matches!(result, Err(session::SessionError::SignedOut)) && !self.session.is_signed_in() {
			self.navigation.replace(Login);
			return false;
		}

		self.session.generation() == self.generation
	}

	fn accounts(&self) -> Accounts {
		Accounts {
			entity_id: self.route.entity_id.clone(),
			initial_account_id: None,
		}
	}

	fn load_accounts(&self, choices: RwSignal<Choices>) {
		let scope = self.clone();
		choices.set(Choices::Loading);
		tasks::spawn(async move {
			if !scope.active() {
				return;
			}

			let result = scope
				.session
				.request(|client, token| {
					let entity_id = scope.route.entity_id.clone();
					async move {
						let entities = client.list_entities(&token, Some(false)).await?;

						if !entities.iter().any(|entity| {
							entity.id.as_deref() == Some(&entity_id) && entity.archived_at.is_none()
						}) {
							return Err(Error::InvalidPayload);
						}

						let accounts = client.list_all_accounts(&token).await?;
						let choices = accounts
							.iter()
							.filter_map(|account| {
								let entity = entities.iter().find(|entity| {
									entity.id.as_deref() == Some(&account.entity_id)
										&& entity.archived_at.is_none()
								})?;

								if account.balance_source != "transactions"
									|| account.closed_at.is_some()
								{
									return None;
								}

								Some(AccountChoice {
									id: account.id.clone()?,
									account: account.clone(),
									entity_name: entity.name.clone(),
								})
							})
							.collect();
						Ok((
							choices,
							accounts
								.into_iter()
								.filter(|account| account.entity_id == entity_id)
								.collect(),
						))
					}
				})
				.await;

			if choices.try_get_untracked().is_some() && scope.accepts(&result) {
				let choices_state = result.map_or(Choices::Unavailable, |(choices, accounts)| {
					scope.budget_accounts.publish(accounts);
					Choices::Ready(choices)
				});
				let _ = choices.try_set(choices_state);
			}
		});
	}
}

fn can_pair(entity_id: &str, from: &AccountChoice, to: &AccountChoice) -> bool {
	from.id != to.id && (from.account.entity_id == entity_id || to.account.entity_id == entity_id)
}

fn leaves_plan(from: &AccountChoice, to: &AccountChoice) -> bool {
	from.account.on_budget
		&& (!to.account.on_budget || from.account.entity_id != to.account.entity_id)
}

fn parse_date(value: &str) -> Option<NaiveDate> {
	let value = value.trim();
	if value.len() != 10 {
		return None;
	}

	let date = NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()?;
	(date.year() >= 1900 && date.format("%Y-%m-%d").to_string() == value).then_some(date)
}

fn positive_minor(text: &str, currency: &str) -> Option<i64> {
	let decimals = openbudget_money::currency_decimals_for_code(currency);
	openbudget_money::parse_minor_units(text, decimals)
		.filter(|minor| (1..=openbudget_money::MAX_SAFE_MINOR).contains(minor))
}

fn prepare_transfer(
	draft: &Draft,
	from: &AccountChoice,
	to: &AccountChoice,
	entity_id: &str,
) -> Result<TransferInput, &'static str> {
	if !can_pair(entity_id, from, to) {
		return Err("Choose two different accounts, including one from this entity.");
	}

	let day = parse_date(&draft.date).ok_or("Enter a valid date as YYYY-MM-DD.")?;
	let sent = positive_minor(&draft.sent, &from.account.currency_code)
		.ok_or("Enter a positive amount with the sending currency’s precision.")?;
	let receipt = if from.account.currency_code == to.account.currency_code {
		TransferReceipt::SameCurrency
	} else if draft.received.trim().is_empty() {
		TransferReceipt::MarketRate
	} else {
		let received = positive_minor(&draft.received, &to.account.currency_code)
			.ok_or("Enter a positive received amount with the receiving currency’s precision.")?;
		TransferReceipt::Explicit(received)
	};

	let mut input = TransferInput::new(
		from.id.clone(),
		to.id.clone(),
		format!("{day}T00:00:00.000Z"),
		sent,
		receipt,
	);
	let memo = draft.memo.trim();
	input.memo = (!memo.is_empty()).then(|| memo.to_owned());

	if leaves_plan(from, to) {
		input.envelope_id = draft.envelope.clone();
	}

	Ok(input)
}

fn field(
	label: String,
	placeholder: &str,
	value: String,
	enabled: bool,
	// The currency of an amount field, which takes figures and the number
	// pad; `None` for words.
	currency: Option<&str>,
	on_change: impl Fn(&str) + Send + Sync + 'static,
	submit: impl Fn() + Send + Sync + 'static,
) -> Element {
	labeled_editor(
		&label,
		calm_forms::submits(
			TextInput()
				.class(if currency.is_some() { FIGURES } else { BODY })
				.keyboard(currency.map_or(Keyboard::Text, calm_forms::amount_keyboard))
				.placeholder(placeholder)
				.value(value)
				.enabled(enabled)
				.on_change(on_change),
			submit,
		),
		3,
	)
}

#[track_caller]
fn picker(label: &str, choices: impl Iterator<Item = calm_forms::Choice>) -> Element {
	View()
		.class("gap-2")
		.child(calm::section_heading(label))
		.child(crate::components::calm_forms::radio_group(
			label, "gap-2", choices,
		))
}

fn radio(
	label: String,
	selected: bool,
	enabled: bool,
	on_select: impl Fn() + Send + Sync + 'static,
) -> calm_forms::Choice {
	calm_forms::choice(&label, selected)
		.enabled(enabled)
		.on_press(on_select)
}

fn button(
	label: &str,
	variant: ButtonVariant,
	enabled: bool,
	on_press: impl Fn() + Send + Sync + 'static,
) -> Element {
	if variant == ButtonVariant::Secondary {
		return calm::action(label).enabled(enabled).on_press(on_press);
	}
	HandButton(
		label.into(),
		on_press,
		variant,
		!enabled,
		4,
		OPENBUDGET,
		Some("w-full".into()),
	)
}

fn transfer_quote(
	scope: TransferScope,
	pair: (&AccountChoice, &AccountChoice),
	current: &Draft,
	draft: RwSignal<Draft>,
	work: RwSignal<Work>,
) -> Option<Element> {
	let (from, to) = pair;
	let from_code = &from.account.currency_code;
	let to_code = &to.account.currency_code;
	let day = parse_date(&current.date)?;
	let sent = positive_minor(&current.sent, from_code)?;
	let key = (
		&scope.route.entity_id,
		scope.generation,
		&from.id,
		&to.id,
		day,
	);
	let result = remember_keyed(&key, || None);
	remember_keyed(&key, || {
		let scope = scope.clone();
		let (from_code, to_code) = (from_code.clone(), to_code.clone());
		tasks::spawn(async move {
			if result.try_get_untracked().is_none() || !scope.active() {
				return;
			}

			let request = scope
				.session
				.request(|client, token| {
					let (from_code, to_code) = (from_code.clone(), to_code.clone());
					let date = format!("{day}T00:00:00.000Z");
					async move { client.fx_quote(&token, &from_code, &to_code, &date).await }
				})
				.await;

			if scope.accepts(&request) {
				let _ = result.try_set(Some(request.map_err(quote_error)));
			}
		});
	});

	let quote = match result.get() {
		None => return Some(Text("Fetching rate…").role(Role::Status)),
		Some(Err(message)) => return Some(Text(message).role(Role::Status)),
		Some(Ok(quote)) => quote,
	};
	let from_decimals = openbudget_money::currency_decimals_for_code(from_code);
	let to_decimals = openbudget_money::currency_decimals_for_code(to_code);
	let converted =
		openbudget_money::convert_minor_units(sent, &quote.rate, from_decimals, to_decimals);
	let rate_day = quote_day(&quote, from_code, to_code, day);
	let (Some(converted), Some(rate_day)) = (converted, rate_day) else {
		return Some(
			Text("Could not calculate the received amount at the stored rate.").role(Role::Status),
		);
	};

	let preview = openbudget_money::format_minor_for_code(converted, to_code);
	let rate = quote.rate;
	let rate_date = rate_day.format("%-d %b %Y");
	let revision = current.quote_revision;
	let received = openbudget_money::format_minor_units(converted, to_decimals);
	Some(
		View()
			.class("gap-2")
			.child(calm::data_row(
				"Estimated received",
				None,
				&format!("≈ {preview}"),
			))
			.child(Text(format!("1 {from_code} = {rate} {to_code}")))
			.child(Text(format!("Market rate: {rate_date}")))
			.children(quote.is_stale.then(|| Text("Stale")))
			.child(button(
				"Use rate for transfer date",
				ButtonVariant::Secondary,
				converted > 0 && work.get() == Work::Idle,
				move || {
					if !scope.active()
						|| result.try_get_untracked().is_none()
						|| work.try_get_untracked() != Some(Work::Idle)
						|| converted <= 0
					{
						return;
					}

					// A native tap can still carry the previous render's callback.
					let _ = draft.try_update(|draft| {
						if draft.quote_revision == revision {
							draft.received.clone_from(&received);
							draft.received_from_quote = true;
							draft.quote_revision = draft.quote_revision.wrapping_add(1);
						}
					});
				},
			)),
	)
}

fn quote_error(error: session::SessionError) -> &'static str {
	match error {
		session::SessionError::Request(Error::Server {
			exception: Some(ServerException::FxRateUnavailable),
			..
		}) => "No market rate is available for this transfer date.",
		_ => "Could not fetch the market rate. You can enter the amount received.",
	}
}

fn quote_day(quote: &FxQuoteView, from: &str, to: &str, day: NaiveDate) -> Option<NaiveDate> {
	if quote.from_currency_code != from || quote.to_currency_code != to || quote.source != "market"
	{
		return None;
	}

	let rate_day = chrono::DateTime::parse_from_rfc3339(&quote.rate_date)
		.ok()?
		.to_utc()
		.date_naive();
	(rate_day <= day).then_some(rate_day)
}

fn envelope_picker(
	scope: TransferScope,
	draft: RwSignal<Draft>,
	source: &AccountChoice,
	work: RwSignal<Work>,
	feedback: RwSignal<String>,
) -> Element {
	let current = draft.get();
	let enabled = work.get() == Work::Idle;

	if let Some(envelopes) = current.envelopes {
		let options = std::iter::once((None, "Unassigned".to_owned()))
			.chain(envelopes.into_iter().map(|(id, label)| (Some(id), label)));
		return picker(
			"Envelope",
			options.map(|(id, label)| {
				radio(label, current.envelope == id, enabled, move || {
					draft.update(|draft| draft.envelope = id.clone());
				})
			}),
		);
	}

	let entity_id = source.account.entity_id.clone();
	button(
		if work.get() == Work::LoadingEnvelopes {
			"Loading envelopes…"
		} else {
			"Choose an envelope (optional)"
		},
		ButtonVariant::Secondary,
		enabled,
		move || {
			if work.get() != Work::Idle {
				return;
			}

			let Some(date) = parse_date(&draft.get().date) else {
				feedback.set("Enter a valid date as YYYY-MM-DD first.".into());
				return;
			};
			let month = date.year() * 100 + date.month() as i32;
			let scope = scope.clone();
			let entity_id = entity_id.clone();
			work.set(Work::LoadingEnvelopes);
			feedback.set(String::new());
			tasks::spawn(async move {
				if !scope.active() {
					return;
				}

				let result = scope
					.session
					.request(|client, token| {
						let entity_id = entity_id.clone();
						async move { client.budget_month(&token, &entity_id, month).await }
					})
					.await;

				if work.try_get_untracked().is_none() || !scope.accepts(&result) {
					return;
				}
				work.set(Work::Idle);

				match result {
					Ok(plan) if plan.entity_id == entity_id && plan.month == month => {
						let envelopes = plan
							.envelopes
							.into_iter()
							.filter_map(|item| {
								let envelope = item.envelope;
								if envelope.entity_id != entity_id || envelope.is_hidden {
									return None;
								}
								Some((envelope.id?, envelope.name))
							})
							.collect();
						draft.update(|draft| draft.envelopes = Some(envelopes));
					}
					_ => feedback.set("Could not load envelopes. Try again.".into()),
				}
			});
		},
	)
}

fn save(
	scope: TransferScope,
	input: TransferInput,
	work: RwSignal<Work>,
	feedback: RwSignal<String>,
) {
	work.set(Work::Saving);
	feedback.set(String::new());
	tasks::spawn(async move {
		if !scope.active() {
			return;
		}

		let result = scope
			.session
			.request(|client, token| {
				let input = input.clone();
				async move { client.create_transfer(&token, &input).await }
			})
			.await;

		if work.try_get_untracked().is_none() || !scope.accepts(&result) {
			return;
		}

		match result {
			Ok(_) => {
				scope.budget_accounts.invalidate();
				scope.navigation.replace(scope.accounts());
			}
			Err(session::SessionError::Request(Error::Server {
				exception: Some(ServerException::FxRateUnavailable),
				..
			})) => {
				work.set(Work::Idle);
				feedback.set("No exchange rate is available. Enter the amount received.".into());
			}
			Err(session::SessionError::Request(Error::Server {
				status: 400 | 403 | 404 | 422,
				..
			})) => {
				work.set(Work::Idle);
				feedback.set(
					"The transfer was rejected. Check the accounts, date, and amounts.".into(),
				);
			}
			Err(_) => {
				// The endpoint has no idempotency key. A lost response could follow a committed write.
				work.set(Work::Unconfirmed);
				feedback.set("Could not confirm the transfer. Check your account activity before trying again.".into());
			}
		}
	});
}

fn transfer_form(
	scope: TransferScope,
	accounts: &[AccountChoice],
	draft: RwSignal<Draft>,
	work: RwSignal<Work>,
	feedback: RwSignal<String>,
	controls: (RwSignal<bool>, RwSignal<Option<bool>>),
	calendar: DatePicker,
) -> Element {
	let (details, chooser) = controls;
	let current = draft.get();
	let date = parse_date(&current.date);
	if let Some(calendar) = calendar.render_optional("Choose transfer date", date, move |value| {
		draft.update(|draft| {
			draft.date = value.to_string();
			draft.rate_inputs_changed();
			draft.clear_envelope();
		});
	}) {
		return calendar;
	}
	let from = accounts
		.iter()
		.find(|item| current.from.as_ref() == Some(&item.id));
	let to = accounts
		.iter()
		.find(|item| current.to.as_ref() == Some(&item.id));
	let enabled = work.get() == Work::Idle;
	let entity_id = &scope.route.entity_id;

	let in_entity = |item: &AccountChoice| item.account.entity_id == *entity_id;
	if accounts.len() < 2 || !accounts.iter().any(in_entity) {
		return Text("You need two eligible accounts, including one from this entity.");
	}

	let account_radio = |item: &AccountChoice, source: bool| {
		let selected = if source { from } else { to };
		let id = item.id.clone();
		calm_forms::choice_detail(
			&item.account.name,
			&format!("{} · {}", item.account.currency_code, item.entity_name),
			selected.is_some_and(|choice| choice.id == id),
		)
		.enabled(enabled)
		.on_press(move || {
			if work.get() != Work::Idle {
				return;
			}

			draft.update(|draft| {
				let selection = if source {
					&mut draft.from
				} else {
					&mut draft.to
				};

				if selection.as_ref() != Some(&id) {
					*selection = Some(id.clone());
					if source {
						draft.sent.clear();
					}
					draft.received.clear();
					draft.rate_inputs_changed();
					draft.clear_envelope();
				}
			});
			feedback.set(String::new());
			chooser.set(None);
		})
		.test_id(format!(
			"{}-{}",
			if source { "from" } else { "to" },
			item.id
		))
	};
	let mut content = View().class("gap-4");
	for (source, label, selected) in [(true, "From", from), (false, "To", to)] {
		let open = chooser.get() == Some(source);
		// Focus returns to this row when Escape closes its chooser.
		let opener = FocusRequest::new();
		let mut choosing = View().class("gap-4").child(
			calm_forms::picker_row(
				label,
				selected.map_or("Choose account", |item| item.account.name.as_str()),
			)
			.aria_expanded(open)
			.enabled(enabled)
			.focus_on(opener)
			.on_press(move || chooser.set((!open).then_some(source))),
		);
		if open {
			choosing = choosing.child(picker(
				if source { "From account" } else { "To account" },
				accounts
					.iter()
					.filter(|item| {
						if source {
							to.is_none_or(|to| can_pair(entity_id, item, to))
						} else {
							from.is_none_or(|from| can_pair(entity_id, from, item))
						}
					})
					.map(|item| account_radio(item, source)),
			));
		}
		content = content.child(calm::closes_on_escape(choosing, Some(opener), move || {
			if chooser.try_get_untracked() != Some(Some(source)) {
				return false;
			}
			chooser.set(None);
			true
		}));
	}
	let pair = from.zip(to);
	let selected = pair.map(|(from, to)| (from.clone(), to.clone()));
	let can_save = selected.is_some();
	let save_scope = scope.clone();
	let save_transfer = std::sync::Arc::new(move || {
		let scope = &save_scope;
		if !scope.active() || work.get() != Work::Idle {
			return;
		}

		if let Some((from, to)) = &selected {
			let current = draft.get();

			// The native tap may arrive before a rebuild has replaced its callbacks.
			if current.from.as_ref() != Some(&from.id) || current.to.as_ref() != Some(&to.id) {
				return;
			}

			match prepare_transfer(&current, from, to, &scope.route.entity_id) {
				Ok(input) => save(scope.clone(), input, work, feedback),
				Err(message) => feedback.set(message.into()),
			}
		}
	});

	if let Some(from) = from {
		let currency = &from.account.currency_code;
		let cross_currency = to.is_some_and(|to| to.account.currency_code != *currency);
		let amount = if cross_currency { "Sent" } else { "Amount" };
		content = content.child(field(
			format!("{amount} ({currency})"),
			"",
			current.sent.clone(),
			enabled,
			Some(currency),
			move |value| {
				draft.update(|draft| {
					if draft.sent != value {
						draft.sent = value.to_owned();
						draft.rate_inputs_changed();
					}
				});
			},
			{
				let save_transfer = save_transfer.clone();
				move || save_transfer()
			},
		));
	}

	if let Some((from, to)) =
		pair.filter(|(from, to)| from.account.currency_code != to.account.currency_code)
	{
		content = content
			.child(field(
				format!("Received ({})", to.account.currency_code),
				"",
				current.received.clone(),
				enabled,
				Some(&to.account.currency_code),
				move |value| {
					draft.update(|draft| {
						draft.received = value.to_owned();
						draft.received_from_quote = false;
						draft.quote_revision = draft.quote_revision.wrapping_add(1);
					});
				},
				{
					let save_transfer = save_transfer.clone();
					move || save_transfer()
				},
			))
			.children(transfer_quote(
				scope.clone(),
				(from, to),
				&current,
				draft,
				work,
			))
			.child(Text(
				"Leave Received empty to use the market rate for the transfer date.",
			));
	}

	content =
		content.child(calm_forms::required_date_picker(calendar, "Date", date).enabled(enabled));

	content = content.child(
		calm_forms::disclosure("More details", details.get())
			.enabled(enabled)
			.on_press(move || details.set(!details.get())),
	);
	if details.get() {
		if let Some((from, _)) = pair.filter(|(from, to)| leaves_plan(from, to)) {
			content = content.child(envelope_picker(scope.clone(), draft, from, work, feedback));
		}
		content = content.child(field(
			"Memo (optional)".into(),
			"",
			current.memo.clone(),
			enabled,
			None,
			move |value| {
				draft.update(|draft| draft.memo = value.to_owned());
			},
			{
				let save_transfer = save_transfer.clone();
				move || save_transfer()
			},
		));
	}

	let label = if work.get() == Work::Saving {
		"Saving transfer…"
	} else {
		"Save transfer"
	};
	let reason = match (from, to) {
		_ if !enabled => None,
		(None, None) => Some("Choose the accounts to move money from and to."),
		(None, Some(_)) => Some("Choose the account to move money from."),
		(Some(_), None) => Some("Choose the account to move money to."),
		(Some(_), Some(_)) => None,
	};
	let save = button(label, ButtonVariant::Primary, enabled && can_save, {
		let save_transfer = save_transfer.clone();
		move || save_transfer()
	});
	content.child(calm::primary_with_reason(save, reason.map(str::to_owned)))
}

#[component]
pub fn Page(route: &Transfer, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Text(session::unavailable_message());
	};
	if !session.is_signed_in() {
		let navigation = navigation.clone();
		return button("Sign in", ButtonVariant::Primary, true, move || {
			navigation.replace(Login)
		});
	}

	let generation = session.generation();
	let key = (&route.entity_id, generation);
	let scope = TransferScope {
		route: route.clone(),
		navigation: navigation.clone(),
		budget_accounts: BudgetAccounts::for_budget(&session, &route.entity_id),
		session,
		generation,
	};
	let choices = remember_keyed(&key, || Choices::Loading);
	let draft = remember_keyed(&key, Draft::default);
	let work = remember_keyed(&key, || Work::Idle);
	let feedback = remember_keyed(&key, String::new);
	let details = remember_keyed(&key, || false);
	let chooser = remember_keyed(&key, || None::<bool>);
	let calendar = DatePicker::new(&key);
	remember_keyed(&key, || scope.load_accounts(choices));

	let form = match choices.get() {
		Choices::Loading => calm::status("Loading accounts…"),
		Choices::Unavailable => {
			let scope = scope.clone();
			calm::error_retry("Could not load accounts for this entity.", move || {
				if matches!(choices.get(), Choices::Unavailable) {
					scope.load_accounts(choices);
				}
			})
		}
		Choices::Ready(accounts) => {
			transfer_form(
				scope.clone(),
				&accounts,
				draft,
				work,
				feedback,
				(details, chooser),
				calendar,
			)
		}
	};
	let message = feedback.get();

	let back = calm::action("‹ Accounts")
		.aria_label("Back to accounts")
		.enabled(work.get() != Work::Saving)
		.on_press(move || {
			if work.get() != Work::Saving {
				crate::navigation::return_to(&scope.navigation, scope.accounts());
			}
		});
	calm::page(
		Some(back),
		None,
		"Account transfer",
		View()
			.class("gap-4")
			.child(form)
			.children((!message.is_empty()).then(|| Text(message).role(Role::Alert))),
	)
}

#[cfg(test)]
mod tests {
	use std::io::BufRead;
	use std::io::BufReader;
	use std::io::Read;
	use std::io::Write;
	use std::net::TcpListener;
	use std::net::TcpStream;
	use std::time::Duration;

	use leptoskit::native::NativeKind;
	use leptoskit_router::Routable;
	use leptoskit_testing::Finder;
	use leptoskit_testing::Queries;
	use leptoskit_testing::WidgetTester;
	use openbudget_serverpod_client::Client;
	use openbudget_serverpod_client::Environment;
	use reactive_graph::owner::Owner;
	use serde_json::Value;
	use serde_json::json;

	use super::*;

	const DATE: &str = "2026-11-30T00:00:00.000Z";

	#[test]
	fn transfer_route_round_trips_the_requested_entity() {
		let path = "/budgets/owned-entity/transfer";
		let route = crate::routes::Route::parse(path).unwrap();
		assert_eq!(
			route,
			Transfer {
				entity_id: "owned-entity".into()
			}
			.into()
		);
		assert_eq!(route.href().as_str(), path);
	}

	fn account(id: &str, entity: &str, name: &str, currency: &str, balance: i64) -> Value {
		json!({"id":id, "entityId":entity, "name":name, "kind":"checking", "currencyCode":currency,
			"balanceSource":"transactions", "balanceMinor":balance, "onBudget":true})
	}

	fn entity(id: &str, name: &str) -> Value {
		json!({"id":id, "ownerId":"user", "name":name, "kind":"individual", "countryCode":"GB",
			"baseCurrencyCode":"GBP", "timeZone":"Europe/London", "accountingMode":"envelope",
			"fiscalYearEndMonth":12, "fiscalYearEndDay":31, "includeInNetWorth":true, "sortOrder":0,
			"createdAt":DATE, "updatedAt":DATE})
	}

	fn request(socket: &mut TcpStream) -> (String, Value) {
		let mut reader = BufReader::new(socket);
		let mut line = String::new();
		reader.read_line(&mut line).unwrap();
		let path = line.split_whitespace().nth(1).unwrap().to_owned();
		let mut length = 0;
		let mut authorized = false;
		loop {
			line.clear();
			assert_ne!(reader.read_line(&mut line).unwrap(), 0);
			let header = line.trim().to_ascii_lowercase();
			if header.is_empty() {
				break;
			}
			if let Some(value) = header.strip_prefix("content-length:") {
				length = value.trim().parse().unwrap();
			}
			authorized |= header == "authorization: bearer synthetic";
		}
		assert!(authorized);
		let mut body = vec![0; length];
		reader.read_exact(&mut body).unwrap();
		(path, serde_json::from_slice(&body).unwrap())
	}

	fn reply(mut socket: TcpStream, status: u16, body: Value) {
		let body = body.to_string();
		write!(
			socket,
			"HTTP/1.1 {status} reply\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
			body.len()
		)
		.unwrap();
	}

	async fn wait_for(tester: &mut WidgetTester, label: &str) {
		for _ in 0..240 {
			tokio::time::sleep(Duration::from_millis(10)).await;
			tester.pump();
			if tester.query_by_text(label).unwrap().is_some() {
				return;
			}
		}
		tester.get_by_text(label).unwrap();
	}

	#[test]
	fn transfer_validates_calendar_date_and_safe_minor_units() {
		assert!(parse_date("2024-02-29").is_some());
		for invalid in ["2026-2-01", "2026-02-29", "1899-12-31", "2026-11-30z"] {
			assert!(parse_date(invalid).is_none(), "{invalid}");
		}
		assert_eq!(positive_minor("1", "JPY"), Some(1));
		assert_eq!(positive_minor("1.234", "KWD"), Some(1234));
		assert_eq!(positive_minor("1.0", "JPY"), None);
		assert_eq!(positive_minor("0.001", "GBP"), None);
		assert_eq!(
			positive_minor("90071992547409.91", "GBP"),
			Some(9_007_199_254_740_991)
		);
		assert_eq!(positive_minor("90071992547409.92", "GBP"), None);
	}

	#[test]
	fn same_currency_form_uses_one_amount_and_never_submits_an_internal_envelope() {
		let choice = |id| {
			AccountChoice {
				account: serde_json::from_value(account(id, "home", "Bank", "GBP", 500)).unwrap(),
				id: id.into(),
				entity_name: "Home".into(),
			}
		};
		let from = choice("from");
		let to = choice("to");
		let draft = Draft {
			date: "2026-11-30".into(),
			sent: "12.34".into(),
			received: "999".into(),
			envelope: Some("travel".into()),
			..Draft::default()
		};
		let input = prepare_transfer(&draft, &from, &to, "home").unwrap();
		let wire = serde_json::to_value(input).unwrap();
		assert_eq!(wire["fromAmountMinor"], 1234);
		assert_eq!(wire["useMarketRate"], false);
		assert!(wire.get("toAmountMinor").is_none());
		assert!(wire.get("envelopeId").is_none());
		assert!(prepare_transfer(&draft, &from, &from, "home").is_err());
		assert!(prepare_transfer(&draft, &from, &to, "other").is_err());
	}

	#[tokio::test(flavor = "current_thread")]
	async fn transfer_form_scopes_accounts_prevents_duplicate_saves_and_refreshes_register() {
		let source = account("source", "home", "Bank", "JPY", 500);
		let target = account("target", "other", "Savings", "KWD", 0);
		let third = account("third", "other", "Other", "JPY", 0);
		let foreign = account("foreign", "unowned", "Foreign", "GBP", 0);
		let mut closed = account("closed", "home", "Closed", "JPY", 0);
		closed["closedAt"] = json!(DATE);
		let mut valuation = account("valuation", "home", "Valuation", "JPY", 0);
		valuation["balanceSource"] = json!("valuations");
		let mut refreshed = source.clone();
		refreshed["balanceMinor"] = json!(377);
		let outbound = json!({"transaction":{"id":"out","accountId":"source","date":DATE,"amountMinor":-123},
			"accountCurrencyCode":"JPY","accountName":"Bank","transferPeer":{"accountName":"Savings"}});
		let inbound = json!({"transaction":{"id":"in","accountId":"target","date":DATE,"amountMinor":2500},
			"accountCurrencyCode":"KWD","accountName":"Savings","transferPeer":{"accountName":"Bank"}});
		let plan = json!({"entityId":"home","month":202611,"currencyCode":"JPY","categories":[],
		"summary":{"month":202611,"incomeMinor":0,"uncategorizedMinor":0,"fxDifferenceMinor":0,
		"allocatedMinor":0,"activityMinor":0,"overspentLastMonthMinor":0,"assignedInFutureMinor":0,
		"readyToAssignMinor":0,"availableMinor":0},"envelopes":[
			{"envelope":{"id":"travel","entityId":"home","categoryId":"cat","name":"Travel",
			"sortOrder":0,"isHidden":false,"createdAt":DATE,"updatedAt":DATE},"carryoverMinor":0,
			"allocatedMinor":0,"activityMinor":0,"availableMinor":0,"goalUnderfundedMinor":0}
		]});
		let mut market_input = json!({"__className__":"TransferInput","fromAccountId":"source","toAccountId":"target",
			"date":DATE,"fromAmountMinor":123,"useMarketRate":true,"status":"uncleared","envelopeId":"travel"});
		let first_input = market_input.clone();
		market_input["toAmountMinor"] = json!(2500);
		market_input["useMarketRate"] = json!(false);
		let quote_request =
			|date| json!({"fromCurrencyCode":"JPY","toCurrencyCode":"KWD","date":date});
		let quote = |rate, rate_date, is_stale| {
			json!({"__className__":"FxQuoteView","fromCurrencyCode":"JPY",
			"toCurrencyCode":"KWD","rate":rate,"rateDate":rate_date,"source":"market","isStale":is_stale})
		};
		let previous_date = "2026-11-29T00:00:00.000Z";
		let writes = [
			(
				"/account/list",
				json!({"entityId":"home"}),
				200,
				json!([source]),
			),
			(
				"/entity/list",
				json!({"includeArchived":false}),
				200,
				json!([entity("home", "Home"), entity("other", "Other")]),
			),
			(
				"/account/listAll",
				json!({}),
				200,
				json!([source, target, third, foreign, closed, valuation]),
			),
			(
				"/fxRate/quote",
				quote_request(previous_date),
				200,
				quote("0.1", previous_date, false),
			),
			(
				"/fxRate/quote",
				quote_request(DATE),
				200,
				quote("0.0205", "2026-11-27T00:00:00.000Z", true),
			),
			(
				"/budget/getMonth",
				json!({"entityId":"home","month":202611}),
				200,
				plan,
			),
			(
				"/transaction/createTransfer",
				json!({"input":first_input}),
				400,
				json!({"className":"FxRateUnavailableException","data":{"__className__":"FxRateUnavailableException"}}),
			),
			(
				"/transaction/createTransfer",
				json!({"input":market_input}),
				200,
				json!([outbound, inbound]),
			),
			(
				"/account/list",
				json!({"entityId":"home"}),
				200,
				json!([refreshed]),
			),
			(
				"/transaction/list",
				json!({"query":{"__className__":"TransactionQuery","entityId":"home",
				"accountId":"source","uncategorizedOnly":false,"limit":50}}),
				200,
				json!({"items":[outbound]}),
			),
		];
		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let url = format!("http://{}", listener.local_addr().unwrap());
		let (old_started, mut started) = tokio::sync::mpsc::unbounded_channel();
		let (old_released, released) = std::sync::mpsc::channel();
		let (old_finished, mut finished) = tokio::sync::mpsc::unbounded_channel();
		let fixture = std::thread::spawn(move || {
			let mut delayed_quote = None;
			for (path, expected, status, body) in writes {
				let (mut socket, _) = listener.accept().unwrap();
				socket
					.set_read_timeout(Some(Duration::from_secs(2)))
					.unwrap();
				let delayed = path == "/fxRate/quote" && expected["date"] == previous_date;
				assert_eq!(request(&mut socket), (path.into(), expected));
				if delayed {
					delayed_quote = Some((socket, status, body));
					old_started.send(()).unwrap();
					continue;
				}

				if path == "/fxRate/quote" {
					reply(socket, status, body);
					released.recv_timeout(Duration::from_secs(3)).unwrap();
					let (socket, status, body) = delayed_quote.take().unwrap();
					reply(socket, status, body);
					old_finished.send(()).unwrap();
					continue;
				}

				if path == "/transaction/createTransfer" {
					std::thread::sleep(Duration::from_millis(50));
				}
				reply(socket, status, body);
			}
		});

		tokio::task::LocalSet::new()
			.run_until(async {
				let session =
					session::Session::new(Client::new(Environment::Dev, Some(&url)).unwrap());
				session.sign_in(
					serde_json::from_value(json!({
						"authStrategy":"jwt", "token":"synthetic", "authUserId":"user", "scopeNames":[]
					}))
					.unwrap(),
				);
				let owner = Owner::new();
				let screen = owner.with(|| {
					let screen = leptoskit::native::remember::ScreenState::new();
					screen.provide();
					screen
				});
				let navigation = Navigation::new(Accounts {
					entity_id: "home".into(),
					initial_account_id: None,
				});
				let mut tester = WidgetTester::new(
					move || {
						owner.with(|| {
							session::install(Ok(session.clone()));
							screen.build(|| navigation.render())
						})
					},
					390.0,
					650.0,
				)
				.unwrap();

				wait_for(&mut tester, "¥500").await;
				tester
					.tap(&Finder::aria_role(Role::Button, "Transfer"))
					.unwrap();
				wait_for(&mut tester, "From").await;
				tester
					.tap(&Finder::aria_role(Role::Button, "From: Choose account"))
					.unwrap();

				for id in ["from-foreign", "from-closed", "from-valuation"] {
					assert!(tester.tap(&Finder::test_id(id)).is_err());
				}
				tester.tap(&Finder::test_id("from-third")).unwrap();
				tester
					.tap(&Finder::aria_role(Role::Button, "To: Choose account"))
					.unwrap();
				assert!(tester.tap(&Finder::test_id("to-target")).is_err());
				tester
					.tap(&Finder::aria_role(Role::Button, "From: Other"))
					.unwrap();
				tester.tap(&Finder::test_id("from-source")).unwrap();
				tester
					.tap(&Finder::aria_role(Role::Button, "To: Choose account"))
					.unwrap();
				assert!(tester.tap(&Finder::test_id("to-source")).is_err());
				tester.tap(&Finder::test_id("to-target")).unwrap();

				let surface = tester.surface();
				let shell = surface.children(surface.root().unwrap())[0];
				let [header, row, tabs] = surface.children(shell) else {
					panic!("expected the phone budget shell")
				};
				let main = surface
					.children(*row)
					.iter()
					.find(|&&id| surface.props(id).test_id() == Some("budget-main"))
					.unwrap();
				let [viewport] = surface.children(*main) else {
					panic!("transfer viewport")
				};
				assert_eq!(surface.kind(*viewport), NativeKind::ScrollView);
				let visible_height = 650.0
					- surface.frame(*header).unwrap().height
					- surface.frame(*tabs).unwrap().height;
				assert_eq!(surface.frame(*viewport).unwrap().height, visible_height);
				let [content] = surface.children(*viewport) else {
					panic!("transfer content")
				};
				assert!(surface.frame(*content).unwrap().height > visible_height);
				tester.resize(390.0, 1400.0).unwrap();
				let today = crate::services::entity_today("UTC").unwrap();
				let previous = NaiveDate::from_ymd_opt(2026, 11, 29).unwrap();
				crate::components::calendar::select_date_for_test(
					&mut tester,
					"Date",
					Some(today),
					previous,
				);
				tester
					.enter_text(&Finder::label("Sent (JPY)"), "123.4")
					.unwrap();
				let submit = Finder::aria_role(Role::Button, "Save transfer");
				tester.tap(&submit).unwrap();
				tester
					.get_by_text("Enter a positive amount with the sending currency’s precision.")
					.unwrap();

				tester
					.enter_text(&Finder::label("Sent (JPY)"), "123")
					.unwrap();
				wait_for(&mut tester, "Fetching rate…").await;
				tokio::time::timeout(Duration::from_secs(3), started.recv())
					.await
					.unwrap()
					.unwrap();
				let use_rate = Finder::aria_role(Role::Button, "Use rate for transfer date");
				assert!(tester.tap(&use_rate).is_err());
				crate::components::calendar::select_date_for_test(
					&mut tester,
					"Date",
					Some(previous),
					NaiveDate::from_ymd_opt(2026, 11, 30).unwrap(),
				);
				wait_for(&mut tester, "≈ KWD 2.522").await;
				tester.get_by_text("1 JPY = 0.0205 KWD").unwrap();
				tester.get_by_text("Market rate: 27 Nov 2026").unwrap();
				tester.get_by_text("Stale").unwrap();

				let received = Finder::label("Received (KWD)");
				let received_value = |tester: &WidgetTester| {
					tester
						.find(&received)
						.unwrap()
						.props
						.value
						.unwrap_or_default()
				};
				assert_eq!(received_value(&tester), "");
				tester.tap(&use_rate).unwrap();
				assert_eq!(received_value(&tester), "2.522");
				tester
					.enter_text(&Finder::label("Sent (JPY)"), "124")
					.unwrap();
				tester.get_by_text("≈ KWD 2.542").unwrap();
				assert_eq!(received_value(&tester), "");
				tester.enter_text(&received, "2.500").unwrap();
				old_released.send(()).unwrap();
				tokio::time::timeout(Duration::from_secs(3), finished.recv())
					.await
					.unwrap()
					.unwrap();
				tester
					.enter_text(&Finder::label("Sent (JPY)"), "123")
					.unwrap();
				wait_for(&mut tester, "≈ KWD 2.522").await;
				assert!(tester.query_by_text("≈ KWD 12.300").unwrap().is_none());
				assert_eq!(received_value(&tester), "2.500");
				tester.enter_text(&received, "").unwrap();

				tester
					.tap(&Finder::aria_role(Role::Button, "More details"))
					.unwrap();
				tester
					.tap(&Finder::aria_role(
						Role::Button,
						"Choose an envelope (optional)",
					))
					.unwrap();
				wait_for(&mut tester, "Travel").await;
				tester
					.tap(&Finder::aria_role(Role::Radio, "Travel"))
					.unwrap();
				tester.tap(&submit).unwrap();
				assert!(
					tester
						.tap(&Finder::aria_role(Role::Button, "Saving transfer…"))
						.is_err()
				);
				wait_for(
					&mut tester,
					"No exchange rate is available. Enter the amount received.",
				)
				.await;

				tester.enter_text(&received, "2.500").unwrap();
				tester.tap(&submit).unwrap();
				assert!(
					tester
						.tap(&Finder::aria_role(Role::Button, "Saving transfer…"))
						.is_err()
				);
				wait_for(&mut tester, "¥377").await;
				tester
					.tap(&Finder::aria_role(Role::Button, "Bank"))
					.unwrap();
				wait_for(&mut tester, "30 Nov 2026").await;
				tester.get_by_text("Transfer to Savings").unwrap();
				tester.get_by_text("-¥123").unwrap();
			})
			.await;
		fixture.join().unwrap();
	}
}
