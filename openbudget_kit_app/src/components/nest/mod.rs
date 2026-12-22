//! Nest is decorative. The host animates the layers once on insertion.
//! Their base appearance is the complete sleeping logo, including the coin.
mod art;

use leptoskit::native::Role;
use leptoskit::native::animation::{Easing, Keyframe, Keyframes, Offset, Transform};
use leptoskit::native::vector::Drawing;
use leptoskit::prelude::*;
use openbudget_messages::Messages;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum Reaction {
	Hello,
	Sleep,
	Focus,
	Save,
	Hug,
	Celebrate,
}

/// The logo at 40 points and above. One drawing for either appearance.
/// Native hosts lay out every child, including any alternate artwork hidden
/// only by a browser stylesheet.
pub(crate) fn brand_mark(size: &str) -> Element {
	mark(&art::MARK, size)
}

/// The logo below 40 points, where the full drawing blurs.
pub(crate) fn small_mark(size: &str) -> Element {
	mark(&art::SMALL, size)
}

fn mark(drawing: &Drawing, size: &str) -> Element {
	Vector(drawing.view_box())
		.drawing(drawing.clone())
		.class("shrink-0")
		.class(size)
		.aria_hidden(true)
		.test_id("brand-mark")
}

/// The product name in its own lettering and the page's text colour. Set it
/// directly beside a mark of the same height, with no gap, for the
/// proportions of brand/lockup.svg: it is 4.14 times as wide as it is high.
pub(crate) fn wordmark(size: &str) -> Element {
	Vector(art::NAME.view_box())
		.drawing(art::NAME.clone())
		.class("shrink-0")
		.class(crate::theme::TEXT_INK)
		.class(size)
		.role(Role::Img)
		.aria_label(openbudget_messages::En.app_title())
		.test_id("brand-name")
}

/// The logo and name together, for the top of a page.
pub(crate) fn lockup() -> Element {
	View()
		.class("flex-row items-center self-start")
		.child(brand_mark("size-10 md:size-12"))
		.child(wordmark("h-10 w-[166px] md:h-12 md:w-[199px]"))
}

/// The lockup for a sidebar or another tight row.
pub(crate) fn small_lockup() -> Element {
	View()
		.class("flex-row items-center self-start")
		.child(small_mark("size-9"))
		.child(wordmark("h-9 w-[149px]"))
}

const LAYER: &str = "absolute top-0 left-0 size-full";

fn layer(drawing: &Drawing) -> Element {
	Vector(drawing.view_box())
		.drawing(drawing.clone())
		.class(LAYER)
}

// All transforms use the same artboard units, including on a resized window.
fn pose(at: f32, x: f32, y: f32, rotate: f32, scale: f32) -> Keyframe {
	let offset = |v| Offset::percent(100. * v / art::SIZE);
	Keyframe::at(at).transform(
		Transform::rotate(rotate)
			.scaled(scale, scale)
			.translated(offset(x), offset(y)),
	)
}

fn rest(at: f32) -> Keyframe {
	Keyframe::at(at).transform(Transform::IDENTITY)
}

// Pivot a layer around its own centre. The compositor rotates about the
// artboard centre (100, 88), so compensate for that orbit in the translation.
fn place(
	at: f32,
	pivot: (f32, f32),
	to: (f32, f32),
	angle: f32,
	width: f32,
	height: f32,
) -> Keyframe {
	let (sin, cos) = angle.to_radians().sin_cos();
	let dx = (pivot.0 - 100.) * width;
	let dy = (pivot.1 - 88.) * height;
	let tx = to.0 - 100. - (dx * cos - dy * sin);
	let ty = to.1 - 88. - (dx * sin + dy * cos);
	Keyframe::at(at).transform(Transform::rotate(angle).scaled(width, height).translated(
		Offset::percent(tx * 100. / art::SIZE),
		Offset::percent(ty * 100. / art::SIZE),
	))
}

fn coin_frame(at: f32, x: f32, y: f32, angle: f32, width: f32) -> Keyframe {
	place(at, (110.62, 128.69), (x, y), angle, width, 1.)
}

fn hand(at: f32, x: f32, y: f32, angle: f32) -> Keyframe {
	place(at, (79., 123.), (x, y), angle, 1.1, 1.1)
}

