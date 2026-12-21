//! Why a turn stopped, in terms the screen can explain, and the panel that
//! says so with the one step that helps.
//!
//! The server's refusals arrive as error classes the client recognises
//! (`ServerException::Guide`); its own text is never shown.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_api::Error;
use openbudget_api::GuideProblem;
use openbudget_api::ServerException;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::components::calm;
use crate::services::session::SessionError;

/// A reason the guide could not answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
	/// No OpenBudget Plus and no provider of the person's own.
	EntitlementRequired,
	/// The included usage for this period is spent.
	AllowanceExhausted,
	/// OpenBudget's own provider is not available.
	ProviderUnavailable,
	/// The person's own provider cannot be used as saved.
	OwnProviderUnusable,
	/// The provider answered with an error; the question may be stored.
	ProviderFailed,
	/// The turn ended without a reply; the question may be stored.
	Incomplete,
	/// The server refused the question before storing it.
	Rejected(GuideProblem),
	/// The device could not reach OpenBudget, or the answer was lost.
	Network,
	/// Anything else; whether the question arrived is not known.
	Unknown,
	/// The question is stored but no reply is, after checking.
	StoredWithoutReply,
}

impl From<&SessionError> for Failure {
	fn from(error: &SessionError) -> Self {
		match error {
			SessionError::Request(Error::Transport | Error::InvalidUrl) => Self::Network,
			SessionError::Request(Error::Server { exception: Some(exception), .. }) => match exception {
				ServerException::EntitlementRequired => Self::EntitlementRequired,
				ServerException::Guide(problem) => Self::from_problem(*problem),
				_ => Self::Unknown,
			},
			_ => Self::Unknown,
		}
	}
}

impl Failure {
	fn from_problem(problem: GuideProblem) -> Self {
		match problem {
			GuideProblem::AllowanceExhausted => Self::AllowanceExhausted,
			GuideProblem::ProviderUnavailable | GuideProblem::KeyStorageUnavailable => Self::ProviderUnavailable,
			GuideProblem::OwnProviderUnusable => Self::OwnProviderUnusable,
			GuideProblem::ProviderFailed => Self::ProviderFailed,
			GuideProblem::TurnIncomplete => Self::Incomplete,
			GuideProblem::Other => Self::Unknown,
			other => Self::Rejected(other),
		}
	}

	/// Whether the server may have stored the question, or even answered
	/// it, without the device learning so. Such a turn is checked before it
	/// is asked again, so a question is never sent twice by a retry.
	pub(crate) fn outcome_unknown(self) -> bool {
		matches!(self, Self::Network | Self::Unknown | Self::StoredWithoutReply)
	}

	/// Whether the words go back in the message box to be changed.
	pub(crate) fn returns_words(self) -> bool {
		matches!(
			self,
			Self::Rejected(GuideProblem::MessageEmpty | GuideProblem::MessageTooLong)
		)
	}

	/// The title and the sentence that explain it. `own` says the person's
	/// own provider was answering.
	pub(crate) fn words(self, own: bool) -> (&'static str, &'static str) {
		match self {
			Self::EntitlementRequired => (En.guide_error_entitlement_title(), En.guide_error_entitlement_message()),
			Self::AllowanceExhausted => (En.guide_error_allowance_title(), En.guide_error_allowance_message()),
			Self::ProviderUnavailable => (En.guide_error_provider_title(), En.guide_error_provider_message()),
			Self::OwnProviderUnusable => (En.guide_error_own_provider_title(), En.guide_error_own_provider_message()),
			Self::ProviderFailed if own => (En.guide_error_provider_failed_title(), En.guide_error_own_provider_failed_message()),
			Self::ProviderFailed => (En.guide_error_provider_failed_title(), En.guide_error_provider_failed_message()),
			Self::Incomplete => (En.guide_error_incomplete_title(), En.guide_error_incomplete_message()),
			Self::Network => (En.guide_error_network_title(), En.guide_error_network_message()),
			Self::Unknown => (En.guide_error_unknown_title(), En.guide_error_unknown_message()),
			Self::StoredWithoutReply => (En.guide_stored_title(), En.guide_stored_message()),
			Self::Rejected(problem) => (
				En.guide_error_rejected_title(),
				match problem {
					GuideProblem::MessageEmpty => En.guide_error_empty(),
					GuideProblem::MessageTooLong => En.guide_error_too_long(),
					GuideProblem::ConversationTooLong => En.guide_error_conversation_too_long(),
					GuideProblem::PrivacyModeOn => En.guide_error_privacy_mode(),
					_ => En.guide_error_rejected(),
				},
			),
		}
	}

