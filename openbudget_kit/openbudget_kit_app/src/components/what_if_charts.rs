//! Hand-drawn charts for the "What if I bought this" screen: lines over
//! years and bars side by side. Every chart is an image named by a sentence
//! and comes with that sentence in text, so the drawing is never the only
//! way to read it.

use leptoskit::native::Role;
use leptoskit::prelude::*;
use leptoskit_skribble::FillStyle;
use leptoskit_skribble::InkDrawing;
use leptoskit_skribble::Shape;
use leptoskit_skribble::Tone;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::ink::tone_class;
use leptoskit_skribble::skribble_core::InkPath;
use leptoskit_skribble::skribble_core::InkScaling;
use leptoskit_skribble::skribble_core::Scribble;
use openbudget_money::currency_decimals_for_code;
use openbudget_money::currency_symbol_for_code;

use crate::navigation;
use crate::theme::*;

/// One line on a chart.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Series {
	pub label: String,
	pub tone: Tone,
	/// Hatched lines read as the second series without relying on colour.
	pub dashed: bool,
	pub points: Vec<i64>,
}

/// A shaded range between a low and a high line, such as the spread of
/// growth cases.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Band {
	pub label: String,
	pub low: Vec<i64>,
	pub high: Vec<i64>,
}

/// One bar.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Bar {
	pub label: String,
	pub value: i64,
	pub tone: Tone,
}

const PAD: f64 = 8.0;

fn canvas() -> (f64, f64, &'static str) {
	if navigation::table_width() {
		(720.0, 220.0, "h-56")
	} else {
		(320.0, 180.0, "h-44")
	}
}

/// The lowest and highest values a chart must show, always including zero.
fn range(values: impl Iterator<Item = i64>) -> (i64, i64) {
	let (low, high) = values.fold((0_i64, 0_i64), |(low, high), value| {
		(low.min(value), high.max(value))
	});
	if high == low {
		(low, low + 1)
	} else {
		(low, high)
	}
}

/// A short axis label such as `£250k`.
pub(crate) fn axis_label(minor: i64, currency: &str) -> String {
	let decimals = i32::from(currency_decimals_for_code(currency));
	let units = minor as f64 / 10_f64.powi(decimals);
	let symbol = currency_symbol_for_code(currency);
	let sign = if units < 0.0 { "-" } else { "" };
	let units = units.abs();
	let short = |value: f64, suffix: &str| {
		let text = format!("{value:.1}");
		format!(
			"{}{suffix}",
			text.trim_end_matches('0').trim_end_matches('.')
		)
	};
	let text = if units >= 1_000_000.0 {
		short(units / 1_000_000.0, "m")
	} else if units >= 1_000.0 {
		short(units / 1_000.0, "k")
	} else {
		format!("{units:.0}")
	};
	format!("{sign}{symbol}{text}")
}

fn scribble(
	size: (f64, f64),
	shapes: Vec<Shape>,
	stroke: Tone,
	fill: Option<(FillStyle, Tone)>,
	stroke_width: f32,
	seed: i64,
) -> Vec<InkPath> {
	if shapes.is_empty() {
		return Vec::new();
	}
	let mut sketch = Scribble::new(size.0 as f32, size.1 as f32, shapes);
	sketch.seed = seed;
	sketch.stroke = stroke;
	sketch.theme = leptoskit_skribble::Theme {
		stroke_width,
		..OPENBUDGET
	};
	if let Some((style, tone)) = fill {
		sketch.fill_style = style;
		sketch.fill = tone;
	}
	sketch
		.drawing()
		.map(|drawing| drawing.paths)
		.unwrap_or_default()
}

fn swatch(tone: Tone, style: FillStyle) -> Element {
	let mut drawing = InkDrawing::new(14.0, 14.0, InkScaling::Fit);
	drawing.paths.extend(scribble(
		(14.0, 14.0),
		vec![Shape::rectangle(1.5, 1.5, 11.0, 11.0)],
		tone,
		Some((style, tone)),
		1.2,
		91,
	));
	View()
		.class("relative size-3.5 shrink-0")
		.aria_hidden(true)
		.child(layer(&drawing))
}

