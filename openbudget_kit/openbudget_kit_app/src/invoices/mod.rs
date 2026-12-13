//! Sales invoices: the list of what customers owe, the business details and
//! brand printed on every invoice, drafts, and an issued invoice with its
//! sends, payments, reminders and void.
//!
//! The server numbers, totals, renders and emails. This screen keeps what
//! the owner types until it is saved, and works out a running total the way
//! the server will.

pub(crate) mod draft;
mod view;

use leptoskit::prelude::*;
use openbudget_api_client::Error;
use openbudget_api_client::ServerException;
use openbudget_api_client::invoice::Contact;
use openbudget_api_client::invoice::InvoiceDetail;
use openbudget_api_client::invoice::InvoiceList;
use openbudget_api_client::invoice::InvoiceProfileView;
use openbudget_api_client::invoice::InvoiceStatus;
use openbudget_messages::En;
use openbudget_messages::Messages;
pub(crate) use view::page;

use self::draft::DetailsForm;
use self::draft::DraftForm;
use crate::components::calendar::DatePicker;
use crate::routes::Invoices;
use crate::routes::Navigation;
use crate::routes::Route as AppRoute;
use crate::services::entity_today;
use crate::services::session::Session;
use crate::services::session::SessionError;
use crate::services::tasks;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Load {
	#[default]
	Pending,
	Ready,
	Failed,
	Missing,
}

/// A form that opens under an issued invoice.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Panel {
	#[default]
	None,
	Send {
		to: String,
		message: String,
	},
	Payment {
		amount: String,
		paid_on: chrono::NaiveDate,
		note: String,
	},
	Void {
		reason: String,
	},
}

#[derive(Clone, Default)]
pub(crate) struct State {
	pub(crate) load: Load,
	pub(crate) list: Option<InvoiceList>,
	pub(crate) profile: Option<InvoiceProfileView>,
	pub(crate) contacts: Vec<Contact>,
	pub(crate) detail: Option<InvoiceDetail>,
	pub(crate) draft: Option<DraftForm>,
	pub(crate) details: Option<DetailsForm>,
	pub(crate) panel: Panel,
	/// What is being saved, said while the controls wait.
	pub(crate) busy: Option<String>,
	pub(crate) failure: Option<String>,
	pub(crate) notice: Option<String>,
}

#[derive(Clone)]
pub(crate) struct Screen {
	pub(crate) route: Invoices,
	pub(crate) navigation: Navigation,
	pub(crate) session: Session,
	pub(crate) generation: u64,
	pub(crate) state: RwSignal<State>,
	pub(crate) calendar: DatePicker,
	pub(crate) paid_calendar: DatePicker,
}

/// The owner's words for a request that failed.
fn failure(error: &SessionError) -> String {
	match error {
		SessionError::Request(Error::Server {
			exception: Some(ServerException::Validation),
			..
		}) => En.invoices_check_details().to_owned(),
		SessionError::Request(Error::Server {
			exception: Some(ServerException::Forbidden),
			..
		}) => En.invoices_not_allowed().to_owned(),
		SessionError::Request(Error::Server { status: 502, .. }) => {
			En.invoices_email_failed().to_owned()
		}
		_ => En.invoices_try_again().to_owned(),
	}
}

impl Screen {
	pub(crate) fn active(&self) -> bool {
		self.session.generation() == self.generation
			&& self.navigation.current() == AppRoute::Invoices(self.route.clone())
			&& self.state.try_with_untracked(|_| ()).is_some()
	}

	pub(crate) fn change(&self, update: impl FnOnce(&mut State)) {
		if self.active() {
			self.state.update(update);
		}
	}

	pub(crate) fn today(&self) -> chrono::NaiveDate {
		let zone = self
			.session
			.budget_entity(&self.route.entity_id)
			.map(|entity| entity.time_zone)
			.unwrap_or_else(|| "UTC".to_owned());
		entity_today(&zone).unwrap_or_default()
	}

