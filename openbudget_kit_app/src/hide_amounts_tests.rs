//! "Hide amounts" masks figures and keeps screens usable. Only a saved
//! view, drawn by the server in a frame the masking cannot reach, waits for
//! amounts to be shown.

use leptoskit::native::Role;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use serde_json::Value;
use serde_json::json;
use tokio::task::LocalSet;

use crate::routes::Route;
use crate::test_api::*;

const LOCKED: &str = "Show amounts to open this screen.";
const ORIGINALS: &str = "Show amounts to open originals and PDFs, which can include figures.";

fn hide_amounts() {
	crate::services::display::hide_amounts_for_test(true);
}

fn entity() -> Value {
	json!({"id":"home","name":"Sam's Plan","ownerId":"test-user","kind":"individual",
		"countryCode":"GB","timeZone":"Europe/London","accountingMode":"envelope",
		"fiscalYearEndMonth":4,"fiscalYearEndDay":5,"baseCurrencyCode":"GBP","includeInNetWorth":true})
}

/// Each screen that used to be replaced while amounts were hidden opens;
/// the saved view still waits.
#[tokio::test(flavor = "current_thread")]
async fn hidden_amounts_leave_every_screen_but_a_saved_view_open() {
	let routes: Vec<Route> = vec![
		crate::routes::Assistant { entity_id: "home".into() }.into(),
		crate::routes::JournalDetail { entity_id: "home".into(), journal_id: "entry".into() }.into(),
		crate::routes::JournalReceipt { entity_id: "home".into(), journal_id: None }.into(),
		crate::routes::Receipts::new("home").into(),
		crate::routes::InboxReceipts { entity_id: "home".into() }.into(),
		crate::routes::Import { entity_id: "home".into() }.into(),
		crate::routes::AppImport { entity_id: "home".into() }.into(),
		crate::routes::Invoices { entity_id: "home".into(), invoice: None, view: None }.into(),
	];
	for route in routes {
		LocalSet::new()
			.run_until(async {
				hide_amounts();
				let api = Fixture::new().await;
				let (mut t, _) = mount(api.session.clone(), route.clone());
				t.pump();
				assert!(
					t.query(&Finder::text(LOCKED)).unwrap().is_none(),
					"{route:?} is still replaced"
				);
			})
			.await;
	}
	LocalSet::new()
		.run_until(async {
			hide_amounts();
			let api = Fixture::new().await;
			let view = crate::routes::SavedView {
				view_id: "6f2c1f0e-2d5b-4a8e-9b1a-1c2d3e4f5a6b".into(),
			};
			let (mut t, _) = mount(api.session.clone(), view);
			t.pump();
			wait_for(&mut t, LOCKED).await;
			wait_for_widget(&mut t, &button("Show amounts")).await;
		})
		.await;
}

/// The documents list stays readable with amounts in names masked, and
/// opening an original waits with its reason, read with the control.
#[tokio::test(flavor = "current_thread")]
async fn documents_mask_names_and_hold_originals_while_amounts_are_hidden() {
	LocalSet::new()
		.run_until(async {
			hide_amounts();
			let mut api = Fixture::new().await;
			let (mut t, _) = mount(
				api.session.clone(),
				crate::routes::InboxReceipts { entity_id: "home".into() },
			);
			resize(&mut t, 390., 2200.);
			let document = json!([{"id":"scan","fileName":"Invoice £120.00.pdf","mimeType":"application/pdf",
				"sizeBytes":4096,"keptAt":"2026-12-06T09:00:00.000Z","title":null,"pageCount":1,"linkCount":0}]);
			let reply = |path: &str| match path {
				"entity/get" => entity(),
				"receipt/listInbox" => document.clone(),
				_ => json!([]),
			};
			tokio::time::timeout(WAIT, async {
				while t.query(&Finder::text("Invoice ••••.pdf")).unwrap().is_none() {
					if let Ok(Some(request)) = tokio::time::timeout(
						std::time::Duration::from_millis(20),
						api.requests.recv(),
					)
					.await
					{
						let body = reply(&request.path);
						request.reply(body);
					}
					t.pump();
				}
			})
			.await
			.unwrap_or_else(|_| panic!("documents missing\n{}", t.describe()));
			assert!(t.query(&Finder::text(LOCKED)).unwrap().is_none());
			wait_for(&mut t, ORIGINALS).await;
			let open = t
				.find(&Finder::aria_role(Role::Button, "Open scan for Invoice ••••.pdf"))
				.unwrap();
			assert_eq!(open.props.enabled, Some(false));
			assert_eq!(
				open.props.aria.as_ref().and_then(|aria| aria.description.as_deref()),
				Some(ORIGINALS)
			);
			assert!(!t.describe().contains("£120"));
		})
		.await;
}
