use leptoskit::native::NativeKind;
use leptoskit::native::Role;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;

#[test]
fn signed_out_entry_offers_authentication() -> Result<(), Box<dyn std::error::Error>> {
	let mut tester = WidgetTester::new(openbudget_kit_app::screen(), 390.0, 844.0)?;
	tester.get_by_role(Role::Heading, "Give your money a job.")?;
	tester.get_by_test_id("brand-mark")?;
	tester.get_by_text("OPENBUDGET")?;
	for label in ["Log In", "Create Account"] {
		let action = tester.get_by_role(Role::Button, label)?;
		assert!(action.frame.height >= 44.0, "{:?}", action.frame);
		assert!(action.frame.x >= 0.0 && action.frame.x + action.frame.width <= 390.0);
	}
	assert!(tester.query_by_text("Your entities")?.is_none());

	tester.tap(&Finder::aria_role(Role::Button, "Log In"))?;
	tester.get_by_role(Role::Heading, "Sign in")?;
	for (label, kind, value) in [
		("Email", NativeKind::TextInput, "kit@example.test"),
		("Password", NativeKind::PasswordInput, "fixture-password"),
	] {
		tester.get_by_text(label)?;
		let empty = tester.get_by_label(label)?;
		tester.enter_text(&Finder::label(label), value)?;
		let filled = tester.get_by_label(label)?;
		assert_eq!(filled.kind, kind);
		assert_eq!(filled.props.value.as_deref(), Some(value));
		assert_eq!((empty.frame.height, filled.frame.height), (44.0, 44.0));
		assert!(filled.frame.width > 300.0);
	}

	tester.resize(390.0, 400.0)?;
	for label in ["Email", "Password"] {
		let editor = tester.get_by_label(label)?.frame;
		assert_eq!(editor.height, 44.0);
		assert!(editor.y >= 0.0 && editor.y + editor.height <= 400.0);
	}
	let submit = tester.get_by_role(Role::Button, "Sign in")?.frame;
	assert!(submit.height >= 44.0 && submit.y + submit.height <= 400.0);
	tester.resize(390.0, 844.0)?;

	tester.tap(&Finder::aria_role(Role::Button, "Create an account"))?;
	tester.get_by_role(Role::Heading, "Create an account")?;

	let mut other = WidgetTester::new(openbudget_kit_app::screen(), 390.0, 844.0)?;
	other.get_by_role(Role::Heading, "Give your money a job.")?;
	other.tap(&Finder::aria_role(Role::Button, "Create Account"))?;
	other.get_by_role(Role::Heading, "Create an account")?;
	other.get_by_text("Email")?;
	other.get_by_label("Email")?;
	other.tap(&Finder::aria_role(
		Role::Button,
		"Already have an account? Sign in",
	))?;
	other.get_by_role(Role::Heading, "Sign in")?;
	Ok(())
}

#[cfg(feature = "ssr")]
#[test]
fn sign_in_renders_a_labeled_password_control_on_the_web() {
	use leptos::prelude::RenderHtml;
	use openbudget_kit_app::routes::Navigation;
	use openbudget_kit_app::routes::Route;
	use openbudget_kit_app::routes::login::Page;

	let html = leptos::prelude::Owner::new().with(|| {
		let navigation = Navigation::new(Route::Login);
		leptoskit::web::render(Page(&navigation)).to_html()
	});
	let password = html
		.split("<input")
		.skip(1)
		.filter_map(|input| input.split('>').next())
		.find(|input| input.contains("aria-label=\"Password\""))
		.expect("the login has an accessible password input");
	assert!(password.contains("type=\"password\""));
	assert!(html.contains("aria-label=\"Email\""));
	assert!(html.contains("<button"));
	assert!(html.contains("<svg"));
	assert!(html.contains("font-[var(--display)]"));
}
