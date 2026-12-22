//! How the register is shown: its sort, its date range, a flag colour,
//! whether reconciled rows show, the flags on rows, and the CSV of the
//! rows on screen.

use chrono::NaiveDate;
use leptoskit::native::FocusRequest;
use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::ink::tone_class;
use openbudget_api::TransactionFlag;
use openbudget_api::TransactionQuery;
use openbudget_api::TransactionStatus;
use openbudget_api::TransactionView;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::table;
use super::table::Ledger;
use crate::components::calm;
use crate::components::calm_forms;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::theme::*;

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(super) enum Sort {
	#[default]
	DateDesc,
	DateAsc,
	AmountDesc,
	AmountAsc,
	Description,
}

impl Sort {
	const ALL: [Self; 5] = [
		Self::DateDesc,
		Self::DateAsc,
		Self::AmountDesc,
		Self::AmountAsc,
		Self::Description,
	];

	fn label(self) -> &'static str {
		match self {
			Self::DateDesc => En.register_sort_date_desc(),
			Self::DateAsc => En.register_sort_date_asc(),
			Self::AmountDesc => En.register_sort_amount_desc(),
			Self::AmountAsc => En.register_sort_amount_asc(),
			Self::Description => En.register_sort_description(),
		}
	}

	/// Whether rows run by date, so the day headings still group them.
	pub(super) fn by_date(self) -> bool {
		matches!(self, Self::DateDesc | Self::DateAsc)
	}
}

/// The view options of one account's register, kept while the app is open.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(super) struct ViewOptions {
	pub(super) sort: Sort,
	pub(super) from: String,
	pub(super) to: String,
	pub(super) flag: Option<TransactionFlag>,
	pub(super) hide_reconciled: bool,
}

/// A date range as typed: either end may be left empty.
type Range = (Option<NaiveDate>, Option<NaiveDate>);

impl ViewOptions {
	/// The range typed, or `None` when a date is not a YYYY-MM-DD day or
	/// From comes after To.
	pub(super) fn range(&self) -> Option<Range> {
		let day = |text: &str| -> Option<Option<NaiveDate>> {
			let text = text.trim();
			if text.is_empty() {
				return Some(None);
			}
			(text.len() == 10)
				.then(|| table::date(text))
				.flatten()
				.map(Some)
		};
		let (from, to) = (day(&self.from)?, day(&self.to)?);
		if let (Some(from), Some(to)) = (from, to)
			&& from > to
		{
			return None;
		}
		Some((from, to))
	}

	/// The range that applies: an invalid one is ignored until it is fixed.
	fn applied(&self) -> Range {
		self.range().unwrap_or_default()
	}

	/// Whether anything here leaves rows out of the list.
	pub(super) fn narrows(&self) -> bool {
		let (from, to) = self.applied();
		from.is_some() || to.is_some() || self.flag.is_some() || self.hide_reconciled
	}

	/// What the loaded page depends on, so a change reads it again.
	pub(super) fn key(&self) -> String {
		format!(
			"{:?}|{:?}|{}",
			self.applied(),
			self.flag,
			self.hide_reconciled
		)
	}

	/// Narrows the server's read to the range.
	pub(super) fn narrow(&self, query: &mut TransactionQuery) {
		let (from, to) = self.applied();
		if let Some(from) = from {
			query.from_date = Some(table::wire_day(from));
		}
		if let Some(to) = to {
			query.to_date = Some(table::wire_day(to));
		}
	}

	pub(super) fn keeps(&self, row: &TransactionView) -> bool {
		if self.hide_reconciled && row.transaction.status == Some(TransactionStatus::Reconciled) {
			return false;
		}
		self.flag
			.is_none_or(|flag| row.transaction.flag == Some(flag))
	}
}