fn legend(items: Vec<(String, Tone, FillStyle)>) -> Element {
	View()
		.class("flex-row flex-wrap items-center gap-x-4 gap-y-1")
		.aria_hidden(true)
		.children(items.into_iter().map(|(label, tone, style)| {
			View()
				.class("flex-row items-center gap-1.5")
				.child(swatch(tone, style))
				.child(Text(label).class("text-sm"))
		}))
}

fn words_below(words: &str) -> Element {
	Text(words.to_owned())
		.aria_hidden(true)
		.class("text-sm")
		.class(tone_class("text", INK_2))
}

/// Lines over the same x positions, with an optional shaded band behind
/// them and a zero line when any value is negative.
pub(crate) fn line_chart(
	words: String,
	test_id: &str,
	currency: &str,
	x_labels: &[String],
	series: &[Series],
	band: Option<&Band>,
) -> Element {
	let (width, height, height_class) = canvas();
	let all = series
		.iter()
		.flat_map(|series| series.points.iter().copied())
		.chain(
			band.into_iter()
				.flat_map(|band| band.low.iter().chain(band.high.iter()).copied()),
		);
	let (low, high) = range(all);
	let count = series
		.iter()
		.map(|series| series.points.len())
		.chain(band.map(|band| band.low.len()))
		.max()
		.unwrap_or(0)
		.max(2);
	let x = |index: usize| PAD + (width - 2.0 * PAD) * index as f64 / (count - 1) as f64;
	let y = |value: i64| {
		let share = (value - low) as f64 / (high - low) as f64;
		height - PAD - share * (height - 2.0 * PAD)
	};
	let size = (width, height);
	let mut drawing = InkDrawing::new(width, height, InkScaling::Stretch);
	let grid = (0..=2)
		.map(|step| {
			let at = PAD + (height - 2.0 * PAD) * f64::from(step) / 2.0;
			Shape::line((0.0, at), (width, at))
		})
		.collect();
	drawing
		.paths
		.extend(scribble(size, grid, RULE, None, 1.0, 92));
	if low < 0 {
		drawing.paths.extend(scribble(
			size,
			vec![Shape::line((0.0, y(0)), (width, y(0)))],
			CONTROL,
			None,
			1.3,
			93,
		));
	}
	if let Some(band) = band {
		let mut outline: Vec<(f64, f64)> = band
			.high
			.iter()
			.enumerate()
			.map(|(index, value)| (x(index), y(*value)))
			.collect();
		outline.extend(
			band.low
				.iter()
				.enumerate()
				.rev()
				.map(|(index, value)| (x(index), y(*value))),
		);
		if outline.len() >= 3 {
			drawing.paths.extend(scribble(
				size,
				vec![Shape::polygon(outline)],
				RULE,
				Some((FillStyle::Hachure, CONTROL)),
				0.8,
				94,
			));
		}
	}
	for (index, line) in series.iter().enumerate() {
		let points: Vec<(f64, f64)> = line
			.points
			.iter()
			.enumerate()
			.map(|(at, value)| (x(at), y(*value)))
			.collect();
		if points.len() < 2 {
			continue;
		}
		let mut shapes = vec![Shape::linear_path(points.clone())];
		if line.dashed {
			// Small ticks along the second line, so it differs by shape too.
			shapes.extend(
				points
					.iter()
					.step_by(2)
					.map(|(px, py)| Shape::line((*px, py - 4.0), (*px, py + 4.0))),
			);
		}
		drawing.paths.extend(scribble(
			size,
			shapes,
			line.tone,
			None,
			if line.dashed { 1.4 } else { 2.0 },
			95 + index as i64,
		));
	}
	let labels = View()
		.class("w-12 shrink-0 items-end justify-between")
		.class(height_class)
		.aria_hidden(true)
		.children([high, (high + low) / 2, low].map(|value| {
			Text(axis_label(value, currency))
				.class("text-xs leading-4")
				.class(tone_class("text", INK_3))
		}));
	// Callers leave a label empty where it would crowd its neighbours.
	let ticks = x_labels.iter().map(|label| {
		Text(label.clone())
			.class("min-w-0 flex-1 text-center text-xs")
			.class(tone_class("text", INK_2))
	});
	let mut key: Vec<_> = series
		.iter()
		.map(|line| {
			(
				line.label.clone(),
				line.tone,
				if line.dashed {
					FillStyle::Hachure
				} else {
					FillStyle::Solid
				},
			)
		})
		.collect();
	if let Some(band) = band {
		key.push((band.label.clone(), CONTROL, FillStyle::Hachure));
	}
	View()
		.class("min-w-0 gap-1")
		.child(legend(key))
		.child(
			View()
				.role(Role::Img)
				.aria_label(words.clone())
				.test_id(test_id)
				.class("flex-row gap-2")
				.child(labels)
				.child(
					View()
						.class("relative min-w-0 flex-1")
						.class(height_class)
						.aria_hidden(true)
						.child(layer(&drawing)),
				),
		)
		.child(
			View()
				.class("flex-row gap-2")
				.aria_hidden(true)
				.child(View().class("w-12 shrink-0"))
				.child(View().class("min-w-0 flex-1 flex-row").children(ticks)),
		)
		.child(words_below(&words))
}

