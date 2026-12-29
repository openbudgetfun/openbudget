//! Manual value history is separate from both transactions and watched wallets.
use chrono::NaiveDate;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::Account;
use openbudget_api::FxQuoteView;
use openbudget_messages::En;
use openbudget_messages::Messages;
use openbudget_money::convert_minor_units;
use openbudget_money::currency_decimals_for_code;

use super::Context;
use super::account;
use super::table;
use crate::components::number_field::Kind;
use crate::components::number_field::NumberField;
use crate::components::number_field;
use crate::components::sketch::NumberLook;
use openbudget_money::Sign;
use crate::components::balances::named_amount;
use crate::components::budget_picker::worth::Read;
use crate::components::budget_picker::worth::read;
use crate::components::budget_picker::worth::summary;
use crate::components::calendar;
use crate::components::calm;
use crate::components::calm::Unavailable;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::components::sketch::SketchPrimary;
use crate::remember_keyed;
use crate::routes::Accounts;
use crate::services::tasks;

pub(super) fn today(ctx: &Context) -> Option<NaiveDate> {
	let entity = ctx.session.budget_entity(&ctx.route.entity_id);
	crate::services::entity_today(entity.as_ref().map_or("UTC", |e| &e.time_zone))
}

fn equivalent(quote: &FxQuoteView, code: &str, base: &str, minor: i64) -> Option<String> {
	if quote.from_currency_code != code || quote.to_currency_code != base {
		return None;
	}
	let amount = convert_minor_units(
		minor,
		&quote.rate,
		currency_decimals_for_code(code),
		currency_decimals_for_code(base),
	)?;
	let mut line = format!(
		"≈ {} · 1 {code} = {} {base} · {}",
		named_amount(amount, base),
		quote.rate,
		quote.rate_date.get(..10).unwrap_or(&quote.rate_date)
	);
	if quote.is_stale {
		line.push_str(&format!(" · {}", En.worth_old()));
	}
	Some(line)
}

pub(super) fn preview(ctx: &Context, code: &str, minor: i64, date: String) -> Option<Element> {
	let base = ctx
		.session
		.budget_entity(&ctx.route.entity_id)?
		.base_currency_code;
	if base == code || openbudget_money::currency_for_code(code).is_none() {
		return None;
	}
	let from = code.to_owned();
	let to = base.clone();
	let (state, retry) = read(
		("quote", code, &base, date.clone()),
		&ctx.session,
		async move |client, token| client.fx_quote(&token, &from, &to, &date).await,
	);
	let quote = match state {
		Read::Loading => Text(En.tracking_quote_busy()),
		Read::Ready(q) => Text(
			equivalent(&q, code, &base, minor).unwrap_or_else(|| En.tracking_quote_error().into()),
		),
		Read::Failed => {
			calm::error_retry(En.tracking_quote_error(), move || retry.update(|n| *n += 1))
		}
	};
	Some(
		View()
			.class("gap-1")
			.child(quote)
			.children((minor != 0).then(|| Text(En.tracking_quote_preview()).role(Role::Alert))),
	)
}

pub(super) fn loan(account: &Account) -> Option<Element> {
	matches!(account.kind.as_str(), "loan" | "mortgage").then(|| {
		View()
			.class("gap-1")
			.child(calm::section_heading(En.tracking_loan_title()))
			.child(Text(format!(
				"{} · {}",
				En.worth_current(),
				named_amount(account.balance_minor, &account.currency_code)
			)))
			.child(Text(En.tracking_terms()).class("text-sm"))
	})
}

fn scoped(
	ctx: &Context,
	accounts: &[Account],
) -> Option<(Read<openbudget_api::NetWorthView>, RwSignal<u32>)> {
	let entity = ctx.session.budget_entity(&ctx.route.entity_id)?;
	let code = entity.base_currency_code;
	let ids = [ctx.route.entity_id.clone()];
	let balances: Vec<_> = accounts
		.iter()
		.map(|a| (&a.id, a.balance_minor, &a.closed_at))
		.collect();
	Some(read(
		("account-worth", ids.clone(), code.clone(), balances),
		&ctx.session,
		async move |client, token| {
			client
				.report_net_worth(&token, Some(&ids), Some(&code), None)
				.await
		},
	))
}