pub(super) fn sort_rows(rows: &mut [TransactionView], sort: Sort) {
	match sort {
		// The server returns rows newest first.
		Sort::DateDesc => {}
		Sort::DateAsc => {
			rows.sort_by(|a, b| {
				(&a.transaction.date, &a.transaction.id)
					.cmp(&(&b.transaction.date, &b.transaction.id))
			})
		}
		Sort::AmountDesc => {
			rows.sort_by_key(|row| std::cmp::Reverse(row.transaction.amount_minor.unsigned_abs()))
		}
		Sort::AmountAsc => rows.sort_by_key(|row| row.transaction.amount_minor.unsigned_abs()),
		Sort::Description => rows.sort_by_cached_key(|row| table::title(row).to_lowercase()),
	}
}

pub(super) const FLAGS: [TransactionFlag; 6] = [
	TransactionFlag::Red,
	TransactionFlag::Orange,
	TransactionFlag::Yellow,
	TransactionFlag::Green,
	TransactionFlag::Blue,
	TransactionFlag::Purple,
];

pub(super) fn flag_label(flag: TransactionFlag) -> &'static str {
	match flag {
		TransactionFlag::Red => En.register_flag_red(),
		TransactionFlag::Orange => En.register_flag_orange(),
		TransactionFlag::Yellow => En.register_flag_yellow(),
		TransactionFlag::Green => En.register_flag_green(),
		TransactionFlag::Blue => En.register_flag_blue(),
		TransactionFlag::Purple => En.register_flag_purple(),
	}
}

fn flag_hue(flag: TransactionFlag) -> Hue {
	match flag {
		TransactionFlag::Red => CORAL,
		TransactionFlag::Orange => ORANGE,
		TransactionFlag::Yellow => SUN,
		TransactionFlag::Green => MINT,
		TransactionFlag::Blue => SKY,
		TransactionFlag::Purple => GRAPE,
	}
}

/// The dot a flagged row wears. Its colour is also said in words, in the
/// row's label and in the details, so colour is never the only sign.
pub(super) fn flag_mark(flag: TransactionFlag) -> Element {
	View()
		.aria_hidden(true)
		.test_id("register-flag")
		.class("size-2.5 shrink-0 rounded-[5px]")
		.class(tone_class("bg", flag_hue(flag).fill))
}

/// A chip for one flag colour, with its dot.
pub(super) fn flag_chip(flag: TransactionFlag, selected: bool) -> Element {
	let label = flag_label(flag);
	ledger_layout::chip(
		label,
		En.register_flag_named(label),
		selected,
		Some(flag_mark(flag).test_id("register-flag-swatch")),
	)
}

/// A flag colour as a round swatch with no word, for one row of all six in
/// the detail panel: the chosen one ringed in ballpoint.
pub(super) fn flag_dot(flag: TransactionFlag, selected: bool) -> Element {
	let label = flag_label(flag);
	Pressable(En.register_flag_named(label))
		.aria_pressed(selected)
		.class("size-11 shrink-0 items-center justify-center rounded-lg min-[900px]:size-9")
		.class(crate::theme::HOVER_BG_MIST)
		.child(
			View()
				.aria_hidden(true)
				.class("size-7 items-center justify-center rounded-md border-2")
				.class(tone_class("border", if selected { BALLPOINT } else { TRANSPARENT }))
				.child(
					View()
						.test_id("register-flag-swatch")
						.class("size-4 rounded-[8px]")
						.class(tone_class("bg", flag_hue(flag).fill)),
				),
		)
}

/// The rows as CSV: the earlier app's columns, newest first as shown, and
/// each amount as an exact decimal in the account's currency, written
/// from its minor units.
pub(super) fn csv(rows: &[TransactionView]) -> String {
	if crate::services::display::get().money.hidden {
		return String::new();
	}
	let mut out = String::from("Date,Description,Amount,Memo,Status\n");
	for row in rows {
		let transaction = &row.transaction;
		let date = table::date(&transaction.date)
			.map_or_else(|| transaction.date.clone(), |day| day.to_string());
		let amount = openbudget_money::format_minor_units(
			transaction.amount_minor,
			openbudget_money::currency_decimals_for_code(&row.account_currency_code),
		);
		let status = match transaction.status.unwrap_or(TransactionStatus::Uncleared) {
			TransactionStatus::Uncleared => "uncleared",
			TransactionStatus::Cleared => "cleared",
			TransactionStatus::Reconciled => "reconciled",
		};
		let fields = [
			date,
			table::title(row),
			amount,
			transaction.memo.clone().unwrap_or_default(),
			status.to_owned(),
		];
		let line: Vec<_> = fields.iter().map(|field| escape(field)).collect();
		out.push_str(&line.join(","));
		out.push('\n');
	}
	out
}

