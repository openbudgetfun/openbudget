//! The ledger prototype's pen strokes on a 24-point grid.

use leptoskit::prelude::*;
use leptoskit_skribble::InkDrawing;
use leptoskit_skribble::Tone;
use leptoskit_skribble::ink::layer;
use leptoskit_skribble::skribble_core::InkScaling;

#[derive(Clone, Copy)]
pub(crate) enum Icon {
	Plan,
	Accounts,
	Reflect,
	Recurring,
	Guide,
	Books,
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
	Alert,
	/// A hand-drawn arrow that curls down, for a note pointing at something.
	Nudge,
	Close,
	Transfer,
	Import,
	Help,
	Circle,
	Lock,
	#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
	Move,
}

impl Icon {
	fn path(self) -> &'static str {
		match self {
			Self::Plan => {
				"M3 7 Q12 6.6 21 7 L21 18.8 Q12 19.6 3 19 Z M3 7.5 Q7 10 12 13.5 L21 7.5 M8 4 Q12 4.4 16 4"
			}
			Self::Accounts => {
				"M3 9.5 L12 4 L21 9.5 M4 10.5 Q12 10.2 20 10.5 M6.5 12.5 L6.4 17 M12 12.5 L12 17 M17.5 12.5 L17.6 17 M3 20 Q12 19.7 21 20"
			}
			Self::Reflect => "M4 4 Q3.7 12 4 20 L20 20 M8 16 L8 12 M12 16 L12 8 M16 16 L16 10.5",
			Self::Recurring => {
				"M5.6 8.1 C9.4 1.4 19.1 4.2 19.5 11.7 C19.9 16.5 16.2 20 10.4 19.6 M13.2 17.6 L10.4 19.6 L12.9 21.8 M11 4.5 L13.8 5.6 L11.6 7.5"
			}
			Self::Guide => {
				"M4 5 Q12 4.8 20 5 L20 16 L11 16 L6.5 20 L7.5 16 L4 16 Z M9 10.5 l0.1 0.1 M12 10.5 l0.1 0.1 M15 10.5 l0.1 0.1"
			}
			Self::Books => {
				"M4 5 L4 19 Q10 19.1 12 20.5 Q14 19.1 20 19 L20 5 Q14 4.9 12 6.5 Q10 4.9 4 5 Z M12 7 L12 19.5"
			}
			Self::Taxes => {
				"M6 3 L6 21 L8.5 19.5 L11 21 L13.5 19.5 L16 21 L18 19.5 L18 3 Z M9.5 14.5 L14.5 8.5 M10 9 l0.1 0.1 M14 14 l0.1 0.1"
			}
			Self::More => "M5.4 12 l0.2 0.1 M11.9 12 l0.2 0.1 M18.4 12 l0.2 0.1",
			Self::Add => "M12 4.5 Q11.7 12 12 19.5 M4.5 12 Q12 12.4 19.5 12",
			Self::Down => "M6 9 L12 15 L18 9",
			Self::Left => "M14.5 5 L8 12 L14.5 19",
			Self::Right => "M9.5 5 L16 12 L9.5 19",
			Self::Search => {
				"M16.5 10.5 C16.5 14 13.8 16.7 10.4 16.5 C7.1 16.4 4.5 14 4.5 10.5 C4.5 7.1 7.3 4.4 10.6 4.5 C13.9 4.6 16.5 7.2 16.5 10.5 M15 15 L20.5 20.5"
			}
			Self::Settings => {
				"M15 12 C15 16 9 16 9 12 C9 8 15 8 15 12 M12 3 L12 6 M12 18 L12 21 M3 12 L6 12 M18 12 L21 12 M5.6 5.6 L7.8 7.8 M16.2 16.2 L18.4 18.4 M5.6 18.4 L7.8 16.2 M16.2 7.8 L18.4 5.6"
			}
			Self::Collapse => "M4 4 Q12 4.3 20 4 L20 20 L4 20 Z M9.5 4 L9.5 20 M16 9 L13 12 L16 15",
			Self::Expand => "M4 4 Q12 4.3 20 4 L20 20 L4 20 Z M9.5 4 L9.5 20 M13 9 L16 12 L13 15",
			Self::SignOut => "M12 4 L4 4 L4 20 L12 20 M9 12 Q15 12.2 21 12 M17 8 L21 12 L17 16",
			Self::Check => "M4.5 12.5 Q7.5 15 9.8 18 Q13.5 10.5 19.5 5.5",
			Self::Up => "M12 19.5 Q11.8 12 12 4.5 M6 10.5 L12 4.5 L18 10.5",
			Self::DownArrow => "M12 4.5 Q12.2 12 12 19.5 M6 13.5 L12 19.5 L18 13.5",
			Self::Alert => "M12 3.5 L21.5 20 Q12 20.3 2.5 20 Z M12 9.5 L12 14.5 M12 17.4 l0.1 0.1",
			Self::Nudge => "M5 3 Q18 8 10 20 M9.9 15 L10 20 L14.6 18.2",
			Self::Close => "M6 6 L18 18 M18 6 L6 18",
			Self::Transfer => "M4 8 L19 8 M15 4 L19 8 L15 12 M20 16 L5 16 M9 12 L5 16 L9 20",
			Self::Import => "M12 3 L12 14 M8 10 L12 14 L16 10 M4 13 L4 20 Q12 21 20 20 L20 13",
			Self::Help => "M8 8 Q8 4 12 4 Q17 4 16 9 Q16 11 12 13 L12 15 M12 20 L12 20.4",
			Self::Circle => "M18 12 C18 20 6 20 6 12 C6 4 18 4 18 12 Z",
			Self::Lock => {
				"M6 11 L18 11 L18 20 L6 20 Z M8 11 L8 7 C8 2 16 2 16 7 L16 11 M12 15 L12 17"
			}
			#[cfg(all(target_arch = "wasm32", feature = "web", not(feature = "extension")))]
			Self::Move => "M4 12 Q12 11.8 20 12 M15 7 L20 12 L15 17 M4 7 L4 17",
		}
	}

	pub(crate) fn draw(self, class: &str, colour: Tone) -> Element {
		let mut drawing = InkDrawing::new(24.0, 24.0, InkScaling::Fit);
		drawing.push_stroke(self.path().to_owned(), colour, 1.75);
		View()
			.class("relative shrink-0")
			.class(class)
			.aria_hidden(true)
			.child(layer(&drawing))
	}
}
