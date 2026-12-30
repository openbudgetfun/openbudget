//! Hand-drawn charts in the app's hues, shared by every screen that draws
//! money over time: Reflect, the forecasts, purchase plans and deadlines.
//!
//! Every chart is a drawing that fills its box (so a wobble keeps its
//! weight at any width) with its words in real text around it: the axis,
//! the legend and a sentence that says what the chart shows, which is also
//! its accessible name. Colour is never the only sign: series differ by fill
//! pattern or dash as well as hue, and markers carry a label.
//!
//! Amounts are minor units of one currency. A chart never adds amounts in
//! different currencies together; the caller draws one chart per currency.
// The forecasting, purchase-planning and deadline screens draw with the
// line charts, share bars, sparklines and stage strips as they land.
#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::HashMap;
use std::mem::Discriminant;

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
use openbudget_money::format_minor_total_for_code;

use crate::navigation;
use crate::theme::*;

/// Room inside the canvas above the top gridline and below the floor.
const PAD: f64 = 10.0;

/// The canvas a chart draws on, sized to the room it is shown in so the
/// hand's strokes keep their weight: wide beside the full sidebar, a little
/// narrower beside the rail, and phone-sized below the table width.
pub(crate) fn canvas(height: f64) -> (f64, f64) {
	if navigation::full_sidebar_width() {
		(820.0, height)
	} else if navigation::table_width() {
		(760.0, height)
	} else {
		(340.0, height * 0.85)
	}
}

/// How a series is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Stroke {
	/// A solid line: what happened, or the plan.
	Solid,
	/// A dashed line: a projection, a forecast or a scenario not taken.
	Dashed,
	/// A solid line with the area beneath it hatched in the hue.
	Area,
}

/// One line on a [`LineChart`]: a value per x position. `None` leaves a gap,
/// so a forecast can start where the history ends.
#[derive(Clone, Debug)]
pub(crate) struct Series {
	pub label: String,
	pub values: Vec<Option<i64>>,
	pub hue: Hue,
	pub stroke: Stroke,
}

impl Series {
	pub(crate) fn new(label: impl Into<String>, values: Vec<i64>, hue: Hue) -> Self {
		Self {
			label: label.into(),
			values: values.into_iter().map(Some).collect(),
			hue,
			stroke: Stroke::Solid,
		}
	}

	pub(crate) fn stroke(mut self, stroke: Stroke) -> Self {
		self.stroke = stroke;
		self
	}

	/// The series with gaps where `values` has `None`.
	pub(crate) fn sparse(label: impl Into<String>, values: Vec<Option<i64>>, hue: Hue) -> Self {
		Self {
			label: label.into(),
			values,
			hue,
			stroke: Stroke::Solid,
		}
	}
}

/// A range between two lines, such as a low and a high estimate, hatched in
/// its hue behind the lines.
#[derive(Clone, Debug)]
pub(crate) struct Band {
	pub label: String,
	pub low: Vec<i64>,
	pub high: Vec<i64>,
	pub hue: Hue,
}

/// A labelled moment on the x axis: today, a payoff, a break-even year, the
/// month cash first runs out. `at` is an x position, and may fall between
/// two.
#[derive(Clone, Debug)]
pub(crate) struct Marker {
	pub at: f64,
	pub label: String,
	pub hue: Hue,
}

impl Marker {
	pub(crate) fn new(at: f64, label: impl Into<String>, hue: Hue) -> Self {
		Self {
			at,
			label: label.into(),
			hue,
		}
	}
}

/// The vertical scale shared by every chart: rounded gridlines that include
/// zero and clear the largest and smallest value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Scale {
	pub low: i128,
	pub high: i128,
	pub step: i128,
}

impl Scale {
	/// Four or so round steps covering `low..=high`, always including zero.
	pub(crate) fn covering(low: i128, high: i128) -> Self {
		let low = low.min(0);
		let high = high.max(0).max(low + 1);
		let span = (high - low).max(1);
		let step = round_step(span);
		let low = if low < 0 { -((-low + step - 1) / step) * step } else { 0 };
		let high = ((high + step - 1) / step).max(1) * step;
		Self { low, high, step }
	}

	/// The y coordinate of `value` on a canvas `height` tall.
	fn y(&self, value: i128, height: f64) -> f64 {
		let floor = height - PAD;
		let share = (value - self.low) as f64 / (self.high - self.low) as f64;
		floor - share * (floor - PAD)
	}

	/// The gridline values from the top down.
	pub(crate) fn ticks(&self) -> Vec<i128> {
		let mut ticks = Vec::new();
		let mut at = self.high;
		while at >= self.low {
			ticks.push(at);
			at -= self.step;
		}
		ticks
	}
}

/// A round step for about four gridlines across `span`.
fn round_step(span: i128) -> i128 {
	let raw = (span as f64 * 1.05 / 4.0).max(1.0);
	let magnitude = 10_f64.powf(raw.log10().floor());
	let step = [1.0, 2.0, 2.5, 5.0, 10.0]
		.into_iter()
		.map(|multiple| multiple * magnitude)
		.find(|step| *step >= raw)
		.unwrap_or(10.0 * magnitude);
	(step.ceil() as i128).max(1)
}

/// A short axis label: `£4k`, `£1.5m`, `-£200`.
pub(crate) fn axis_label(minor: i128, currency: &str) -> String {
	let scale = 10u128.pow(currency_decimals_for_code(currency).into());
	let amount = minor.unsigned_abs();
	let sign = if minor < 0 { "-" } else { "" };
	let symbol = currency_symbol_for_code(currency);
	let (unit, suffix) = if amount >= 1_000_000 * scale {
		(1_000_000 * scale, "m")
	} else if amount >= 1000 * scale {
		(1000 * scale, "k")
	} else {
		(scale, "")
	};
	let whole = amount / unit;
	let rest = amount % unit;
	let digits = if suffix.is_empty() {
		(whole + u128::from(rest * 2 >= unit)).to_string()
	} else {
		let tenths = whole * 10 + (rest * 10 + unit / 2) / unit;
		if tenths % 10 == 0 {
			(tenths / 10).to_string()
		} else {
			format!("{}.{}", tenths / 10, tenths % 10)
		}
	};
	openbudget_money::present_quantity(format!("{sign}{symbol}{digits}{suffix}"), Some(currency))
}

/// A figure shortened the same way every time, for a cell too small for the
/// whole amount: exact below a thousand ("£19.99", "£20"), then one decimal
/// with "k" or "m" ("£2.0k", "£2.9k"), so neighbouring days read alike.
pub(crate) fn short_figure(minor: i128, currency: &str) -> String {
	if crate::services::display::get().money != openbudget_money::DisplayStyle::default() {
		return openbudget_money::format_minor_total_for_code(minor, currency);
	}
	let decimals = u32::from(currency_decimals_for_code(currency));
	let scale = 10_i128.pow(decimals);
	let sign = if minor < 0 { "-" } else { "" };
	let minor = minor.abs();
	if minor < 1_000 * scale {
		let exact = openbudget_money::format_minor_total_for_code(minor, currency);
		let whole = exact
			.strip_suffix(&format!(".{}", "0".repeat(decimals as usize)))
			.filter(|_| decimals > 0)
			.map(str::to_owned)
			.unwrap_or(exact);
		return format!("{sign}{whole}");
	}
	let (unit, suffix) = if minor >= 1_000_000 * scale {
		(1_000_000 * scale, "m")
	} else {
		(1_000 * scale, "k")
	};
	// Tenths of the unit, rounded half up.
	let tenths = (minor * 10 + unit / 2) / unit;
	format!(
		"{sign}{}{}.{}{suffix}",
		currency_symbol_for_code(currency),
		tenths / 10,
		tenths % 10
	)
}

