use leptoskit::native::NativeKind;
use leptoskit::native::Role;
use leptoskit::native::VectorScaling;
use leptoskit_testing::Finder;
use leptoskit_testing::Queries;
use leptoskit_testing::WidgetTester;

// A second drawing can overflow a fixed-height parent without moving the
// next row. Check each layer in the native layout, where CSS cannot hide it.
fn check_mark(tester: &WidgetTester, below: &Finder) -> Result<(), Box<dyn std::error::Error>> {
	let slot = tester.get_by_test_id("brand-mark")?.frame;
	let next = tester.get(below)?.frame;
	assert!(slot.width > 0.0 && slot.width == slot.height);
	assert!(slot.y + slot.height <= next.y, "{slot:?} overlaps {next:?}");

	let surface = tester.surface();
	let mut pending = vec![(surface.root().unwrap(), false)];
	while let Some((node, inside_mark)) = pending.pop() {
		if inside_mark {
			let layer = surface.frame(node).unwrap();
			assert_eq!((layer.x, layer.y), (0.0, 0.0), "{layer:?}");
			assert_eq!((layer.width, layer.height), (slot.width, slot.height));
		}
		let inside = inside_mark || surface.props(node).test_id() == Some("brand-mark");
		for &child in surface.children(node) {
			pending.push((child, inside));
		}
	}
	Ok(())
}

#[test]
fn iphone_entry_marks_stay_in_one_slot() -> Result<(), Box<dyn std::error::Error>> {
	use leptoskit::native::Appearance;

	for appearance in [Appearance::Light, Appearance::Dark] {
		let screen = openbudget_kit_app::screen();
		let mut tester = WidgetTester::new(
			move || {
				let mut root = screen();
				root.props.appearance = Some(appearance);
				root
			},
			390.0,
			844.0,
		)?;
		for (link, below) in [
			(
				None,
				Finder::aria_role(Role::Heading, "Give your money a job."),
			),
			(Some("I already have an account"), Finder::text("Email")),
			(Some("Create an account"), Finder::text("Step 1 of 3")),
		] {
			if let Some(link) = link {
				tester.tap(&Finder::aria_role(Role::Link, link))?;
			}
			assert_eq!(tester.surface().is_dark(), appearance == Appearance::Dark);
			for (width, height) in [(320., 568.), (390., 844.), (430., 932.), (440., 956.)] {
				tester.resize(width, height)?;
				check_mark(&tester, &below)?;
			}
		}
	}
	Ok(())
}

#[test]
fn signed_out_entry_offers_authentication() -> Result<(), Box<dyn std::error::Error>> {
	let mut tester = WidgetTester::new(openbudget_kit_app::screen(), 390.0, 844.0)?;
	tester.get_by_role(Role::Heading, "Give your money a job.")?;
	tester.get_by_label("OpenBudget")?;
	tester.get_by_test_id("brand-mark")?;
	// Create account acts; the way to sign in leads to another screen, so
	// it is a link.
	for (role, label) in [
		(Role::Link, "I already have an account"),
		(Role::Button, "Create account"),
	] {
		let action = tester.get_by_role(role, label)?;
		assert!(action.frame.height >= 44.0, "{:?}", action.frame);
		assert!(action.frame.x >= 0.0 && action.frame.x + action.frame.width <= 390.0);
	}
	assert!(tester.query_by_text("Your budgets")?.is_none());

	tester.tap(&Finder::aria_role(Role::Link, "I already have an account"))?;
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
		assert!(filled.frame.width > 300.0, "{:?}", filled.frame);
	}

	tester.resize(390.0, 400.0)?;
	for label in ["Email", "Password"] {
		let editor = tester.get_by_label(label)?.frame;
		assert_eq!(editor.height, 44.0);
		assert!(editor.y >= 0.0 && editor.y + editor.height <= 400.0);
	}
	// The web form includes a browser persistence checkbox above the button.
	let height = if cfg!(feature = "web") { 500.0 } else { 400.0 };
	tester.resize(390.0, height)?;
	let submit = tester.get_by_role(Role::Button, "Sign in")?.frame;
	assert!(submit.height >= 44.0 && submit.y + submit.height <= height, "{submit:?}");
	tester.resize(390.0, 844.0)?;

	tester.tap(&Finder::aria_role(Role::Link, "Create an account"))?;
	tester.get_by_role(Role::Heading, "Create an account")?;

	let mut other = WidgetTester::new(openbudget_kit_app::screen(), 390.0, 844.0)?;
	other.get_by_role(Role::Heading, "Give your money a job.")?;
	other.get_by_label("OpenBudget")?;
	other.tap(&Finder::aria_role(Role::Button, "Create account"))?;
	other.get_by_role(Role::Heading, "Create an account")?;
	other.get_by_text("Email")?;
	other.get_by_label("Email")?;
	other.tap(&Finder::aria_role(
		Role::Link,
		"Already have an account? Sign in",
	))?;
	other.get_by_role(Role::Heading, "Sign in")?;
	Ok(())
}