fn escape(field: &str) -> String {
	// A leading formula character is kept as text when a spreadsheet opens
	// the file.
	let field = if field.starts_with(['=', '+', '@'])
		|| field.starts_with('-') && field.parse::<f64>().is_err()
	{
		format!("'{field}")
	} else {
		field.to_owned()
	};
	if field.contains([',', '"', '\n', '\r']) {
		format!("\"{}\"", field.replace('"', "\"\""))
	} else {
		field
	}
}

/// Hands the CSV to the browser as a download. Native hosts and tests
/// show it instead, to be selected and copied.
#[cfg(all(target_arch = "wasm32", feature = "web"))]
fn download(name: &str, text: &str) -> bool {
	use wasm_bindgen::JsCast;

	let Some(document) = web_sys::window().and_then(|window| window.document()) else {
		return false;
	};
	let parts = js_sys::Array::new();
	parts.push(&wasm_bindgen::JsValue::from_str(text));
	let options = web_sys::BlobPropertyBag::new();
	options.set_type("text/csv;charset=utf-8");
	let Ok(blob) = web_sys::Blob::new_with_str_sequence_and_options(&parts, &options) else {
		return false;
	};
	let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else {
		return false;
	};
	let saved = document
		.create_element("a")
		.ok()
		.and_then(|link| {
			link.set_attribute("href", &url).ok()?;
			link.set_attribute("download", name).ok()?;
			link.dyn_into::<web_sys::HtmlElement>().ok()
		})
		.map(|link| link.click())
		.is_some();
	let _ = web_sys::Url::revoke_object_url(&url);
	saved
}

#[cfg(not(all(target_arch = "wasm32", feature = "web")))]
fn download(_name: &str, _text: &str) -> bool {
	false
}

impl Ledger {
	/// The rows on screen, in the chosen order.
	pub(super) fn visible(&self) -> std::sync::Arc<Vec<TransactionView>> {
		let mut rows = self.optimistic(self.rows());
		let sort = self.options().sort;
		if sort != Sort::DateDesc {
			sort_rows(std::sync::Arc::make_mut(&mut rows).as_mut_slice(), sort);
		}
		rows
	}

	fn export(&self) {
		if crate::services::display::get().money.hidden {
			self.ctx
				.memory
				.update(|state| state.announce(En.prefs_export().to_owned()));
			return;
		}
		let rows = self.visible();
		if rows.is_empty() {
			self.ctx
				.memory
				.update(|state| state.announce(En.register_export_empty().to_owned()));
			return;
		}
		let text = csv(&rows);
		let name = format!(
			"{}-transactions.csv",
			self.account
				.name
				.chars()
				.map(|char| if char.is_alphanumeric() { char } else { '-' })
				.collect::<String>()
		);
		if download(&name, &text) {
			self.ctx
				.memory
				.update(|state| state.announce(En.register_export_done(rows.len() as i64)));
		} else {
			self.exported.set(Some(text));
		}
	}

	/// "Sort and filter", which opens the options in a sheet.
	pub(super) fn view_options(&self) -> Element {
		let ledger = self.clone();
		let focus = FocusRequest::new();
		calm::action(En.register_view_options())
			.test_id("register-view-options")
			.class("self-start")
			.focus_on(focus)
			.on_press(move || {
				ledger
					.ctx
					.open_sheet(ledger.ctx.route.clone().with_sheet("view"), focus)
			})
	}