pub(super) fn detail(ctx: &Context, account: &Account) -> Option<Element> {
	if !crate::components::budget_picker::reads_worth()
		|| account.closed_at.is_some()
		|| account.currency_code
			== ctx
				.session
				.budget_entity(&ctx.route.entity_id)?
				.base_currency_code
	{
		return None;
	}
	let id = account.id.as_deref()?;
	let (state, retry) = scoped(ctx, std::slice::from_ref(account))?;
	Some(match state {
		Read::Loading => Text(En.tracking_quote_busy()),
		Read::Failed => calm::error_retry(En.worth_error(), move || retry.update(|n| *n += 1)),
		Read::Ready(view) => {
			let amount = view
				.accounts
				.iter()
				.find(|row| {
					row.account_id == id
						&& row.entity_id == ctx.route.entity_id
						&& row.currency_code == account.currency_code
				})
				.and_then(|row| row.converted_minor);
			let stale = view
				.currencies
				.iter()
				.any(|row| row.currency_code == account.currency_code && row.is_stale);
			match amount {
				Some(value) => Text(format!(
					"≈ {}{}",
					named_amount(value, &view.currency_code),
					if stale {
						format!(" · {}", En.worth_old())
					} else {
						String::new()
					}
				)),
				None => Text(format!(
					"{} · {}",
					En.worth_missing(),
					account.currency_code
				)),
			}
		}
	})
}

pub(super) fn overview(ctx: &Context, accounts: &[Account]) -> Option<Element> {
	if !crate::components::budget_picker::reads_worth() || accounts.is_empty() {
		return None;
	}
	let (state, retry) = scoped(ctx, accounts)?;
	Some(match state {
		Read::Loading => Text(En.worth_loading()),
		Read::Failed => calm::error_retry(En.worth_error(), move || retry.update(|n| *n += 1)),
		Read::Ready(view) => {
			// With every account on budget in the budget's currency, net
			// worth is the "In your budget" figure above: say it once.
			let same = view.is_complete
				&& !view.has_stale_rates
				&& view.accounts.iter().all(|row| {
					row.currency_code == view.currency_code
						&& accounts
							.iter()
							.any(|account| account.id.as_deref() == Some(row.account_id.as_str()) && account.on_budget)
				});
			if same {
				return None;
			}
			let mut card = summary(&view, En.worth_title());
			for liability in [false, true] {
				let rows = view
					.accounts
					.iter()
					.filter(|row| row.is_liability == liability);
				let mut group = View().class("gap-1");
				for row in rows {
					let mut label = format!(
						"{} · {}",
						row.name,
						named_amount(row.balance_minor, &row.currency_code)
					);
					if row.currency_code != view.currency_code {
						let value = row
							.converted_minor
							.map(|n| named_amount(n, &view.currency_code))
							.unwrap_or_else(|| En.worth_missing().into());
						label.push_str(&format!(" · {value}"));
					}
					let nav = ctx.navigation.clone();
					let target =
						Accounts::for_account(&ctx.route.entity_id, Some(row.account_id.clone()));
					group = group.child(
						Pressable(label.clone())
							.class("min-h-11 flex-row items-center gap-2 rounded-lg px-1")
							.class(crate::theme::HOVER_BG_MIST)
							.child(Text(label).class("min-w-0 flex-1 text-base"))
							.child(calm::chevron())
							.on_press(move || nav.navigate(target.clone())),
					);
				}
				if !group.children.is_empty() {
					card = card
						.child(
							Text(if liability {
								En.worth_debts()
							} else {
								En.worth_assets()
							})
							.class("text-base font-semibold"),
						)
						.child(group);
				}
			}
			crate::components::sketch::long_sticker(
				crate::theme::SKY,
				74,
				card.class("px-4 py-3"),
			)
		}
	})
}

#[derive(Clone)]
enum Change {
	Add {
		account: String,
		date: String,
		minor: i64,
	},
	Delete(String),
}

#[derive(Clone, Copy)]
struct Editor {
	busy: RwSignal<bool>,
	failed: RwSignal<bool>,
	amount: RwSignal<String>,
	confirm: RwSignal<Option<String>>,
	reload: RwSignal<u32>,
}

