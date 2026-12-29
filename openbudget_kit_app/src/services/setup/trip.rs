//! Setup's answers, kept for the trip to the bank's page and back.
//!
//! On the web, the bank's page replaces this one and setup's answers live
//! only in memory. So just before leaving, setup writes them to this tab's
//! session storage, bound to the account signed in. They leave it again as
//! soon as the app opens, at whatever address, and wait in memory for that
//! account; they are never restored for another. Finishing setup and
//! signing out clear them wherever they are. Anything unreadable is treated
//! as absent. They hold what was typed, the ids setup made and the accounts
//! already linked, never a token or the link's continuation.
//!
//! Native apps keep the answers in memory while the browser is open, so
//! there is nothing to write.
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::PoisonError;

use openbudget_api::AccountKind;
use openbudget_api::EntityKind;
use openbudget_api::TaxCountryAnswer;
use serde_json::Value;
use serde_json::json;

use super::CategoryDraft;
use super::Create;
use super::GroupDraft;
use super::Progress;
use super::SetupDraft;
use super::Starter;
use super::bank::LinkedAccount;
use super::bank::LinkedBank;
use crate::services::session::Session;

/// The shape of what is written.
const VERSION: i64 = 1;

/// The session storage key it is written under.
#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
const KEY: &str = "openbudget-setup-trip";

/// Writes `draft` for the trip, bound to the account signed in. False when
/// it could not be kept, so the trip is not started.
pub(crate) fn save(session: &Session, draft: &SetupDraft) -> bool {
	let Some(user) = session.account_id() else {
		return false;
	};
	let saved = json!({"version": VERSION, "user": user, "draft": encode(draft)});
	write(Some(&saved.to_string()))
}

/// What was written for a trip, once the app has opened again: out of the
/// tab's storage, and unread until its account is signed in.
#[derive(Clone, Default)]
pub(crate) struct Carried(Arc<Mutex<Option<String>>>);

impl Carried {
	fn held(&self) -> MutexGuard<'_, Option<String>> {
		self.0.lock().unwrap_or_else(PoisonError::into_inner)
	}

	/// Moves what was written out of the tab's storage.
	pub(super) fn collect(&self) {
		if let Some(saved) = read() {
			forget();
			*self.held() = Some(saved);
		}
	}

	pub(super) fn clear(&self) {
		*self.held() = None;
	}

	/// The answers written for `session`'s account, once. They wait while
	/// nobody is signed in, and are dropped for anyone else.
	pub(super) fn take(&self, session: &Session) -> Option<SetupDraft> {
		self.collect();
		let user = session.account_id()?;
		let saved = self.held().take()?;
		let saved: Value = serde_json::from_str(&saved).ok()?;
		if saved["version"].as_i64() != Some(VERSION)
			|| saved["user"].as_str() != Some(user.as_str())
		{
			return None;
		}
		decode(&saved["draft"])
	}
}

/// Clears the tab's storage when Back brings this page back as it was left:
/// the answers are still in its memory.
#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
pub(super) fn watch_back() {
	leptoskit::web::window_event_listener("pageshow", |event| {
		let kept = js_sys::Reflect::get(event.as_ref(), &"persisted".into());
		if kept.is_ok_and(|kept| kept.is_truthy()) {
			forget();
		}
	});
}

/// Clears the tab's storage of what was written.
pub(crate) fn forget() {
	write(None);
}

#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
fn read() -> Option<String> {
	crate::services::bank_link::storage()?
		.get_item(KEY)
		.ok()
		.flatten()
}

#[cfg(all(not(test), target_arch = "wasm32", feature = "web"))]
fn write(value: Option<&str>) -> bool {
	let Some(store) = crate::services::bank_link::storage() else {
		return false;
	};
	match value {
		Some(value) => store.set_item(KEY, value),
		None => store.remove_item(KEY),
	}
	.is_ok()
}