fn catch() -> Keyframes {
	// Constant lateral speed and quadratic descent until contact. The paw
	// yields under the weight, then pulls the coin into the curl.
	let mut frames = Vec::new();
	for step in 0..=8 {
		let t = step as f32 / 8.;
		let width = (0.15 + 0.85 * (std::f32::consts::PI * t).cos().powi(2)).sqrt();
		frames.push(
			coin_frame(
				0.42 * t,
				8. + 26. * t,
				-3. + 90. * t * t,
				-28. + 24. * t,
				width,
			)
			.opacity((4. * t).min(1.))
			.easing(Easing::Linear),
		);
	}
	frames.extend([
		coin_frame(0.51, 41., 110., 1., 1.)
			.opacity(1.)
			.easing(Easing::EASE_OUT),
		coin_frame(0.61, 66., 116., 6., 1.).opacity(1.),
		coin_frame(0.77, 105., 127., -3., 1.).opacity(1.),
		rest(0.87).opacity(1.),
		rest(1.).opacity(1.),
	]);
	Keyframes::new(1800., frames)
}

fn reach() -> Keyframes {
	Keyframes::new(
		1800.,
		[
			rest(0.),
			hand(0.29, 33., 119., -22.),
			hand(0.42, 33., 119., -22.).easing(Easing::EASE_OUT),
			hand(0.51, 40., 132., -22.).easing(Easing::EASE_OUT),
			hand(0.61, 54., 132., -15.),
			hand(0.77, 78., 126., 0.),
			rest(0.87),
			rest(1.),
		],
	)
}