	/// The steps that can help, the most useful first.
	pub(crate) fn steps(self, own: bool) -> Vec<Step> {
		match self {
			Self::EntitlementRequired => vec![Step::Plans, Step::Provider(false)],
			Self::AllowanceExhausted => vec![Step::Provider(false)],
			Self::ProviderUnavailable => vec![Step::Retry, Step::Provider(false)],
			Self::OwnProviderUnusable => vec![Step::Provider(true), Step::Retry],
			Self::ProviderFailed if own => vec![Step::Provider(true), Step::Retry],
			Self::ProviderFailed | Self::Incomplete | Self::Network | Self::Unknown => vec![Step::Retry],
			Self::StoredWithoutReply => vec![Step::Check, Step::AskAgain],
			Self::Rejected(GuideProblem::ConversationTooLong) => vec![Step::NewConversation],
			Self::Rejected(GuideProblem::MessageEmpty | GuideProblem::MessageTooLong | GuideProblem::PrivacyModeOn) => Vec::new(),
			Self::Rejected(_) => vec![Step::Retry],
		}
	}
}

/// One step a failure panel offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step {
	/// Open the plan sheet.
	Plans,
	/// Open the provider settings; `true` when they are the person's own
	/// to check rather than to start.
	Provider(bool),
	/// Ask again, checking first when the outcome is not known.
	Retry,
	/// Look for the reply without asking again.
	Check,
	/// Ask again on purpose.
	AskAgain,
	/// Start a new conversation.
	NewConversation,
}

impl Step {
	pub(crate) fn label(self) -> &'static str {
		match self {
			Self::Plans => En.guide_see_plans(),
			Self::Provider(false) => En.guide_use_own_provider(),
			Self::Provider(true) => En.guide_open_provider_settings(),
			Self::Retry => En.guide_try_again(),
			Self::Check => En.guide_check_again(),
			Self::AskAgain => En.guide_ask_again(),
			Self::NewConversation => En.guide_start_new(),
		}
	}
}

/// The panel under the question that did not get a reply: what happened,
/// and the steps that help. `act` runs the step pressed.
pub(crate) fn panel(failure: Failure, own: bool, act: impl Fn(Step) + Clone + Send + Sync + 'static) -> Element {
	let (title, message) = failure.words(own);
	let mut actions = View().class("w-full flex-row flex-wrap items-center gap-x-3 gap-y-1");
	for (index, step) in failure.steps(own).into_iter().enumerate() {
		let act = act.clone();
		let control = if index == 0 {
			crate::components::sketch::SketchButton(step.label())
				.class("w-auto px-4 py-2")
				.on_press(move || act(step))
		} else {
			calm::action(step.label()).on_press(move || act(step))
		};
		actions = actions.child(control);
	}
	View()
		.role(Role::Group)
		.aria_label(title)
		.test_id("guide-failure")
		.class("w-full gap-2 rounded-lg border-2 px-3.5 py-3")
		.class(leptoskit_skribble::ink::tone_class("border", crate::theme::CORAL.pen))
		.child(Alert(title.to_owned()).class("w-full text-base font-semibold"))
		.child(Text(message.to_owned()).class("w-full text-sm"))
		.child(actions)
}