#[cfg(test)]
thread_local! {
	/// This test's stand-in for the tab's session storage.
	pub(crate) static TEST_STORAGE: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn read() -> Option<String> {
	TEST_STORAGE.with_borrow(Clone::clone)
}

#[cfg(test)]
fn write(value: Option<&str>) -> bool {
	TEST_STORAGE.set(value.map(str::to_owned));
	true
}

#[cfg(not(any(test, all(target_arch = "wasm32", feature = "web"))))]
fn read() -> Option<String> {
	None
}

#[cfg(not(any(test, all(target_arch = "wasm32", feature = "web"))))]
fn write(_value: Option<&str>) -> bool {
	true
}

fn starter_word(starter: Starter) -> &'static str {
	match starter {
		Starter::Sketch => "sketch",
		Starter::Household => "household",
		Starter::Basics => "basics",
		Starter::Business => "business",
	}
}

fn starter(word: &str) -> Option<Starter> {
	Some(match word {
		"sketch" => Starter::Sketch,
		"household" => Starter::Household,
		"basics" => Starter::Basics,
		"business" => Starter::Business,
		_ => return None,
	})
}

fn create_value(create: Create) -> Value {
	match create {
		Create::Budget => json!(["budget"]),
		Create::Account => json!(["account"]),
		Create::Group(group) => json!(["group", group]),
		Create::Category(group, category) => json!(["category", group, category]),
		Create::Target(group, category) => json!(["target", group, category]),
	}
}

fn create(value: &Value) -> Option<Create> {
	let parts = value.as_array()?;
	let at = |index: usize| index_at(parts.get(index)?);
	Some(match (parts.first()?.as_str()?, parts.len()) {
		("budget", 1) => Create::Budget,
		("account", 1) => Create::Account,
		("group", 2) => Create::Group(at(1)?),
		("category", 3) => Create::Category(at(1)?, at(2)?),
		("target", 3) => Create::Target(at(1)?, at(2)?),
		_ => return None,
	})
}

fn encode(draft: &SetupDraft) -> Value {
	let progress = &draft.progress;
	json!({
		"name": draft.name,
		"kind": draft.kind,
		"currency": draft.currency,
		"country": draft.country,
		"tax": draft.tax,
		"taxLater": draft.tax_later,
		"zone": draft.zone,
		"ownZone": draft.own_zone,
		"yearEnd": draft.year_end,
		"accountName": draft.account_name,
		"accountKind": draft.account_kind,
		"accountCurrency": draft.account_currency,
		"balance": draft.balance,
		"skipAccount": draft.skip_account,
		"starter": starter_word(draft.starter),
		"groups": draft.groups.iter().map(|group| json!({
			"name": group.name,
			"categories": group.categories.iter().map(|category| json!({
				"name": category.name,
				"keep": category.keep,
				"target": category.target,
			})).collect::<Vec<_>>(),
		})).collect::<Vec<_>>(),
		"firstRun": draft.first_run,
		"banks": draft.banks.iter().map(|bank| json!({
			"connection": bank.connection,
			"name": bank.name,
			"accounts": bank.accounts.iter().map(|account| json!({
				"id": account.id,
				"name": account.name,
				"currency": account.currency,
				"balanceMinor": account.balance_minor,
			})).collect::<Vec<_>>(),
		})).collect::<Vec<_>>(),
		"progress": {
			"entityId": progress.entity_id,
			"account": progress.account,
			"groups": progress.groups.iter().map(|(group, id)| json!([group, id])).collect::<Vec<_>>(),
			"categories": progress.categories.iter()
				.map(|((group, category), id)| json!([group, category, id]))
				.collect::<Vec<_>>(),
			"goals": progress.goals.iter().map(|(group, category)| json!([group, category])).collect::<Vec<_>>(),
			"knownEntities": progress.known_entities,
			"started": progress.started,
			"failed": progress.failed.map(|(create, lost)| json!([create_value(create), lost])),
			"noRate": progress.no_rate,
		},
	})
}

fn text(value: &Value, name: &str) -> Option<String> {
	value.get(name)?.as_str().map(str::to_owned)
}

