//! The agreement and other papers kept with an account: a signed credit
//! agreement, a car finance contract, a statement of terms. The file stays
//! private to the budget; the panel lists, opens and removes it.

use std::sync::Arc;

use leptoskit::native::Role;
use leptoskit::prelude::*;
use openbudget_serverpod_client::AccountDocument;

use super::Context;
use crate::components::calm::Unavailable;
use crate::components::ledger_icons::Icon;
use crate::components::ledger_layout;
use crate::services::account_terms;
use crate::services::tasks;

/// A file the person read with Jot, handed to the sheet that saves what was
/// read in it, so the sheet can keep it with the account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Original {
	pub(crate) name: String,
	pub(crate) mime: &'static str,
	pub(crate) bytes: Arc<Vec<u8>>,
}

#[derive(Clone, Default)]
pub(super) enum Papers {
	#[default]
	Initial,
	Loading,
	Ready(Vec<AccountDocument>),
	Failed,
}

#[derive(Clone, Default, PartialEq)]
enum Doing {
	#[default]
	Nothing,
	Attaching,
	/// Asking before removing the document with this id.
	Removing(String),
}

fn state(ctx: &Context, account_id: &str) -> Papers {
	ctx.papers
		.with(|papers| papers.get(account_id).cloned().unwrap_or_default())
}

fn set(ctx: &Context, account_id: &str, papers: Papers) {
	let _ = ctx.papers.try_update(|all| {
		all.insert(account_id.to_owned(), papers);
	});
}

fn load(ctx: &Context, account_id: &str) {
	set(ctx, account_id, Papers::Loading);
	let ctx = ctx.clone();
	let generation = ctx.session.generation();
	let account_id = account_id.to_owned();
	tasks::spawn(async move {
		let result = ctx
			.session
			.request(|client, token| {
				let account_id = account_id.clone();
				async move { client.list_account_documents(&token, &account_id).await }
			})
			.await;
		if ctx.session.generation() != generation {
			return;
		}
		set(
			&ctx,
			&account_id,
			match result {
				Ok(list) => Papers::Ready(list),
				Err(_) => Papers::Failed,
			},
		);
	});
}

/// Uploads `original` and keeps it with the account, adding it to the
/// panel's list when that list is showing.
pub(super) async fn keep(
	ctx: &Context,
	account_id: &str,
	original: &Original,
) -> Result<AccountDocument, crate::services::session::SessionError> {
	let kept = ctx
		.session
		.request(|client, token| {
			let account_id = account_id.to_owned();
			let original = original.clone();
			async move {
				client
					.keep_account_document(
						&token,
						&account_id,
						&original.name,
						original.mime,
						&original.bytes,
					)
					.await
			}
		})
		.await?;
	let _ = ctx.papers.try_update(|all| {
		if let Some(Papers::Ready(list)) = all.get_mut(account_id)
			&& !list.iter().any(|document| document.id == kept.id)
		{
			list.push(kept.clone());
		}
	});
	Ok(kept)
}

/// How large a file is, in the words a person uses.
pub(super) fn size(bytes: usize) -> String {
	if bytes < 1024 {
		format!("{bytes} bytes")
	} else if bytes < 1024 * 1024 {
		format!("{} KB", bytes.div_ceil(1024))
	} else {
		format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
	}
}