/// Paths for `shapes` drawn with the hand's wobble.
pub(crate) fn scribble(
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

/// The shortest bar drawn for an amount other than zero, in points.
const MIN_BAR: f64 = 4.0;

/// The x centre of slot `index` of `count` across `width`.
fn slot_centre(index: f64, count: usize, width: f64) -> f64 {
	let slot = width / count.max(1) as f64;
	slot * (index + 0.5)
}

type GridKey = (i128, i128, i128, u64, u64, i64);

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum KeyMarkKey {
	Line,
	Dashed,
	Fill(Discriminant<FillStyle>),
	Marker,
}

impl From<KeyMark> for KeyMarkKey {
	fn from(mark: KeyMark) -> Self {
		match mark {
			KeyMark::Line => Self::Line,
			KeyMark::Dashed => Self::Dashed,
			KeyMark::Fill(style) => Self::Fill(std::mem::discriminant(&style)),
			KeyMark::Marker => Self::Marker,
		}
	}
}

thread_local! {
	static GRID_CACHE: RefCell<HashMap<GridKey, Vec<InkPath>>> = RefCell::new(HashMap::new());
	static KEY_SWATCHES: RefCell<HashMap<(Tone, KeyMarkKey), InkDrawing>> =
		RefCell::new(HashMap::new());
}

/// Gridlines and the zero line, drawn lightly so the data leads.
fn grid(scale: &Scale, (width, height): (f64, f64), seed: i64) -> Vec<InkPath> {
	let key = (
		scale.low,
		scale.high,
		scale.step,
		width.to_bits(),
		height.to_bits(),
		seed,
	);
	GRID_CACHE.with(|cache| {
		let mut cache = cache.borrow_mut();
		if let Some(paths) = cache.get(&key) {
			return paths.clone();
		}
		if cache.len() >= 64 {
			cache.clear();
		}
		let mut lines = Vec::new();
		for tick in scale.ticks() {
			if tick == 0 {
				continue;
			}
			let y = scale.y(tick, height);
			lines.push(Shape::line((0.0, y), (width, y)));
		}
		let mut paths = scribble((width, height), lines, RULE, None, 1.0, seed);
		let zero = scale.y(0, height);
		paths.extend(scribble(
			(width, height),
			vec![Shape::line((0.0, zero), (width, zero))],
			CONTROL,
			None,
			1.3,
			seed + 1,
		));
		cache.insert(key, paths.clone());
		paths
	})
}

/// Dashes short enough to show on a sparkline's last step.
fn short_dashes(points: &[(f64, f64)]) -> Vec<Shape> {
	let mut shapes = Vec::new();
	for pair in points.windows(2) {
		let ((x1, y1), (x2, y2)) = (pair[0], pair[1]);
		let length = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt();
		let mut at = 0.0;
		while at < length {
			let end = (at + 4.0).min(length);
			let point = |distance: f64| {
				(
					x1 + (x2 - x1) * distance / length,
					y1 + (y2 - y1) * distance / length,
				)
			};
			shapes.push(Shape::linear_path(vec![point(at), point(end)]));
			at += 7.0;
		}
	}
	shapes
}

/// Short dashes along a polyline, for a projection.
fn dashes(points: &[(f64, f64)]) -> Vec<Shape> {
	const DASH: f64 = 9.0;
	const GAP: f64 = 6.0;
	let mut shapes = Vec::new();
	for pair in points.windows(2) {
		let ((x1, y1), (x2, y2)) = (pair[0], pair[1]);
		let length = ((x2 - x1).powi(2) + (y2 - y1).powi(2)).sqrt();
		if length <= 0.0 {
			continue;
		}
		let mut at = 0.0;
		while at < length {
			let end = (at + DASH).min(length);
			let point = |distance: f64| {
				(
					x1 + (x2 - x1) * distance / length,
					y1 + (y2 - y1) * distance / length,
				)
			};
			shapes.push(Shape::line(point(at), point(end)));
			at = end + GAP;
		}
	}
	shapes
}

/// Runs of consecutive values in `values` as canvas points.
fn runs(values: &[Option<i64>], scale: &Scale, (width, height): (f64, f64)) -> Vec<Vec<(f64, f64)>> {
	let mut runs = Vec::new();
	let mut current: Vec<(f64, f64)> = Vec::new();
	for (index, value) in values.iter().enumerate() {
		match value {
			Some(value) => {
				current.push((
					slot_centre(index as f64, values.len(), width),
					scale.y(i128::from(*value), height),
				));
			}
			None if !current.is_empty() => runs.push(std::mem::take(&mut current)),
			None => {}
		}
	}
	if !current.is_empty() {
		runs.push(current);
	}
	runs
}

/// The y-axis labels beside a chart, top to bottom on the gridlines.
fn y_axis(scale: &Scale, currency: &str, height: &str) -> Element {
	View()
		.class("w-12 shrink-0 items-end justify-between")
		.class(height)
		.aria_hidden(true)
		.children(scale.ticks().into_iter().map(|tick| {
			Text(axis_label(tick, currency))
				.class("text-[0.8125rem] leading-4")
				.class(crate::theme::TEXT_INK_3)
		}))
}

/// Where the labels to write are: at most `most` of those that say
/// something, and `strong` (today, this month).
fn written_labels(labels: &[String], strong: Option<usize>, most: usize) -> Vec<usize> {
	let named: Vec<usize> = (0..labels.len()).filter(|at| !labels[*at].is_empty()).collect();
	let every = named.len().div_ceil(most.max(1)).max(1);
	(0..labels.len())
		.filter(|at| {
			// A thinned label right beside the bold one gives way to it,
			// so "9" and "10" never run together.
			let beside = every > 1 && strong.is_some_and(|strong| strong.abs_diff(*at) == 1);
			let place = named.binary_search(at).ok();
			strong == Some(*at) || (place.is_some_and(|place| place % every == 0) && !beside)
		})
		.collect()
}

/// The x-axis labels under a chart, thinned so they never crowd: at most
/// `most` are written, and `strong` is set in bold (today, this month).
///
/// Where larger text in a browser leaves a phone 16 letters' width, every
/// second one shows.
///
/// Each is as wide as the empty places on both sides of it allow, since one
/// of thirty places on a phone is too narrow for "25y".
fn x_axis(labels: &[String], strong: Option<usize>, most: usize) -> Element {
	let written = written_labels(labels, strong, most);
	let spaced = written_labels(labels, strong, most.div_ceil(2));
	let places = |count: usize| View().class(format!("min-w-0 flex-[{count}] basis-0"));
	let mut row = View().class("min-w-0 flex-1 flex-row");
	let mut next = 0;
	for (nth, at) in written.iter().copied().enumerate() {
		// Half of what lies between two labels belongs to each.
		let before = match nth.checked_sub(1) {
			Some(nth) => (at - written[nth] - 1) / 2,
			None => at,
		};
		let after = match written.get(nth + 1) {
			Some(following) => (following - at - 1) / 2,
			None => labels.len() - 1 - at,
		};
		// At an end there is room on one side only, and the label keeps to
		// the end. Without room there either, it stays under its own place.
		let (before, after, side) = match before.min(after) {
			0 if at == 0 && after > 0 => (0, after, "items-start"),
			0 if at + 1 == labels.len() && before > 0 => (before, 0, "items-end"),
			both => (both, both, "items-center"),
		};
		if at - before > next {
			row = row.child(places(at - before - next));
		}
		let now = strong == Some(at);
		row = row.child(
			View()
				.class(format!("min-w-0 flex-[{}] basis-0", before + 1 + after))
				.class(side)
				.class(if spaced.contains(&at) { "" } else { "max-[256px]:opacity-0" })
				.child(
					Text(labels[at].clone())
						.class("text-[0.8125rem]")
						.class(if now { "font-bold" } else { "" })
						.class(tone_class("text", if now { INK } else { INK_3 })),
				),
		);
		next = at + after + 1;
	}
	if labels.len() > next {
		row = row.child(places(labels.len() - next));
	}
	View()
		.class("flex-row gap-2")
		.aria_hidden(true)
		.child(View().class("w-12 shrink-0"))
		.child(row)
}

/// A key entry: a small drawn swatch in the series' hue and pattern, then
/// its label.
pub(crate) fn key(label: &str, hue: Hue, mark: KeyMark) -> Element {
	let cache_key = (hue.pen, KeyMarkKey::from(mark));
	let swatch = KEY_SWATCHES.with(|cache| {
		let mut cache = cache.borrow_mut();
		if cache.len() >= 128 && !cache.contains_key(&cache_key) {
			cache.clear();
		}
		let drawing = cache.entry(cache_key).or_insert_with(|| {
			let mut drawing = InkDrawing::new(18.0, 14.0, InkScaling::Fit);
			let size = (18.0, 14.0);
			let paths = match mark {
				KeyMark::Line => scribble(
					size,
					vec![Shape::line((1.0, 7.0), (17.0, 7.0))],
					hue.pen,
					None,
					2.4,
					91,
				),
				KeyMark::Dashed => scribble(
					size,
					vec![
						Shape::line((1.0, 7.0), (7.0, 7.0)),
						Shape::line((11.0, 7.0), (17.0, 7.0)),
					],
					hue.pen,
					None,
					2.4,
					92,
				),
				KeyMark::Fill(style) => scribble(
					size,
					vec![Shape::rectangle(2.0, 1.5, 14.0, 11.0)],
					hue.pen,
					Some((style, hue.pen)),
					1.4,
					93,
				),
				KeyMark::Marker => scribble(
					size,
					vec![Shape::line((9.0, 0.5), (9.0, 13.5))],
					hue.pen,
					None,
					2.0,
					94,
				),
			};
			drawing.paths.extend(paths);
			drawing
		});
		layer(drawing)
	});
	View()
		.class("min-w-0 shrink flex-row items-center gap-1.5")
		.child(
			View()
				.class("relative h-3.5 w-[18px] shrink-0")
				.aria_hidden(true)
				.child(swatch),
		)
		.child(
			Text(label.to_owned())
				.class("min-w-0 shrink text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
}

/// How a key entry draws its swatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum KeyMark {
	Line,
	Dashed,
	Fill(FillStyle),
	Marker,
}

fn legend(entries: Vec<Element>) -> Element {
	View()
		.class("flex-row flex-wrap items-center gap-x-4 gap-y-1")
		.aria_hidden(true)
		.children(entries)
}

/// The frame around a chart: its key on top, the drawing with its axes, and
/// the sentence underneath that says what it shows.
fn frame(test_id: &str, words: &str, key: Element, figure: Element) -> Element {
	View()
		.class("min-w-0 gap-3")
		.test_id(test_id)
		.child(key)
		.child(
			View()
				.role(Role::Img)
				.aria_label(words.to_owned())
				.class("gap-1")
				.child(figure),
		)
		.child(
			Text(words.to_owned())
				.aria_hidden(true)
				.class("text-sm")
				.class(crate::theme::TEXT_INK_2),
		)
}

/// Lines over time: history, forecasts and scenarios side by side, with
/// optional ranges and labelled moments.
#[derive(Clone, Debug)]
pub(crate) struct LineChart {
	pub test_id: String,
	/// One sentence that says what the chart shows: its accessible name and
	/// its caption.
	pub words: String,
	pub currency: String,
	pub x_labels: Vec<String>,
	/// The x position written in bold, such as this month.
	pub now: Option<usize>,
	pub series: Vec<Series>,
	pub bands: Vec<Band>,
	pub markers: Vec<Marker>,
	/// The canvas height in points; the width follows the window.
	pub height: f64,
}

impl LineChart {
	pub(crate) fn new(
		test_id: impl Into<String>,
		words: impl Into<String>,
		currency: impl Into<String>,
		x_labels: Vec<String>,
	) -> Self {
		Self {
			test_id: test_id.into(),
			words: words.into(),
			currency: currency.into(),
			x_labels,
			now: None,
			series: Vec::new(),
			bands: Vec::new(),
			markers: Vec::new(),
			height: 240.0,
		}
	}

	pub(crate) fn series(mut self, series: Series) -> Self {
		self.series.push(series);
		self
	}

	pub(crate) fn band(mut self, band: Band) -> Self {
		self.bands.push(band);
		self
	}

	pub(crate) fn marker(mut self, marker: Marker) -> Self {
		self.markers.push(marker);
		self
	}

	pub(crate) fn now(mut self, index: usize) -> Self {
		self.now = Some(index);
		self
	}

	pub(crate) fn height(mut self, height: f64) -> Self {
		self.height = height;
		self
	}

	/// The scale that holds every series and band.
	pub(crate) fn scale(&self) -> Scale {
		let values = self
			.series
			.iter()
			.flat_map(|series| series.values.iter().flatten().copied())
			.chain(
				self.bands
					.iter()
					.flat_map(|band| band.low.iter().chain(&band.high).copied()),
			)
			.map(i128::from);
		let (low, high) = values.fold((0, 0), |(low, high), value| {
			(low.min(value), high.max(value))
		});
		Scale::covering(low, high)
	}

	/// The drawing alone, at `size`.
	pub(crate) fn drawing(&self, size: (f64, f64)) -> InkDrawing {
		self.drawing_with_scale(size, &self.scale())
	}

	fn drawing_with_scale(&self, size: (f64, f64), scale: &Scale) -> InkDrawing {
		let (width, height) = size;
		let count = self.x_labels.len().max(1);
		let mut drawing = InkDrawing::new(width, height, InkScaling::Stretch);
		drawing.paths.extend(grid(scale, size, 101));
		for (index, band) in self.bands.iter().enumerate() {
			let upper = band
				.high
				.iter()
				.enumerate()
				.map(|(at, value)| {
					(
						slot_centre(at as f64, count, width),
						scale.y(i128::from(*value), height),
					)
				})
				.collect::<Vec<_>>();
			let lower = band
				.low
				.iter()
				.enumerate()
				.rev()
				.map(|(at, value)| {
					(
						slot_centre(at as f64, count, width),
						scale.y(i128::from(*value), height),
					)
				});
			let outline: Vec<_> = upper.iter().copied().chain(lower).collect();
			if outline.len() >= 3 {
				drawing.paths.extend(scribble(
					size,
					vec![Shape::polygon(outline)],
					band.hue.wash,
					Some((FillStyle::Hachure, band.hue.pen)),
					0.8,
					111 + index as i64,
				));
			}
		}
		for (index, marker) in self.markers.iter().enumerate() {
			let x = slot_centre(marker.at, count, width);
			drawing.paths.extend(scribble(
				size,
				dashes(&[(x, PAD - 4.0), (x, height - PAD)]),
				marker.hue.pen,
				None,
				1.6,
				121 + index as i64,
			));
			drawing.paths.extend(scribble(
				size,
				vec![Shape::circle(x, PAD - 2.0, 7.0)],
				marker.hue.pen,
				Some((FillStyle::Solid, marker.hue.pen)),
				1.2,
				131 + index as i64,
			));
		}
		for (index, series) in self.series.iter().enumerate() {
			let seed = 141 + index as i64 * 3;
			for run in runs(&series.values, scale, size) {
				if series.stroke == Stroke::Area && run.len() >= 2 {
					let floor = scale.y(0, height);
					let mut outline = run.clone();
					outline.push((run[run.len() - 1].0, floor));
					outline.push((run[0].0, floor));
					drawing.paths.extend(scribble(
						size,
						vec![Shape::polygon(outline)],
						series.hue.wash,
						Some((FillStyle::Hachure, series.hue.pen)),
						0.7,
						seed,
					));
				}
				let line = match series.stroke {
					Stroke::Dashed => dashes(&run),
					_ if run.len() == 1 => vec![Shape::circle(run[0].0, run[0].1, 6.0)],
					_ => vec![Shape::linear_path(run.clone())],
				};
				drawing.paths.extend(scribble(
					size,
					line,
					series.hue.pen,
					None,
					2.6,
					seed + 1,
				));
				// A dot on the last point, where the eye lands.
				if let Some(&(x, y)) = run.last() {
					drawing.paths.extend(scribble(
						size,
						vec![Shape::circle(x, y, 7.0)],
						series.hue.pen,
						Some((FillStyle::Solid, series.hue.pen)),
						1.2,
						seed + 2,
					));
				}
			}
		}
		drawing
	}

	pub(crate) fn render(self) -> Element {
		let size = canvas(self.height);
		let scale = self.scale();
		let height = if navigation::table_width() {
			"h-60"
		} else {
			"h-[12.5rem]"
		};
		let mut entries: Vec<Element> = self
			.series
			.iter()
			.map(|series| {
				key(
					&series.label,
					series.hue,
					match series.stroke {
						Stroke::Dashed => KeyMark::Dashed,
						Stroke::Area => KeyMark::Fill(FillStyle::Hachure),
						Stroke::Solid => KeyMark::Line,
					},
				)
			})
			.collect();
		entries.extend(
			self.bands
				.iter()
				.map(|band| key(&band.label, band.hue, KeyMark::Fill(FillStyle::Hachure))),
		);
		entries.extend(
			self.markers
				.iter()
				.map(|marker| key(&marker.label, marker.hue, KeyMark::Marker)),
		);
		let figure = View()
			.class("gap-1")
			.child(
				View()
					.class("flex-row gap-2")
					.child(y_axis(&scale, &self.currency, height))
					.child(
						View()
							.class("relative min-w-0 flex-1")
							.class(height)
							.aria_hidden(true)
							.child(layer(&self.drawing_with_scale(size, &scale))),
					),
			)
			.child(x_axis(
				&self.x_labels,
				self.now,
				if navigation::table_width() { 12 } else { 6 },
			));
		frame(&self.test_id, &self.words, legend(entries), figure)
	}
}

/// One set of bars on a [`BarChart`]: a value per x position.
#[derive(Clone, Debug)]
pub(crate) struct Bars {
	pub label: String,
	pub values: Vec<i64>,
	pub hue: Hue,
	pub fill: FillStyle,
}

impl Bars {
	pub(crate) fn new(label: impl Into<String>, values: Vec<i64>, hue: Hue, fill: FillStyle) -> Self {
		Self {
			label: label.into(),
			values,
			hue,
			fill,
		}
	}
}

/// How a [`BarChart`] places its sets of bars at one x position.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Arrangement {
	/// Side by side: compare the sets, such as income against spending.
	Grouped,
	/// One on top of another: the parts of a whole, such as spending by
	/// group.
	Stacked,
}

/// Bars by month, year or option, grouped or stacked, with a dot over any
/// position flagged as needing attention.
#[derive(Clone, Debug)]
pub(crate) struct BarChart {
	pub test_id: String,
	pub words: String,
	pub currency: String,
	pub x_labels: Vec<String>,
	pub now: Option<usize>,
	/// A position still filling up, such as the month under way: its bars
	/// are drawn as dashed outlines, so they never pass for a finished one.
	pub unfinished: Option<usize>,
	pub bars: Vec<Bars>,
	pub arrangement: Arrangement,
	/// Positions to flag, with what the flag means in the key.
	pub flagged: Vec<usize>,
	pub flag_label: Option<String>,
	pub height: f64,
	/// A figure under each position, in its own ink, such as a month's
	/// profit; written only where the chart is wide enough to read them.
	pub notes: Option<(String, Vec<Option<(String, Tone)>>)>,
}

impl BarChart {
	pub(crate) fn new(
		test_id: impl Into<String>,
		words: impl Into<String>,
		currency: impl Into<String>,
		x_labels: Vec<String>,
	) -> Self {
		Self {
			test_id: test_id.into(),
			words: words.into(),
			currency: currency.into(),
			x_labels,
			now: None,
			unfinished: None,
			bars: Vec::new(),
			arrangement: Arrangement::Grouped,
			flagged: Vec::new(),
			flag_label: None,
			height: 240.0,
			notes: None,
		}
	}

	/// A row of figures under the month labels, named by `label`, one per
	/// position; wide windows only.
	pub(crate) fn notes(mut self, label: impl Into<String>, notes: Vec<Option<(String, Tone)>>) -> Self {
		self.notes = Some((label.into(), notes));
		self
	}

	pub(crate) fn bars(mut self, bars: Bars) -> Self {
		self.bars.push(bars);
		self
	}

	pub(crate) fn stacked(mut self) -> Self {
		self.arrangement = Arrangement::Stacked;
		self
	}

	pub(crate) fn now(mut self, index: usize) -> Self {
		self.now = Some(index);
		self
	}

	/// Draws the bars at `index` as dashed outlines: a period still under
	/// way, whose figures will still grow.
	pub(crate) fn unfinished(mut self, index: usize) -> Self {
		self.unfinished = Some(index);
		self
	}

	pub(crate) fn flag(mut self, positions: Vec<usize>, label: impl Into<String>) -> Self {
		self.flagged = positions;
		self.flag_label = Some(label.into());
		self
	}

	pub(crate) fn height(mut self, height: f64) -> Self {
		self.height = height;
		self
	}

	pub(crate) fn scale(&self) -> Scale {
		let (low, high) = match self.arrangement {
			Arrangement::Grouped => {
				self.bars
					.iter()
					.flat_map(|bars| bars.values.iter().copied())
					.map(i128::from)
					.fold((0, 0), |(low, high), value| (low.min(value), high.max(value)))
			}
			Arrangement::Stacked => {
				let count = self.x_labels.len();
				(0..count).fold((0, 0), |(low, high), at| {
					let (down, up) = self.bars.iter().fold((0_i128, 0_i128), |(down, up), bars| {
						let value = i128::from(bars.values.get(at).copied().unwrap_or(0));
						if value < 0 {
							(down + value, up)
						} else {
							(down, up + value)
						}
					});
					(low.min(down), high.max(up))
				})
			}
		};
		Scale::covering(low, high)
	}

	pub(crate) fn drawing(&self, size: (f64, f64)) -> InkDrawing {
		self.drawing_with_scale(size, &self.scale())
	}

	fn drawing_with_scale(&self, size: (f64, f64), scale: &Scale) -> InkDrawing {
		let (width, height) = size;
		let count = self.x_labels.len().max(1);
		let pad_x = 6.0;
		let plot_w = (width - pad_x * 2.0).max(1.0);
		let slot = plot_w / count as f64;
		let sets = self.bars.len().max(1);
		let zero = scale.y(0, height);
		let mut drawing = InkDrawing::new(width, height, InkScaling::Stretch);
		drawing.paths.extend(grid(scale, size, 201));
		let (bar, gap) = match self.arrangement {
			Arrangement::Grouped => {
				let bar = (slot * 0.72 / sets as f64).clamp(3.0, 48.0);
				(bar, (slot * 0.05).clamp(1.0, 6.0))
			}
			Arrangement::Stacked => ((slot * 0.56).clamp(4.0, 48.0), 0.0),
		};
		let mut tops = vec![(zero, zero); count];
		for (set, bars) in self.bars.iter().enumerate() {
			let mut shapes = Vec::new();
			let mut open = Vec::new();
			for (at, value) in bars.values.iter().enumerate().take(count) {
				let value = i128::from(*value);
				if value == 0 {
					continue;
				}
				let centre = pad_x + slot_centre(at as f64, count, plot_w);
				let (x, from, to) = match self.arrangement {
					Arrangement::Grouped => {
						let total = sets as f64 * bar + (sets - 1) as f64 * gap;
						let x = centre - total / 2.0 + set as f64 * (bar + gap);
						(x, zero, scale.y(value, height))
					}
					Arrangement::Stacked => {
						let (up, down) = tops[at];
						let base = if value > 0 { up } else { down };
						let end = base - (zero - scale.y(value, height));
						if value > 0 {
							tops[at].0 = end;
						} else {
							tops[at].1 = end;
						}
						(centre - bar / 2.0, base, end)
					}
				};
				let (mut top, mut bottom) = (from.min(to), from.max(to));
				// A small amount beside large ones still shows as a bar a
				// hand could have drawn, not a sliver on the axis.
				if self.arrangement == Arrangement::Grouped && bottom - top < MIN_BAR {
					if value > 0 {
						top = bottom - MIN_BAR;
					} else {
						bottom = top + MIN_BAR;
					}
				}
				if bottom - top > 0.5 {
					if self.unfinished == Some(at) {
						open.extend(dashes(&[
							(x, bottom),
							(x, top),
							(x + bar, top),
							(x + bar, bottom),
						]));
					} else {
						shapes.push(Shape::rectangle(x, top, bar, bottom - top));
					}
				}
			}
			drawing
				.paths
				.extend(scribble(size, open, bars.hue.pen, None, 2.2, 221 + set as i64 * 2));
			// A solid bar takes the bright fill under a pen outline; a
			// hatched one draws its lines in the pen, which reads on paper.
			let fill = if bars.fill == FillStyle::Solid {
				bars.hue.fill
			} else {
				bars.hue.pen
			};
			drawing.paths.extend(scribble(
				size,
				shapes,
				bars.hue.pen,
				Some((bars.fill, fill)),
				1.5,
				211 + set as i64 * 2,
			));
		}
		// A flag over each position that needs attention: a stroke and a dot,
		// like a hand's exclamation mark.
		let mut flags = Vec::new();
		for &at in &self.flagged {
			if at >= count {
				continue;
			}
			let x = pad_x + slot_centre(at as f64, count, plot_w);
			let top = match self.arrangement {
				Arrangement::Stacked => tops[at].0,
				Arrangement::Grouped => {
					self.bars
						.iter()
						.filter_map(|bars| bars.values.get(at))
						.map(|value| scale.y(i128::from(*value), height))
						.fold(zero, f64::min)
				}
			}
			.max(PAD + 16.0);
			flags.push(Shape::line((x, top - 17.0), (x, top - 9.0)));
			flags.push(Shape::circle(x, top - 4.5, 2.5));
		}
		drawing
			.paths
			.extend(scribble(size, flags, OVERSPENT_PEN, None, 2.0, 231));
		drawing
	}

	pub(crate) fn render(self) -> Element {
		let size = canvas(self.height);
		let scale = self.scale();
		let height = if navigation::table_width() {
			"h-60"
		} else {
			"h-[9.75rem]"
		};
		let mut entries: Vec<Element> = self
			.bars
			.iter()
			.map(|bars| key(&bars.label, bars.hue, KeyMark::Fill(bars.fill)))
			.collect();
		if self.unfinished.is_some_and(|at| at < self.x_labels.len()) {
			entries.push(key("Still under way", crate::theme::SLATE, KeyMark::Dashed));
		}
		if let Some(label) = self.flag_label.as_deref().filter(|_| !self.flagged.is_empty()) {
			entries.push(
				View()
					.class("min-w-0 shrink flex-row items-center gap-1.5")
					.child(
						Text("!".to_owned())
							.class("w-[18px] shrink-0 text-center font-bold")
							.class(crate::theme::TEXT_OVERSPENT_PEN),
					)
					.child(
						Text(label.to_owned())
							.class("min-w-0 shrink text-sm")
							.class(crate::theme::TEXT_INK_2),
					),
			);
		}
		let edge = if navigation::table_width() { "" } else { "pr-2" };
		let figure = View()
			.class("gap-1")
			.class(edge)
			.child(
				View()
					.class("flex-row gap-2")
					.child(y_axis(&scale, &self.currency, height))
					.child(
						View()
							.class("relative min-w-0 flex-1")
							.class(height)
							.aria_hidden(true)
							.child(layer(&self.drawing_with_scale(size, &scale))),
					),
			)
			.child(x_axis(
				&self.x_labels,
				self.now,
				if navigation::table_width() { 12 } else { 6 },
			))
			.children(self.notes.filter(|_| navigation::table_width()).map(|(label, notes)| {
				View()
					.class("flex-row gap-2")
					.aria_hidden(true)
					.child(
						View().class("w-12 shrink-0 items-end").child(
							Text(label)
								.class("text-end text-[0.8125rem]")
								.class(crate::theme::TEXT_INK_3),
						),
					)
					.child(View().class("min-w-0 flex-1 flex-row").children(
						notes.into_iter().map(|note| {
							let (text, ink) = note.unwrap_or_else(|| (String::new(), INK_3));
							Text(text)
								.class(FIGURES)
								.class("min-w-0 flex-1 text-center text-[0.8125rem] font-semibold")
								.class(tone_class("text", ink))
						}),
					))
			}));
		frame(&self.test_id, &self.words, legend(entries), figure)
	}
}

/// One part of a whole in a [`ShareBar`].
#[derive(Clone, Debug)]
pub(crate) struct Share {
	pub label: String,
	pub minor: i64,
	pub hue: Hue,
}

impl Share {
	pub(crate) fn new(label: impl Into<String>, minor: i64, hue: Hue) -> Self {
		Self {
			label: label.into(),
			minor,
			hue,
		}
	}
}

/// A whole split into its parts: one drawn bar in the parts' hues, then each
/// part's name, amount and share. Parts at or below zero are listed but not
/// drawn.
#[derive(Clone, Debug)]
pub(crate) struct ShareBar {
	pub test_id: String,
	pub words: String,
	pub currency: String,
	pub shares: Vec<Share>,
	pub wide_canvas: bool,
}

impl ShareBar {
	pub(crate) fn new(
		test_id: impl Into<String>,
		words: impl Into<String>,
		currency: impl Into<String>,
		shares: Vec<Share>,
	) -> Self {
		Self {
			test_id: test_id.into(),
			words: words.into(),
			currency: currency.into(),
			shares,
			wide_canvas: false,
		}
	}

	/// Draws the bar on a wider canvas so full-width desktop bars keep crisp
	/// vertical dividers instead of stretching a 360px sketch.
	pub(crate) fn wide(mut self) -> Self {
		self.wide_canvas = true;
		self
	}

	pub(crate) fn drawing(&self, size: (f64, f64)) -> InkDrawing {
		let (width, height) = size;
		let total: i128 = self
			.shares
			.iter()
			.map(|share| i128::from(share.minor.max(0)))
			.sum();
		let mut drawing = InkDrawing::new(width, height, InkScaling::Stretch);
		if total <= 0 {
			drawing.paths.extend(scribble(
				size,
				vec![Shape::rectangle(1.0, 1.0, width - 2.0, height - 2.0)],
				CONTROL,
				None,
				1.2,
				301,
			));
			return drawing;
		}
		let mut x = 1.0;
		let room = width - 2.0;
		for (index, share) in self.shares.iter().enumerate() {
			if share.minor <= 0 {
				continue;
			}
			let part = room * share.minor as f64 / total as f64;
			drawing.paths.extend(scribble(
				size,
				vec![Shape::rectangle(x, 1.0, part, height - 2.0)],
				PRIMARY_OUTLINE,
				Some((FillStyle::Solid, share.hue.fill)),
				1.3,
				311 + index as i64,
			));
			x += part;
		}
		drawing
	}

	/// The bar alone, without its key, where the parts are listed beside
	/// it already in their own hues (the phone's accounts list).
	pub(crate) fn render_bar(self) -> Element {
		let size = if self.wide_canvas && navigation::table_width() {
			(780.0, 24.0)
		} else {
			(360.0, 24.0)
		};
		View()
			.class("relative h-6 w-full")
			.test_id(&self.test_id)
			.role(Role::Img)
			.aria_label(self.words.clone())
			.child(layer(&self.drawing(size)))
	}

	pub(crate) fn render(self) -> Element {
		let total: i128 = self
			.shares
			.iter()
			.map(|share| i128::from(share.minor.max(0)))
			.sum();
		let size = if self.wide_canvas && navigation::table_width() {
			(780.0, 24.0)
		} else {
			(340.0, 24.0)
		};
		let bar = View()
			.class("relative h-6 w-full")
			.aria_hidden(true)
			.child(layer(&self.drawing(size)));
		// Largest-remainder (Hamilton) rounding so displayed percentages always
		// sum to 100% across positive parts.
		let percents = hamilton_percents(&self.shares, total);
		let rows = self.shares.iter().enumerate().map(|(index, share)| {
			let percent = percents[index]
				.map(|pct| format!("{pct}%"))
				.unwrap_or_default();
			View()
				.class("min-h-9 flex-row items-center gap-2")
				.aria_hidden(true)
				.child(
					View()
						.class("size-3 shrink-0 rounded-[3px]")
						.class(tone_class("bg", share.hue.fill)),
				)
				.child(Text(share.label.clone()).class("min-w-0 flex-1 truncate text-sm"))
				.child(
					Text(format_minor_total_for_code(share.minor.into(), &self.currency))
						.class(FIGURES)
						.class("text-sm"),
				)
				.child(
					Text(percent)
						.class("w-10 text-end text-[0.8125rem]")
						.class(crate::theme::TEXT_INK_3),
				)
		});
		View()
			.class("min-w-0 gap-2")
			.test_id(&self.test_id)
			.role(Role::Img)
			.aria_label(self.words.clone())
			.child(bar)
			.child(View().class("gap-0").children(rows))
	}
}

/// Largest-remainder integer percentages summing to 100 for positive shares.
fn hamilton_percents(shares: &[Share], total: i128) -> Vec<Option<i128>> {
	if total <= 0 {
		return vec![None; shares.len()];
	}
	let mut floors = vec![None; shares.len()];
	let mut remainders: Vec<(usize, i128)> = Vec::new();
	let mut sum = 0_i128;
	for (index, share) in shares.iter().enumerate() {
		if share.minor > 0 {
			let scaled = i128::from(share.minor) * 100;
			let floor = scaled / total;
			let rem = scaled % total;
			floors[index] = Some(floor);
			remainders.push((index, rem));
			sum += floor;
		}
	}
	remainders.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
	let mut leftover = (100 - sum).max(0) as usize;
	for (index, _) in remainders {
		if leftover == 0 {
			break;
		}
		if let Some(value) = &mut floors[index] {
			*value += 1;
			leftover -= 1;
		}
	}
	floors
}

/// A small line with a dot on its last point, for a row or a stat tile: the
/// shape of a trend, without axes.
pub(crate) fn sparkline(values: &[i64], hue: Hue, words: &str) -> Element {
	sparkline_drawn(values, hue, words, false)
}

/// A sparkline whose last point is a period still under way: the last
/// step is dashed and its dot left open, so a month that has only just
/// started never reads as a sudden fall.
pub(crate) fn sparkline_open(values: &[i64], hue: Hue, words: &str) -> Element {
	sparkline_drawn(values, hue, words, true)
}

fn sparkline_drawn(values: &[i64], hue: Hue, words: &str, open: bool) -> Element {
	View()
		.class("relative h-8 w-[7.5rem] min-w-0 max-w-[55%] shrink")
		.role(Role::Img)
		.aria_label(words.to_owned())
		.child(layer(&sparkline_drawing(values, hue, open)))
}

fn sparkline_drawing(values: &[i64], hue: Hue, open: bool) -> InkDrawing {
	let size = (120.0, 32.0);
	let mut drawing = InkDrawing::new(size.0, size.1, InkScaling::Stretch);
	if values.len() >= 2 {
		let (raw_low, raw_high) = values
			.iter()
			.fold((i64::MAX, i64::MIN), |(low, high), value| {
				(low.min(*value), high.max(*value))
			});
		// Anchor open-month flow sparklines to zero so a month still under way
		// shows proportional progress instead of an artificial cliff drop.
		let low = if open && raw_high > 0 {
			raw_low.min(0)
		} else {
			raw_low
		};
		let high = if open && raw_high > 0 {
			raw_high.saturating_add((raw_high - low) / 10)
		} else {
			raw_high
		};
		let span = (high - low).max(1) as f64;
		let points: Vec<(f64, f64)> = values
			.iter()
			.enumerate()
			.map(|(index, value)| {
				(
					4.0 + (size.0 - 8.0) * index as f64 / (values.len() - 1) as f64,
					size.1 - 5.0 - (size.1 - 10.0) * (*value - low) as f64 / span,
				)
			})
			.collect();
		let last = points[points.len() - 1];
		let (settled, tail) = if open {
			(&points[..points.len() - 1], Some(&points[points.len() - 2..]))
		} else {
			(&points[..], None)
		};
		if settled.len() >= 2 {
			drawing.paths.extend(scribble(
				size,
				vec![Shape::linear_path(settled.to_vec())],
				hue.pen,
				None,
				2.0,
				401,
			));
		}
		if let Some(tail) = tail {
			drawing.paths.extend(scribble(size, short_dashes(tail), hue.pen, None, 2.0, 403));
		}
		drawing.paths.extend(scribble(
			size,
			vec![Shape::circle(last.0, last.1, 5.0)],
			hue.pen,
			(!open).then_some((FillStyle::Solid, hue.pen)),
			1.0,
			402,
		));
	}
	drawing
}

/// One stage of a [`StageStrip`]: what is owed until a date, or from the
/// last date on.
#[derive(Clone, Debug)]
pub(crate) struct Stage {
	pub minor: i64,
	/// "until 19 Dec", "after 2 Jan".
	pub when: String,
	/// The amount is a ceiling, such as a debt-collection fee.
	pub up_to: bool,
}

/// A notice's price stages left to right, each a step taller than the last,
/// with the current one marked: what it costs now, when it next jumps and
/// by how much.
#[derive(Clone, Debug)]
pub(crate) struct StageStrip {
	pub test_id: String,
	pub words: String,
	pub currency: String,
	pub stages: Vec<Stage>,
	/// The index of the stage in force today.
	pub current: usize,
}

impl StageStrip {
	pub(crate) fn render(self) -> Element {
		let largest = self
			.stages
			.iter()
			.map(|stage| stage.minor)
			.max()
			.unwrap_or(1)
			.max(1);
		let columns = self.stages.iter().enumerate().map(|(index, stage)| {
			let now = index == self.current;
			let past = index < self.current;
			let hue = if now {
				SUN
			} else if past {
				Hue {
					pen: CONTROL,
					wash: NOTHING_LEFT_MARKER,
					fill: CONTROL,
				}
			} else {
				CORAL
			};
			let share = (stage.minor as f64 / largest as f64).clamp(0.12, 1.0);
			// Wider canvas avoids stretching short bars horizontally so edges stay upright.
			let size = (160.0, 56.0);
			let top = size.1 - 2.0 - (size.1 - 4.0) * share;
			let mut drawing = InkDrawing::new(size.0, size.1, InkScaling::Stretch);
			drawing.paths.extend(scribble(
				size,
				vec![Shape::rectangle(4.0, top, size.0 - 8.0, size.1 - 2.0 - top)],
				hue.pen,
				Some(if now {
					(FillStyle::Solid, hue.fill)
				} else {
					(FillStyle::Hachure, hue.pen)
				}),
				1.5,
				501 + index as i64,
			));
			let amount = format!(
				"{}{}",
				if stage.up_to { "up to " } else { "" },
				format_minor_total_for_code(stage.minor.into(), &self.currency)
			);
			View()
				// Narrow columns on one baseline read as bars of a chart,
				// so a price twice the size looks twice as tall.
				.class("min-w-0 max-w-[10rem] flex-1 items-center gap-0.5 rounded-lg px-1.5 py-1.5")
				.class(if now {
					crate::theme::BG_SUN_WASH
				} else {
					""
				})
				// Every column keeps the same rows, so the bars stand on
				// one baseline whatever the labels say.
				.child(
					Text(if now { "Now".to_owned() } else { "\u{a0}".to_owned() })
						.class("h-5 text-[0.8125rem] font-bold")
						.class(crate::theme::TEXT_INK),
				)
				.child(
					View()
						.class("relative h-[3.5rem] w-full")
						.aria_hidden(true)
						.child(layer(&drawing)),
				)
				.child(
					View()
						.aria_hidden(true)
						.class("h-0.5 w-full")
						.class(tone_class("bg", INK_3)),
				)
				.child(
					Text(amount)
						.class(FIGURES)
						.class("text-sm text-center")
						.class(tone_class("text", if past { INK_3 } else { INK })),
				)
				.child(
					Text(stage.when.clone())
						.class("min-h-[2.25rem] text-[0.8125rem] text-center")
						.class(crate::theme::TEXT_INK_3),
				)
		});
		View()
			.class("min-w-0 flex-row items-start gap-0")
			.test_id(&self.test_id)
			.role(Role::Img)
			.aria_label(self.words.clone())
			.children(columns)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn short_figures_read_alike_from_day_to_day() {
		assert_eq!(short_figure(1_999, "GBP"), "£19.99");
		assert_eq!(short_figure(20_000, "GBP"), "£200");
		assert_eq!(short_figure(196_000, "GBP"), "£2.0k");
		assert_eq!(short_figure(285_000, "GBP"), "£2.9k");
		assert_eq!(short_figure(-285_000, "GBP"), "-£2.9k");
		assert_eq!(short_figure(125_000_000, "GBP"), "£1.3m");
		assert_eq!(short_figure(150_000, "JPY"), "¥150.0k");
	}

	#[test]
	fn scales_include_zero_and_round_their_steps() {
		let scale = Scale::covering(0, 7_450_00);
		assert_eq!(scale.low, 0);
		assert!(scale.high >= 7_450_00);
		assert_eq!(scale.ticks().first(), Some(&scale.high));
		assert_eq!(scale.ticks().last(), Some(&0));
		let below = Scale::covering(-1_200_00, 3_000_00);
		assert!(below.low <= -1_200_00);
		assert!(below.ticks().contains(&0));
		assert_eq!(below.low % below.step, 0);
	}

	#[test]
	fn axis_labels_are_short_and_signed() {
		assert_eq!(axis_label(400_000, "GBP"), "£4k");
		assert_eq!(axis_label(150_000_000, "GBP"), "£1.5m");
		assert_eq!(axis_label(-20_000, "GBP"), "-£200");
	}

	/// A native app refuses an element whose properties take more than 64 KiB,
	/// and stops. The longest loan drawn has forty years of hatched interest.
	#[test]
	fn every_part_of_a_long_hatched_chart_fits_a_native_app() {
		fn largest(element: &Element) -> usize {
			let own = element.props.drawing.as_ref().map_or(0, |drawing| {
				let path = |path: &leptoskit::native::VectorPath| path.data().to_string().len() + 128;
				drawing.paths().iter().map(path).sum()
			});
			element.children.iter().map(largest).fold(own, usize::max)
		}
		let years = 40_i64;
		let labels = (0..years).map(|year| year.to_string()).collect();
		let series = |name: &str, fill| {
			let minor = (0..years).map(|year| 1_500_000 - year * 20_000).collect();
			Bars::new(name, minor, crate::theme::CORAL, fill)
		};
		let chart = BarChart::new("loan", "A loan", "GBP", labels)
			.bars(series("Repaid", FillStyle::Solid))
			.bars(series("Interest", FillStyle::Hachure))
			.stacked()
			.height(200.0)
			.render();
		let largest = largest(&chart);
		assert!((1..64 * 1024).contains(&largest), "{largest} bytes");
	}

	#[test]
	fn a_forecast_starts_where_the_history_gaps() {
		let scale = Scale::covering(0, 100);
		let runs = runs(&[Some(10), Some(20), None, Some(40)], &scale, (400.0, 100.0));
		assert_eq!(runs.len(), 2);
		assert_eq!(runs[0].len(), 2);
		assert_eq!(runs[1].len(), 1);
	}

	#[test]
	fn a_period_under_way_is_drawn_open_and_named_in_the_key() {
		let labels = vec!["Nov".to_owned(), "Dec so far".to_owned()];
		let chart = move |unfinished: bool| {
			let chart = BarChart::new("chart", "words", "GBP", labels.clone())
				.bars(Bars::new("A", vec![300, 100], MINT, FillStyle::Hachure));
			if unfinished { chart.unfinished(1) } else { chart }
		};
		// The open month is a few dashes rather than one filled rectangle,
		// so it draws more strokes than the closed one.
		let closed = chart(false).drawing((400.0, 200.0)).paths.len();
		let open = chart(true).drawing((400.0, 200.0)).paths.len();
		assert_ne!(open, closed);
		let tester =
			leptoskit_testing::WidgetTester::new(move || chart(true).render(), 1280.0, 800.0).unwrap();
		use leptoskit_testing::Queries as _;
		tester.get_by_text("Still under way").unwrap();
	}

	#[test]
	fn a_sparkline_under_way_dashes_its_last_step() {
		let values = [300, 320, 310, 80];
		let closed = super::sparkline_drawing(&values, MINT, false).paths.len();
		let open = super::sparkline_drawing(&values, MINT, true).paths.len();
		// The last step breaks into dashes, so it draws more strokes.
		assert!(open > closed, "open {open} closed {closed}");
	}

	#[test]
	fn stacked_bars_scale_to_the_whole_and_grouped_to_the_tallest() {
		let labels = vec!["Jan".to_owned(), "Feb".to_owned()];
		let grouped = BarChart::new("chart", "words", "GBP", labels.clone())
			.bars(Bars::new("A", vec![100, 300], MINT, FillStyle::Hachure))
			.bars(Bars::new("B", vec![200, 100], CORAL, FillStyle::CrossHatch));
		assert!(grouped.scale().high >= 300 && grouped.scale().high < 400);
		let stacked = grouped.clone().stacked();
		assert!(stacked.scale().high >= 400);
		assert!(!stacked.drawing((400.0, 200.0)).paths.is_empty());
	}

	#[test]
	fn every_chart_names_what_it_shows() {
		let chart = LineChart::new(
			"forecast",
			"Cash stays above zero for five years.",
			"GBP",
			vec!["Now".into(), "Later".into()],
		)
		.series(Series::new("Cash", vec![100, 200], MINT))
		.marker(Marker::new(1.0, "Payoff", SUN))
		.band(Band {
			label: "Range".into(),
			low: vec![50, 150],
			high: vec![150, 250],
			hue: SKY,
		});
		assert!(!chart.drawing((400.0, 200.0)).paths.is_empty());
		let element = chart.render();
		assert_eq!(element.props.test_id(), Some("forecast"));
		assert!(format!("{element:?}").contains("Cash stays above zero for five years."));
	}

	/// A long loan names every fifth year only, and each name is written.
	#[test]
	fn labels_that_say_nothing_are_not_counted_when_thinning() {
		let years = |count: i32| -> Vec<String> {
			(1..=count)
				.map(|year| crate::components::planning::year_label(year, 5, false))
				.collect()
		};
		assert_eq!(written_labels(&years(25), None, 6), [4, 9, 14, 19, 24]);
		// Eight names on a phone: every second one.
		assert_eq!(written_labels(&years(40), None, 6), [4, 14, 24, 34]);

		// Where every label is written, each is centred under its own place.
		let months: Vec<String> = ["Jul", "Aug", "Sep"].map(str::to_owned).to_vec();
		let row = x_axis(&months, Some(2), 6).children.remove(1);
		assert!(row.children.iter().all(|label| label.classes().classes().contains("items-center")));

		// The row still has a place for every bar, so a name stays under its own.
		let row = x_axis(&years(25), None, 6).children.remove(1);
		let resolved = row.resolved(&leptoskit::native::tailwind::StyleContext::default());
		let places: f32 = resolved.children.iter().map(|part| part.style.flex_grow).sum();
		assert_eq!(places, 25.0);
		assert!(resolved.children.iter().all(|part| {
			part.children.is_empty() || part.style.flex_grow >= 3.0
		}));
	}

	#[test]
	fn a_thinned_label_beside_the_bold_one_gives_way() {
		let labels: Vec<String> = (1..=31).map(|day| day.to_string()).collect();
		let written = format!("{:?}", x_axis(&labels, Some(8), 11));
		// Every third day is written; "9" is today and bold, so "10" beside it
		// is left out, and "7" two days off stays.
		assert!(written.contains("\"9\""));
		assert!(!written.contains("\"10\""));
		assert!(written.contains("\"7\""));
		assert!(written.contains("\"13\""));
	}
}
