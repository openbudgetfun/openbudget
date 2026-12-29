//! Presentation shared by the tax routes, Plan and the register.
use openbudget_api::Entity;
use openbudget_api::EntityKind;
use openbudget_api::EntityRole;
use openbudget_api::Error;
use openbudget_api::ServerException;
use openbudget_api::tax::WriteProblem;
use openbudget_messages::En;
use openbudget_messages::Messages;

use crate::services::session::Session;
use crate::services::session::SessionError;

pub(crate) fn pack(country: &str) -> bool {
	matches!(country, "GB" | "US" | "DE" | "NG")
}

pub(crate) fn country_and_currency(code: &str) -> (&'static str, &'static str) {
	match code {
		"US" => (En.tax_country_us(), "USD"),
		"DE" => (En.tax_country_de(), "EUR"),
		"NG" => (En.tax_country_ng(), "NGN"),
		_ => (En.tax_country_gb(), "GBP"),
	}
}

pub(crate) fn kind_label(kind: EntityKind) -> &'static str {
	match kind {
		EntityKind::Individual => En.tax_q_common_entity_kind_individual(),
		EntityKind::SoleTrader => En.tax_q_common_entity_kind_sole_trader(),
		EntityKind::Company => En.tax_q_common_entity_kind_company(),
	}
}

pub(crate) async fn books(session: &Session, entity: &Entity) -> Result<(), &'static str> {
	if entity.archived_at.is_some() {
		return Err(En.tax_archived());
	}
	if session.is_account(&entity.owner_id) {
		return Ok(());
	}
	let id = entity.id.clone().ok_or(En.tax_access_error())?;
	let members = session
		.request(move |client, token| {
			let id = id.clone();
			async move { client.entity_members(&token, &id).await }
		})
		.await
		.map_err(|_| En.tax_access_error())?;
	if members.iter().any(|member| {
		session.is_account(&member.user_id)
			&& matches!(
				member.role,
				EntityRole::Owner | EntityRole::Admin | EntityRole::Accountant
			)
	}) {
		Ok(())
	} else {
		Err(En.tax_books_only())
	}
}

pub(crate) fn exception(error: &SessionError) -> Option<ServerException> {
	match error {
		SessionError::Request(Error::Server { exception, .. }) => *exception,
		_ => None,
	}
}

pub(crate) fn problem(error: &SessionError, fallback: &'static str) -> &'static str {
	match exception(error) {
		Some(ServerException::TaxWrite(reason)) => match reason {
			WriteProblem::Archived => En.tax_archived(),
			WriteProblem::Reconciled => En.tax_reconciled(),
			WriteProblem::Transfer => En.tax_transfer(),
			WriteProblem::Posted => En.tax_posted(),
			WriteProblem::Changed => En.tax_changed(),
			WriteProblem::Locked => En.tax_locked(),
			WriteProblem::Sales => En.tax_transaction_sales_tax_error(),
			WriteProblem::Category => En.tax_invalid_code(),
		},
		Some(ServerException::TaxRulesUnavailable) => En.tax_rules_unavailable_message(),
		Some(ServerException::FxRateUnavailable) => En.tax_fx_error(),
		Some(ServerException::Forbidden) => En.tax_books_only(),
		Some(ServerException::NotFound) => En.tax_missing_row(),
		_ => fallback,
	}
}

pub(crate) mod coding;
pub(crate) mod countries;
pub(crate) mod evidence;
pub(crate) mod summary;

#[cfg(test)]
mod labels;
