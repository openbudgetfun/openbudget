//! The width model: which navigation, table and inspector a window of a
//! given width shows.
//!
//! Plan and the register are tables first. A docked inspector is only worth
//! its 360 points when the table beside it keeps room for its real content,
//! so the model is built from the table's minimum, not from device names:
//!
//! | Column of the Plan table   | Minimum | Why |
//! |----------------------------|---------|-----|
//! | Row padding                | 24      | `px-3` |
//! | Category                   | 192     | icon, a 16-character name, the ⋯ menu |
//! | This month's target        | 240     | a 48-point bar and "£1,000.00 more by 24 Dec" |
//! | Assigned, Activity, Avail. | 3 × 104 | "£12,345.67" in the figure face |
//! | **Table**                  | **768** | |
//! | Page gutters               | 48      | `px-6` either side of the table |
//! | **Main column**            | **816** | |
//!
//! A longer amount, or one on a highlight, widens its money column: the target
//! column gives up what it has over 224, then the category's name gives way,
//! then the target's words take a second line.
//!
//! From that:
//!
//! - below 900 points there is no table: one column of rows, sheets for detail;
//! - from 900 the table has the rail (84) beside it: 900 − 84 − 48 = 768;
//! - the full sidebar (256) replaces the rail from 1200 when nothing is docked;
//! - the inspector docks from [`DOCKED_INSPECTOR`] (84 + 360 + 816 = 1260); below
//!   that a selected row opens a right sheet over the table;
//! - while the inspector is docked the sidebar yields to the rail until
//!   [`SIDEBAR_BESIDE_INSPECTOR`] (256 + 360 + 816 = 1432);
//! - from 1600 the sidebar is 272 and the inspector 400: 272 + 400 + 816 = 1488,
//!   and the Plan table's extra Target column (112) still fits at 1600
//!   (1600 − 672 − 48 = 880 = 768 + 112).
//!
//! Tailwind breakpoints must be literal class names, so the classes below
//! spell the numbers out and a test checks them against the arithmetic.

/// The rail of icons over labels.
pub(crate) const RAIL: f64 = 84.0;

/// Below this the budget shell is a phone's: a header and a tab bar.
pub(crate) const PHONE: f64 = 600.0;

/// Below this window height a page's fixed top bar would take most of the
/// screen, so it scrolls away with the rest.
pub(crate) const SHORT: f64 = 600.0;

/// The full sidebar below 1600 points.
#[cfg(test)]
pub(crate) const SIDEBAR: f64 = 256.0;
/// The docked inspector below 1600 points.
pub(crate) const INSPECTOR: f64 = 360.0;
/// The narrowest the Plan table and the register may be.
pub(crate) const TABLE_MINIMUM: f64 = 768.0;
/// Page gutters either side of the table.
pub(crate) const GUTTERS: f64 = 48.0;
/// The narrowest main column beside a docked inspector.
pub(crate) const MAIN_MINIMUM: f64 = TABLE_MINIMUM + GUTTERS;
/// The window width from which the table layout replaces the phone column.
pub(crate) const TABLE: f64 = 900.0;
/// The window width from which the full sidebar replaces the rail.
pub(crate) const FULL_SIDEBAR: f64 = 1200.0;
/// The window width from which a selected row's inspector docks beside the
/// table instead of opening as a sheet.
pub(crate) const DOCKED_INSPECTOR: f64 = RAIL + INSPECTOR + MAIN_MINIMUM;
/// The window width from which the full sidebar and a docked inspector both
/// fit beside the table.
#[cfg(test)]
pub(crate) const SIDEBAR_BESIDE_INSPECTOR: f64 = SIDEBAR + INSPECTOR + MAIN_MINIMUM;

