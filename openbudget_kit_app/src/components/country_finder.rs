//! Finding one of the countries OpenBudget serves, by name, code or another
//! name for it.

use leptoskit::prelude::*;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::calm;
use super::calm::Unavailable;
use super::sketch::labeled_editor;
use crate::remember_keyed;
use crate::services::setup::location;

/// How many countries lead the list, with tax rules built in.
const WITH_RULES: usize = 4;

/// A search over the served countries, without the ones in `without`.
/// `key` keeps what was typed; `choose` gets the code of the one pressed.
pub(crate) fn finder(
	key: &'static str,
	without: &[String],
	busy: Option<&'static str>,
	choose: impl Fn(&'static str) + Clone + Send + Sync + 'static,
) -> Element {
	let query = remember_keyed(&(key, "country-query"), String::new);
	let typed = query.get();
	let found: Vec<_> = location::matching(&typed)
		.into_iter()
		.filter(|(code, _)| !without.iter().any(|c| c == code))
		.collect();
	let count = if found.is_empty() {
		En.prefs_empty().to_owned()
	} else {
		format!("{} {}", found.len(), En.prefs_results())
	};
	// Only the whole list has its headings; a search reads as one list.
	let leading = if typed.trim().is_empty() {
		WITH_RULES - without.iter().filter(|c| super::tax::pack(c)).count()
	} else {
		0
	};
	let mut rows = Vec::with_capacity(found.len() + 2);
	for (index, (code, name)) in found.into_iter().enumerate() {
		if leading > 0 && index == 0 {
			rows.push(calm::section_heading(En.prefs_tax()));
		}
		if leading > 0 && index == leading {
			rows.push(calm::section_heading(En.prefs_all()));
		}
		let choose = choose.clone();
		rows.push(calm::action(name).unavailable(busy).on_press(move || {
			query.set(String::new());
			choose(code);
		}));
	}
	View()
		.class("gap-2")
		.child(labeled_editor(
			En.prefs_country(),
			TextInput()
				.value(typed)
				.on_change(move |text| query.set(text.to_owned())),
			44,
		))
		.child(Text(count))
		.child(ScrollView().class("max-h-64").children(rows))
}