	fn currency(&self) -> String {
		self.session
			.budget_entity(&self.route.entity_id)
			.map(|entity| entity.base_currency_code)
			.unwrap_or_else(|| "GBP".to_owned())
	}

	pub(crate) fn business_name(&self) -> String {
		self.session
			.budget_entity(&self.route.entity_id)
			.map(|entity| entity.name)
			.unwrap_or_default()
	}

	pub(crate) fn go(&self, invoice: Option<String>, view: Option<&str>) {
		self.navigation.navigate(Invoices {
			entity_id: self.route.entity_id.clone(),
			invoice,
			view: view.map(str::to_owned),
		});
	}

	fn replace(&self, invoice: Option<String>) {
		self.navigation.replace(Invoices {
			entity_id: self.route.entity_id.clone(),
			invoice,
			view: None,
		});
	}

	/// Reads what this page shows.
	pub(crate) fn load(&self) {
		if !self.active() {
			return;
		}
		self.state.update(|state| {
			state.load = Load::Pending;
			state.failure = None;
		});
		let screen = self.clone();
		tasks::spawn(async move {
			let entity_id = screen.route.entity_id.clone();
			let profile = screen
				.session
				.request(|client, token| {
					let entity_id = entity_id.clone();
					async move { client.invoice_profile(&token, &entity_id).await }
				})
				.await;
			let Ok(profile) = profile else {
				screen.change(|state| state.load = Load::Failed);
				return;
			};
			if profile.historical_only
				&& (screen.route.invoice.as_deref() == Some("new")
					|| screen.route.view.as_deref() == Some("details"))
			{
				screen.change(|state| state.load = Load::Missing);
				return;
			}
			let business = screen.business_name();
			if screen.route.view.as_deref() == Some("details") {
				screen.change(|state| {
					state.details = Some(DetailsForm::from_profile(&profile.profile, &business));
					state.profile = Some(profile);
					state.load = Load::Ready;
				});
				return;
			}
			let Some(invoice) = screen.route.invoice.clone() else {
				let list = screen
					.session
					.request(|client, token| {
						let entity_id = entity_id.clone();
						async move { client.list_invoices(&token, &entity_id).await }
					})
					.await;
				screen.change(|state| {
					state.profile = Some(profile);
					match list {
						Ok(list) => {
							state.list = Some(list);
							state.load = Load::Ready;
						}
						Err(_) => state.load = Load::Failed,
					}
				});
				return;
			};
			let contacts = screen
				.session
				.request(|client, token| {
					let entity_id = entity_id.clone();
					async move { client.invoice_contacts(&token, &entity_id).await }
				})
				.await
				.unwrap_or_default();
			if invoice == "new" {
				let form = DraftForm::new(&profile.profile, &screen.currency(), screen.today());
				screen.change(|state| {
					state.draft = Some(form);
					state.profile = Some(profile);
					state.contacts = contacts;
					state.load = Load::Ready;
				});
				return;
			}
			let detail = screen
				.session
				.request(|client, token| {
					let invoice = invoice.clone();
					async move { client.invoice(&token, &invoice).await }
				})
				.await;
			screen.change(|state| {
				state.profile = Some(profile);
				state.contacts = contacts;
				match detail {
					Ok(detail) => {
						state.draft = (detail.form != "historical"
							&& detail.invoice.status == InvoiceStatus::Draft)
							.then(|| DraftForm::from_detail(&detail));
						state.detail = Some(detail);
						state.load = Load::Ready;
					}
					Err(SessionError::Request(Error::Server {
						exception: Some(ServerException::NotFound),
						..
					})) => state.load = Load::Missing,
					Err(_) => state.load = Load::Failed,
				}
			});
		});
	}