/// Shows a docked inspector from [`DOCKED_INSPECTOR`].
pub(crate) const DOCKED: &str = "hidden min-[1260px]:flex";
/// Hides an inspector's sheet once the inspector docks.
pub(crate) const UNDOCKED: &str = "min-[1260px]:hidden";
/// The full sidebar on a page that docks an inspector: from 1200 while the
/// inspector is still a sheet, then the rail from 1260 where the inspector
/// docks, and the sidebar again from 1432 where both fit. Larger
/// breakpoints win on every host.
pub(crate) const SIDEBAR_WITH_INSPECTOR: &str =
	"hidden min-[1200px]:flex min-[1260px]:hidden min-[1432px]:flex";
/// The rail on a page that docks an inspector.
pub(crate) const RAIL_WITH_INSPECTOR: &str =
	"min-[1200px]:hidden min-[1260px]:flex min-[1432px]:hidden";
/// The full sidebar with nothing docked.
pub(crate) const SIDEBAR_ALONE: &str = "hidden min-[1200px]:flex";
/// The rail with nothing docked.
pub(crate) const RAIL_ALONE: &str = "min-[1200px]:hidden";

/// Where a window of `width` points puts the navigation and an inspector:
/// the model the classes above spell out, for the layout tests.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Layout {
	/// The bottom tab bar, the rail, or the full sidebar.
	pub(crate) navigation: Navigation,
	/// Whether a selected row's inspector docks beside the table.
	pub(crate) docked: bool,
}

/// The three forms of budget navigation.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Navigation {
	Tabs,
	Rail,
	Sidebar,
}

#[cfg(test)]
impl Layout {
	/// The layout at `width`, for a page that wants an inspector docked
	/// (`inspector`) or not.
	pub(crate) fn at(width: f64, inspector: bool) -> Self {
		let docked = inspector && width >= DOCKED_INSPECTOR;
		let navigation = if width < 600.0 {
			Navigation::Tabs
		} else if width < FULL_SIDEBAR || (docked && width < SIDEBAR_BESIDE_INSPECTOR) {
			Navigation::Rail
		} else {
			Navigation::Sidebar
		};
		Self { navigation, docked }
	}

	/// The width the main column keeps.
	pub(crate) fn main_width(self, width: f64) -> f64 {
		let wide = width >= 1600.0;
		let navigation = match self.navigation {
			Navigation::Tabs => 0.0,
			Navigation::Rail => RAIL,
			Navigation::Sidebar if wide => 272.0,
			Navigation::Sidebar => SIDEBAR,
		};
		let inspector = match (self.docked, wide) {
			(false, _) => 0.0,
			(true, true) => 400.0,
			(true, false) => INSPECTOR,
		};
		width - navigation - inspector
	}
}

/// Whether a window of `width` points docks an inspector.
pub(crate) fn docks(width: f64) -> bool {
	width >= DOCKED_INSPECTOR
}

/// Frame checks shared by the Plan and register layout tests.
#[cfg(test)]
pub(crate) mod testing {
	use leptoskit::native::NativeKind;
	use leptoskit::yoga::Size;
	use leptoskit_testing::WidgetTester;

	/// A node's frame in viewport coordinates.
	#[derive(Clone, Copy, Debug)]
	pub(crate) struct Placed {
		pub(crate) x: f32,
		#[allow(dead_code, reason = "shown when an assertion fails")]
		pub(crate) y: f32,
		pub(crate) size: Size<f32>,
	}

