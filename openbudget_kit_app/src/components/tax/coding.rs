//! The same catalogue controls both defaults in Plan and overrides in the
//! register. A bulk change leaves each line's sales tax in its own currency.
use std::sync::Arc;

use leptoskit::prelude::*;
use openbudget_api::ServerException;
use openbudget_api::TransactionLine;
use openbudget_api::tax::Category;
use openbudget_api::tax::LineTax;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::format_minor_units;

use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::number_field;
use crate::components::sketch::NumberLook;
use openbudget_money::Sign;
use crate::components::calm;
use crate::components::calm_forms;
use crate::components::sketch::SketchPrimary;
use crate::components::sketch::sketch_input;
use crate::routes::Navigation;
use crate::routes::TaxProfile;
use crate::services::session::Session;
use crate::services::tasks;

#[derive(Clone)]
pub(crate) enum Target {
	Envelope(String, Option<String>),
	Lines(Vec<TransactionLine>, String),
}
#[derive(Clone)]
enum State {
	Closed,
	Loading,
	Setup,
	Problem(&'static str),
	Ready(Vec<Category>),
}

#[derive(Clone)]
struct Editor {
	key: Vec<String>,
	session: Session,
	id: String,
	target: Target,
	state: RwSignal<State>,
	pending: RwSignal<bool>,
	done: Arc<dyn Fn(Option<String>) + Send + Sync>,
}

impl Editor {
	fn load(&self) {
		self.state.set(State::Loading);
		let editor = self.clone();
		tasks::spawn(async move {
			let result = editor.catalogue().await;
			if matches!(editor.state.try_get_untracked(), Some(State::Loading)) {
				editor.state.try_set(result);
			}
		});
	}
	async fn catalogue(&self) -> State {
		let session = &self.session;
		let id = self.id.clone();
		let entity = if let Some(entity) = session.budget_entity(&id) {
			entity
		} else {
			match session
				.request(move |client, token| {
					let id = id.clone();
					async move { client.entity(&token, &id).await }
				})
				.await
			{
				Ok(e) => e,
				Err(_) => return State::Problem(En.tax_access_error()),
			}
		};
		if let Err(reason) = super::books(session, &entity).await {
			return State::Problem(reason);
		}
		// setEnvelopeTaxCategory requires a pack profile, even
		// where listCategories and setLineTax support universal codes.
		// Before anyone has said where tax is paid, both take universal codes.
		if matches!(self.target, Target::Envelope(..))
			&& entity.tax_country().is_some_and(|country| !super::pack(country))
		{
			return State::Problem(En.tax_no_envelope());
		}
		let id = self.id.clone();
		match session
			.request(move |client, token| {
				let id = id.clone();
				async move { client.tax_categories(&token, &id).await }
			})
			.await
		{
			Ok(items) => State::Ready(items),
			Err(e) if super::exception(&e) == Some(ServerException::NotFound) => State::Setup,
			Err(e) => State::Problem(super::problem(&e, En.tax_category_sheet_load_error())),
		}
	}

