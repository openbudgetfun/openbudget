//! Record a purchase using the budget's existing account register.
use chrono::Datelike;
use chrono::NaiveDate;
use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ButtonVariant;
use openbudget_money::MAX_SAFE_MINOR;
use openbudget_money::currency_for_code;
use openbudget_money::parse_minor_units;
use openbudget_serverpod_client::Account;
use openbudget_serverpod_client::Client;
use openbudget_serverpod_client::Error;
use openbudget_serverpod_client::ServerException;
use openbudget_serverpod_client::TransactionInput;
use openbudget_serverpod_client::TransactionLineInput;

use crate::components::budget_navigation::destination;
use crate::components::calendar::DatePicker;
use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::HandButton;
use crate::components::sketch::labeled_editor;
use crate::navigation::return_to;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Plan;
use crate::services::budget_accounts::BudgetAccounts;
use crate::services::entity_today;
use crate::services::register;
use crate::services::session;
use crate::services::tasks;
use crate::theme::DISPLAY;
use crate::theme::OPENBUDGET;

#[derive(Route, Clone, Debug, PartialEq)]
pub struct Spending {
	pub entity_id: String,
}

#[derive(Clone)]
struct SpendingData {
	accounts: Vec<Account>,
	categories: Vec<(String, String)>,
	currency: String,
	today: NaiveDate,
}

impl SpendingData {
	async fn load(
		client: Client,
		token: String,
		entity_id: String,
	) -> Result<(Self, Vec<Account>), Error> {
		let entity = client.entity(&token, &entity_id).await?;
		let today = entity_today(&entity.time_zone).ok_or(Error::InvalidPayload)?;
		let month = today.year() * 100 + today.month() as i32;
		let budget = client.budget_month(&token, &entity_id, month).await?;

		if budget.entity_id != entity_id || budget.month != month {
			return Err(Error::InvalidPayload);
		}

		let budget_accounts = client.list_accounts(&token, &entity_id).await?;
		let accounts = budget_accounts
			.iter()
			.filter(|account| account.on_budget && register::is_writable(account, &entity_id))
			.cloned()
			.collect();
		let categories = budget
			.envelopes
			.into_iter()
			.filter(|row| {
				!row.envelope.is_hidden
					&& row.envelope.entity_id == entity_id
					&& !budget.categories.iter().any(|group| {
						group.is_hidden
							&& group.id.as_deref() == Some(row.envelope.category_id.as_str())
					})
			})
			.filter_map(|row| row.envelope.id.map(|id| (id, row.envelope.name)))
			.collect();

		Ok((
			Self {
				accounts,
				categories,
				currency: entity.base_currency_code,
				today,
			},
			budget_accounts,
		))
	}
}

#[derive(Clone)]
enum Load {
	Loading,
	Failed,
	Ready(SpendingData),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Field {
	Account,
	Category,
}

#[derive(Clone, Copy)]
struct Form {
	data: RwSignal<Load>,
	expanded: RwSignal<Option<Field>>,
	account: RwSignal<Option<String>>,
	category: RwSignal<Option<String>>,
	amount: RwSignal<String>,
	description: RwSignal<String>,
	date: RwSignal<Option<NaiveDate>>,
	calendar: DatePicker,
	confirmed: RwSignal<bool>,
	busy: RwSignal<bool>,
	message: RwSignal<String>,
	details: RwSignal<bool>,
	/// Focus returns to these rows when Escape closes their chooser.
	account_opener: FocusRequest,
	category_opener: FocusRequest,
}

impl Form {
	fn opener(self, field: Field) -> FocusRequest {
		match field {
			Field::Account => self.account_opener,
			Field::Category => self.category_opener,
		}
	}

	/// Closes `field`'s chooser, saying whether it was open.
	fn collapse(self, field: Field) -> bool {
		if self.expanded.try_get_untracked().flatten() != Some(field) {
			return false;
		}
		self.expanded.set(None);
		true
	}

	/// Closes `field`'s chooser after a choice and puts focus back on the
	/// row that opened it, which now names the choice, so a keyboard user
	/// is not dropped at the top of the page.
	fn chosen(self, field: Field) {
		self.expanded.set(None);
		self.opener(field).request();
	}

	fn change(self) {
		self.confirmed.set(false);
		self.message.set(String::new());
	}
}

#[derive(Clone)]
struct Visit {
	navigation: Navigation,
	route: Spending,
	session: session::Session,
	generation: u64,
	budget_accounts: BudgetAccounts,
}

impl Visit {
	fn active(&self, form: Form) -> bool {
		if self.navigation.current() != self.route.clone().into()
			|| form.data.try_get_untracked().is_none()
		{
			return false;
		}

		if !self.session.is_signed_in() {
			self.navigation.replace(self.route.clone());
			return false;
		}

		self.session.generation() == self.generation
	}