	/// The sort, date range, flag colour and reconciled rows, and the CSV of
	/// the rows they leave on screen.
	pub(super) fn view_sheet(&self) -> Element {
		let options = self.options();
		let view = self.view;
		let close = self.ctx.clone();
		let back = self.ctx.clone();
		let sorts = Sort::ALL.map(|sort| {
			calm_forms::choice(sort.label(), options.sort == sort)
				.on_press(move || view.update(|view| view.sort = sort))
		});
		let date = |label: &'static str, value: String, set: fn(&mut ViewOptions, String)| {
			super::entry::labeled(
				label,
				TextInput()
					.aria_label(label)
					.class("min-h-11 w-36 rounded-lg border px-3")
					.class(BORDER_CONTROL)
					.placeholder("YYYY-MM-DD")
					.value(value)
					.on_change(move |text| {
						let text = text.to_owned();
						view.update(|view| set(view, text));
					}),
			)
		};
		let flags = View()
			.class("flex-row flex-wrap gap-x-2 gap-y-1.5")
			.role(Role::Group)
			.aria_label(En.register_flag_colour())
			.child(
				ledger_layout::chip(
					En.register_flag_any(),
					En.register_flag_any().to_owned(),
					options.flag.is_none(),
					None,
				)
				.on_press(move || view.update(|view| view.flag = None)),
			)
			.children(FLAGS.map(|flag| {
				flag_chip(flag, options.flag == Some(flag))
					.on_press(move || view.update(|view| view.flag = Some(flag)))
			}));
		let exported = self
			.exported
			.get()
			.filter(|_| !crate::services::display::get().money.hidden)
			.map(|text| {
				let hide = self.exported;
				View()
					.class("gap-1")
					.child(Text(En.register_export_copy()).class("text-sm"))
					.child(
						TextArea()
							.aria_label(En.register_export())
							.test_id("register-export-text")
							.class("min-h-32 rounded-lg border px-3 py-2 text-sm")
							.class(BORDER_CONTROL)
							.value(text),
					)
					.child(
						calm::action(En.register_export_close())
							.class("self-start")
							.on_press(move || hide.set(None)),
					)
			});
		let ledger = self.clone();
		let title = View()
			.class("flex-row items-center justify-between gap-2")
			.child(calm::sheet_title(En.register_view_options()))
			.child(
				ledger_layout::icon_button(En.register_view_close(), Icon::Close)
					.on_press(move || back.close_sheet()),
			);
		// The CSV takes the sheet while it is shown, so its text and the
		// way back sit in view rather than below the options.
		let body = match exported {
			Some(exported) => {
				View()
					.test_id("register-view-panel")
					.class("gap-3")
					.child(title)
					.child(exported)
			}
			None => {
				View()
					.test_id("register-view-panel")
					.class("gap-3")
					.child(title)
					.child(Text(En.register_sort()).class("text-sm font-semibold"))
					.child(calm_forms::radio_group(En.register_sort(), "gap-1", sorts))
					.child(Text(En.register_date_range()).class("text-sm font-semibold"))
					.child(
						View()
							.class("flex-row flex-wrap items-end gap-3")
							.child(date(
								En.register_date_from(),
								options.from.clone(),
								|view, text| view.from = text,
							))
							.child(date(
								En.register_date_to(),
								options.to.clone(),
								|view, text| view.to = text,
							))
							.children((!options.from.is_empty() || !options.to.is_empty()).then(
								|| {
									calm::action(En.register_clear_dates()).on_press(move || {
										view.update(|view| {
											view.from.clear();
											view.to.clear();
										})
									})
								},
							)),
					)
					.children(
						options
							.range()
							.is_none()
							.then(|| calm::disabled_reason(En.register_date_invalid())),
					)
					.child(Text(En.register_flag_colour()).class("text-sm font-semibold"))
					.child(flags)
					.child(calm_forms::check(
						En.register_hide_reconciled(),
						options.hide_reconciled,
						move |hide| view.update(|view| view.hide_reconciled = hide),
					))
					.child(if crate::services::display::get().money.hidden {
						Text(En.prefs_export())
					} else {
						calm::action(En.register_export())
							.class("self-start")
							.on_press(move || ledger.export())
					})
			}
		};
		ledger_layout::sheet(
			En.register_view_options(),
			"register-view-sheet",
			ledger_layout::Form::Fit,
			ledger_layout::pane(body),
			move || close.close_sheet(),
		)
	}
}

