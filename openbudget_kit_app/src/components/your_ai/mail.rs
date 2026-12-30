//! What a letter is made of: the stamp of the app it goes to, the postmark of
//! its last visit, the sheet still to be written on, and the names on it.
//!
//! All of it is decoration. The words beside it say the same.

use leptoskit::prelude::*;
use leptoskit_skribble::InkDrawing;
use leptoskit_skribble::Tone;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::InkScaling;

use crate::theme::*;

/// The picture on a stamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Doodle {
	/// An app you talk to.
	Chat,
	/// An app in a terminal.
	Terminal,
	/// An app that edits code.
	Pointer,
	/// An envelope, for the payments that go in one.
	Envelope,
}

impl Doodle {
	/// Its strokes on a 40-point square.
	const fn strokes(self) -> &'static [&'static str] {
		match self {
			Self::Chat => &[
				"M5 6C14 5 23 5 32 6C34.7 6 36 7.3 36 10C36.5 15 36 20 36 24C36 26.7 34.7 28 32 28C27 28.5 22 28 18 28C15 30.3 12 32.7 9 35C9.5 32.7 10 30.3 10.5 28C6.2 28 4 26.3 4 23C3.6 18 4 14 4 10C4 7.3 4.3 6 5 6Z",
				"M12 14C18 13.5 23 14.5 28 14M12 20C16 20.5 19 19.6 23 20",
			],
			Self::Terminal => &[
				"M4 7C14 6.3 26 6.5 36 7C36.6 16 36.4 25 36 33C25 33.6 14 33.4 4 33C3.5 24 3.7 16 4 7Z",
				"M10 14C12 16 14 17.5 16 19C14 21 12 22.5 10 25M20 26C23 25.6 26 26.3 29 26",
			],
			Self::Pointer => &[
				"M9 5C16 12 24 18 32 23C28 23.5 24 24 20.5 24.5C18 28 15.5 31.5 13 35C11.5 25 10 15 9 5Z",
			],
			Self::Envelope => &[
				"M4 10C14 9.4 26 9.6 36 10C36.5 17 36.3 24 36 31C25 31.5 14 31.4 4 31C3.6 24 3.7 17 4 10Z",
				"M5 11C10 15.5 15 19 20 22C25 19 30 15.5 35 11",
			],
		}
	}
}

/// `path`, made `scale` times as big and then moved by `dx` and `dy`. The path
/// is absolute moves, curves and closes, as every host draws.
fn placed(path: &str, scale: f32, dx: f32, dy: f32) -> String {
	let mut out = String::with_capacity(path.len() + 16);
	let mut number = String::new();
	let mut across = true;
	let mut end = |number: &mut String, out: &mut String| {
		if number.is_empty() {
			return;
		}
		let value: f32 = number.parse().unwrap_or_default();
		out.push_str(&format!("{:.2}", value * scale + if across { dx } else { dy }));
		across = !across;
		number.clear();
	};
	for c in path.chars() {
		if c.is_ascii_digit() || matches!(c, '.' | '-') {
			number.push(c);
		} else {
			end(&mut number, &mut out);
			out.push(c);
		}
	}
	end(&mut number, &mut out);
	out
}

/// A stamp's outline, with the half circles its perforation leaves.
fn perforated(width: f32, height: f32) -> String {
	const RADIUS: f32 = 2.9;
	const INSET: f32 = 1.5;
	let mut path = format!("M{INSET} {INSET}");
	let mut side = |from: (f32, f32), to: (f32, f32), holes: u8| {
		let length = (to.0 - from.0).abs() + (to.1 - from.1).abs();
		let along = ((to.0 - from.0) / length, (to.1 - from.1) / length);
		// The paper is on the right of the direction it is walked in.
		let inward = (-along.1, along.0);
		let at = |distance: f32, depth: f32| {
			format!(
				"{:.2} {:.2}",
				from.0 + along.0 * distance + inward.0 * depth,
				from.1 + along.1 * distance + inward.1 * depth
			)
		};
		let line = |to: String| format!("C{to} {to} {to}");
		let gap = length / f32::from(holes);
		for hole in 0..holes {
			let start = f32::from(hole) * gap + gap / 2.0 - RADIUS;
			let end = start + 2.0 * RADIUS;
			let depth = RADIUS * 4.0 / 3.0;
			path.push_str(&line(at(start, 0.0)));
			path.push_str(&format!("C{} {} {}", at(start, depth), at(end, depth), at(end, 0.0)));
		}
		path.push_str(&line(at(length, 0.0)));
	};
	let (right, bottom) = (width - INSET, height - INSET);
	side((INSET, INSET), (right, INSET), 8);
	side((right, INSET), (right, bottom), 10);
	side((right, bottom), (INSET, bottom), 8);
	side((INSET, bottom), (INSET, INSET), 10);
	path.push('Z');
	path
}