impl Editor {
	fn save(self, ctx: &Context, change: Change) {
		if self.busy.get_untracked() {
			return;
		}
		self.busy.set(true);
		self.failed.set(false);
		let ctx = ctx.clone();
		tasks::spawn(async move {
			let generation = ctx.session.generation();
			let result = ctx
				.session
				.request_once(generation, |client, token| async move {
					match change {
						Change::Add {
							account,
							date,
							minor,
						} => client
							.set_valuation(&token, &account, &date, minor, None)
							.await
							.map(|_| ()),
						Change::Delete(id) => client.delete_valuation(&token, &id).await,
					}
				})
				.await;
			if ctx.session.generation() != generation {
				return;
			}
			let _ = self.busy.try_set(false);
			if result.is_err() {
				let _ = self.failed.try_set(true);
				return;
			}
			let _ = self.amount.try_set(String::new());
			let _ = self.confirm.try_set(None);
			let _ = self.reload.try_update(|n| *n += 1);
			ctx.accounts.refresh(&ctx.session, &ctx.route.entity_id);
		});
	}
}

fn value(
	code: &str,
	text: &str,
	day: Option<NaiveDate>,
	today: Option<NaiveDate>,
) -> Option<(String, i64)> {
	let day = day?;
	if day < NaiveDate::from_ymd_opt(2000, 1, 1)? || day > today? {
		return None;
	}
	let minor = number_field::amount(text, currency_decimals_for_code(code), true)
		.filter(|v| v.unsigned_abs() <= openbudget_money::MAX_SAFE_MINOR as u64)?;
	Some((table::wire_day(day), minor))
}

