use super::*;
use leptoskit::native::animation::Visual;

// Collect visible paint in draw order, both at rest (motion disabled) and
// just before the compositor removes the animation.
fn visible(
	element: &Element,
	ending: bool,
	paths: &mut Vec<leptoskit::native::vector::VectorPath>,
) {
	let props = &element.props;
	let mut appearance = Visual {
		opacity: props.opacity,
		transform: props.transform,
	};
	if let Some(keys) = props.animation.as_ref().and_then(|a| a.keyframes.as_ref()) {
		assert_eq!(keys.iterations.count(), 1.);
		if ending {
			appearance = keys.sample(keys.duration_ms - 0.1, appearance);
		}
	}
	if appearance.opacity == Some(0.) {
		return;
	}
	assert_eq!(appearance.opacity.unwrap_or(1.), 1.);
	assert_eq!(
		appearance.transform.unwrap_or_default(),
		Transform::IDENTITY
	);
	if let Some(drawing) = &props.drawing {
		paths.extend_from_slice(drawing.paths());
	}
	for child in &element.children {
		visible(child, ending, paths);
	}
}

#[test]
fn every_reaction_settles_on_the_same_mark_as_reduced_motion() {
	use Reaction::*;
	for reaction in [Hello, Sleep, Focus, Save, Hug, Celebrate] {
		let element = reaction.show("size-16");
		for ending in [false, true] {
			let mut paths = Vec::new();
			visible(&element, ending, &mut paths);
			assert_eq!(paths, art::MARK.paths(), "{reaction:?}");
		}
	}
}

/// Every master path, in its own units, by the colour it is filled with.
fn fills(svg: &str) -> usize {
	svg.matches(" d=\"").count() + svg.matches("<circle").count()
}

#[test]
fn the_logo_and_name_are_the_drawings_in_brand() {
	let small = include_str!("../../../../brand/mark-small.svg");
	assert_eq!(art::SMALL.paths().len(), fills(small));
	for outline in [art::CHEEKS, art::LIDS] {
		assert!(small.contains(outline), "{outline}");
	}
	// The name has one outline and takes the colour of the text around it.
	let [name] = art::NAME.paths() else {
		panic!("one outline");
	};
	assert_eq!(name.fill_paint(), Some(leptoskit::native::vector::Paint::CurrentColor));
	let bounds = art::NAME.view_box();
	assert_eq!((bounds.width(), bounds.height()), (530., 128.));
}

fn position(keys: &Keyframes, point: (f32, f32), time: f32) -> (f32, f32) {
	let m = keys
		.sample(time * keys.duration_ms, Visual::NONE)
		.transform
		.unwrap();
	let (sin, cos) = m.rotate.to_radians().sin_cos();
	let dx = (point.0 - 100.) * m.scale_x;
	let dy = (point.1 - 88.) * m.scale_y;
	(
		100. + m.translate_x.resolve(art::SIZE) + dx * cos - dy * sin,
		88. + m.translate_y.resolve(art::SIZE) + dx * sin + dy * cos,
	)
}

#[test]
fn the_coin_clears_the_eye_and_stays_in_the_paw_from_contact_to_rest() {
	let save = Reaction::Save.show("size-16");
	let layers = &save.children[0].children;
	let keys = |i: usize| {
		layers[i]
			.props
			.animation
			.as_ref()
			.unwrap()
			.keyframes
			.as_ref()
			.unwrap()
	};
	let (face, coin, tail, paw) = (keys(1), keys(2), keys(3), keys(4));
	let mut previous_y = -4.;
	for step in 0..100 {
		let t = step as f32 / 100.;
		let (x, y) = position(coin, (110.62, 128.69), t);
		let (eye_x, eye_y) = position(face, (67.6, 80.8), t);
		assert!((x - eye_x).hypot(y - eye_y) > 40., "coin across eye at {t}");
		if step <= 42 {
			assert!(y >= previous_y, "reversed fall at {t}");
			previous_y = y;
			let (_, tip) = position(tail, (21., 75.), t);
			assert!(tip > y + 30., "tail intercepts coin at {t}");
		}
		if step >= 42 {
			let (px, py) = position(paw, (79., 123.), t);
			assert!((x - px).hypot(y - py) < 34., "lost grip at {t}");
		}
	}
}
