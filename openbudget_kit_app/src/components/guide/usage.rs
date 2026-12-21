//! The usage line above a conversation: how much of the included allowance
//! this period has used and what is left, or that the person's own provider
//! is answering, with a way to its settings.
//!
//! Usage is a separate read: when it fails the line says so and the
//! conversation stays usable.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::InkDrawing;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::skribble_core::InkScaling;
use openbudget_api::GuideUsage;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::calm;
use crate::theme::CONTROL;
use crate::theme::MIST_2;

/// What the usage read has given so far.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum Usage {
	#[default]
	Loading,
	Failed,
	Ready(GuideUsage),
}

impl Usage {
	/// Whether the person's own provider answers turns.
	pub(crate) fn own(&self) -> bool {
		matches!(self, Self::Ready(usage) if usage.provider == "byo")
	}
}

/// Micro-dollars as cents, rounded half up, for the shared money formatter.
fn cents(micro_usd: i64) -> i64 {
	micro_usd.saturating_add(5_000).div_euclid(10_000)
}

fn dollars(micro_usd: i64) -> String {
	openbudget_money::format_minor_for_code(cents(micro_usd), "USD")
}

/// The day a period ends, in the reader's date style.
fn day(rfc3339: &str) -> Option<String> {
	chrono::DateTime::parse_from_rfc3339(rfc3339)
		.ok()
		.map(|at| crate::components::calendar::date_label(at.date_naive()))
}

/// The lines the meter says, in order: the headline, then its details.
pub(crate) fn lines(usage: &GuideUsage) -> Vec<String> {
	if usage.provider == "byo" {
		return vec![En.guide_usage_own().to_owned(), En.guide_usage_own_hint().to_owned()];
	}
	let left = usage.allowance_micro_usd.saturating_sub(usage.used_micro_usd).max(0);
	let mut lines = vec![
		En.guide_usage_included(&dollars(usage.used_micro_usd), &dollars(usage.allowance_micro_usd)),
		match usage.period_end.as_deref().and_then(day) {
			Some(date) => En.guide_usage_resets(&dollars(left), &date),
			None => En.guide_usage_left(&dollars(left)),
		},
	];
	if let Some(count) = usage.conversations_left {
		lines.push(En.guide_conversations_left(count));
	}
	lines
}

/// How full the allowance is, from 0 to 100.
fn percent(usage: &GuideUsage) -> i64 {
	if usage.allowance_micro_usd <= 0 {
		return 0;
	}
	(usage.used_micro_usd.max(0).saturating_mul(100) / usage.allowance_micro_usd).min(100)
}

/// A drawn track filled as far as the allowance is used. Decoration: the
/// words beside it say the same.
fn track(percent: i64) -> Element {
	let mut drawing = InkDrawing::new(100.0, 9.0, InkScaling::Stretch);
	let outline = "M1 1.7 Q51 2.4 99 1.4 L98.8 7.6 Q49 6.8 1.3 7.7 Z";
	drawing.push_fill(outline.into(), MIST_2);
	drawing.push_stroke(outline.into(), CONTROL, 0.65);
	#[allow(clippy::cast_precision_loss)]
	let end = 1.0 + percent as f32 * 0.98;
	if end > 2.0 {
		drawing.push_stroke(
			format!("M1 4.7 Q{:.1} 3.9 {end:.1} 4.5", (end + 1.0) / 2.0),
			crate::theme::BALLPOINT,
			5.0,
		);
	}
	View()
		.aria_hidden(true)
		.class("relative h-2.5 w-full")
		.child(layer(&drawing))
}

/// The meter. `retry` reads usage again; `settings` opens the provider
/// settings.
pub(crate) fn meter(
	usage: &Usage,
	retry: impl Fn() + Send + Sync + 'static,
	settings: impl Fn() + Send + Sync + 'static,
) -> Element {
	let settings = calm::action(En.guide_provider_settings()).on_press(settings);
	let body = match usage {
		Usage::Loading => View().child(calm::status(En.guide_usage_loading())),
		Usage::Failed => View()
			.class("w-full flex-row flex-wrap items-center gap-x-3")
			.child(Text(En.guide_usage_unavailable()).class("min-w-0 shrink text-sm"))
			.child(calm::action(En.guide_usage_retry()).on_press(retry)),
		Usage::Ready(usage) => {
			let lines = lines(usage);
			let mut view = View().class("w-full gap-1");
			if usage.provider != "byo" {
				view = view.child(track(percent(usage)));
			}
			for (index, line) in lines.into_iter().enumerate() {
				view = view.child(
					Text(line)
						.class("w-full")
						.class(if index == 0 { "text-sm font-semibold" } else { "text-[0.8125rem]" })
						.class(if index == 0 { "" } else { crate::theme::TEXT_INK_2 }),
				);
			}
			view
		}
	};
	View()
		.role(Role::Group)
		.aria_label(En.guide_provider_settings())
		.test_id("guide-usage")
		.class("w-full flex-row flex-wrap items-center gap-x-3 gap-y-1")
		.child(View().class("min-w-0 flex-1 basis-[12rem]").child(body))
		.child(settings)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn zen(used: i64, left: Option<i64>) -> GuideUsage {
		GuideUsage {
			provider: "zen".into(),
			allowance_micro_usd: 5_000_000,
			used_micro_usd: used,
			period_end: None,
			conversations_left: left,
		}
	}

	/// Ported from "shows the included usage meter for the built-in provider".
	#[test]
	fn says_what_is_used_and_left_of_the_allowance() {
		assert_eq!(lines(&zen(420_000, None)), ["$0.42 of $5.00 used", "$4.58 left this period"]);
		assert_eq!(percent(&zen(420_000, None)), 8);
		assert_eq!(percent(&zen(9_000_000, None)), 100);
	}

	#[test]
	fn says_when_the_period_resets() {
		let mut usage = zen(0, None);
		usage.period_end = Some("2026-12-31T00:00:00+00:00".into());
		assert_eq!(lines(&usage)[1], "$5.00 left until 31 Dec 2026");
	}

	/// Ported from "says about how many conversations are left", "says when one
	/// conversation is left" and "hides the conversations-left line without an
	/// estimate".
	#[test]
	fn says_about_how_many_conversations_are_left() {
		assert_eq!(lines(&zen(0, Some(42)))[2], "About 42 conversations left");
		assert_eq!(lines(&zen(0, Some(1)))[2], "About 1 conversation left");
		assert_eq!(lines(&zen(0, Some(0)))[2], "No full conversations left this period");
		assert_eq!(lines(&zen(0, None)).len(), 2);
	}

	/// Ported from "says when the user provider is answering".
	#[test]
	fn says_when_the_own_provider_is_answering() {
		let usage = GuideUsage {
			provider: "byo".into(),
			allowance_micro_usd: 0,
			used_micro_usd: 0,
			period_end: None,
			conversations_left: None,
		};
		assert_eq!(lines(&usage)[0], "Using your own provider");
		assert!(lines(&usage).iter().all(|line| !line.contains("$0.00")));
		assert!(Usage::Ready(usage).own());
	}

	#[test]
	fn rounds_micro_dollars_to_the_nearest_cent() {
		assert_eq!(cents(4_999), 0);
		assert_eq!(cents(5_000), 1);
		assert_eq!(cents(4_995_000), 500);
	}
}
