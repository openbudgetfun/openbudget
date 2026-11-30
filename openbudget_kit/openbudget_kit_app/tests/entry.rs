use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;

#[test]
fn signed_out_entry_offers_authentication() -> Result<(), Box<dyn std::error::Error>> {
	let tester = WidgetTester::new(openbudget_kit_app::screen, 390.0, 844.0)?;
	tester.get_by_text("Give your money a job.")?;
	tester.get_by_text("Sign in")?;
	tester.get_by_text("Create an account")?;
	assert!(tester.query_by_text("Your entities")?.is_none());
	Ok(())
}