/// Ported from the earlier app's `assistant_failure_test.dart`: a refusal is
/// recognised by its class, never guessed from its wording.
#[cfg(test)]
mod tests {
	use super::*;

	fn server(exception: Option<ServerException>) -> SessionError {
		SessionError::Request(Error::Server { status: 400, exception })
	}

	#[test]
	fn recognises_an_entitlement_requirement() {
		assert_eq!(
			Failure::from(&server(Some(ServerException::EntitlementRequired))),
			Failure::EntitlementRequired
		);
	}

	#[test]
	fn recognises_an_exhausted_allowance() {
		assert_eq!(
			Failure::from(&server(Some(ServerException::Guide(GuideProblem::AllowanceExhausted)))),
			Failure::AllowanceExhausted
		);
	}

	#[test]
	fn recognises_an_unavailable_provider() {
		assert_eq!(
			Failure::from(&server(Some(ServerException::Guide(GuideProblem::ProviderUnavailable)))),
			Failure::ProviderUnavailable
		);
		assert_eq!(
			Failure::from(&server(Some(ServerException::Guide(GuideProblem::OwnProviderUnusable)))),
			Failure::OwnProviderUnusable
		);
	}

	/// The earlier app showed the server's validation text; this one names the
	/// refusal in its own words and keeps the server's text out of the screen.
	#[test]
	fn names_a_validation_refusal_in_its_own_words() {
		let failure = Failure::from(&server(Some(ServerException::Guide(GuideProblem::MessageTooLong))));
		assert_eq!(failure, Failure::Rejected(GuideProblem::MessageTooLong));
		assert_eq!(failure.words(false).1, En.guide_error_too_long());
		assert!(failure.returns_words());
	}

	#[test]
	fn recognises_a_network_failure() {
		assert_eq!(Failure::from(&SessionError::Request(Error::Transport)), Failure::Network);
		assert!(Failure::Network.outcome_unknown());
	}

	#[test]
	fn does_not_guess_from_an_exception_name() {
		assert_eq!(Failure::from(&server(Some(ServerException::Other))), Failure::Unknown);
	}

	#[test]
	fn falls_back_to_an_unknown_failure() {
		assert_eq!(Failure::from(&SessionError::Request(Error::InvalidPayload)), Failure::Unknown);
		assert_eq!(Failure::from(&server(None)), Failure::Unknown);
	}

	#[test]
	fn a_refusal_before_anything_was_stored_is_asked_again_directly() {
		for failure in [
			Failure::EntitlementRequired,
			Failure::AllowanceExhausted,
			Failure::ProviderUnavailable,
			Failure::ProviderFailed,
			Failure::Incomplete,
		] {
			assert!(!failure.outcome_unknown(), "{failure:?}");
		}
	}

	#[test]
	fn each_failure_offers_the_step_that_helps() {
		assert_eq!(Failure::EntitlementRequired.steps(false), [Step::Plans, Step::Provider(false)]);
		assert_eq!(Failure::AllowanceExhausted.steps(false), [Step::Provider(false)]);
		assert_eq!(Failure::ProviderUnavailable.steps(false), [Step::Retry, Step::Provider(false)]);
		assert_eq!(Failure::OwnProviderUnusable.steps(true), [Step::Provider(true), Step::Retry]);
		assert_eq!(Failure::ProviderFailed.steps(true), [Step::Provider(true), Step::Retry]);
		assert_eq!(Failure::ProviderFailed.steps(false), [Step::Retry]);
		assert_eq!(Failure::Network.steps(false), [Step::Retry]);
		assert_eq!(Failure::StoredWithoutReply.steps(false), [Step::Check, Step::AskAgain]);
		assert_eq!(
			Failure::Rejected(GuideProblem::ConversationTooLong).steps(false),
			[Step::NewConversation]
		);
	}
}