	fn load(self, form: Form) {
		form.data.set(Load::Loading);
		tasks::spawn(async move {
			let entity_id = self.route.entity_id.clone();
			let result = self
				.session
				.request(move |client, token| SpendingData::load(client, token, entity_id.clone()))
				.await;

			if self.active(form) {
				form.data.set(match result {
					Ok((data, accounts)) => {
						self.budget_accounts.publish(accounts);
						Load::Ready(data)
					}
					Err(_) => Load::Failed,
				});
			}
		});
	}

	fn save(self, form: Form, account: Account, day: NaiveDate) {
		if form.busy.get_untracked() || !self.active(form) {
			return;
		}

		let Some(account_id) = account.id else { return };
		let Some(currency) = currency_for_code(&account.currency_code) else {
			form.message
				.set("This account’s currency isn’t supported.".into());
			return;
		};
		let Some(amount) = parse_minor_units(&form.amount.get(), currency.decimals)
			.filter(|amount| (1..=MAX_SAFE_MINOR).contains(amount))
		else {
			form.message
				.set(format!("Enter a valid amount in {}.", currency.code));
			return;
		};
		let amount = -amount;
		let date = format!("{day}T00:00:00.000Z");
		let mut description = form.description.get().trim().to_owned();

		if description.is_empty() {
			description = "Spending".into();
		}

		let lines = form
			.category
			.get()
			.map(|id| TransactionLineInput::new(amount, Some(id)))
			.into_iter()
			.collect();
		let input =
			TransactionInput::new(account_id.clone(), date.clone(), amount, description, lines);
		let confirmed = form.confirmed.get();
		form.busy.set(true);
		form.message.set(String::new());

		tasks::spawn(async move {
			if !confirmed {
				let duplicates = self
					.session
					.request(move |client, token| {
						let (account_id, date) = (account_id.clone(), date.clone());
						async move {
							client
								.find_duplicates(&token, &account_id, &date, amount)
								.await
						}
					})
					.await;

				if !self.active(form) {
					return;
				}

				match duplicates {
					Ok(matches) if !matches.is_empty() => {
						form.confirmed.set(true);
						form.message.set("A similar purchase is already in this account. Check before saving again.".into());
						form.busy.set(false);
						return;
					}
					Err(_) => {
						form.message
							.set("Could not check for duplicate spending. Try again.".into());
						form.busy.set(false);
						return;
					}
					_ => {}
				}
			}

			let result = register::save(&self.session, self.generation, input).await;

			if !self.active(form) {
				return;
			}

			match result {
				Ok(_) => {
					self.budget_accounts.invalidate();
					return_to(
						&self.navigation,
						Plan {
							entity_id: self.route.entity_id,
						},
					);
				}
				Err(error) => {
					let message = if matches!(
						error,
						session::SessionError::Request(Error::Server {
							exception: Some(ServerException::FxRateUnavailable),
							..
						})
					) {
						"An exchange rate is unavailable for this purchase date. Try again later."
					} else {
						"Could not confirm that spending was saved. Check the account before trying again."
					};
					form.message.set(message.into());
					form.busy.set(false);
				}
			}
		});
	}
}

fn action(
	label: impl Into<String>,
	primary: bool,
	busy: bool,
	on_press: impl Fn() + Send + Sync + 'static,
) -> Element {
	HandButton::builder()
		.label(label.into())
		.theme(OPENBUDGET)
		.variant(if primary {
			ButtonVariant::Primary
		} else {
			ButtonVariant::Secondary
		})
		.disabled(busy)
		.class(format!("{} min-h-11 w-full", crate::theme::HAND))
		.on_press(on_press)
		.build()
}

fn toggle(form: Form, field: Field, label: &str, value: &str) -> Element {
	let open = form.expanded.get() == Some(field);
	calm_forms::picker_row(label, value)
		.enabled(!form.busy.get())
		.on_press(move || form.expanded.set((!open).then_some(field)))
		.aria_expanded(open)
		.focus_on(form.opener(field))
}

fn account_picker(form: Form, data: &SpendingData, account: Option<&Account>) -> Element {
	let selected = account.map_or_else(
		|| "Choose an account".to_owned(),
		|account| format!("{} ({})", account.name, account.currency_code),
	);
	let open = form.expanded.get() == Some(Field::Account) || account.is_none();
	let mut content = View().class("gap-1");

	if data.accounts.len() == 1 {
		return content
			.child(Text("Account").class("font-semibold"))
			.child(Text(selected.clone()));
	}

	if account.is_some() {
		content = content.child(toggle(form, Field::Account, "Account", &selected));
	}

	if open {
		if account.is_none() {
			content = content.child(Text("Account").class("font-semibold"));
		}
		content = content.child(calm_forms::radio_group(
			"Account",
			"",
			data.accounts.iter().filter_map(|account| {
				let id = account.id.clone()?;
				Some(
					calm_forms::choice_detail(
						&account.name,
						&account.currency_code,
						form.account.get().as_deref() == Some(&id),
					)
					.enabled(!form.busy.get())
					.on_press(move || {
						if form.account.get_untracked().as_deref() != Some(id.as_str()) {
							form.amount.set(String::new());
							form.account.set(Some(id.clone()));
						}
						form.chosen(Field::Account);
						form.change();
					}),
				)
			}),
		));
	}

	calm::closes_on_escape(content, Some(form.opener(Field::Account)), move || {
		form.collapse(Field::Account)
	})
}

fn category_picker(form: Form, data: &SpendingData) -> Element {
	let selected = form.category.get();
	let label = selected
		.as_ref()
		.and_then(|id| {
			data.categories
				.iter()
				.find(|(category_id, _)| category_id == id)
		})
		.map_or_else(|| "Choose a category".into(), |(_, name)| name.clone());
	let mut content =
		View()
			.class("gap-1")
			.child(toggle(form, Field::Category, "Category (optional)", &label));

	if form.expanded.get() == Some(Field::Category) {
		content = content
			.child(
				calm::action("No category")
					.enabled(!form.busy.get())
					.on_press(move || {
						form.category.set(None);
						form.chosen(Field::Category);
						form.change();
					}),
			)
			.children(data.categories.iter().map(|(id, name)| {
				let id = id.clone();
				calm::action(name.clone())
					.enabled(!form.busy.get())
					.on_press(move || {
						form.category.set(Some(id.clone()));
						form.chosen(Field::Category);
						form.change();
					})
			}));
	}

	calm::closes_on_escape(content, Some(form.opener(Field::Category)), move || {
		form.collapse(Field::Category)
	})
}

fn purchase_form(visit: Visit, form: Form, data: SpendingData) -> Element {
	let date = form.date.get().unwrap_or(data.today);
	let change = visit.clone();
	if let Some(calendar) =
		form.calendar
			.render_optional("Choose spending date", form.date.get(), move |date| {
				if !form.busy.get_untracked() && change.active(form) {
					form.date.set(Some(date));
					form.change();
				}
			}) {
		return calendar;
	}

	let selected = form.account.get();
	let account = if let [single] = data.accounts.as_slice() {
		Some(single)
	} else {
		data.accounts
			.iter()
			.find(|account| selected.is_some() && account.id == selected)
	};
	let mut content = View()
		.class("gap-3")
		.child(account_picker(form, &data, account));

	if let Some(account) = account.cloned() {
		let busy = form.busy.get();
		let keyboard = calm_forms::amount_keyboard(&account.currency_code);

		content = content
			.child(labeled_editor(
				&format!("Amount ({})", account.currency_code),
				calm_forms::submits(
					TextInput()
						.value(form.amount.get())
						.keyboard(keyboard)
						.enabled(!busy)
						.on_change(move |value| {
							form.amount.set(value.to_owned());
							form.change();
						}),
					{
						let (visit, account) = (visit.clone(), account.clone());
						move || visit.clone().save(form, account.clone(), date)
					},
				),
				2,
			))
			.child(
				calm_forms::disclosure("More details", form.details.get())
					.enabled(!busy)
					.on_press(move || form.details.set(!form.details.get())),
			)
			.children(form.details.get().then(|| {
				labeled_editor(
					"Description (optional)",
					calm_forms::submits(
						TextInput()
							.value(form.description.get())
							.enabled(!busy)
							.on_change(move |value| {
								form.description.set(value.to_owned());
								form.change();
							}),
						{
							let (visit, account) = (visit.clone(), account.clone());
							move || visit.clone().save(form, account.clone(), date)
						},
					),
					3,
				)
			}))
			.children(
				(form.details.get() && !data.categories.is_empty())
					.then(|| category_picker(form, &data)),
			)
			.child(
				calm_forms::date_picker(form.calendar, "Date", date)
					.aria_label(format!(
						"Date: {}",
						calm_forms::display_date(&date.to_string())
					))
					.enabled(!busy),
			)
			.child(action(
				if busy {
					"Saving…"
				} else if form.confirmed.get() {
					"Save anyway"
				} else {
					"Save spending"
				},
				true,
				busy,
				move || visit.clone().save(form, account.clone(), date),
			));
	}

	content
}

fn add_account(visit: Visit, form: Form, data: SpendingData) -> Element {
	let name = remember(String::new);
	let code = remember(|| data.currency.clone());
	let busy = form.busy.get();
	let currency = code.get();

	View()
		.class("gap-3")
		.child(
			Heading(2, "Add a spending account")
				.class(DISPLAY)
				.class("text-xl"),
		)
		.child(labeled_editor(
			"Account name",
			TextInput()
				.placeholder("e.g. Everyday card")
				.value(name.get())
				.enabled(!busy)
				.on_change(move |value| {
					name.set(value.to_owned());
					form.change();
				}),
			5,
		))
		.child(labeled_editor(
			"Account currency",
			TextInput()
				.value(currency)
				.enabled(!busy)
				.on_change(move |value| {
					code.set(value.to_owned());
					form.change();
				}),
			6,
		))
		.child(action(
			if busy {
				"Adding account…"
			} else {
				"Add account"
			},
			true,
			busy,
			move || {
				if form.busy.get_untracked() || !visit.active(form) {
					return;
				}

				let name = name.get().trim().to_owned();
				let Some(currency) = currency_for_code(&code.get()).filter(|_| !name.is_empty())
				else {
					form.message.set(
						"Enter an account name and a currency code, such as GBP or JPY.".into(),
					);
					return;
				};
				let visit = visit.clone();
				let mut data = data.clone();
				form.change();
				form.busy.set(true);

				tasks::spawn(async move {
					let entity = visit.route.entity_id.clone();
					let result = visit
						.session
						.request(move |client, token| {
							let (entity, name) = (entity.clone(), name.clone());
							async move {
								client
									.create_on_budget_account(
										&token,
										&entity,
										&name,
										"checking",
										currency.code,
									)
									.await
							}
						})
						.await;

					if !visit.active(form) {
						return;
					}

					form.busy.set(false);
					match result {
						Ok(account)
							if account.on_budget
								&& register::is_writable(&account, &visit.route.entity_id) =>
						{
							visit.budget_accounts.add(account.clone());
							data.accounts.push(account);
							form.data.set(Load::Ready(data));
						}
						_ => form.message.set(
							"Could not add the account. Check your accounts before trying again."
								.into(),
						),
					}
				});
			},
		))
}

#[component]
pub fn Page(route: &Spending, navigation: &Navigation) -> Element {
	let Some(session) = session::current() else {
		return Alert(session::unavailable_message()).class("p-6");
	};

	if !session.is_signed_in() {
		return destination(navigation, "Sign in", Login, true);
	}

	let generation = session.generation();
	let visit = Visit {
		navigation: navigation.clone(),
		route: route.clone(),
		budget_accounts: BudgetAccounts::for_budget(&session, &route.entity_id),
		session,
		generation,
	};
	let scope = (generation, &route.entity_id);
	let form = Form {
		data: remember_keyed(&scope, || Load::Loading),
		expanded: remember_keyed(&scope, || None),
		account: remember_keyed(&scope, || None),
		category: remember_keyed(&scope, || None),
		amount: remember_keyed(&scope, String::new),
		description: remember_keyed(&scope, String::new),
		date: remember_keyed(&scope, || None),
		calendar: DatePicker::new(&scope),
		confirmed: remember_keyed(&scope, || false),
		busy: remember_keyed(&scope, || false),
		message: remember_keyed(&scope, String::new),
		details: remember_keyed(&scope, || false),
		account_opener: FocusRequest::new(),
		category_opener: FocusRequest::new(),
	};
	let initial = visit.clone();
	let _started = remember_keyed(&scope, move || {
		initial.load(form);
		true
	});
	#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
	{
		let back = visit.clone();
		crate::navigation::on_system_back(move || {
			back.navigation.current() == back.route.clone().into()
				&& back.session.generation() == back.generation
				&& form.calendar.dismiss()
		});
	}
	let contents = match form.data.get() {
		Load::Loading => calm::status("Loading spending form…"),
		Load::Failed => {
			calm::error_retry("Could not load your accounts and categories.", move || {
				visit.clone().load(form)
			})
		}
		Load::Ready(data) if data.accounts.is_empty() => add_account(visit, form, data),
		Load::Ready(data) => purchase_form(visit, form, data),
	};
	let message = form.message.get();
	let plan = Plan {
		entity_id: route.entity_id.clone(),
	};

	calm::page(
		(!form.calendar.is_open())
			.then(|| calm::back(navigation, "Plan", plan).enabled(!form.busy.get())),
		None,
		"Add spending",
		View()
			.class("gap-3")
			.children((!message.is_empty()).then(|| Text(message).role(Role::Alert)))
			.child(contents),
	)
}
