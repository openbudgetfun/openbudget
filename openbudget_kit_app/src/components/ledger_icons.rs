//! Every icon the app draws, by name: Skribble's rough-drawn Lucide icons.
//!
//! An icon is pen strokes on a 24-point grid drawn through [`InkDrawing`],
//! never a text glyph or a CSS shape: a glyph draws at the host's text size
//! on native, and one-sided borders do not draw on iOS and macOS. To add an
//! icon, name a variant here with its Lucide icon in [`Icon::glyph`], then
//! run `cargo -Zscript tools/skribble_icons.rs <skribble checkout>` to vendor
//! its path data into `lucide.rs`.

use leptoskit::prelude::*;
use leptoskit_skribble::InkDrawing;
use leptoskit_skribble::Tone;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::skribble_core::InkScaling;

#[allow(
	dead_code,
	reason = "`Move` is drawn on the web only, and tests read the names"
)]
#[path = "lucide.rs"]
mod lucide;

/// The pen width on the 24-point grid: a little finer than Lucide's 2, so
/// the rough strokes stay crisp at 16 points.
const STROKE: f32 = 1.75;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Icon {
	Bell,
	Plan,
	Accounts,
	Reflect,
	Recurring,
	Guide,
	Books,
	Invoice,
	Taxes,
	More,
	Add,
	Down,
	Left,
	Right,
	Search,
	Settings,
	Collapse,
	Expand,
	SignOut,
	Check,
	Up,
	/// An arrow pointing down, the partner of [`Icon::Up`]; [`Icon::Down`]
	/// is a chevron.
	DownArrow,
	/// An arrow pointing right, from a value to what it becomes.
	ArrowRight,
	/// A chevron pointing up, the partner of [`Icon::Down`]: steps a number up.
	Higher,
	Alert,
	/// An arrow that turns down, for a note pointing at something.
	Nudge,
	Close,
	Transfer,
	Import,
	Help,
	Circle,
	Lock,
	/// Plus over minus: switches an amount between money in and money out.
	PlusMinus,
	/// A watched blockchain wallet.
	Wallet,
	/// Copies to the clipboard, which only the web gives the app so far.
	#[cfg(all(target_arch = "wasm32", feature = "web"))]
	Copy,
	/// Reads something again.
	Refresh,
	/// Jot: write something down.
	Pen,
	/// Attaches a file.
	Paperclip,
	/// Takes a photo.
	Camera,
	/// A home to buy.
	House,
	/// A home for family.
	HouseHeart,
	/// A car to buy.
	Car,
	/// A project to build.
	Hammer,
	/// A purchase to plan.
	Bag,
	/// Deletes the last digit typed.
	Backspace,
	/// A credit card.
	Card,
	/// Savings: a piggy bank.
	PiggyBank,
	/// Cash: a banknote.
	Banknote,
	/// Sport and winning: a trophy.
	Trophy,
	/// A page of widgets.
	Dashboard,
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	Move,
}

impl Icon {
	/// Every icon on every host, for the icon sheet and its tests.
	#[cfg(test)]
	pub(crate) const ALL: [Self; 48] = [
		Self::Plan,
		Self::Accounts,
		Self::Reflect,
		Self::Recurring,
		Self::Guide,
		Self::Books,
		Self::Invoice,
		Self::Taxes,
		Self::More,
		Self::Add,
		Self::Down,
		Self::Left,
		Self::Right,
		Self::Search,
		Self::Settings,
		Self::Collapse,
		Self::Expand,
		Self::SignOut,
		Self::Check,
		Self::Up,
		Self::DownArrow,
		Self::ArrowRight,
		Self::Higher,
		Self::Alert,
		Self::Nudge,
		Self::Close,
		Self::Transfer,
		Self::Import,
		Self::Help,
		Self::Circle,
		Self::Lock,
		Self::PlusMinus,
		Self::Wallet,
		Self::Refresh,
		Self::Pen,
		Self::Paperclip,
		Self::Camera,
		Self::House,
		Self::HouseHeart,
		Self::Car,
		Self::Hammer,
		Self::Bag,
		Self::Backspace,
		Self::Card,
		Self::PiggyBank,
		Self::Banknote,
		Self::Trophy,
		Self::Dashboard,
	];

