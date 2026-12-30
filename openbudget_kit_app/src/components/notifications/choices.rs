//! What the person wants to be told: one switch for each kind.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::FocusIndicator;
use leptoskit_skribble::FocusOutline;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::skribble_core::components;
use openbudget_api::NotificationChoice;
use openbudget_api::NotificationKind as Kind;
use openbudget_messages::En;
use openbudget_messages::Messages;

use super::Place;
use super::head;
use crate::components::calm;
use crate::components::calm::Rule;
use crate::components::ledger_layout;
use crate::remember_keyed;
use crate::services::session::Session;
use crate::services::tasks;
use crate::theme::*;

#[derive(Clone, Default)]
enum Choices {
	#[default]
	Pending,
	Failed,
	Ready(Vec<NotificationChoice>),
}

#[derive(Clone)]
struct Screen {
	session: Session,
	choices: RwSignal<Choices>,
	/// The switch whose last change was not saved.
	failed: RwSignal<Option<Kind>>,
}

/// A switch's name, and what it tells.
fn about(kind: Kind) -> Option<(&'static str, &'static str)> {
	Some(match kind {
		Kind::DueSoon => (En.tell_due_soon(), En.tell_due_soon_detail()),
		Kind::OverBudget => (En.tell_over_budget(), En.tell_over_budget_detail()),
		Kind::ToSort => (En.tell_to_sort(), En.tell_to_sort_detail()),
		Kind::BankStopped => (En.tell_bank_stopped(), En.tell_bank_stopped_detail()),
		Kind::Sharing => (En.tell_sharing(), En.tell_sharing_detail()),
		Kind::WeeklyReview => (En.tell_weekly_review(), En.tell_weekly_review_detail()),
		Kind::Other => return None,
	})
}

impl Screen {
	fn load(&self) {
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| async move { client.notification_choices(&token).await })
				.await;
			if screen.choices.try_get_untracked().is_some() {
				screen
					.choices
					.set(result.map_or(Choices::Failed, Choices::Ready));
			}
		});
	}

	fn show(&self, kind: Kind, on: bool) {
		self.choices.update(|choices| {
			if let Choices::Ready(choices) = choices {
				for choice in choices.iter_mut().filter(|choice| choice.kind == kind) {
					choice.on = on;
				}
			}
		});
	}

	/// Turns `kind` on or off. It shows at once, and goes back if it was not
	/// saved.
	fn turn(&self, kind: Kind, on: bool) {
		self.failed.set(None);
		self.show(kind, on);
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					async move { client.set_notification_choice(&token, kind, on).await }
				})
				.await;
			if result.is_err() && screen.choices.try_get_untracked().is_some() {
				screen.show(kind, !on);
				screen.failed.set(Some(kind));
			}
		});
	}
}

pub(super) fn page(session: &Session, place: &Place) -> Element {
	let key = (session.generation(), "notification-choices");
	let screen = Screen {
		session: session.clone(),
		choices: remember_keyed(&key, Choices::default),
		failed: remember_keyed(&key, || None),
	};
	let initial = screen.clone();
	let _started = remember_keyed(&key, move || {
		initial.load();
		true
	});
	let body = match screen.choices.get() {
		Choices::Pending => {
			ledger_layout::sketch(
				"choices",
				En.tell_loading(),
				En.tell_loading(),
				ledger_layout::sketch_rows(6),
			)
		}
		Choices::Failed => {
			let screen = screen.clone();
			calm::error_retry(En.tell_load_failed(), move || {
				screen.choices.set(Choices::Pending);
				screen.load();
			})
		}
		Choices::Ready(choices) => {
			let failed = screen.failed.get();
			View()
				.role(Role::Group)
				.aria_label(En.tell_title())
				.class("w-full")
				.child(calm::rule(Rule::Light))
				.children(choices.into_iter().filter_map(|choice| {
					let row = switch(&screen, choice)?;
					let failed = (failed == Some(choice.kind)).then(|| {
						Alert(En.tell_save_failed())
							.class("px-1 pb-3 text-sm")
							.class(TEXT_OVERSPENT_PEN)
					});
					Some(
						View()
							.class("relative w-full")
							.child(calm::row_rule(Rule::Light))
							.child(row)
							.children(failed),
					)
				}))
		}
	};
	let note = |text: &str| Text(text.to_owned()).class("text-base").class(TEXT_INK_2);
	calm::column("max-w-[44rem]")
		.class("gap-5")
		.child(
			View()
				.class("w-full gap-2")
				.child(head(
					place,
					(place.route(None), En.inbox_title()),
					En.tell_title(),
					GRAPE,
				))
				.child(note(En.tell_intro())),
		)
		.child(body)
		.child(
			View()
				.class("w-full gap-1 rounded-xl border px-4 py-3")
				.class(BORDER_RULE)
				.class(BG_MIST)
				.child(note(En.tell_privacy()))
				.child(note(En.tell_where())),
		)
}

/// A drawn switch at the end of its line. The whole line turns it.
fn switch(screen: &Screen, choice: NotificationChoice) -> Option<Element> {
	let (name, detail) = about(choice.kind)?;
	let ink = components::switch(choice.on, 5, OPENBUDGET);
	let focus = FocusOutline::new(
		&ink.track,
		BALLPOINT,
		FocusIndicator::WhileFocusVisible,
		("tell", name),
	);
	let drawing = View()
		.aria_hidden(true)
		.class("relative h-7 w-[52px] shrink-0")
		.child(layer(&ink.track.drawing()))
		.child(focus.indicator())
		.child(
			View()
				.class("absolute top-[4px] size-5")
				.class(format!("left-[{}px]", ink.knob_left))
				.child(layer(&ink.knob.drawing())),
		);
	let screen = screen.clone();
	Some(
		focus.control(
			Pressable(name)
				.role(Role::Switch)
				.aria_checked(choice.on)
				.aria_description(detail)
				.class("min-h-[4.25rem] w-full flex-row items-center gap-4 rounded-lg px-1 py-3")
				.class(HOVER_BG_MIST)
				.child(
					View()
						.class("min-w-0 flex-1 gap-0.5")
						.child(Text(name).class("text-base font-bold"))
						.child(Text(detail).class("text-sm").class(TEXT_INK_2)),
				)
				.child(drawing)
				.on_press(move || screen.turn(choice.kind, !choice.on)),
		),
	)
}