	/// Every laid-out node whose test id starts with `prefix`, in viewport
	/// coordinates, with the text nodes inside it.
	pub(crate) fn nodes(tester: &WidgetTester, prefix: &str) -> Vec<(String, Placed, Vec<Text>)> {
		let surface = tester.surface();
		let mut found = Vec::new();
		let mut pending = vec![(
			surface.root().unwrap(),
			0.0_f32,
			0.0_f32,
			None::<usize>,
			f32::INFINITY,
		)];
		while let Some((id, parent_x, parent_y, inside, clip_bottom)) = pending.pop() {
			let Some(frame) = surface.frame(id) else {
				continue;
			};
			// A node taken out of the layout keeps its last frame; its layout
			// is empty.
			let layout = surface.layout(id);
			if layout.width <= 0.0 || layout.height <= 0.0 || surface.props(id).hidden == Some(true)
			{
				continue;
			}
			let (x, y) = (parent_x + frame.x, parent_y + frame.y);
			let props = surface.props(id);
			let mut inside = inside;
			if let Some(test_id) = props.test_id().filter(|id| id.starts_with(prefix)) {
				found.push((
					test_id.to_owned(),
					Placed {
						x,
						y,
						size: Size::new(frame.width, frame.height),
					},
					Vec::new(),
				));
				inside = Some(found.len() - 1);
			}
			if surface.kind(id) == NativeKind::Text
				&& let (Some(index), Some(text)) = (inside, props.text.as_deref())
			{
				let font = props.font_size.unwrap_or(14.0);
				let line = props
					.line_height
					.and_then(|line| line.points(font))
					.unwrap_or(16.0 * font / 14.0);
				// What shows: a one-line frame clips a label's later lines.
				found[index].2.push(Text {
					text: text.to_owned(),
					width: frame.width,
					height: frame.height.min(clip_bottom - y),
					line,
				});
			}
			let clip_bottom = if props.clip == Some(true) {
				clip_bottom.min(y + frame.height)
			} else {
				clip_bottom
			};
			pending.extend(
				surface
					.children(id)
					.iter()
					.map(|&child| (child, x, y, inside, clip_bottom)),
			);
		}
		found
	}

	/// A laid-out text node and the height of one of its lines.
	#[derive(Clone, Debug)]
	pub(crate) struct Text {
		#[allow(dead_code, reason = "shown when an assertion fails")]
		pub(crate) text: String,
		#[allow(dead_code, reason = "shown when an assertion fails")]
		pub(crate) width: f32,
		pub(crate) height: f32,
		pub(crate) line: f32,
	}

	impl Text {
		/// Whether the text wrapped onto a second line.
		pub(crate) fn wraps(&self) -> bool {
			self.height > self.line + 0.5
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn the_breakpoint_classes_spell_out_the_arithmetic() {
		assert_eq!(DOCKED_INSPECTOR, 1260.0);
		assert_eq!(SIDEBAR_BESIDE_INSPECTOR, 1432.0);
		assert!(DOCKED.contains(&format!("min-[{DOCKED_INSPECTOR}px]")));
		assert!(UNDOCKED.contains(&format!("min-[{DOCKED_INSPECTOR}px]")));
		for classes in [SIDEBAR_WITH_INSPECTOR, RAIL_WITH_INSPECTOR] {
			for breakpoint in [FULL_SIDEBAR, DOCKED_INSPECTOR, SIDEBAR_BESIDE_INSPECTOR] {
				assert!(classes.contains(&format!("min-[{breakpoint}px]")));
			}
		}
		assert!(SIDEBAR_ALONE.contains(&format!("min-[{FULL_SIDEBAR}px]")));
		assert!(RAIL_ALONE.contains(&format!("min-[{FULL_SIDEBAR}px]")));
		assert_eq!(TABLE - RAIL - GUTTERS, TABLE_MINIMUM);
	}

	#[test]
	fn the_table_keeps_its_minimum_at_every_window_width() {
		for width in (900..=2560).map(f64::from) {
			for inspector in [false, true] {
				let layout = Layout::at(width, inspector);
				let main = layout.main_width(width);
				assert!(
					main >= MAIN_MINIMUM,
					"{width} {inspector}: {layout:?} leaves {main}"
				);
			}
		}
		for (width, navigation, docked) in [
			(1024.0, Navigation::Rail, false),
			(1112.0, Navigation::Rail, false),
			(1210.0, Navigation::Sidebar, false),
			(1280.0, Navigation::Rail, true),
			(1366.0, Navigation::Rail, true),
			(1440.0, Navigation::Sidebar, true),
			(1600.0, Navigation::Sidebar, true),
			(1920.0, Navigation::Sidebar, true),
		] {
			assert_eq!(
				Layout::at(width, true),
				Layout { navigation, docked },
				"{width}"
			);
		}
	}
}
