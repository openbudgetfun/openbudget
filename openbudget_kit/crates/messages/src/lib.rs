//! Typed English messages generated from the original application's canonical ARB.

// Message signatures follow the ARB, including messages with many placeholders.
#[allow(clippy::too_many_arguments)]
mod generated {
	include!(concat!(env!("OUT_DIR"), "/l10n.rs"));
}

pub use generated::*;

#[cfg(test)]
mod tests {
	use leptoskit_l10n::Translations;

	use super::*;

	#[test]
	fn english_messages_preserve_plural_forms() {
		let en = AppTranslations::messages(&leptoskit_l10n::__private::locale("en"));
		assert_eq!(en.app_title(), "OpenBudget");
		assert_eq!(en.data_import_continue_named("Monzo"), "Continue Monzo");
		assert_eq!(en.documents_attach_named("Groceries"), "Attach to Groceries");
		assert_eq!(en.documents_pages(0), "0 pages");
		assert_eq!(en.documents_pages(1), "1 page");
		assert_eq!(en.documents_pages(2), "2 pages");
		assert_eq!(en.documents_pages(-1), "-1 pages");
		assert_eq!(en.documents_attached_count(0), "Not attached yet");
		assert_eq!(en.documents_attached_count(1), "Attached to 1 item");
		assert_eq!(en.documents_attached_count(3), "Attached to 3 items");
		assert_eq!(en.documents_attached_count(-1), "Attached to -1 items");
	}
}
