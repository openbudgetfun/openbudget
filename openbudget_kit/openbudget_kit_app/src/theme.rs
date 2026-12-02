//! The typography and paper palette used by OpenBudget screens.

use leptoskit_skribble::Palette;
use leptoskit_skribble::Theme;
use leptoskit_skribble::colorway::Rgba;

/// Linear Playful for body copy, labels, and input text.
pub const HAND: &str = "font-[var(--hand)]";

/// Skribble Noto for page titles and headlines.
pub const DISPLAY: &str = "font-[var(--display)] font-normal";

/// Linear Playful with tabular digits where the renderer supports them.
pub const FIGURES: &str = "font-[var(--figures)] font-bold tabular-nums";

/// Muted ink for secondary lines and samples: 6.8:1 on the newsprint paper.
pub const MUTED: &str = "text-[#5b4f7a]";

const NEWSPRINT: Palette = Palette {
	paper: Rgba::hex(0xff_f4_de),
	ink: Rgba::hex(0x1a_12_33),
	muted_ink: Rgba::hex(0x5b_4f_7a),
	..Palette::LIGHT
};

/// OpenBudget's newsprint and ink with the Skribble pen.
pub const OPENBUDGET: Theme = Theme {
	light: NEWSPRINT,
	// Existing screens use fixed cream backgrounds, so they need dark ink
	// in both system appearances.
	dark: NEWSPRINT,
	..Theme::SKRIBBLE
};
