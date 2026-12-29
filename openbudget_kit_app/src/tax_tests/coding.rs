use super::*;
use crate::components::tax::coding::Target;
use crate::components::tax::coding::control;
use crate::routes::Navigation;
use crate::routes::Route;

const ENVELOPE: &str = "00000000-0000-0000-0000-0000000000a403";
const LINE: &str = "00000000-0000-0000-0000-0000000000a407";

fn categories() -> Value {
	json!([{"code":"gb.ind.employment","label":"Employment income","kind":"income","reportReference":"SA100 box 1"},{"code":"gb.se.office_costs","label":"Office costs","kind":"expense","reportReference":"SA103F box 20"},{"code":"gb.ind.pension_contributions","label":"Pension contributions","kind":"relief"}])
}
fn envelope() -> Target {
	Target::Envelope(ENVELOPE.into(), Some("gb.ind.employment".into()))
}
fn lines(ids: &[&str]) -> Target {
	Target::Lines(
		ids.iter()
			.map(|id| {
				serde_json::from_value(
					json!({"id":id,"amountMinor":4250,"businessUsePercent":40,"salesTaxMinor":250}),
				)
				.unwrap()
			})
			.collect(),
		"GBP".into(),
	)
}
fn mount_control(api: &Fixture, target: Target, country: &str, owner: &str) -> WidgetTester {
	let session = api.session.clone();
	let mut entity = studio();
	entity["countryCode"] = json!(country);
	entity["taxCountryCode"] = json!(country);
	entity["ownerId"] = json!(owner);
	session.remember_entities([serde_json::from_value(entity).unwrap()]);
	let nav = Navigation::new(Route::Tax(Tax {
		entity_id: "studio".into(),
	}));
	let scope = leptoskit::reactive::Owner::new();
	let state = scope.with(leptoskit::remember::ScreenState::new);
	let mut t = WidgetTester::new(
		move || {
			scope.with(|| {
				state.provide();
				state.build(|| control(&session, &nav, "studio", target.clone(), |_| {}))
			})
		},
		390.,
		1600.,
	)
	.unwrap();
	t.tap(&button("Tax category")).unwrap();
	t
}
async fn catalogue(api: &mut Fixture) -> Request {
	api.taxes("tax/listCategories", json!({"entityId":"studio"}))
		.await
}
async fn editor(api: &mut Fixture, target: Target) -> WidgetTester {
	let mut t = mount_control(api, target, "GB", "test-user");
	let request = catalogue(api).await;
	wait_for(&mut t, "Loading tax categories").await;
	request.reply(categories());
	wait_for(&mut t, "Save category").await;
	t
}
fn search(t: &mut WidgetTester, s: &str) {
	t.enter_text(&Finder::label("Search categories"), s)
		.unwrap();
}
fn office(t: &mut WidgetTester) {
	search(t, "office");
	t.tap(&Finder::text("Office costs")).unwrap();
}
#[tokio::test]
async fn grouped_catalogue_filter_by_label_or_reference_and_save_default() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = editor(&mut api, Target::Envelope(ENVELOPE.into(), None)).await;
			for text in [
				"None",
				"Income",
				"Expenses",
				"Reliefs",
				"Employment income",
				"Office costs",
				"SA103F box 20",
			] {
				assert!(t.describe().contains(text), "missing category {text}");
			}
			search(&mut t, "office");
			t.find(&Finder::text("Office costs")).unwrap();
			absent(&t, &Finder::text("Employment income"));
			search(&mut t, "SA100");
			t.find(&Finder::text("Employment income")).unwrap();
			absent(&t, &Finder::text("Office costs"));
			search(&mut t, "zzz");
			t.find(&Finder::text("No categories match \"zzz\"."))
				.unwrap();
			office(&mut t);
			t.tap(&button("Save category")).unwrap();
			api.taxes(
				"tax/setEnvelopeTaxCategory",
				json!({"envelopeId":ENVELOPE,"code":"gb.se.office_costs"}),
			)
			.await
			.reply(json!({}));
			wait_gone(&mut t, &button("Save category")).await;
			api.quiet().await;
		})
		.await
}
#[tokio::test]
async fn none_clears_and_save_failure_keeps_the_editor() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = editor(&mut api, envelope()).await;
			t.tap(&Finder::text("None")).unwrap();
			let body = json!({"envelopeId":ENVELOPE,"code":null});
			t.tap(&button("Save category")).unwrap();
			api.taxes("tax/setEnvelopeTaxCategory", body.clone())
				.await
				.fail(500, json!({}));
			wait_for(&mut t, "We couldn't update the tax category.").await;
			t.tap(&button("Save category")).unwrap();
			api.taxes("tax/setEnvelopeTaxCategory", body)
				.await
				.reply(json!({}));
			wait_gone(&mut t, &button("Save category")).await;
			api.quiet().await;
		})
		.await
}
#[tokio::test]
async fn category_retry_and_missing_profile_setup() {
	LocalSet::new()
		.run_until(async {
			let mut api = Fixture::new().await;
			let mut t = mount_control(&api, envelope(), "GB", "test-user");
			catalogue(&mut api).await.fail(500, json!({}));
			wait_for(&mut t, "We couldn't load tax categories.").await;
			t.tap(&button("Retry")).unwrap();
			catalogue(&mut api).await.fail(
				404,
				json!({"code":"NotFoundException","message":"Tax profile not found for this entity"}),
			);
			wait_for(&mut t, "Set up a tax profile first to choose a category.").await;
			t.find(&button("Set up taxes")).unwrap();
		})
		.await
}