/// Horizontal bars, one per row with its label and figure in text beside
/// it, so the bar only shows the size.
pub(crate) fn bar_chart(words: String, test_id: &str, currency: &str, bars: &[Bar]) -> Element {
	let largest = bars
		.iter()
		.map(|bar| bar.value.abs())
		.max()
		.unwrap_or(1)
		.max(1);
	let rows = bars.iter().enumerate().map(|(index, bar)| {
		let share = bar.value.abs() as f64 / largest as f64;
		let mut drawing = InkDrawing::new(100.0, 12.0, InkScaling::Stretch);
		if share > 0.0 {
			drawing.paths.extend(scribble(
				(100.0, 12.0),
				vec![Shape::rectangle(1.0, 1.5, (98.0 * share).max(1.5), 9.0)],
				bar.tone,
				Some((
					if bar.value < 0 {
						FillStyle::CrossHatch
					} else {
						FillStyle::Hachure
					},
					bar.tone,
				)),
				1.2,
				101 + index as i64,
			));
		}
		View()
			.class("gap-0.5")
			.child(
				View()
					.class("flex-row justify-between gap-3")
					.child(Text(bar.label.clone()).class("min-w-0 text-sm"))
					.child(
						Text(axis_label(bar.value, currency))
							.class("shrink-0 text-sm tabular-nums")
							.class(tone_class("text", INK_2)),
					),
			)
			.child(
				View()
					.class("relative h-3 w-full")
					.aria_hidden(true)
					.child(layer(&drawing)),
			)
	});
	View()
		.class("min-w-0 gap-2")
		.child(
			View()
				.role(Role::Img)
				.aria_label(words.clone())
				.test_id(test_id)
				.class("gap-2")
				.children(rows),
		)
		.child(words_below(&words))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn axis_labels_are_short_and_signed() {
		assert_eq!(axis_label(25_000_000, "GBP"), "£250k");
		assert_eq!(axis_label(-150_000, "GBP"), "-£1.5k");
		assert_eq!(axis_label(120_000_000, "GBP"), "£1.2m");
		assert_eq!(axis_label(9_900, "GBP"), "£99");
	}

	#[test]
	fn ranges_always_include_zero() {
		assert_eq!(range([5, 10].into_iter()), (0, 10));
		assert_eq!(range([-5, 10].into_iter()), (-5, 10));
		assert_eq!(range(std::iter::empty()), (0, 1));
	}
}