#[cfg(test)]
mod tests {
	use serde_json::json;

	use super::*;

	fn row(
		id: &str,
		date: &str,
		minor: i64,
		description: &str,
		memo: Option<&str>,
	) -> TransactionView {
		serde_json::from_value(json!({
			"transaction": {"id": id, "accountId": "bank", "date": date, "amountMinor": minor,
				"description": description, "memo": memo, "status": "cleared"},
			"accountCurrencyCode": "GBP", "accountName": "Bank"
		}))
		.unwrap()
	}

	#[test]
	fn csv_writes_exact_decimals_and_escapes_fields() {
		let rows = [
			row(
				"a",
				"2026-12-02T00:00:00.000Z",
				-1234,
				"Corner, Fresh",
				Some("said \"hi\""),
			),
			row("b", "2026-12-01", 100_000_001, "Pay", None),
			row("c", "2026-11-30", -5, "=SUM(A1)", Some("two\nlines")),
		];
		assert_eq!(
			csv(&rows),
			"Date,Description,Amount,Memo,Status\n\
			 2026-12-02,\"Corner, Fresh\",-12.34,\"said \"\"hi\"\"\",cleared\n\
			 2026-12-01,Pay,1000000.01,,cleared\n\
			 2026-11-30,'=SUM(A1),-0.05,\"two\nlines\",cleared\n"
		);
	}

	#[test]
	fn csv_uses_each_currencys_own_decimals() {
		let mut yen = row("y", "2026-12-02", -1500, "Ramen", None);
		yen.account_currency_code = "JPY".into();
		assert!(csv(&[yen]).ends_with("2026-12-02,Ramen,-1500,,cleared\n"));
	}

	#[test]
	fn sorts_match_the_earlier_app() {
		let mut rows = vec![
			row("a", "2026-12-02", -500, "banana", None),
			row("b", "2026-12-03", 2000, "Apple", None),
			row("c", "2026-12-01", -9000, "cherry", None),
		];
		let ids = |rows: &[TransactionView]| -> Vec<String> {
			rows.iter()
				.map(|row| row.transaction.id.clone().unwrap())
				.collect()
		};
		sort_rows(&mut rows, Sort::AmountDesc);
		assert_eq!(ids(&rows), ["c", "b", "a"]);
		sort_rows(&mut rows, Sort::AmountAsc);
		assert_eq!(ids(&rows), ["a", "b", "c"]);
		sort_rows(&mut rows, Sort::DateAsc);
		assert_eq!(ids(&rows), ["c", "a", "b"]);
		sort_rows(&mut rows, Sort::Description);
		assert_eq!(ids(&rows), ["b", "a", "c"]);
	}

	#[test]
	fn a_date_range_applies_only_when_it_reads_as_one() {
		let range = |from: &str, to: &str| {
			ViewOptions {
				from: from.into(),
				to: to.into(),
				..ViewOptions::default()
			}
		};
		assert_eq!(range("", "").range(), Some((None, None)));
		assert!(!range("", "").narrows());
		let day = |text| NaiveDate::parse_from_str(text, "%Y-%m-%d").ok();
		assert_eq!(
			range("2026-12-01", "").range(),
			Some((day("2026-12-01"), None))
		);
		assert_eq!(
			range("2026-12-01", "2026-12-31").range(),
			Some((day("2026-12-01"), day("2026-12-31")))
		);
		assert_eq!(range("2026-12-31", "2026-12-01").range(), None);
		assert_eq!(range("2026-12", "").range(), None);
		assert_eq!(range("2026-02-30", "").range(), None);
		// An invalid range is ignored rather than emptying the register.
		assert!(!range("2026-12-31", "2026-12-01").narrows());
		let mut query = TransactionQuery::new("home");
		range("2026-12-01", "2026-12-31").narrow(&mut query);
		assert_eq!(query.from_date.as_deref(), Some("2026-12-01T00:00:00.000Z"));
		assert_eq!(query.to_date.as_deref(), Some("2026-12-31T00:00:00.000Z"));
	}
}