	fn glyph(self) -> &'static lucide::Glyph {
		match self {
			Self::Bell => &lucide::BELL,
			Self::Plan => &lucide::MAIL,
			Self::Accounts => &lucide::LANDMARK,
			Self::Reflect => &lucide::CHART_COLUMN,
			Self::Recurring => &lucide::REPEAT,
			Self::Guide => &lucide::MESSAGE_SQUARE_MORE,
			Self::Books => &lucide::BOOK_OPEN,
			Self::Invoice => &lucide::RECEIPT_TEXT,
			Self::Taxes => &lucide::BADGE_PERCENT,
			Self::More => &lucide::ELLIPSIS,
			Self::Add => &lucide::PLUS,
			Self::Down => &lucide::CHEVRON_DOWN,
			Self::Left => &lucide::CHEVRON_LEFT,
			Self::Right => &lucide::CHEVRON_RIGHT,
			Self::Search => &lucide::SEARCH,
			Self::Settings => &lucide::SETTINGS,
			Self::Collapse => &lucide::PANEL_LEFT_CLOSE,
			Self::Expand => &lucide::PANEL_LEFT_OPEN,
			Self::SignOut => &lucide::LOG_OUT,
			Self::Check => &lucide::CHECK,
			Self::Up => &lucide::ARROW_UP,
			Self::DownArrow => &lucide::ARROW_DOWN,
			Self::ArrowRight => &lucide::ARROW_RIGHT,
			Self::Higher => &lucide::CHEVRON_UP,
			Self::Alert => &lucide::TRIANGLE_ALERT,
			Self::Nudge => &lucide::CORNER_RIGHT_DOWN,
			Self::Close => &lucide::X,
			Self::Transfer => &lucide::ARROW_LEFT_RIGHT,
			Self::Import => &lucide::IMPORT,
			Self::Help => &lucide::CIRCLE_HELP,
			Self::Circle => &lucide::CIRCLE,
			Self::Lock => &lucide::LOCK,
			Self::PlusMinus => &lucide::DIFF,
			Self::Wallet => &lucide::WALLET,
			#[cfg(all(target_arch = "wasm32", feature = "web"))]
			Self::Copy => &lucide::COPY,
			Self::Refresh => &lucide::REFRESH_CW,
			Self::Pen => &lucide::PEN_LINE,
			Self::Paperclip => &lucide::PAPERCLIP,
			Self::Camera => &lucide::CAMERA,
			Self::House => &lucide::HOUSE,
			Self::HouseHeart => &lucide::HOUSE_HEART,
			Self::Car => &lucide::CAR,
			Self::Hammer => &lucide::HAMMER,
			Self::Bag => &lucide::SHOPPING_BAG,
			Self::Backspace => &lucide::DELETE,
			Self::Card => &lucide::CREDIT_CARD,
			Self::PiggyBank => &lucide::PIGGY_BANK,
			Self::Banknote => &lucide::BANKNOTE,
			Self::Trophy => &lucide::TROPHY,
			Self::Dashboard => &lucide::LAYOUT_DASHBOARD,
			#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
			Self::Move => &lucide::ARROW_RIGHT_TO_LINE,
		}
	}

	/// The Lucide icon this draws.
	#[cfg(test)]
	pub(crate) fn source(self) -> &'static str {
		self.glyph().name
	}

	/// The icon in `colour`, sized and placed by `class`. It is decoration:
	/// the control it sits in carries the name.
	pub(crate) fn draw(self, class: &str, colour: Tone) -> Element {
		use std::cell::RefCell;
		use std::collections::HashMap;

		type Key = (u8, [u8; 8]);
		thread_local! {
			static CACHE: RefCell<HashMap<Key, InkDrawing>> = RefCell::new(HashMap::new());
		}
		let key: Key = (
			self as u8,
			[
				colour.light.red,
				colour.light.green,
				colour.light.blue,
				colour.light.alpha,
				colour.dark.red,
				colour.dark.green,
				colour.dark.blue,
				colour.dark.alpha,
			],
		);
		let icon_layer = CACHE.with(|cache| {
			let mut cache = cache.borrow_mut();
			if cache.len() >= 256 && !cache.contains_key(&key) {
				cache.clear();
			}
			let drawing = cache.entry(key).or_insert_with(|| self.drawing(colour));
			layer(drawing)
		});
		View()
			.class("relative shrink-0")
			.class(class)
			.aria_hidden(true)
			.child(icon_layer)
	}

	/// The icon's strokes in `colour` on its 24-point grid.
	fn drawing(self, colour: Tone) -> InkDrawing {
		let mut drawing = InkDrawing::new(24.0, 24.0, InkScaling::Fit);
		for stroke in self.glyph().strokes {
			if stroke.filled {
				drawing.push_fill(stroke.path.to_owned(), colour);
			}
			drawing.push_stroke(stroke.path.to_owned(), colour, STROKE);
		}
		drawing
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	/// Every icon is pen strokes the native hosts draw: absolute moves, cubic
	/// curves and closes, inside its 24-point grid.
	#[test]
	fn every_icon_is_drawable_strokes_on_the_grid() {
		for icon in Icon::ALL {
			let glyph = icon.glyph();
			assert!(!glyph.strokes.is_empty(), "{icon:?} draws nothing");
			for stroke in glyph.strokes {
				let mut numbers = Vec::new();
				for token in stroke
					.path
					.split([' ', 'M', 'C', 'Z'])
					.filter(|token| !token.is_empty())
				{
					numbers.push(
						token
							.parse::<f32>()
							.unwrap_or_else(|_| panic!("{icon:?}: `{token}` in {}", stroke.path)),
					);
				}
				assert!(stroke.path.starts_with('M'), "{icon:?} starts with a move");
				assert_eq!(numbers.len() % 2, 0, "{icon:?} pairs its coordinates");
				for number in numbers {
					assert!(
						(-0.5..=24.5).contains(&number),
						"{icon:?} leaves its grid: {number}"
					);
				}
			}
		}
	}

	/// One concept, one icon: no two names draw the same Lucide icon.
	#[test]
	fn every_icon_draws_its_own_lucide_icon() {
		let mut sources: Vec<_> = Icon::ALL.iter().map(|icon| icon.source()).collect();
		sources.sort_unstable();
		let count = sources.len();
		sources.dedup();
		assert_eq!(sources.len(), count, "{sources:?}");
	}

	/// Writes every icon at the sizes the app draws, in both appearances,
	/// with its Lucide name, to the HTML file `ICON_SHEET` names:
	/// `ICON_SHEET=/tmp/icons.html cargo test -p openbudget_kit_app icon_sheet -- --ignored`.
	#[test]
	#[ignore = "writes a review sheet; run on demand"]
	fn icon_sheet() {
		use leptoskit_skribble::colorway::Appearance;

		use crate::theme::BALLPOINT;
		use crate::theme::INK;
		use crate::theme::INK_3;
		use crate::theme::PAPER;

		let path = std::env::var("ICON_SHEET").expect("ICON_SHEET names the file to write");
		let sizes = [12, 14, 16, 20, 24, 28, 48];
		let mut html = String::from(
			"<!doctype html><meta charset=utf-8><title>OpenBudget icons</title><style>\
			 body{margin:0;font:14px system-ui}section{padding:16px 20px}\
			 table{border-collapse:collapse}td{padding:6px 10px;vertical-align:middle}\
			 svg{display:block}code{font-size:12px}</style>",
		);
		for appearance in Appearance::ALL {
			let paper = PAPER.get(appearance).css_hex();
			let ink = INK.get(appearance).css_hex();
			html.push_str(&format!(
				"<section style=\"background:{paper};color:{ink}\"><h2>{appearance:?}</h2><table><tr><th>Icon</th><th>Lucide</th>"
			));
			for size in sizes {
				html.push_str(&format!("<th>{size}</th>"));
			}
			html.push_str("<th>ballpoint 20</th><th>ink-3 16</th></tr>");
			for icon in Icon::ALL {
				html.push_str(&format!(
					"<tr><td>{icon:?}</td><td><code>{}</code></td>",
					icon.source()
				));
				for size in sizes {
					let svg = icon.drawing(INK).to_svg(appearance).replacen(
						"width=\"24\" height=\"24\"",
						&format!("width=\"{size}\" height=\"{size}\""),
						1,
					);
					html.push_str(&format!("<td>{svg}</td>"));
				}
				for (tone, size) in [(BALLPOINT, 20), (INK_3, 16)] {
					let svg = icon.drawing(tone).to_svg(appearance).replacen(
						"width=\"24\" height=\"24\"",
						&format!("width=\"{size}\" height=\"{size}\""),
						1,
					);
					html.push_str(&format!("<td>{svg}</td>"));
				}
				html.push_str("</tr>");
			}
			html.push_str("</table></section>");
		}
		std::fs::write(path, html).unwrap();
	}
}
