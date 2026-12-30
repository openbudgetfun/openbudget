//! What a person wants to be told about.
use serde::Deserialize;
use serde::Serialize;
use serde_json::json;

use crate::Client;
use crate::Error;

/// A kind of notification, with a switch of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotificationKind {
	/// A bill or a fine's deadline is coming up.
	DueSoon,
	/// An envelope has gone over budget.
	OverBudget,
	/// New transactions have no envelope. At most one a day.
	ToSort,
	/// A bank connection stopped working.
	BankStopped,
	/// Someone invited the person to a budget, or joined theirs.
	Sharing,
	/// It is time for a weekly look at the budget.
	WeeklyReview,
	/// One this version does not know.
	#[serde(other)]
	Other,
}

impl NotificationKind {
	/// Every kind with a switch, in the order they are listed.
	pub const ALL: [Self; 6] = [
		Self::DueSoon,
		Self::OverBudget,
		Self::ToSort,
		Self::BankStopped,
		Self::Sharing,
		Self::WeeklyReview,
	];

	/// Whether it is on for someone who has not said.
	#[must_use]
	pub const fn starts_on(self) -> bool {
		!matches!(self, Self::WeeklyReview | Self::Other)
	}

	/// Its name on the wire and in the database.
	#[must_use]
	pub const fn as_str(self) -> &'static str {
		match self {
			Self::DueSoon => "dueSoon",
			Self::OverBudget => "overBudget",
			Self::ToSort => "toSort",
			Self::BankStopped => "bankStopped",
			Self::Sharing => "sharing",
			Self::WeeklyReview => "weeklyReview",
			Self::Other => "other",
		}
	}
}

/// What one notification says. It has no words of its own, so none can be
/// passed along with it: each reader looks them up.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotificationTopic {
	BillDue,
	FineDeadline,
	OverBudget,
	ToSort,
	BankStopped,
	Invited,
	Joined,
	WeeklyReview,
	/// One this version does not know.
	#[serde(other)]
	Other,
}

impl NotificationTopic {
	/// The switch it goes by.
	#[must_use]
	pub const fn kind(self) -> NotificationKind {
		match self {
			Self::BillDue | Self::FineDeadline => NotificationKind::DueSoon,
			Self::OverBudget => NotificationKind::OverBudget,
			Self::ToSort => NotificationKind::ToSort,
			Self::BankStopped => NotificationKind::BankStopped,
			Self::Invited | Self::Joined => NotificationKind::Sharing,
			Self::WeeklyReview => NotificationKind::WeeklyReview,
			Self::Other => NotificationKind::Other,
		}
	}

	/// Its name on the wire and in the database.
	#[must_use]
	pub const fn as_str(self) -> &'static str {
		match self {
			Self::BillDue => "billDue",
			Self::FineDeadline => "fineDeadline",
			Self::OverBudget => "overBudget",
			Self::ToSort => "toSort",
			Self::BankStopped => "bankStopped",
			Self::Invited => "invited",
			Self::Joined => "joined",
			Self::WeeklyReview => "weeklyReview",
			Self::Other => "other",
		}
	}
}

/// One switch, as it stands for the signed-in person.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationChoice {
	pub kind: NotificationKind,
	pub on: bool,
	/// Whether the person set it. Until they do, it is how it starts.
	pub chosen: bool,
}

/// One thing the signed-in person was told, by topic and ids. What it says
/// is looked up from the topic.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Notification {
	pub id: String,
	pub topic: NotificationTopic,
	/// The budget it is about. None for an invitation to one the person does
	/// not belong to yet.
	pub entity_id: Option<String>,
	/// That budget's name, for a list that covers several.
	pub entity_name: Option<String>,
	/// The bill, notice, envelope, connection, invitation or member it is
	/// about. None once a bill or an envelope is gone.
	pub subject_id: Option<String>,
	pub created_at: String,
	pub read: bool,
}

/// What the signed-in person was told and may still know, newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NotificationInbox {
	pub items: Vec<Notification>,
	/// How many of `items` are unread.
	pub unread: u32,
}

impl Client {
	/// What the person was told and may still know.
	pub async fn notifications(&self, token: &str) -> Result<NotificationInbox, Error> {
		self.call("notification", "list", &json!({}), Some(token))
			.await
	}

	/// How many notifications are unread.
	pub async fn unread_notifications(&self, token: &str) -> Result<u32, Error> {
		self.call("notification", "getUnread", &json!({}), Some(token))
			.await
	}

	/// Marks one read, and answers how many are left.
	pub async fn mark_notification_read(&self, token: &str, id: &str) -> Result<u32, Error> {
		self.call("notification", "markRead", &json!({"id": id}), Some(token))
			.await
	}

	/// Marks every one read up to `newest`, the newest the person has seen,
	/// and answers how many are left.
	pub async fn mark_notifications_read(&self, token: &str, newest: &str) -> Result<u32, Error> {
		self.call(
			"notification",
			"markAllRead",
			&json!({"id": newest}),
			Some(token),
		)
		.await
	}

	/// Every switch, in the order they are listed.
	pub async fn notification_choices(
		&self,
		token: &str,
	) -> Result<Vec<NotificationChoice>, Error> {
		self.call("notification", "getChoices", &json!({}), Some(token))
			.await
	}

	/// Turns one kind on or off, and answers every switch as it now stands.
	pub async fn set_notification_choice(
		&self,
		token: &str,
		kind: NotificationKind,
		on: bool,
	) -> Result<Vec<NotificationChoice>, Error> {
		self.call(
			"notification",
			"setChoice",
			&json!({"kind": kind, "on": on}),
			Some(token),
		)
		.await
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn names_match_the_wire_and_an_unknown_one_is_not_an_error() {
		for kind in NotificationKind::ALL {
			assert_eq!(json!(kind), kind.as_str());
		}
		for topic in [
			NotificationTopic::BillDue,
			NotificationTopic::FineDeadline,
			NotificationTopic::OverBudget,
			NotificationTopic::ToSort,
			NotificationTopic::BankStopped,
			NotificationTopic::Invited,
			NotificationTopic::Joined,
			NotificationTopic::WeeklyReview,
		] {
			assert_eq!(json!(topic), topic.as_str());
			assert!(NotificationKind::ALL.contains(&topic.kind()));
		}
		let later: NotificationTopic = serde_json::from_value(json!("somethingNew")).unwrap();
		assert_eq!(later, NotificationTopic::Other);
	}

	#[test]
	fn only_the_weekly_review_starts_off() {
		let off: Vec<_> = NotificationKind::ALL
			.into_iter()
			.filter(|kind| !kind.starts_on())
			.collect();
		assert_eq!(off, [NotificationKind::WeeklyReview]);
	}
}