	async fn save(
		&self,
		code: Option<String>,
		business: String,
		sales: String,
	) -> Result<(), String> {
		let session = &self.session;
		match &self.target {
			Target::Envelope(id, _) => {
				let id = id.clone();
				session
					.request(move |client, token| {
						let id = id.clone();
						let code = code.clone();
						async move {
							client
								.set_envelope_tax_category(&token, &id, code.as_deref())
								.await
						}
					})
					.await
					.map_err(|e| super::problem(&e, En.tax_category_sheet_error()))?;
			}
			Target::Lines(lines, currency) => {
				let share = if business.trim().is_empty() {
					None
				} else {
					Some(
						number_field::whole(&business)
							.filter(|n| (0..=100).contains(n))
							.ok_or(En.tax_business_error())?,
					)
				};
				let tax = if lines.len() == 1 && !sales.trim().is_empty() {
					let amount = lines[0].amount_minor.ok_or(En.tax_missing_row())?;
					let n = number_field::amount(&sales, currency_decimals_for_code(currency), false)
						.filter(|n| n.unsigned_abs() <= amount.unsigned_abs())
						.ok_or(En.tax_transaction_sales_tax_error())?;
					Some(if amount < 0 { -n } else { n })
				} else {
					None
				};
				let change = LineTax {
					clear_tax_category_code: code.as_deref() == Some(""),
					tax_category_code: code.filter(|s| !s.is_empty()),
					business_use_percent: share,
					sales_tax_minor: tax,
				};
				let generation = session.generation();
				for (index, line) in lines.iter().enumerate() {
					if session.generation() != generation
						|| self.state.try_get_untracked().is_none()
					{
						return Err(En.tax_changed().into());
					}
					let id = line.id.clone().ok_or(En.tax_missing_row())?;
					let result = session
						.request(|client, token| {
							let id = id.clone();
							let change = change.clone();
							async move { client.set_line_tax(&token, &id, &change).await }
						})
						.await;
					if let Err(e) = result {
						let message = super::problem(&e, En.tax_category_sheet_error());
						return Err(if index == 0 {
							message.into()
						} else {
							format!("{} {message}", En.tax_partial(index as i64))
						});
					}
				}
			}
		}
		Ok(())
	}
}

fn options(
	items: &[Category],
	bulk: bool,
	selected: RwSignal<Option<String>>,
	query: &str,
) -> Element {
	let search = query.trim().to_lowercase();
	let mut view = View().class("w-full gap-2");
	let current = selected.get();
	let choose = |code: Option<String>, label: &str| {
		let active = current == code;
		calm_forms::choice(label, active).on_press(move || selected.set(code.clone()))
	};
	view = view.child(calm_forms::choice_group(
		En.tax_category_sheet_title(),
		bulk.then(|| choose(None, En.tax_keep()))
			.into_iter()
			.chain([choose(Some(String::new()), En.tax_category_none())]),
	));
	let mut found = false;
	for (kind, title) in [
		("income", En.tax_category_kind_income()),
		("expense", En.tax_category_kind_expense()),
		("disposalProceeds", En.tax_category_kind_disposal_proceeds()),
		("disposalCost", En.tax_category_kind_disposal_cost()),
		("relief", En.tax_category_kind_relief()),
		("taxPaid", En.tax_category_kind_tax_paid()),
		(
			"salesTaxCollected",
			En.tax_category_kind_sales_tax_collected(),
		),
		("salesTaxPaid", En.tax_category_kind_sales_tax_paid()),
		("outOfScope", En.tax_category_kind_out_of_scope()),
	] {
		let mut group = Vec::new();
		for item in items.iter().filter(|c| c.kind == kind) {
			let reference = item.report_reference.as_deref().unwrap_or_default();
			let label = category_label(&item.code, &item.label);
			if ![label, reference, &item.code]
				.iter()
				.any(|v| v.to_lowercase().contains(&search))
			{
				continue;
			}
			let code = item.code.clone();
			let active = current.as_ref() == Some(&code);
			let detail = [
				item.report_reference.as_deref(),
				item.description.as_deref(),
			]
			.into_iter()
			.flatten()
			.collect::<Vec<_>>()
			.join(" · ");
			group.push(
				calm_forms::choice_detail(label, &detail, active)
					.on_press(move || selected.set(Some(code.clone()))),
			);
		}
		if !group.is_empty() {
			found = true;
			view = view
				.child(calm::section_heading(title))
				.child(calm_forms::choice_group(title, group));
		}
	}
	view.children((!found).then(|| Text(En.tax_category_search_empty(query))))
}

fn form(editor: Editor, items: Vec<Category>) -> Element {
	let mut view = View().class("w-full gap-2");
	let search = crate::remember_keyed(&editor.key, String::new);
	let line = match &editor.target {
		Target::Lines(lines, currency) if lines.len() == 1 => Some((&lines[0], currency)),
		_ => None,
	};
	let business = crate::remember_keyed(&editor.key, || {
		line.map(|(line, _)| {
			line.business_use_percent
				.unwrap_or(100)
				.clamp(0, 100)
				.to_string()
		})
		.unwrap_or_default()
	});
	let sales = crate::remember_keyed(&editor.key, || {
		line.and_then(|(line, currency)| {
			line.sales_tax_minor.map(|n| {
				format_minor_units(n.saturating_abs(), currency_decimals_for_code(currency))
			})
		})
		.unwrap_or_default()
	});
	let initial = match &editor.target {
		Target::Envelope(_, code) => Some(code.clone().unwrap_or_default()),
		Target::Lines(..) => {
			line.map(|(line, _)| line.tax_category_code.clone().unwrap_or_default())
		}
	};
	let bulk = initial.is_none();
	let selected = crate::remember_keyed(&editor.key, || initial);
	view = view
		.child(Text(En.tax_category_sheet_search()))
		.child(sketch_input(
			TextInput()
				.aria_label(En.tax_category_sheet_search())
				.bind_value(move || search.get())
				.on_change(move |v| search.set(v.to_owned())),
		))
		.child(ScrollView().class("w-full h-52").child(For(
			move || vec![(search.get(), selected.get())],
			Clone::clone,
			move |(q, _)| options(&items, bulk, selected, &q),
		)));
	if let Target::Lines(lines, currency) = &editor.target {
		view = view
			.children(bulk.then(|| Text(En.tax_bulk_hint())))
			.child(Text(move || {
				format!(
					"{} · {}",
					En.tax_transaction_business_use(),
					En.tax_transaction_business_use_value(&business.get())
				)
			}))
			.child(Show(
				|| true,
				move || {
					let text = business.get();
					NumberField::of(&"tax-business-use", Kind::count(), &text, move |text| {
						business.set(text)
					})
					.field(
						En.tax_transaction_business_use(),
						NumberLook::plain(31),
						&text,
						"",
						None,
						None,
					)
				},
			));
		if lines.len() == 1 {
			let kind = Kind::money(currency, Sign::Unsigned);
			view = view
				.child(Text(format!(
					"{} · {currency}",
					En.tax_transaction_sales_tax()
				)))
				.child(Show(
					|| true,
					move || {
						let text = sales.get();
						NumberField::of(&"tax-sales-tax", kind.clone(), &text, move |text| {
							sales.set(text)
						})
						.field(
							En.tax_transaction_sales_tax(),
							NumberLook::plain(33),
							&text,
							"",
							None,
							None,
						)
					},
				));
		}
	}
	let error = crate::remember_keyed(&editor.key, String::new);
	let pending = editor.pending;
	view.child(Status(move || error.get()).class("w-full text-sm"))
		.child(
			SketchPrimary(En.tax_category_sheet_save()).on_press(move || {
				if pending.get_untracked() {
					return;
				}
				pending.set(true);
				error.set(String::new());
				let editor = editor.clone();
				let choice = selected.get_untracked();
				let code = match editor.target {
					Target::Envelope(..) => choice.filter(|c| !c.is_empty()),
					_ => choice,
				};
				let share = business.get_untracked();
				let amount = sales.get_untracked();
				tasks::spawn(async move {
					let result = editor.save(code.clone(), share, amount).await;
					if pending.try_get_untracked().is_none() {
						return;
					}
					pending.set(false);
					match result {
						Ok(()) => {
							editor.state.set(State::Closed);
							(editor.done)(code);
						}
						Err(message) => error.set(message),
					}
				});
			}),
		)
}

pub(crate) fn control(
	session: &Session,
	nav: &Navigation,
	id: &str,
	target: Target,
	done: impl Fn(Option<String>) + Send + Sync + 'static,
) -> Element {
	let mut key = vec![id.to_owned()];
	match &target {
		Target::Envelope(envelope, _) => key.push(envelope.clone()),
		Target::Lines(lines, _) => key.extend(lines.iter().filter_map(|line| line.id.clone())),
	}
	let state = crate::remember_keyed(&key, || State::Closed);
	let pending = crate::remember_keyed(&key, || false);
	let editor = Editor {
		key,
		session: session.clone(),
		id: id.to_owned(),
		target,
		state,
		pending,
		done: Arc::new(done),
	};
	let nav = nav.clone();
	For(
		move || vec![state.get()],
		std::mem::discriminant,
		move |phase| {
			let action = editor.clone();
			let nav = nav.clone();
			let id = editor.id.clone();
			if matches!(phase, State::Closed) {
				return calm::action(En.tax_category_sheet_title()).on_press(move || action.load());
			}
			View()
				.class("w-full gap-2")
				.child(For(
					move || vec![pending.get() || matches!(state.get(), State::Loading)],
					|v| *v,
					move |busy| {
						if busy {
							View()
						} else {
							calm::action(En.tax_cancel()).on_press(move || state.set(State::Closed))
						}
					},
				))
				.child(match phase {
					State::Loading | State::Closed => calm::status(En.tax_category_sheet_loading()),
					State::Problem(reason)
						if reason == En.tax_books_only()
							|| reason == En.tax_no_envelope()
							|| reason == En.tax_archived() =>
					{
						Text(reason)
					}
					State::Problem(reason) => calm::error_retry(reason, move || action.load()),
					State::Setup => View().child(Text(En.tax_category_sheet_empty())).child(
						calm::action(En.tax_setup_title()).on_press(move || {
							nav.navigate(TaxProfile {
								entity_id: id.clone(),
							})
						}),
					),
					State::Ready(items) => form(action, items),
				})
		},
	)
}
pub(super) fn category_label<'a>(code: &str, fallback: &'a str) -> &'a str {
	match code {
		"universal.income.employment" => En.tax_universal_category_income_employment(),
		"universal.income.self_employment" => En.tax_universal_category_income_self_employment(),
		"universal.income.interest" => En.tax_universal_category_income_interest(),
		"universal.income.dividends" => En.tax_universal_category_income_dividends(),
		"universal.income.rent" => En.tax_universal_category_income_rent(),
		"universal.income.pension" => En.tax_universal_category_income_pension(),
		"universal.income.capital_gains_proceeds" => {
			En.tax_universal_category_income_capital_gains_proceeds()
		}
		"universal.income.capital_gains_cost" => {
			En.tax_universal_category_income_capital_gains_cost()
		}
		"universal.income.digital_asset_proceeds" => {
			En.tax_universal_category_income_digital_asset_proceeds()
		}
		"universal.income.digital_asset_cost" => {
			En.tax_universal_category_income_digital_asset_cost()
		}
		"universal.income.digital_asset_income" => {
			En.tax_universal_category_income_digital_asset_income()
		}
		"universal.income.other" => En.tax_universal_category_income_other(),
		"universal.expense.cost_of_goods" => En.tax_universal_category_expense_cost_of_goods(),
		"universal.expense.office" => En.tax_universal_category_expense_office(),
		"universal.expense.rent" => En.tax_universal_category_expense_rent(),
		"universal.expense.utilities" => En.tax_universal_category_expense_utilities(),
		"universal.expense.phone_and_internet" => {
			En.tax_universal_category_expense_phone_and_internet()
		}
		"universal.expense.software" => En.tax_universal_category_expense_software(),
		"universal.expense.travel" => En.tax_universal_category_expense_travel(),
		"universal.expense.vehicle" => En.tax_universal_category_expense_vehicle(),
		"universal.expense.meals" => En.tax_universal_category_expense_meals(),
		"universal.expense.professional_fees" => {
			En.tax_universal_category_expense_professional_fees()
		}
		"universal.expense.insurance" => En.tax_universal_category_expense_insurance(),
		"universal.expense.equipment" => En.tax_universal_category_expense_equipment(),
		"universal.expense.wages" => En.tax_universal_category_expense_wages(),
		"universal.expense.bank_fees" => En.tax_universal_category_expense_bank_fees(),
		"universal.expense.marketing" => En.tax_universal_category_expense_marketing(),
		"universal.expense.training" => En.tax_universal_category_expense_training(),
		"universal.expense.other" => En.tax_universal_category_expense_other(),
		"universal.relief.pension" => En.tax_universal_category_relief_pension(),
		"universal.relief.charitable" => En.tax_universal_category_relief_charitable(),
		"universal.relief.medical" => En.tax_universal_category_relief_medical(),
		"universal.relief.education" => En.tax_universal_category_relief_education(),
		"universal.relief.childcare" => En.tax_universal_category_relief_childcare(),
		"universal.relief.mortgage_interest" => {
			En.tax_universal_category_relief_mortgage_interest()
		}
		"universal.relief.social_contributions" => {
			En.tax_universal_category_relief_social_contributions()
		}
		"universal.tax.income_tax_withheld" => En.tax_universal_category_tax_income_tax_withheld(),
		"universal.tax.instalments" => En.tax_universal_category_tax_instalments(),
		"universal.tax.sales_tax_paid" => En.tax_universal_category_tax_sales_tax_paid(),
		"universal.tax.sales_tax_collected" => En.tax_universal_category_tax_sales_tax_collected(),
		"universal.out_of_scope.transfers" => En.tax_universal_category_out_of_scope_transfers(),
		"universal.out_of_scope.loans" => En.tax_universal_category_out_of_scope_loans(),
		"universal.out_of_scope.gifts_received" => {
			En.tax_universal_category_out_of_scope_gifts_received()
		}
		"universal.out_of_scope.owner_capital_and_drawings" => {
			En.tax_universal_category_out_of_scope_owner_capital_and_drawings()
		}
		_ => fallback,
	}
}