/// Text that may be absent: the outer `None` is a value that is not text.
fn optional(value: &Value, name: &str) -> Option<Option<String>> {
	match value.get(name)? {
		Value::Null => Some(None),
		text => Some(Some(text.as_str()?.to_owned())),
	}
}

fn flag(value: &Value, name: &str) -> Option<bool> {
	value.get(name)?.as_bool()
}

fn list<'a>(value: &'a Value, name: &str) -> Option<&'a Vec<Value>> {
	value.get(name)?.as_array()
}

fn index_at(value: &Value) -> Option<usize> {
	usize::try_from(value.as_u64()?).ok()
}

/// Where tax is paid, as `encode` writes it: what was not said is left out.
fn tax(value: &Value) -> Option<TaxCountryAnswer> {
	let said = |name: &str| match value.get(name) {
		None => Some(None),
		Some(_) => optional(value, name),
	};
	Some(TaxCountryAnswer {
		country_code: text(value, "countryCode")?,
		basis: match value.get("basis") {
			None => None,
			Some(basis) => Some(serde_json::from_value(basis.clone()).ok()?),
		},
		starts_on: said("startsOn")?,
		ends_on: said("endsOn")?,
	})
}

fn decode(value: &Value) -> Option<SetupDraft> {
	let groups = list(value, "groups")?
		.iter()
		.map(|group| {
			Some(GroupDraft {
				name: text(group, "name")?,
				categories: list(group, "categories")?
					.iter()
					.map(|category| {
						Some(CategoryDraft {
							name: text(category, "name")?,
							keep: flag(category, "keep")?,
							target: text(category, "target")?,
						})
					})
					.collect::<Option<_>>()?,
			})
		})
		.collect::<Option<Vec<_>>>()?;
	let banks = list(value, "banks")?
		.iter()
		.map(|bank| {
			Some(LinkedBank {
				connection: text(bank, "connection")?,
				name: optional(bank, "name")?,
				accounts: list(bank, "accounts")?
					.iter()
					.map(|account| {
						Some(LinkedAccount {
							id: text(account, "id")?,
							name: text(account, "name")?,
							currency: text(account, "currency")?,
							balance_minor: account.get("balanceMinor")?.as_i64()?,
						})
					})
					.collect::<Option<_>>()?,
			})
		})
		.collect::<Option<Vec<_>>>()?;
	let saved = value.get("progress")?;
	let pair = |item: &Value| -> Option<(usize, usize)> {
		let parts = item.as_array()?;
		Some((index_at(parts.first()?)?, index_at(parts.get(1)?)?))
	};
	let progress = Progress {
		entity_id: optional(saved, "entityId")?,
		account: flag(saved, "account")?,
		groups: list(saved, "groups")?
			.iter()
			.map(|item| {
				let parts = item.as_array()?;
				Some((
					index_at(parts.first()?)?,
					parts.get(1)?.as_str()?.to_owned(),
				))
			})
			.collect::<Option<_>>()?,
		categories: list(saved, "categories")?
			.iter()
			.map(|item| Some((pair(item)?, item.get(2)?.as_str()?.to_owned())))
			.collect::<Option<_>>()?,
		goals: list(saved, "goals")?
			.iter()
			.map(pair)
			.collect::<Option<_>>()?,
		known_entities: list(saved, "knownEntities")?
			.iter()
			.map(|id| id.as_str().map(str::to_owned))
			.collect::<Option<_>>()?,
		started: flag(saved, "started")?,
		failed: match saved.get("failed")? {
			Value::Null => None,
			failed => Some((create(failed.get(0)?)?, failed.get(1)?.as_bool()?)),
		},
		no_rate: flag(saved, "noRate")?,
	};
	let draft = SetupDraft {
		name: text(value, "name")?,
		kind: serde_json::from_value::<EntityKind>(value.get("kind")?.clone()).ok()?,
		currency: text(value, "currency")?,
		country: text(value, "country")?,
		tax: list(value, "tax")?.iter().map(tax).collect::<Option<_>>()?,
		// Only an offer on the first step, which the trip leaves behind.
		tax_hint: None,
		tax_later: flag(value, "taxLater")?,
		zone: text(value, "zone")?,
		own_zone: flag(value, "ownZone")?,
		year_end: optional(value, "yearEnd")?,
		account_name: text(value, "accountName")?,
		account_kind: serde_json::from_value::<AccountKind>(value.get("accountKind")?.clone())
			.ok()?,
		account_currency: optional(value, "accountCurrency")?,
		balance: text(value, "balance")?,
		skip_account: flag(value, "skipAccount")?,
		starter: starter(value.get("starter")?.as_str()?)?,
		groups,
		first_run: flag(value, "firstRun")?,
		banks,
		progress,
	};
	draft.indices_hold().then_some(draft)
}

