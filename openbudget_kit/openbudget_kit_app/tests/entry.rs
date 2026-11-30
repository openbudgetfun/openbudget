use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;

#[test]
fn entry_explains_what_is_available() -> Result<(), Box<dyn std::error::Error>> {
	let tester = WidgetTester::new(openbudget_kit_app::routes::index::Page, 390.0, 844.0)?;
	tester.get_by_text("Give your money a job.")?;
	tester.get_by_text(
		"The new OpenBudget client is taking shape. Budgeting and sign-in are not available here yet.",
	)?;
	assert!(tester.query_by_text("Sign in")?.is_none());
	Ok(())
}
