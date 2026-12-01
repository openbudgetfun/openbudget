//! Record a purchase using the budget's existing account register.
use chrono::Datelike;
use chrono::NaiveDate;
use leptoskit::native::Keyboard;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_router::Route;
use leptoskit_skribble::ButtonVariant;
use leptoskit_skribble::WiredButton;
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
use crate::components::sketch::labeled_editor;
use crate::navigation::return_to;
use crate::routes::Login;
use crate::routes::Navigation;
use crate::routes::Plan;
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
	today: Option<NaiveDate>,
}

impl SpendingData {
	async fn load(client: Client, token: String, entity_id: String) -> Result<Self, Error> {
		let entity = client.entity(&token, &entity_id).await?;
		let today = entity_today(&entity.time_zone);
		let month = if let Some(day) = today {
			day.year() * 100 + day.month() as i32
		} else {
			client
				.list_entity_summaries(&token)
				.await?
				.into_iter()
				.find(|summary| summary.entity.id.as_deref() == Some(&entity_id))
				.ok_or(Error::InvalidPayload)?
				.month
		};
		let budget = client.budget_month(&token, &entity_id, month).await?;

		if budget.entity_id != entity_id || budget.month != month {
			return Err(Error::InvalidPayload);
		}

		let accounts = client
			.list_accounts(&token, &entity_id)
			.await?
			.into_iter()
			.filter(|account| account.on_budget && register::is_writable(account, &entity_id))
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

		Ok(Self {
			accounts,
			categories,
			currency: entity.base_currency_code,
			today,
		})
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
	Date,
}

#[derive(Clone, Copy)]
struct Form {
	data: RwSignal<Load>,
	expanded: RwSignal<Option<Field>>,
	account: RwSignal<Option<String>>,
	category: RwSignal<Option<String>>,
	amount: RwSignal<String>,
	description: RwSignal<String>,
	date: RwSignal<Option<String>>,
	confirmed: RwSignal<bool>,
	busy: RwSignal<bool>,
	message: RwSignal<String>,
}

impl Form {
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
					Ok(data) => Load::Ready(data),
					Err(_) => Load::Failed,
				});
			}
		});
	}

	fn save(self, form: Form, account: Account, date: String) {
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
		let Ok(day) = NaiveDate::parse_from_str(&date, "%Y-%m-%d") else {
			form.message.set("Choose a valid date.".into());
			form.expanded.set(Some(Field::Date));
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
	WiredButton::builder()
		.label(label.into())
		.theme(OPENBUDGET)
		.variant(if primary {
			ButtonVariant::Primary
		} else {
			ButtonVariant::Secondary
		})
		.disabled(busy)
		.class("min-h-11 w-full")
		.on_press(on_press)
		.build()
}

fn toggle(form: Form, field: Field, label: impl Into<String>) -> Element {
	let open = form.expanded.get() == Some(field);
	action(label, false, form.busy.get(), move || {
		form.expanded.set((!open).then_some(field))
	})
	.aria_expanded(open)
}

fn account_label(account: &Account) -> String {
	format!("{} · {}", account.name, account.currency_code)
}

fn account_picker(form: Form, data: &SpendingData, account: Option<&Account>) -> Element {
	let selected = account.map_or_else(|| "Choose an account".into(), account_label);
	let open = form.expanded.get() == Some(Field::Account) || account.is_none();
	let mut content = View()
		.class("gap-1")
		.child(Text("Account").class("font-semibold"));

	if data.accounts.len() == 1 {
		return content.child(Text(selected));
	}

	if account.is_some() {
		content = content.child(toggle(form, Field::Account, selected));
	}

	if open {
		content = content.children(data.accounts.iter().filter_map(|account| {
			let id = account.id.clone()?;
			Some(action(
				account_label(account),
				false,
				form.busy.get(),
				move || {
					if form.account.get_untracked().as_deref() != Some(id.as_str()) {
						form.amount.set(String::new());
						form.account.set(Some(id.clone()));
					}
					form.expanded.set(None);
					form.change();
				},
			))
		}));
	}

	content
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
	let mut content = View()
		.class("gap-1")
		.child(Text("Category (optional)").class("font-semibold"))
		.child(toggle(form, Field::Category, label));

	if form.expanded.get() == Some(Field::Category) {
		content = content
			.child(action("No category", false, form.busy.get(), move || {
				form.category.set(None);
				form.expanded.set(None);
				form.change();
			}))
			.children(data.categories.iter().map(|(id, name)| {
				let id = id.clone();
				action(name.clone(), false, form.busy.get(), move || {
					form.category.set(Some(id.clone()));
					form.expanded.set(None);
					form.change();
				})
			}));
	}

	content
}

fn purchase_form(visit: Visit, form: Form, data: SpendingData) -> Element {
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
		let date = form
			.date
			.get()
			.unwrap_or_else(|| data.today.map(|day| day.to_string()).unwrap_or_default());
		let date_editor = date.is_empty() || form.expanded.get() == Some(Field::Date);
		let day_label = NaiveDate::parse_from_str(&date, "%Y-%m-%d")
			.map(|day| day.format("%-d %b %Y").to_string())
			.unwrap_or_else(|_| "Choose date".into());
		let keyboard =
			if currency_for_code(&account.currency_code).is_some_and(|code| code.decimals == 0) {
				Keyboard::Number
			} else {
				Keyboard::Decimal
			};
		let save_date = date.clone();

		content = content
			.child(labeled_editor(
				&format!("Amount ({})", account.currency_code),
				TextInput()
					.value(form.amount.get())
					.keyboard(keyboard)
					.enabled(!busy)
					.on_change(move |value| {
						form.amount.set(value.to_owned());
						form.change();
					}),
				2,
			))
			.child(labeled_editor(
				"Description (optional)",
				TextInput()
					.value(form.description.get())
					.enabled(!busy)
					.on_change(move |value| {
						form.description.set(value.to_owned());
						form.change();
					}),
				3,
			))
			.children((!data.categories.is_empty()).then(|| category_picker(form, &data)))
			.child(toggle(form, Field::Date, format!("Date · {day_label}")))
			.children(date_editor.then(|| {
				labeled_editor(
					"Date (YYYY-MM-DD)",
					TextInput()
						.value(date)
						.enabled(!busy)
						.on_change(move |value| {
							form.date.set(Some(value.to_owned()));
							form.change();
						}),
					4,
				)
			}))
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
				move || visit.clone().save(form, account.clone(), save_date.clone()),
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
		confirmed: remember_keyed(&scope, || false),
		busy: remember_keyed(&scope, || false),
		message: remember_keyed(&scope, String::new),
	};
	let initial = visit.clone();
	let _started = remember_keyed(&scope, move || {
		initial.load(form);
		true
	});
	let contents = match form.data.get() {
		Load::Loading => Status("Loading spending form…"),
		Load::Failed => {
			View()
				.class("gap-2")
				.child(Alert("Could not load your accounts and categories."))
				.child(action("Retry", false, false, move || {
					visit.clone().load(form)
				}))
		}
		Load::Ready(data) if data.accounts.is_empty() => add_account(visit, form, data),
		Load::Ready(data) => purchase_form(visit, form, data),
	};
	let message = form.message.get();
	let cancel_nav = navigation.clone();
	let plan = Plan {
		entity_id: route.entity_id.clone(),
	};

	ScrollView().class("h-screen w-full shrink-0").child(
		View()
			.class("w-full max-w-md self-center gap-3 px-5 py-5")
			.child(Heading(1, "Add spending").class(DISPLAY).class("text-3xl"))
			.children((!message.is_empty()).then(|| Text(message).role(Role::Alert)))
			.child(contents)
			.child(action("Cancel", false, form.busy.get(), move || {
				return_to(&cancel_nav, plan.clone())
			})),
	)
}