/// A stamp's paper, in points.
const STAMP: (f32, f32) = (74.0, 88.0);

/// A stroke of a doodle, big enough to fill a stamp.
fn on_stamp(stroke: &str) -> String {
	const SCALE: f32 = 1.35;
	placed(
		stroke,
		SCALE,
		(STAMP.0 - 40.0 * SCALE) / 2.0,
		(STAMP.1 - 40.0 * SCALE) / 2.0,
	)
}

/// The stamp of an app. It carries no name: the letter says who it is to.
pub(crate) fn stamp(hue: Hue, doodle: Doodle) -> Element {
	let mut drawing = InkDrawing::new(STAMP.0.into(), STAMP.1.into(), InkScaling::Fit);
	let edge = perforated(STAMP.0, STAMP.1);
	drawing.push_fill(edge.clone(), hue.wash);
	drawing.push_stroke(edge, hue.pen, 1.1);
	drawing.push_stroke("M7.5 7.8C27 7.2 47 7.6 66.5 7.5C66.8 31 66.3 56 66.5 80.5C47 80.8 27 80.2 7.5 80.5C7.2 56 7.7 31 7.5 7.8Z".into(), hue.pen, 1.5);
	for stroke in doodle.strokes() {
		drawing.push_stroke(on_stamp(stroke), hue.pen, 2.6);
	}
	View()
		.aria_hidden(true)
		.class("relative h-[5.5rem] w-[4.625rem] shrink-0")
		.child(layer(&drawing))
}

/// A postmark: inked round `words` once the app has been here, and an empty
/// ring of dashes until then. Its waves run to the right, over the stamp. The
/// ring has room for one short line, and grows with the reader's text size.
pub(crate) fn postmark(words: Option<&str>, ink: Tone) -> Element {
	let mut drawing = InkDrawing::new(150.0, 86.0, InkScaling::Fit);
	if words.is_some() {
		drawing.push_stroke(
			"M43 5C65 4 81 21 81 43C81.5 65 64 81 43 81C21 81 5 65 5 43C5 21 21 5.5 43 5Z".into(),
			ink,
			2.1,
		);
		drawing.push_stroke(
			"M43 11.5C61 11 74.5 25 74.5 43C75 61 61 74.5 43 74.5C25 75 11.5 61 11.5 43C11 25 25 12 43 11.5Z".into(),
			ink,
			1.4,
		);
		for (from, y) in [(86.0, 22.0), (88.0, 36.0), (88.0, 50.0), (86.0, 64.0)] {
			let mut wave = format!("M{from} {y}");
			for step in 0..4_u8 {
				let x = from + 15.0 * f32::from(step);
				wave.push_str(&format!(
					"C{} {} {} {} {} {y}",
					x + 5.0,
					y - 6.0,
					x + 10.0,
					y + 6.0,
					x + 15.0
				));
			}
			drawing.push_stroke(wave, ink, 2.1);
		}
	} else {
		let mut ring = String::new();
		for dash in 0..22_u8 {
			let angle = |part: f32| (f32::from(dash) + part) / 22.0 * std::f32::consts::TAU;
			let at = |angle: f32| (43.0 + 38.0 * angle.cos(), 43.0 + 38.0 * angle.sin());
			let ((ax, ay), (bx, by), (cx, cy)) = (at(angle(0.0)), at(angle(0.27)), at(angle(0.55)));
			ring.push_str(&format!(
				"M{ax:.2} {ay:.2}C{bx:.2} {by:.2} {bx:.2} {by:.2} {cx:.2} {cy:.2}"
			));
		}
		drawing.push_stroke(ring, ink, 2.0);
	}
	View()
		.aria_hidden(true)
		.class("h-[5.375rem] w-[9.375rem] shrink-0")
		.child(layer(&drawing))
		.children(words.map(|words| {
			View()
				.class("absolute left-0 top-0 h-[5.375rem] w-[5.375rem] items-center justify-center")
				.child(
					Text(words.to_owned())
						.class("text-center text-[0.8125rem] font-bold leading-[1rem]")
						.class(tone_class("text", ink)),
				)
		}))
}