/// The papers kept with `account`: each one opens or goes, and a writable
/// register can attach another.
pub(super) fn section(
	ctx: &Context,
	account_id: &str,
	name: &str,
	writable: bool,
) -> Option<Element> {
	if account_terms::reads()
		&& ctx
			.papers
			.with_untracked(|all| !all.contains_key(account_id))
	{
		load(ctx, account_id);
	}
	let scope = (
		ctx.session.generation(),
		&ctx.route.entity_id,
		account_id,
		"papers-ui",
	);
	let doing = remember_keyed(&scope, Doing::default);
	let error = remember_keyed(&scope, String::new);
	let list = match state(ctx, account_id) {
		Papers::Ready(list) => list,
		Papers::Failed => {
			return Some(
				Text("Could not load the papers kept with this account.").class("text-sm"),
			);
		}
		Papers::Initial | Papers::Loading => return None,
	};
	if list.is_empty() && !writable {
		return None;
	}
	let rows = list.into_iter().map(|document| {
		let open = ctx.clone();
		let open_id = document.id.clone();
		let open_name = document.file_name.clone();
		let ask_id = document.id.clone();
		let confirming = doing.get() == Doing::Removing(document.id.clone());
		let remove = ctx.clone();
		let remove_id = document.id.clone();
		let remove_name = document.file_name.clone();
		let account_name = name.to_owned();
		let account_id = account_id.to_owned();
		let mut row = View().class("gap-1").child(
			View()
				.class("flex-row flex-wrap items-center gap-x-3")
				.child(Text(document.file_name.clone()).class("font-semibold"))
				.child(Text(size(document.size_bytes)).class("text-sm"))
				.child(
					ledger_layout::quiet_action(
						&format!("Open {}", document.file_name),
						Icon::Paperclip,
					)
					.on_press(move || {
						let ctx = open.clone();
						let id = open_id.clone();
						let name = open_name.clone();
						tasks::spawn(async move {
							let url = ctx
								.session
								.request(|client, token| {
									let id = id.clone();
									async move { client.account_document_url(&token, &id).await }
								})
								.await;
							let opened = match url {
								Ok(url) => crate::receipt_entry::open_download(&url).await.is_ok(),
								Err(_) => false,
							};
							if !opened {
								let _ = error.try_set(format!("Could not open {name}. Try again."));
							}
						});
					}),
				)
				.children((writable && !confirming).then(|| {
					ledger_layout::quiet_action(
						&format!("Remove {}", document.file_name),
						Icon::Close,
					)
					.on_press(move || doing.set(Doing::Removing(ask_id.clone())))
				})),
		);
		if confirming {
			row = row.child(
				View()
					.role(Role::Group)
					.aria_label(format!("Remove {remove_name}?"))
					.class("flex-row flex-wrap items-center gap-x-2")
					.child(
						Text(format!("Remove {remove_name}? The file is deleted."))
							.class("text-sm"),
					)
					.child(
						ledger_layout::quiet_action("Remove it", Icon::Close).on_press(move || {
							let ctx = remove.clone();
							let id = remove_id.clone();
							let name = remove_name.clone();
							let account_name = account_name.clone();
							let account_id = account_id.clone();
							tasks::spawn(async move {
								let result = ctx
									.session
									.request(|client, token| {
										let id = id.clone();
										async move { client.delete_account_document(&token, &id).await }
									})
									.await;
								let _ = doing.try_set(Doing::Nothing);
								if result.is_err() {
									let _ = error
										.try_set(format!("Could not remove {name}. Try again."));
									return;
								}
								let _ = ctx.papers.try_update(|all| {
									if let Some(Papers::Ready(list)) = all.get_mut(&account_id) {
										list.retain(|document| document.id != id);
									}
								});
								ctx.memory.update(|state| {
									state.announce(format!("Removed {name} from {account_name}."));
								});
							});
						}),
					)
					.child(
						ledger_layout::quiet_action("Keep it", Icon::Check)
							.on_press(move || doing.set(Doing::Nothing)),
					),
			);
		}
		row
	});
	let attach = writable.then(|| {
		let ctx = ctx.clone();
		let account_id = account_id.to_owned();
		let account_name = name.to_owned();
		let busy = doing.get() == Doing::Attaching;
		ledger_layout::quiet_action(
			if busy {
				"Keeping the file…"
			} else {
				"Attach the agreement"
			},
			Icon::Paperclip,
		)
		.test_id("account-attach")
		.unavailable(busy.then_some("Keeping the file…"))
		.on_press(move || {
			if doing.get_untracked() == Doing::Attaching {
				return;
			}
			error.set(String::new());
			let ctx = ctx.clone();
			let account_id = account_id.clone();
			let account_name = account_name.clone();
			let picked = crate::receipt_entry::pick_paper();
			tasks::spawn(async move {
				let file = match picked.await {
					Ok(Some(file)) => file,
					Ok(None) => return,
					Err(message) => {
						let _ = error.try_set(message.to_owned());
						return;
					}
				};
				let _ = doing.try_set(Doing::Attaching);
				let original = Original {
					name: file.name().to_owned(),
					mime: file.mime(),
					bytes: file.bytes().clone(),
				};
				let result = keep(&ctx, &account_id, &original).await;
				let _ = doing.try_set(Doing::Nothing);
				match result {
					Ok(_) => ctx.memory.update(|state| {
						state.announce(format!("Kept {} with {account_name}.", original.name));
					}),
					Err(_) => {
						let _ =
							error.try_set(format!("Could not keep {}. Try again.", original.name));
					}
				}
			});
		})
	});
	Some(
		View()
			.test_id("account-papers")
			.role(Role::Group)
			.aria_label("Agreement and papers")
			.class("gap-1")
			.child(Text("Agreement and papers").class("text-xs font-bold"))
			.children(rows)
			.children(attach)
			.children((!error.get().is_empty()).then(|| Text(error.get()).role(Role::Alert))),
	)
}

/// The choice to keep the file the details were read from, ticked unless
/// the person unticks it.
pub(super) fn keep_tick(original: &Original, keep: RwSignal<bool>) -> Element {
	let label = format!("Keep {} with this account", original.name);
	View()
		.class("flex-row items-center gap-1")
		.child(crate::components::calm_forms::check(
			&label,
			keep.get(),
			move |checked| keep.set(checked),
		))
		.child(Text(label.clone()).class("min-w-0 flex-1 text-sm"))
}
