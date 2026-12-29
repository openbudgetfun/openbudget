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
use openbudget_api::Error;
use openbudget_api::ServerException;
use openbudget_api::invoice::Contact;
use openbudget_api::invoice::InvoiceDetail;
use openbudget_api::invoice::InvoiceList;
use openbudget_api::invoice::InvoiceProfileView;
use openbudget_api::invoice::InvoiceStatus;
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
	pub(crate) editing_contact: bool,
	pub(crate) archiving_contact: bool,
	pub(crate) detail: Option<InvoiceDetail>,
	pub(crate) draft: Option<DraftForm>,
	pub(crate) details: Option<DetailsForm>,
	pub(crate) panel: Panel,
	/// What is being saved, said while the controls wait.
	pub(crate) busy: Option<String>,
	pub(crate) failure: Option<String>,
	pub(crate) logo_failure: Option<String>,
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
	if let Some(message) = crate::services::books::refusal(error) {
		return message.into();
	}
	match error {
		SessionError::Request(Error::Server {
			exception: Some(ServerException::FxRateUnavailable),
			..
		}) => En.books_fx_failed().into(),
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
		self.read(false);
	}

	/// Reads the invoice list again in the background. A read that fails
	/// keeps the list on screen and says nothing.
	pub(crate) fn refresh(&self) {
		self.read(true);
	}

	fn read(&self, quiet: bool) {
		if !self.active() {
			return;
		}
		self.state.update(|state| {
			if state.list.is_none() {
				state.load = Load::Pending;
			}
			if !quiet {
				state.failure = None;
			}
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
			let profile = profile.ok();
			if profile.is_none() && !quiet {
				screen.change(|state| state.failure = Some(En.books_profile_failed().into()));
			}
			let business = screen.business_name();
			if screen.route.view.as_deref() == Some("details") {
				let Some(profile) = profile else {
					screen.change(|state| state.load = Load::Failed);
					return;
				};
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
					if profile.is_some() || !quiet {
						state.profile = profile;
					}
					match list {
						Ok(list) => {
							state.list = Some(list);
							state.load = Load::Ready;
						}
						Err(_) if quiet && state.list.is_some() => {}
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
				.unwrap_or_else(|_| {
					screen.change(|state| state.failure = Some(En.books_contacts_failed().into()));
					Vec::new()
				});
			if invoice == "new" {
				let Some(profile) = profile else {
					screen.change(|state| state.load = Load::Failed);
					return;
				};
				let entity = match screen.session.budget_entity(&entity_id) {
					Some(entity) => entity,
					None => {
						let result = screen
							.session
							.request(|client, token| {
								let id = entity_id.clone();
								async move { client.entity(&token, &id).await }
							})
							.await;
						let Some(entity) =
							result.ok().filter(|e| e.id.as_ref() == Some(&entity_id))
						else {
							screen.change(|state| state.load = Load::Failed);
							return;
						};
						if !screen.active() {
							return;
						}
						screen.session.remember_entities([entity.clone()]);
						entity
					}
				};
				let form =
					DraftForm::new(&profile.profile, &entity.base_currency_code, screen.today());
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
				state.profile = profile;
				state.contacts = contacts;
				match detail {
					Ok(detail)
						if detail.invoice.entity_id != entity_id
							|| detail.invoice.id.as_ref() != Some(&invoice) =>
					{
						state.load = Load::Missing
					}
					Ok(detail) => {
						state.draft = (detail.invoice.status == InvoiceStatus::Draft)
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
			let file = match picked.await {
				Ok(Some(crate::services::intake::Incoming::File(file))) => file,
				Ok(None) => return,
				_ => {
					screen.change(|state| {
						state.logo_failure = Some(En.books_logo_pick_failed().into())
					});
					return;
				}
			};
			if file.size > 1024 * 1024 {
				screen.change(|state| state.logo_failure = Some(En.invoices_logo_size().into()));
				return;
			}
			let mime = file.mime.clone().unwrap_or_default();
			let Some(bytes) = file
				.bytes
				.clone()
				.filter(|_| mime == "image/png" || mime == "image/jpeg")
			else {
				screen
					.change(|state| state.logo_failure = Some(En.invoices_logo_kind().to_owned()));
				return;
			};
			if bytes.len() > 1024 * 1024 {
				screen
					.change(|state| state.logo_failure = Some(En.invoices_logo_size().to_owned()));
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
				Ok(profile) => screen.finish(|state| {
					state.profile = Some(profile);
					state.logo_failure = None;
				}),
				Err(error) => screen.finish(|state| state.logo_failure = Some(failure(&error))),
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
				Ok(profile) => screen.finish(|state| {
					state.profile = Some(profile);
					state.logo_failure = None;
				}),
				Err(error) => screen.finish(|state| state.logo_failure = Some(failure(&error))),
			}
		});
	}

	pub(crate) fn change_contact(&self, archive: bool) {
		let Some((customer, contact)) = self.state.with_untracked(|s| {
			let customer = s.draft.as_ref()?.customer.clone();
			let contact = s
				.contacts
				.iter()
				.find(|c| c.id == customer.contact_id)?
				.clone();
			Some((customer, contact))
		}) else {
			return;
		};
		let Some(key) = contact.id else { return };
		if !self.begin(En.invoices_saving()) {
			return;
		}
		let screen = self.clone();
		tasks::spawn(async move {
			let id = screen.route.entity_id.clone();
			let input = openbudget_api::invoice::ContactInput {
				contact_id: Some(key.clone()),
				name: customer.name.trim().to_owned(),
				email: Some(customer.email).filter(|s| !s.trim().is_empty()),
				address_lines: Some(customer.address).filter(|s| !s.trim().is_empty()),
				phone: contact.phone,
				tax_number: contact.tax_number,
				city: contact.city,
				postal_code: contact.postal_code,
				region: contact.region,
				country_code: contact.country_code,
			};
			let result = screen
				.session
				.request_once(screen.generation, |client, token| {
					let key = key.clone();
					async move {
						if archive {
							client.archive_contact(&token, &key).await?;
							Ok(None)
						} else {
							client
								.save_invoice_contact(&token, &id, &input)
								.await
								.map(Some)
						}
					}
				})
				.await;
			match result {
				Err(error) => screen.fail(&error),
				Ok(saved) => screen.finish(|state| {
					state.editing_contact = false;
					state.archiving_contact = false;
					state.contacts.retain(|c| c.id.as_ref() != Some(&key));
					if let Some(draft) = &mut state.draft {
						draft.customer = saved
							.as_ref()
							.map(draft::CustomerForm::from_contact)
							.unwrap_or_default();
					}
					if let Some(c) = saved {
						state.contacts.push(c)
					}
				}),
			}
		});
	}

	/// Saves the draft, saving a typed-in customer first; then issues it
	/// when `issue` is set and nothing is missing.
	pub(crate) fn save_draft(&self, issue: bool) {
		if self
			.state
			.with_untracked(|s| s.editing_contact || s.archiving_contact)
		{
			return;
		}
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
			// Keep the server id even when issuing fails. Retrying edits this draft.
			screen.change(|state| {
				if let Some(draft) = &mut state.draft {
					draft.invoice_id = detail.invoice.id.clone();
				}
				state.detail = Some(detail.clone());
			});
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
			let new = screen.route.invoice.as_deref() == Some("new");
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
		F: Fn(openbudget_api::Client, String, String) -> Fut + Send + Sync + 'static,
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
		let Some(amount) = crate::components::number_field::amount(&amount, decimals, false)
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
		if let Some(reason) = crate::services::display::originals_withheld() {
			self.change(|state| state.failure = Some(reason.to_owned()));
			return;
		}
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
