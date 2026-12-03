//! Compact ledger presentation shared by books screens.
use leptoskit::prelude::*;

use crate::components::calendar::DatePicker;
use crate::theme::FIGURES;

pub(crate) fn date_picker(picker: DatePicker, label: &str, value: chrono::NaiveDate) -> Element {
	let name = format!("{label} {}", value.format("%-d %b %Y"));
	Pressable(name)
		.focus_on(picker.focus())
		.class("min-h-11 flex-row items-center justify-between border-b border-[#72668138] py-2")
		.child(Text(label.to_owned()))
		.child(Text(format!("{} ›", value.format("%-d %b %Y"))))
		.on_press(move || picker.open(value))
}

pub(crate) fn picker_row(label: &str, value: &str) -> Element {
	Pressable(format!("{label}: {value}"))
		.class(
			"min-h-11 flex-row items-center justify-between gap-2 border-b border-[#72668138] py-2",
		)
		.child(Text(label.to_owned()).class("flex-1"))
		.child(Text(value.to_owned()))
		.child(Text("›").aria_hidden(true))
}

pub(crate) fn navigation_description(label: &str, description: &str) -> Element {
	Pressable(label.to_owned())
		.class(
			"min-h-11 flex-row items-center justify-between gap-2 border-b border-[#72668138] py-2",
		)
		.child(
			View()
				.class("flex-1 gap-1")
				.child(Text(label.to_owned()))
				.child(Text(description.to_owned()).class("text-sm")),
		)
		.child(Text("›").aria_hidden(true))
}

pub(crate) fn report_row(label: &str, secondary: Option<&str>, value: &str) -> Element {
	View()
		.class("min-h-11 flex-row items-center gap-3 border-b border-[#72668138] py-2")
		.child(
			View()
				.class("flex-1 min-w-0 gap-1")
				.child(Text(label.to_owned()).class("text-base font-semibold"))
				.children(secondary.map(|text| Text(text.to_owned()).class("text-sm"))),
		)
		.child(Text(value.to_owned()).class(FIGURES).class("text-lg"))
}

pub(crate) fn table_header() -> Element {
	View()
		.class("flex-row gap-2 border-b border-[#72668138] py-2")
		.child(Text("Account").class("flex-1"))
		.child(column("Debit".into(), false))
		.child(column("Credit".into(), false))
}

fn column(value: String, figures: bool) -> Element {
	let text = Text(value);
	View()
		.class("w-20 flex-row justify-between")
		.child(View().class("grow"))
		.child(if figures { text.class(FIGURES) } else { text })
}

pub(crate) fn table_row(label: String, debit: String, credit: String, total: bool) -> Element {
	let rule = if total {
		"border-b border-[#726681]"
	} else {
		"border-b border-[#72668138]"
	};
	let row = View()
		.class("flex-row items-center gap-2 py-2")
		.class(rule)
		.child(Text(label).class("flex-1"))
		.child(column(debit, true))
		.child(column(credit, true));
	if total {
		View()
			.child(View().class("border-b border-[#726681]"))
			.child(row)
	} else {
		row
	}
}

pub(crate) fn date(value: &str) -> String {
	crate::services::books::stored_date(value)
		.or_else(|| chrono::NaiveDate::parse_from_str(value, "%Y-%m-%d").ok())
		.map(|date| date.format("%-d %b %Y").to_string())
		.unwrap_or_else(|| value.to_owned())
}