pub(super) fn page(ctx: &Context, account: &Account, id: &str) -> Element {
	let key = (ctx.session.generation(), id);
	let code = &account.currency_code;
	let writable = account.closed_at.is_none()
		&& ctx
			.session
			.budget_entity(&ctx.route.entity_id)
			.is_none_or(|e| e.archived_at.is_none());
	let account_id = id.to_owned();
	let (state, reload) = read(("history", id), &ctx.session, async move |client, token| {
		client.list_valuations(&token, &account_id).await
	});
	let editor = Editor {
		busy: remember_keyed(&key, || false),
		failed: remember_keyed(&key, || false),
		amount: remember_keyed(&key, String::new),
		confirm: remember_keyed(&key, || None),
		reload,
	};
	let day = remember_keyed(&key, || today(ctx));
	let picker = calendar::DatePicker::new(&key);
	let nav = ctx.navigation.clone();
	let parent = Accounts::new(&ctx.route.entity_id);
	let settings = ctx.route.clone().with_sheet("account");
	let more = ctx.navigation.clone();
	let mut panel = View()
		.class("w-full gap-3 px-4 py-3 min-[600px]:px-6")
		.child(
			calm::back_action(En.tracking_list())
				.on_press(move || crate::navigation::return_to(&nav, parent.clone())),
		)
		.child(
			View()
				.class("flex-row items-center justify-between")
				.child(calm::title_in(&account.name, crate::theme::MINT))
				.child(
					ledger_layout::icon_button(En.tracking_settings(), Icon::More)
						.on_press(move || more.navigate(settings.clone())),
				),
		)
		.child(
			Text(named_amount(account.balance_minor, code))
				.class(crate::theme::FIGURES)
				.class("text-3xl"),
		)
		.children(
			account
				.closed_at
				.is_some()
				.then(|| Text(En.tracking_closed_badge())),
		)
		.children(detail(ctx, account))
		.children(loan(account))
		.child(calm::section_heading(En.tracking_history()));
	let busy = editor.busy.get().then_some(En.tracking_busy());
	if writable {
		let text = editor.amount.get();
		let parsed = value(code, &text, day.get(), today(ctx));
		let target = ctx.clone();
		let id = id.to_owned();
		panel = panel
			.child(
				NumberField::of(
					&(&key, "valuation"),
					Kind::money(code, Sign::Signed),
					&text,
					move |text| editor.amount.set(text),
				)
				.field(
					En.tracking_value_label(),
					NumberLook::plain(23),
					&text,
					code,
					busy,
					None,
				),
			)
			.child(calm_forms::required_date_picker(
				picker,
				En.tracking_value_date(),
				day.get(),
			))
			.children((parsed.is_none() && !text.is_empty()).then(|| Text(En.tracking_invalid())))
			.child(
				SketchPrimary(En.tracking_add())
					.enabled(parsed.is_some() && busy.is_none())
					.on_press(move || {
						if let Some((date, minor)) = &parsed {
							editor.save(
								&target,
								Change::Add {
									account: id.clone(),
									date: date.clone(),
									minor: *minor,
								},
							)
						}
					}),
			);
	}
	if editor.failed.get() {
		panel = panel.child(Text(En.tracking_write_error()).role(Role::Alert))
	}
	match state {
		Read::Loading => panel = panel.child(Text(En.tracking_read())),
		Read::Failed => {
			panel = panel.child(calm::error_retry(En.tracking_read_error(), move || {
				reload.update(|n| *n += 1)
			}))
		}
		Read::Ready(rows) => {
			if rows.is_empty() {
				panel = panel.child(Text(En.tracking_empty()))
			}
			// The newest valuation is the balance; say so while the two differ.
			if rows.first().map_or(0, |r| r.value_minor) != account.balance_minor {
				panel = panel.child(
					Text(if rows.is_empty() {
						En.tracking_opening()
					} else {
						En.tracking_cache()
					})
					.role(Role::Alert),
				);
			}
			for (index, row) in rows.iter().enumerate() {
				let mut item = View()
					.class("gap-1")
					.child(
						Text(format!(
							"{} · {}",
							row.valuation_date.get(..10).unwrap_or(&row.valuation_date),
							named_amount(row.value_minor, code)
						))
						.class("text-base font-semibold"),
					)
					.children(row.note.clone().map(Text))
					.children(
						rows.get(index + 1)
							.and_then(|prior| row.value_minor.checked_sub(prior.value_minor))
							.map(|delta| Text(format!("Δ {}", named_amount(delta, code)))),
					);
				if writable {
					let id = row.id.clone();
					if editor.confirm.get().as_ref() == Some(&id) {
						let target = ctx.clone();
						item = item
							.child(Text(En.tracking_remove_confirm()))
							.child(
								calm::action(En.tracking_keep())
									.unavailable(busy)
									.on_press(move || editor.confirm.set(None)),
							)
							.child(
								calm::action(En.tracking_confirm())
									.unavailable(busy)
									.on_press(move || {
										editor.save(&target, Change::Delete(id.clone()))
									}),
							);
					} else {
						item = item.child(
							calm::action(En.tracking_remove())
								.unavailable(busy)
								.on_press(move || editor.confirm.set(Some(id.clone()))),
						);
					}
				}
				panel = panel.child(item);
			}
		}
	}
	let modal = if ctx.route.sheet.as_deref() == Some("account") {
		Some(account::sheet(ctx, Some(account)))
	} else {
		picker
			.render_optional(En.tracking_value_date(), day.get(), move |d| {
				day.set(Some(d))
			})
			.map(|content| {
				#[cfg(any(test, all(target_arch = "wasm32", feature = "native")))]
				crate::navigation::on_system_back(move || picker.dismiss());
				ledger_layout::sheet(
					En.tracking_value_date(),
					"valuation-calendar",
					ledger_layout::Form::Fit,
					ledger_layout::pane(content),
					move || {
						picker.dismiss();
					},
				)
			})
	};
	View()
		.class("min-h-0 flex-1")
		.child(ScrollView().class("min-h-0 flex-1").child(panel))
		.children(modal)
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn valuations_enforce_currency_precision_civil_dates_and_safe_minor_limits() {
		let now = NaiveDate::from_ymd_opt(2026, 9, 15);
		assert_eq!(value("KWD", "1.235", now, now).unwrap().1, 1235);
		assert_eq!(
			value("GBP", "-90071992547409.91", now, now).unwrap().1,
			-openbudget_money::MAX_SAFE_MINOR
		);
		assert!(value("GBP", "90071992547409.92", now, now).is_none());
		assert!(value("JPY", "1.1", now, now).is_none());
		assert!(value("GBP", "1", NaiveDate::from_ymd_opt(1999, 12, 31), now).is_none());
		assert!(value("GBP", "1", NaiveDate::from_ymd_opt(2026, 9, 16), now).is_none());
		assert!(value("GBP", "1", now, None).is_none());
	}
}