impl SetupDraft {
	/// Whether every group and category the progress names is in the
	/// draft, so nothing read back points past its lists.
	fn indices_hold(&self) -> bool {
		let group = |group: usize| group < self.groups.len();
		let category = |group: usize, category: usize| {
			self.groups
				.get(group)
				.is_some_and(|draft| category < draft.categories.len())
		};
		let progress = &self.progress;
		progress.groups.iter().all(|(index, _)| group(*index))
			&& progress
				.categories
				.iter()
				.all(|((index, item), _)| category(*index, *item))
			&& progress
				.goals
				.iter()
				.all(|(index, item)| category(*index, *item))
			&& progress.failed.is_none_or(|(failed, _)| match failed {
				Create::Budget | Create::Account => true,
				Create::Group(index) => group(index),
				Create::Category(index, item) | Create::Target(index, item) => {
					category(index, item)
				}
			})
	}
}

#[cfg(test)]
mod tests {
	use openbudget_api::TaxBasis;

	use super::*;
	use crate::services::setup::CurrencyOf;
	use crate::test_api::Fixture;
	use crate::test_api::credentials;

	fn travelled() -> SetupDraft {
		let mut draft = SetupDraft::new("GBP", Some("GB"), None, None);
		draft.name = "Kit household".into();
		draft.kind = EntityKind::SoleTrader;
		draft.year_end = Some("04-05".into());
		draft.set_tax(vec![
			TaxCountryAnswer::new("GB"),
			TaxCountryAnswer {
				basis: Some(TaxBasis::Liable),
				starts_on: Some("2026-01-05".into()),
				..TaxCountryAnswer::new("US")
			},
		]);
		draft.account_kind = AccountKind::Savings;
		draft.set_currency(CurrencyOf::Account, "USD".into());
		draft.balance = "-12.50".into();
		draft.groups[0].categories[1].keep = false;
		draft.groups[0].categories[0].target = "900".into();
		draft.banks.push(LinkedBank {
			connection: "bank-1".into(),
			name: Some("Example Bank".into()),
			accounts: vec![LinkedAccount {
				id: "a".into(),
				name: "Everyday".into(),
				currency: "USD".into(),
				balance_minor: 9_123,
			}],
		});
		draft.progress.entity_id = Some("home".into());
		draft.progress.known_entities = vec!["older".into()];
		draft.progress.groups.push((0, "bills".into()));
		draft.progress.categories.push(((0, 0), "rent".into()));
		draft.progress.goals.push((0, 0));
		draft.progress.failed = Some((Create::Category(0, 2), true));
		draft
	}

	fn take(session: &Session) -> Option<SetupDraft> {
		session.setup().carried.take(session)
	}

	#[tokio::test]
	async fn the_answers_come_back_once_for_the_same_account() {
		let api = Fixture::new().await;
		let draft = travelled();
		assert!(save(&api.session, &draft));
		let written = read().unwrap();
		assert!(!written.contains("test-token") && !written.contains("refresh-token"));
		assert_eq!(take(&api.session), Some(draft));
		assert_eq!(read(), None, "read once");
		assert_eq!(take(&api.session), None);
	}