	/// Starts saving, unless something else is.
	fn begin(&self, busy: &str) -> bool {
		self.active()
			&& self
				.state
				.try_update(|state| {
					if state.busy.is_some() {
						return false;
					}
					state.busy = Some(busy.to_owned());
					state.failure = None;
					state.notice = None;
					true
				})
				.unwrap_or(false)
	}

	fn finish(&self, update: impl FnOnce(&mut State)) {
		self.change(|state| {
			state.busy = None;
			update(state);
		});
	}

	fn fail(&self, error: &SessionError) {
		let message = failure(error);
		self.finish(|state| state.failure = Some(message));
	}

	/// Saves the business details, then returns to the list.
	pub(crate) fn save_details(&self) {
		let Some((form, saved)) = self
			.state
			.with_untracked(|state| Some((state.details.clone()?, state.profile.clone()?)))
		else {
			return;
		};
		let input = match form.input(&saved.profile, saved.lowest_next_number) {
			Ok(input) => input,
			Err(problem) => {
				self.change(|state| {
					if let Some(details) = &mut state.details {
						details.problem = Some(problem);
					}
				});
				return;
			}
		};
		if !self.begin(En.invoices_saving()) {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let entity_id = screen.route.entity_id.clone();
			let result = screen
				.session
				.request(|client, token| {
					let (entity_id, input) = (entity_id.clone(), input.clone());
					async move {
						client
							.save_invoice_profile(&token, &entity_id, &input)
							.await
					}
				})
				.await;
			match result {
				Ok(profile) => {
					screen.finish(|state| {
						state.profile = Some(profile);
						if let Some(details) = &mut state.details {
							details.problem = None;
						}
					});
					if screen.active() {
						screen.replace(None);
					}
				}
				Err(error) => screen.fail(&error),
			}
		});
	}

	/// Asks for a PNG or JPEG and makes it the logo.
	pub(crate) fn pick_logo(&self) {
		if !self.active() {
			return;
		}
		// The chooser opens now, while the press still counts as the owner's.
		let picked =
			crate::components::intake::pick_source(crate::components::intake::Source::File);
		let screen = self.clone();
		tasks::spawn(async move {
			let Ok(Some(crate::services::intake::Incoming::File(file))) = picked.await else {
				return;
			};
			let mime = file.mime.clone().unwrap_or_default();
			let Some(bytes) = file
				.bytes
				.clone()
				.filter(|_| mime == "image/png" || mime == "image/jpeg")
			else {
				screen.change(|state| state.failure = Some(En.invoices_logo_kind().to_owned()));
				return;
			};
			if bytes.len() > 1024 * 1024 {
				screen.change(|state| state.failure = Some(En.invoices_logo_size().to_owned()));
				return;
			}
			if !screen.begin(En.invoices_logo_saving()) {
				return;
			}
			let entity_id = screen.route.entity_id.clone();
			let result = screen
				.session
				.request(|client, token| {
					let (entity_id, bytes) = (entity_id.clone(), bytes.clone());
					async move { client.set_invoice_logo(&token, &entity_id, &bytes).await }
				})
				.await;
			match result {
				Ok(profile) => screen.finish(|state| state.profile = Some(profile)),
				Err(error) => screen.fail(&error),
			}
		});
	}

	pub(crate) fn clear_logo(&self) {
		if !self.begin(En.invoices_logo_removing()) {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let entity_id = screen.route.entity_id.clone();
			let result = screen
				.session
				.request(|client, token| {
					let entity_id = entity_id.clone();
					async move { client.clear_invoice_logo(&token, &entity_id).await }
				})
				.await;
			match result {
				Ok(profile) => screen.finish(|state| state.profile = Some(profile)),
				Err(error) => screen.fail(&error),
			}
		});
	}

	/// Saves the draft, saving a typed-in customer first; then issues it
	/// when `issue` is set and nothing is missing.
	pub(crate) fn save_draft(&self, issue: bool) {
		let Some(form) = self.state.with_untracked(|state| state.draft.clone()) else {
			return;
		};
		if let Err(problem) = form.input(None) {
			self.change(|state| {
				if let Some(draft) = &mut state.draft {
					draft.problem = Some(problem);
				}
			});
			return;
		}
		if !self.begin(if issue {
			En.invoices_issuing()
		} else {
			En.invoices_saving()
		}) {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let entity_id = screen.route.entity_id.clone();
			let mut contact_id = None;
			if let Some(customer) = form.customer.input() {
				let saved = screen
					.session
					.request(|client, token| {
						let (entity_id, customer) = (entity_id.clone(), customer.clone());
						async move {
							client
								.save_invoice_contact(&token, &entity_id, &customer)
								.await
						}
					})
					.await;
				match saved {
					Ok(contact) => {
						contact_id = contact.id.clone();
						screen.change(|state| {
							state.contacts.push(contact.clone());
							if let Some(draft) = &mut state.draft {
								draft.customer = draft::CustomerForm::from_contact(&contact);
							}
						});
					}
					Err(error) => return screen.fail(&error),
				}
			}
			let Ok(input) = form.input(contact_id) else {
				return screen.finish(|_| {});
			};
			let saved = screen
				.session
				.request(|client, token| {
					let (entity_id, input) = (entity_id.clone(), input.clone());
					async move { client.save_invoice_draft(&token, &entity_id, &input).await }
				})
				.await;
			let mut detail = match saved {
				Ok(detail) => detail,
				Err(error) => return screen.fail(&error),
			};
			if issue && detail.missing.is_empty() {
				let id = detail.invoice.id.clone().unwrap_or_default();
				let issued = screen
					.session
					.request(|client, token| {
						let id = id.clone();
						async move { client.issue_invoice(&token, &id).await }
					})
					.await;
				match issued {
					Ok(issued) => detail = issued,
					Err(error) => return screen.fail(&error),
				}
			}
			let new = form.invoice_id.is_none();
			let id = detail.invoice.id.clone();
			let issued = detail.invoice.status != InvoiceStatus::Draft;
			screen.finish(|state| {
				state.draft = (!issued).then(|| DraftForm::from_detail(&detail));
				state.notice = Some(
					if issued {
						En.invoices_issued_notice()
					} else if detail.missing.is_empty() {
						En.invoices_saved_notice()
					} else {
						En.invoices_saved_missing_notice()
					}
					.to_owned(),
				);
				state.detail = Some(detail);
			});
			if new && screen.active() {
				screen.replace(id);
			}
		});
	}

	pub(crate) fn delete_draft(&self) {
		let Some(id) = self.invoice_id() else {
			return self.replace(None);
		};
		if !self.begin(En.invoices_deleting()) {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let id = id.clone();
					async move { client.delete_invoice_draft(&token, &id).await }
				})
				.await;
			match result {
				Ok(()) => {
					screen.finish(|_| {});
					if screen.active() {
						screen.replace(None);
					}
				}
				Err(error) => screen.fail(&error),
			}
		});
	}

	fn invoice_id(&self) -> Option<String> {
		self.state
			.with_untracked(|state| state.detail.as_ref()?.invoice.id.clone())
	}

	pub(crate) fn open_panel(&self, panel: Panel) {
		self.change(|state| {
			state.panel = panel;
			state.failure = None;
		});
	}

	/// Runs `call` on the open invoice and shows what comes back.
	fn act<F, Fut>(&self, busy: &str, notice: Option<&str>, call: F)
	where
		F: Fn(openbudget_api_client::Client, String, String) -> Fut + Send + Sync + 'static,
		Fut: Future<Output = Result<InvoiceDetail, Error>>,
	{
		let Some(id) = self.invoice_id() else {
			return;
		};
		if !self.begin(busy) {
			return;
		}
		let notice = notice.map(str::to_owned);
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| call(client, token, id.clone()))
				.await;
			match result {
				Ok(detail) => screen.finish(|state| {
					state.detail = Some(detail);
					state.panel = Panel::None;
					state.notice = notice;
				}),
				Err(error) => screen.fail(&error),
			}
		});
	}

	pub(crate) fn send(&self) {
		let Panel::Send { to, message } = self.state.with_untracked(|state| state.panel.clone())
		else {
			return;
		};
		let to = Some(to.trim().to_owned()).filter(|to| !to.is_empty());
		let message = Some(message.trim().to_owned()).filter(|text| !text.is_empty());
		self.act(
			En.invoices_sending(),
			Some(En.invoices_sent_notice()),
			move |client, token, id| {
				let (to, message) = (to.clone(), message.clone());
				async move {
					client
						.send_invoice(&token, &id, to.as_deref(), message.as_deref())
						.await
				}
			},
		);
	}

	pub(crate) fn mark_sent(&self) {
		self.act(
			En.invoices_saving(),
			Some(En.invoices_marked_sent_notice()),
			|client, token, id| async move { client.mark_invoice_sent(&token, &id).await },
		);
	}

	pub(crate) fn set_reminders(&self, enabled: bool) {
		self.act(
			En.invoices_saving(),
			None,
			move |client, token, id| async move {
				client.set_invoice_reminders(&token, &id, enabled).await
			},
		);
	}

	pub(crate) fn record_payment(&self) {
		let Some((panel, currency, due)) = self.state.with_untracked(|state| {
			let detail = state.detail.as_ref()?;
			Some((
				state.panel.clone(),
				detail.invoice.currency_code.clone(),
				detail.amount_due_minor,
			))
		}) else {
			return;
		};
		let Panel::Payment {
			amount,
			paid_on,
			note,
		} = panel
		else {
			return;
		};
		let decimals = openbudget_money::currency_decimals_for_code(&currency);
		let Some(amount) = openbudget_money::parse_minor_units(&amount, decimals)
			.filter(|amount| *amount > 0 && *amount <= due)
		else {
			self.change(|state| state.failure = Some(En.invoices_payment_amount().to_owned()));
			return;
		};
		let note = Some(note.trim().to_owned()).filter(|note| !note.is_empty());
		let paid_on = paid_on.to_string();
		self.act(
			En.invoices_saving(),
			Some(En.invoices_payment_notice()),
			move |client, token, id| {
				let (paid_on, note) = (paid_on.clone(), note.clone());
				async move {
					client
						.record_invoice_payment(&token, &id, amount, &paid_on, note.as_deref())
						.await
				}
			},
		);
	}

	pub(crate) fn remove_payment(&self, payment_id: String) {
		if !self.begin(En.invoices_saving()) {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let result = screen
				.session
				.request(|client, token| {
					let payment_id = payment_id.clone();
					async move { client.remove_invoice_payment(&token, &payment_id).await }
				})
				.await;
			match result {
				Ok(detail) => screen.finish(|state| state.detail = Some(detail)),
				Err(error) => screen.fail(&error),
			}
		});
	}

	pub(crate) fn void(&self) {
		let Panel::Void { reason } = self.state.with_untracked(|state| state.panel.clone()) else {
			return;
		};
		let reason = Some(reason.trim().to_owned()).filter(|reason| !reason.is_empty());
		self.act(
			En.invoices_voiding(),
			Some(En.invoices_voided_notice()),
			move |client, token, id| {
				let reason = reason.clone();
				async move { client.void_invoice(&token, &id, reason.as_deref()).await }
			},
		);
	}

	pub(crate) fn open_pdf(&self) {
		let Some(url) = self
			.state
			.with_untracked(|state| state.detail.as_ref()?.pdf_url.clone())
		else {
			return;
		};
		let screen = self.clone();
		tasks::spawn(async move {
			if crate::receipt_entry::open_link(&url).await.is_err() {
				screen.change(|state| state.failure = Some(En.invoices_pdf_failed().to_owned()));
			}
		});
	}
}
