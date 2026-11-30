//! The typography and paper palette used by OpenBudget screens.

use leptoskit_skribble::Palette;
use leptoskit_skribble::Theme;
use leptoskit_skribble::colorway::Rgba;

/// Linear Playful for body copy, labels, and input text.
pub const HAND: &str = "font-[var(--hand)]";

/// Chunky Skribble for page titles and headlines.
pub const DISPLAY: &str = "font-[var(--display)] font-black";

/// Linear Playful with tabular digits where the renderer supports them.
pub const FIGURES: &str = "font-[var(--figures)] font-bold tabular-nums";

/// OpenBudget's newsprint and ink with the Skribble pen.
pub const OPENBUDGET: Theme = Theme {
	light: Palette {
		paper: Rgba::hex(0xff_f4_de),
		ink: Rgba::hex(0x1a_12_33),
		muted_ink: Rgba::hex(0x5b_4f_7a),
		..Palette::LIGHT
	},
	dark: Palette {
		paper: Rgba::hex(0x14_0f_26),
		ink: Rgba::hex(0xff_f6_e5),
		muted_ink: Rgba::hex(0xc0_b6_dd),
		..Palette::DARK
	},
	..Theme::SKRIBBLE
};