/// Whether the button paints a stretched frame in the primary ink.
fn draws_accent_fill(tester: &WidgetTester, id: leptoskit::yoga::NodeId) -> bool {
	let surface = tester.surface();
	let accent =
		leptoskit_skribble::ink::color(openbudget_kit_app::theme::OPENBUDGET.accent().light);
	let mut pending = vec![id];
	while let Some(node) = pending.pop() {
		let props = surface.props(node);
		if surface.kind(node) == NativeKind::Vector
			&& props.color == Some(accent)
			&& props.drawing.as_ref().is_some_and(|drawing| {
				drawing.vector_scaling() == VectorScaling::Stretch
					&& drawing
						.paths()
						.iter()
						.any(|path| path.fill_paint().is_some())
			}) {
			return true;
		}
		pending.extend_from_slice(surface.children(node));
	}
	false
}

#[test]
fn welcome_fits_every_surface_with_one_primary_action() -> Result<(), Box<dyn std::error::Error>> {
	let mut tester = WidgetTester::new(openbudget_kit_app::screen(), 390.0, 844.0)?;
	let envelopes = ["rent", "food", "fun"].map(|name| Finder::test_id(format!("envelope-{name}")));
	for (width, height) in [
		(320.0, 568.0),
		(390.0, 844.0),
		(380.0, 600.0),
		(768.0, 1024.0),
		(1116.0, 1582.0),
		(1440.0, 900.0),
		(1920.0, 1080.0),
	] {
		tester.resize(width, height)?;
		let size = format!("{width}x{height}");
		let primary = tester.find_all(&Finder::test_id("primary-action"));
		assert_eq!(primary.len(), 1, "{size}");
		let primary = primary[0].frame;
		assert_eq!(
			tester.get_by_role(Role::Button, "Create account")?.frame,
			primary,
			"{size}"
		);
		assert!(primary.y + primary.height <= height, "{size}: {primary:?}");

		let surface = tester.surface();
		let mut pending = vec![surface.root().ok_or("a mounted screen")?];
		let mut filled_actions = Vec::new();
		while let Some(id) = pending.pop() {
			let props = surface.props(id);
			if props.aria().effective_role(surface.kind(id)) == Some(Role::Button)
				&& draws_accent_fill(&tester, id)
			{
				filled_actions.push(props.accessible_name().unwrap_or_default().to_owned());
			}
			pending.extend_from_slice(surface.children(id));
		}
		assert_eq!(filled_actions, ["Create account"], "{size}");

		for envelope in &envelopes {
			let frame = tester.get(envelope)?.frame;
			assert!(
				frame.height >= 44.0 && frame.width >= 44.0,
				"{size}: {frame:?}"
			);
			assert!(
				frame.x >= 0.0 && frame.x + frame.width <= width,
				"{size}: {frame:?}"
			);
			assert!(
				frame.y + frame.height <= height,
				"{size}: {envelope:?} {frame:?}"
			);
		}

		let heading = tester
			.get_by_role(Role::Heading, "Give your money a job.")?
			.frame;
		let rent = tester.get(&envelopes[0])?.frame;
		if width >= 768.0 {
			// Two columns: the words and actions beside the sketch, the pair
			// centred rather than pinned to the top left of the window.
			assert!(
				rent.x >= primary.x + primary.width,
				"{size}: {rent:?} {primary:?}"
			);
			assert!(heading.x >= (width - 1120.0) / 2.0, "{size}: {heading:?}");
			let top = heading.y.min(rent.y);
			let bottom = (primary.y + primary.height).max(rent.y + rent.height);
			assert!(
				(top - (height - bottom)).abs() <= height * 0.2,
				"{size}: {top} {bottom}"
			);
		} else {
			assert!(rent.y > heading.y && primary.y > rent.y, "{size}");
		}
	}
	Ok(())
}

#[cfg(feature = "ssr")]
#[test]
fn sign_in_renders_a_labeled_password_control_on_the_web() {
	use leptoskit::server::axum::http::Request;

	let (parts, ()) = Request::builder()
		.uri("/login")
		.body(())
		.unwrap()
		.into_parts();
	let html = leptoskit::web::render_to_string(|| {
		leptoskit::reactive::provide_context(parts);
		openbudget_kit_app::shell()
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
