use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;

#[test]
fn signed_out_entry_offers_authentication() -> Result<(), Box<dyn std::error::Error>> {
	let mut tester = WidgetTester::new(openbudget_kit_app::screen(), 390.0, 844.0)?;
	tester.get_by_text("Give your money a job.")?;
	tester.get_by_test_id("brand-mark")?;
	tester.get_by_text("OPENBUDGET")?;
	tester.get_by_text("Log In")?;
	tester.get_by_text("Create Account")?;
	assert!(tester.query_by_text("Your entities")?.is_none());
	tester.tap(&Finder::text("Log In"))?;
	tester.pump();
	tester.get_by_label("Email")?;
	tester.get_by_text("Create an account")?;
	let mut other = WidgetTester::new(openbudget_kit_app::screen(), 390.0, 844.0)?;
	other.get_by_text("Give your money a job.")?;
	other.tap(&Finder::text("Create Account"))?;
	other.pump();
	other.get_by_text("Create an account")?;
	Ok(())
}
use leptoskit_testing::Finder;