impl Reaction {
	pub(crate) fn show(self, size: &str) -> Element {
		let (name, ms) = match self {
			Self::Hello => ("nest-hello", 2400.),
			Self::Sleep => ("nest-sleep", 4200.),
			Self::Focus => ("nest-focus", 3200.),
			Self::Save => ("nest-save", 1800.),
			Self::Hug => ("nest-hug", 2600.),
			Self::Celebrate => ("nest-celebrate", 1900.),
		};
		let mut face = View().class(LAYER).child(layer(&art::HEAD));
		let mut coin = layer(&art::COIN);
		let mut paw = layer(&art::PAW);
		let mut tail = layer(&art::TAIL);
		let mut body = View().class(LAYER);
		let mut effects = None;
		let awake = matches!(
			self,
			Self::Hello | Self::Save | Self::Focus | Self::Celebrate
		);
		if awake {
			let lids = |open: bool| {
				let (shut, wide) = if open { (0., 1.) } else { (1., 0.) };
				Keyframes::new(
					ms,
					[
						Keyframe::at(0.).opacity(shut),
						Keyframe::at(0.06).opacity(shut),
						Keyframe::at(0.08).opacity(wide),
						Keyframe::at(0.77).opacity(wide),
						Keyframe::at(0.79).opacity(shut),
						Keyframe::at(1.).opacity(shut),
					],
				)
			};
			let eyes = if self == Self::Celebrate {
				&art::HAPPY
			} else {
				&art::OPEN
			};
			face = face
				.child(layer(&art::CLOSED).keyframes(lids(false)))
				.child(layer(eyes).opacity(0.).keyframes(lids(true)));
		} else {
			face = face.child(layer(&art::CLOSED));
		}
		match self {
			Self::Hello => {
				face = face.keyframes(Keyframes::new(
					ms,
					[
						rest(0.),
						pose(0.22, 1., -10., 12., 1.),
						pose(0.63, 1., -9., 7., 1.),
						rest(0.91),
					],
				));
				paw = View()
					.class(LAYER)
					.child(paw)
					.child(layer(&art::PADS).opacity(0.).keyframes(Keyframes::new(
						ms,
						[
							Keyframe::at(0.12).opacity(0.),
							Keyframe::at(0.22).opacity(1.),
							Keyframe::at(0.65).opacity(1.),
							Keyframe::at(0.76).opacity(0.),
						],
					)))
					.keyframes(Keyframes::new(
						ms,
						[
							rest(0.),
							hand(0.105, 44., 108., -57.),
							hand(0.21, 23., 77., -122.),
							hand(0.32, 35., 74., -79.),
							hand(0.43, 23., 77., -122.),
							hand(0.54, 35., 74., -79.),
							hand(0.65, 23., 77., -122.),
							hand(0.74, 47., 108., -54.),
							rest(0.85),
						],
					));
			}
			Self::Sleep => {
				body = body.keyframes(Keyframes::new(
					ms,
					[rest(0.), pose(0.46, 0., -3., 1., 1.03), rest(1.)],
				));
				tail = tail.keyframes(Keyframes::new(
					ms,
					[rest(0.), pose(0.52, 0., -3., -1., 1.), rest(1.)],
				));
			}
			Self::Focus => {
				effects = Some(layer(&art::DOTS).opacity(0.).keyframes(Keyframes::new(
					ms,
					[
						pose(0.05, 0., -5., 0., 1.).opacity(0.),
						pose(0.21, 0., -15., 0., 1.).opacity(1.),
						pose(0.45, 0., -11., 0., 1.).opacity(1.),
						pose(0.66, 0., -15., 0., 1.).opacity(1.),
						pose(0.83, 0., -11., 0., 1.).opacity(0.),
					],
				)));
				face = face.keyframes(Keyframes::new(
					ms,
					[
						rest(0.),
						pose(0.22, -4., -6., -4., 1.),
						pose(0.51, 4., -7., 15., 1.),
						pose(0.74, 0., -4., 7., 1.),
						rest(0.91),
					],
				));
			}
			Self::Save => {
				coin = coin.keyframes(catch());
				paw = paw.keyframes(reach());
				// Open the curl before the catch. Keep the tip below the grip
				// until the paw has brought the coin against the chest.
				tail = tail.keyframes(Keyframes::new(
					ms,
					[
						rest(0.),
						place(0.32, (100., 188.), (100., 188.), -3., 1., 0.64),
						place(0.52, (100., 188.), (100., 188.), -3., 1., 0.64),
						rest(0.86),
					],
				));
				face = face.keyframes(Keyframes::new(
					ms,
					[
						rest(0.),
						pose(0.21, 10., -7., 3., 1.),
						pose(0.42, 10., -7., 3., 1.),
						pose(0.53, 6., -4., 5., 1.),
						rest(0.92),
					],
				));
			}
			Self::Hug => {
				face = face.keyframes(Keyframes::new(
					ms,
					[
						rest(0.),
						pose(0.31, -1., 6., -6., 1.),
						pose(0.61, -1., 6., -6., 1.),
						rest(0.94),
					],
				));
				paw = paw.keyframes(Keyframes::new(
					ms,
					[
						rest(0.),
						pose(0.32, 9., -4., -3., 1.),
						pose(0.6, 9., -4., -3., 1.),
						rest(0.89),
					],
				));
				effects = Some(layer(&art::HEART).opacity(0.).keyframes(Keyframes::new(
					ms,
					[
						pose(0.2, 0., -16., 0., 1.).opacity(0.),
						pose(0.35, 0., -21., -3., 1.).opacity(1.),
						pose(0.57, 4., -23., 5., 1.).opacity(1.),
						pose(0.75, 7., -23., 8., 1.).opacity(0.),
					],
				)));
			}
			Self::Celebrate => {
				face = face.keyframes(Keyframes::new(
					ms,
					[
						rest(0.),
						pose(0.19, 0., -9., 2., 1.),
						pose(0.68, 0., -9., 2., 1.),
						rest(0.84),
					],
				));
				body = body.keyframes(Keyframes::new(
					ms,
					[
						rest(0.),
						pose(0.18, 0., 6., 0., 0.93).easing(Easing::EASE_OUT),
						pose(0.38, 0., -24., -5., 1.).easing(Easing::EASE_IN),
						pose(0.58, 0., 5., 2., 0.95).easing(Easing::EASE_OUT),
						pose(0.69, 0., -7., 0., 1.).easing(Easing::EASE_IN),
						rest(0.82),
					],
				));
				effects = Some(layer(&art::STARS).opacity(0.).keyframes(Keyframes::new(
					ms,
					[
						rest(0.22).opacity(0.),
						pose(0.35, 0., -6., 1., 1.03).opacity(1.),
						pose(0.54, 0., -8., 3., 1.05).opacity(1.),
						pose(0.75, 0., -9., 4., 1.07).opacity(0.),
					],
				)));
			}
		}
		View()
			.class("relative shrink-0 overflow-hidden")
			.class(size)
			.aria_hidden(true)
			.key(self)
			.test_id(name)
			.child(
				body.child(layer(&art::BACK))
					.child(face)
					.child(coin)
					.child(tail)
					.child(paw),
			)
			.children(effects)
	}
}

#[cfg(test)]
mod tests;
