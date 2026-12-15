//! Adapt a Mac window drag to the same file door as a browser drop.

use std::cell::Cell;
use std::sync::Arc;

use leptoskit_plugin_document_picker::Options;
use leptoskit_plugin_document_picker::file_drop;
use leptoskit_plugin_document_picker::file_drop::DroppedFile;
use leptoskit_plugin_document_picker::file_drop::Event;
use leptoskit::reactive::WithUntracked;

use super::Drag;
use super::arrive;
use super::budget_here;
use super::reading;
use crate::routes::Navigation;
use crate::services::intake::Incoming;
use crate::services::intake::IncomingFile;
use crate::services::session;
use crate::services::session::Session;
use crate::services::tasks;

thread_local! {
	static ACCEPTING: Cell<Option<bool>> = const { Cell::new(None) };
}

pub(crate) fn install(navigation: &Navigation) {
	let Some(session) = session::current() else {
		return;
	};
	let accepting = budget_here(&session, navigation).is_some();

	match ACCEPTING.replace(Some(accepting)) {
		None => {
			let navigation = navigation.clone();
			tasks::spawn(async move {
				if file_drop::set_accepting(accepting).await.is_ok() {
					listen(session, navigation).await;
				}
			});
		}
		Some(previous) if previous != accepting => {
			tasks::spawn(async move {
				let _ = file_drop::set_accepting(accepting).await;
			})
		}
		Some(_) => {}
	}
}

async fn listen(session: Session, navigation: Navigation) {
	while let Ok(event) = file_drop::next().await {
		match event {
			Event::Entered(_) => {
				if session.door().drag.with_untracked(|drag| *drag == Drag::Away) {
					session.door().set_drag(Drag::Over);
				}
			}
			Event::Left => {
				if session.door().drag.with_untracked(|drag| *drag == Drag::Over) {
					session.door().set_drag(Drag::Away);
				}
			}
			Event::Dropped(files) => {
				if budget_here(&session, &navigation).is_none() {
					session.door().set_drag(Drag::Away);
					continue;
				}

				let left_out = files.len().saturating_sub(1);
				if let Some(file) = files.into_iter().next() {
					reading(&session, &file.info.name);
					let incoming = read(file).await;
					arrive(&session, &navigation, incoming, left_out, None);
				}
			}
		}
	}
	session.door().set_drag(Drag::Away);
}

async fn read(file: DroppedFile) -> Incoming {
	let options = Options::new(leptoskit_plugin_document_picker::MAX_BYTES)
		.expect("the document picker's own limit is valid");
	let bytes = file
		.read(options)
		.await
		.ok()
		.map(|document| Arc::new(document.bytes.to_vec()));

	Incoming::File(IncomingFile {
		name: file.info.name,
		mime: file.info.mime_type,
		size: bytes.as_ref().map_or(file.size, |bytes| bytes.len() as u64),
		bytes,
		staged: None,
		receipt_qr_codes: Default::default(),
	})
}