#[tokio::test]
async fn line_prefills_share_and_tax_rejects_malformed_and_preserves_minor_units() {
	LocalSet::new().run_until(async{
 let mut api=Fixture::new().await;let mut t=editor(&mut api,lines(&[LINE])).await;
 office(&mut t);
 // A phone's keypad cannot type letters.
 resize(&mut t,1024.,2200.);
 for (label,value) in [("Business use","40"),("Sales tax included","2.50")]{assert_eq!(number_in(&t,label).as_deref(),Some(value));}
 t.find(&Finder::text("Business use · 40%")).unwrap();
 for value in ["abc","42.51"]{crate::test_api::type_into(&mut t,"Sales tax included",value);t.tap(&button("Save category")).unwrap();wait_for(&mut t,"Enter an amount no larger than the transaction.").await;api.quiet().await;}
 crate::test_api::type_into(&mut t,"Sales tax included","2.50");t.tap(&button("Save category")).unwrap();
 api.taxes("tax/setLineTax",json!({"transactionLineId":LINE,"taxCategoryCode":"gb.se.office_costs","clearTaxCategoryCode":false,"businessUsePercent":40,"salesTaxMinor":250})).await.reply(json!({}));
 wait_gone(&mut t,&button("Save category")).await;api.quiet().await;
 }).await
}
#[tokio::test]
async fn bulk_lines_keep_their_sales_tax_and_report_partial_writes() {
	LocalSet::new().run_until(async{
 let mut api=Fixture::new().await;let mut t=editor(&mut api,lines(&[LINE,"second"])).await;
 office(&mut t);crate::test_api::type_into(&mut t,"Business use","60");
 t.tap(&button("Save category")).unwrap();
 for id in [LINE,"second"]{
 let req=api.taxes("tax/setLineTax",json!({"transactionLineId":id,"taxCategoryCode":"gb.se.office_costs","clearTaxCategoryCode":false,"businessUsePercent":60,"salesTaxMinor":null})).await;
 if id==LINE{req.reply(json!({}));}else{req.fail(400,json!({"code":"ValidationException","message":"The entity period lock rejects this date"}));}
 }
 wait_for(&mut t,"Saved one line before the error. The rest are unchanged. This date is in a locked period. Check the lock in Books.").await;
 }).await
}
#[tokio::test]
async fn universal_lines_work_without_profiles_but_envelopes_explain_the_limit() {
	LocalSet::new().run_until(async{
 let mut api=Fixture::new().await;let mut t=mount_control(&api,envelope(),"KE","test-user");
 wait_for(&mut t,"Envelope defaults are unavailable in this country. Tag individual lines in the register.").await;api.quiet().await;
 let mut t=mount_control(&api,lines(&[LINE]),"KE","test-user");
 catalogue(&mut api).await.reply(json!([{"code":"universal.income.employment","label":"Employment income","kind":"income"}]));
 wait_for(&mut t,"Employment income").await;t.tap(&Finder::text("Employment income")).unwrap();
 t.tap(&button("Save category")).unwrap();
 api.taxes("tax/setLineTax",json!({"transactionLineId":LINE,"taxCategoryCode":"universal.income.employment","clearTaxCategoryCode":false,"businessUsePercent":40,"salesTaxMinor":250})).await.reply(json!({}));
 wait_gone(&mut t,&button("Save category")).await;api.quiet().await;
 }).await
}
#[tokio::test]
async fn only_books_roles_can_code() {
	LocalSet::new()
		.run_until(async {
			for role in ["viewer", "editor", "admin", "accountant"] {
				let mut api = Fixture::new().await;
				let mut t = mount_control(&api, envelope(), "GB", "other");
				api.taxes("member/list", json!({"entityId":"studio"}))
					.await
					.reply(json!([{"userId":"test-user","role":role}]));
				if matches!(role, "viewer" | "editor") {
					wait_for(
						&mut t,
						"Only the owner, an admin or an accountant can edit tax records or export evidence.",
					)
					.await;
					absent(&t, &button("Save category"));
				} else {
					catalogue(&mut api).await.reply(categories());
					wait_for(&mut t, "Save category").await;
				}
				api.quiet().await;
			}
		})
		.await
}