/// The dashed edge and pale fill of a letter nobody has written yet. A
/// stretched drawing stretches its dashes, so each layout has its own.
pub(crate) fn unwritten(wide: bool) -> Element {
	let (width, height) = if wide { (1000.0, 210.0) } else { (350.0, 330.0) };
	const INSET: f32 = 1.5;
	const CORNER: f32 = 9.0;
	let (right, bottom): (f32, f32) = (width - INSET, height - INSET);
	let mut dashes = String::new();
	let mut side = |from: (f32, f32), to: (f32, f32)| {
		let length = (to.0 - from.0).abs() + (to.1 - from.1).abs();
		let count = (length / 14.0).round();
		let at = |part: f32| {
			(
				from.0 + (to.0 - from.0) * part,
				from.1 + (to.1 - from.1) * part,
			)
		};
		let mut dash = 0.0;
		while dash < count {
			let ((ax, ay), (bx, by)) = (at((dash + 0.25) / count), at((dash + 0.75) / count));
			dashes.push_str(&format!(
				"M{ax:.2} {ay:.2}C{ax:.2} {ay:.2} {bx:.2} {by:.2} {bx:.2} {by:.2}"
			));
			dash += 1.0;
		}
	};
	side((INSET + CORNER, INSET), (right - CORNER, INSET));
	side((right, INSET + CORNER), (right, bottom - CORNER));
	side((right - CORNER, bottom), (INSET + CORNER, bottom));
	side((INSET, bottom - CORNER), (INSET, INSET + CORNER));
	let (left, top) = (INSET + CORNER, INSET + CORNER);
	for corner in [
		format!("M{INSET} {top}C{INSET} {INSET} {INSET} {INSET} {left} {INSET}"),
		format!("M{} {INSET}C{right} {INSET} {right} {INSET} {right} {top}", right - CORNER),
		format!("M{right} {}C{right} {bottom} {right} {bottom} {} {bottom}", bottom - CORNER, right - CORNER),
		format!("M{left} {bottom}C{INSET} {bottom} {INSET} {bottom} {INSET} {}", bottom - CORNER),
	] {
		dashes.push_str(&corner);
	}
	let mut drawing = InkDrawing::new(f64::from(width), f64::from(height), InkScaling::Stretch);
	drawing.push_stroke(dashes, BALLPOINT, 2.0);
	View()
		.aria_hidden(true)
		.class("absolute inset-0 rounded-xl")
		.class(BG_MIST)
		.child(layer(&drawing))
}

/// A pen line under a word, filling its parent's width.
pub(crate) fn pen_line(ink: Tone, width: f32) -> Element {
	let mut drawing = InkDrawing::new(120.0, 4.0, InkScaling::Stretch);
	drawing.push_stroke("M1 2.2C40 1.4 80 2.8 119 1.9".into(), ink, width);
	View()
		.aria_hidden(true)
		.class("relative h-1 w-full")
		.child(layer(&drawing))
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Native hosts draw absolute moves, cubic curves and closes, so a stamp
	/// must be made of nothing else and stay on its paper.
	#[test]
	fn a_stamp_is_drawable_and_stays_on_its_paper() {
		let mut paths = vec![(perforated(STAMP.0, STAMP.1), STAMP.0, STAMP.1)];
		for doodle in [Doodle::Chat, Doodle::Terminal, Doodle::Pointer, Doodle::Envelope] {
			paths.extend(
				doodle
					.strokes()
					.iter()
					.map(|stroke| (on_stamp(stroke), STAMP.0, STAMP.1)),
			);
		}
		for (path, width, height) in paths {
			let numbers: Vec<f32> = path
				.split([' ', 'M', 'C', 'Z'])
				.filter(|token| !token.is_empty())
				.map(|token| token.parse().unwrap_or_else(|_| panic!("`{token}` in {path}")))
				.collect();
			assert_eq!(numbers.len() % 2, 0, "{path}");
			for point in numbers.chunks(2) {
				assert!((0.0..=width).contains(&point[0]), "{point:?} in {path}");
				assert!((0.0..=height).contains(&point[1]), "{point:?} in {path}");
			}
		}
	}

	#[test]
	fn placing_a_path_scales_and_moves_every_point_once() {
		assert_eq!(
			placed("M1 2C3 4 5 6 7 8Z", 2.0, 10.0, 20.0),
			"M12.00 24.00C16.00 28.00 20.00 32.00 24.00 36.00Z"
		);
	}
}