	/// Saying later is an answer, and the country offered is not one.
	#[tokio::test]
	async fn saying_where_tax_is_paid_later_comes_back_as_said() {
		let api = Fixture::new().await;
		let mut draft = SetupDraft::suggested(Some("Europe/London"), None, None);
		assert_eq!(draft.tax_hint, Some("GB"));
		draft.say_tax_later();
		assert!(save(&api.session, &draft));
		draft.tax_hint = None;
		assert_eq!(take(&api.session), Some(draft));
	}

	#[tokio::test]
	async fn another_account_never_gets_them_and_they_are_cleared() {
		let api = Fixture::new().await;
		assert!(save(&api.session, &travelled()));
		let mut other = credentials("other-token");
		other.auth_user_id = "someone-else".into();
		let elsewhere = Fixture::signed_out().await;
		elsewhere.session.sign_in(other);
		assert_eq!(take(&elsewhere.session), None);
		assert_eq!(read(), None, "cleared, not left for the next account");
		assert_eq!(take(&api.session), None);
	}

	#[tokio::test]
	async fn nobody_signed_in_leaves_them_for_the_account_that_signs_in() {
		let api = Fixture::new().await;
		assert!(save(&api.session, &travelled()));
		let signed_out = Fixture::signed_out().await;
		assert!(!save(&signed_out.session, &travelled()));
		assert_eq!(take(&signed_out.session), None);
		assert_eq!(read(), None, "they wait in memory, not in the tab");
		signed_out.session.sign_in(credentials("test-token"));
		assert_eq!(take(&signed_out.session), Some(travelled()));
	}

	/// The person can come back to any page, not only to setup.
	#[tokio::test]
	async fn opening_the_app_anywhere_takes_them_out_of_the_tab() {
		let api = Fixture::new().await;
		for signs_out in [false, true] {
			assert!(save(&api.session, &travelled()));
			let opened = Fixture::new().await;
			opened.session.setup().open_after_trip();
			assert_eq!(read(), None);
			if signs_out {
				opened.session.setup().clear();
			}
			assert_eq!(take(&opened.session).is_some(), !signs_out);
		}
	}

	#[tokio::test]
	async fn unreadable_answers_are_absent() {
		let api = Fixture::new().await;
		let mut pointing_past = travelled();
		pointing_past.progress.groups.push((9, "gone".into()));
		let good = encode(&travelled());
		let mut wrong_kind = good.clone();
		wrong_kind["kind"] = json!("castle");
		let mut no_name = good.clone();
		no_name.as_object_mut().unwrap().remove("name");
		let mut no_tax_country = good.clone();
		no_tax_country["tax"][0] = json!({"basis": "resident"});
		for written in [
			"not json".to_owned(),
			json!({"version": 2, "user": "test-user", "draft": good}).to_string(),
			json!({"version": 1, "user": "test-user"}).to_string(),
			json!({"version": 1, "user": "test-user", "draft": encode(&pointing_past)}).to_string(),
			json!({"version": 1, "user": "test-user", "draft": wrong_kind}).to_string(),
			json!({"version": 1, "user": "test-user", "draft": no_name}).to_string(),
			json!({"version": 1, "user": "test-user", "draft": no_tax_country}).to_string(),
		] {
			write(Some(&written));
			assert_eq!(take(&api.session), None, "{written}");
			assert_eq!(read(), None);
		}
	}

	#[tokio::test]
	async fn signing_out_and_finishing_clear_them() {
		let api = Fixture::new().await;
		let memory = api.session.setup();
		memory.start(travelled());
		assert!(save(&api.session, &travelled()));
		memory.finish(&api.session);
		assert_eq!(read(), None);
		assert!(save(&api.session, &travelled()));
		api.session.setup().clear();
		assert_eq!(read(), None);
		assert!(save(&api.session, &travelled()));
		let mut other = credentials("other-token");
		other.auth_user_id = "someone-else".into();
		api.session.sign_in(other);
		assert_eq!(
			read(),
			None,
			"another account signing in signs the first out"
		);
	}
}
