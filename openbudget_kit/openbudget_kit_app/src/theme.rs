//! The typography, colour tokens and themes used by OpenBudget screens.
//!
//! Every colour a screen paints comes from the named tokens below, so a new
//! palette is a change to this file alone.

use leptoskit_skribble::Palette;
use leptoskit_skribble::Theme;
use leptoskit_skribble::colorway::Rgba;
use leptoskit_skribble::ink::tone_class;

/// Linear Playful for body copy, labels, and input text.
pub const HAND: &str = "font-[var(--hand)]";

/// Skribble Noto for page titles and headlines.
pub const DISPLAY: &str = "font-[var(--display)] font-normal";

/// Linear Playful with tabular digits where the renderer supports them.
pub const FIGURES: &str = "font-[var(--figures)] font-bold tabular-nums";

/// Room above and below large text: the hand-drawn faces reach past their
/// declared ascent, and a native label with the font's own line height cuts
/// the tops of the glyphs off. An explicit line height centres them in a
/// taller line, on every host.
pub const LARGE_LEADING: &str = "leading-snug";

/// Page titles, a step smaller on phones narrower than 360 points.
pub const TITLE: &str = "text-4xl leading-snug max-[360px]:text-3xl";

/// Side margins for a page column, narrower on phones under 360 points.
pub const GUTTER: &str = "px-6 max-[360px]:px-4";

/// Muted ink for secondary lines and samples: 6.8:1 on the newsprint paper.
pub const MUTED: &str = "text-[#5b4f7a]";

/// A light rule between rows: the muted ink at 22% over the paper, given
/// opaque so every host draws the same colour whatever it composites under
/// it.
pub const RULE_LIGHT: &str = "bg-[#e0d5ca]";

/// A strong rule above totals and under a headline: the muted ink, opaque.
pub const RULE_STRONG: &str = "bg-[#726681]";

/// White paper: the ground of the welcome, sign-in and registration screens.
pub const PAPER: Rgba = Rgba::hex(0xff_ff_ff);

/// Near-black ink for text and drawn lines, 17:1 on [`PAPER`].
pub const INK: Rgba = Rgba::hex(0x1a_12_33);

/// Quieter ink for secondary marks, 7:1 on [`PAPER`].
pub const MUTED_INK: Rgba = Rgba::hex(0x5b_4f_7a);

/// The one primary action on a screen.
pub const ACCENT: Rgba = Palette::LIGHT.accent;

/// Money that has a job. As a shape on [`PAPER`] it keeps 3:1, and [`INK`]
/// on it keeps 4.5:1.
pub const JOB: Rgba = Rgba::hex(0x2f_a3_5a);

/// The light wash of [`JOB`] behind ink text, such as an envelope's amount.
pub const JOB_WASH: Rgba = Rgba::hex(0xd3_f2_dc);

/// The previous cream ground, still used by the signed-in screens.
const NEWSPRINT_PAPER: Rgba = Rgba::hex(0xff_f4_de);

const NEWSPRINT: Palette = Palette {
	paper: NEWSPRINT_PAPER,
	ink: INK,
	muted_ink: MUTED_INK,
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

const WHITE_PAGE: Palette = Palette {
	paper: PAPER,
	ink: INK,
	muted_ink: MUTED_INK,
	marker: JOB_WASH,
	accent: ACCENT,
	..Palette::LIGHT
};

/// White paper and near-black ink with the Skribble pen, for the screens
/// people see before they sign in. Like [`OPENBUDGET`], it keeps one look in
/// both system appearances.
pub const ENTRY: Theme = Theme {
	light: WHITE_PAGE,
	dark: WHITE_PAGE,
	..Theme::SKRIBBLE
};

/// The white ground and ink colour for a whole entry screen.
pub fn entry_ground() -> String {
	format!(
		"{} {}",
		tone_class("bg", ENTRY.paper()),
		tone_class("text", ENTRY.ink())
	)
}

#[cfg(test)]
mod entry_tests {
	use super::*;

	/// The WCAG 2 contrast ratio between two opaque colours.
	fn contrast(a: Rgba, b: Rgba) -> f64 {
		fn luminance(colour: Rgba) -> f64 {
			let channel = |value: u8| {
				let value = f64::from(value) / 255.0;
				if value <= 0.040_45 {
					value / 12.92
				} else {
					((value + 0.055) / 1.055).powf(2.4)
				}
			};
			0.2126 * channel(colour.red)
				+ 0.7152 * channel(colour.green)
				+ 0.0722 * channel(colour.blue)
		}
		let (a, b) = (luminance(a), luminance(b));
		(a.max(b) + 0.05) / (a.min(b) + 0.05)
	}

	#[test]
	fn entry_tokens_keep_readable_contrast() {
		for (name, ground) in [("paper", PAPER), ("job", JOB), ("job wash", JOB_WASH)] {
			assert!(contrast(INK, ground) >= 4.5, "ink on {name}");
		}
		assert!(contrast(MUTED_INK, PAPER) >= 4.5, "muted ink on paper");
		assert!(contrast(JOB, PAPER) >= 3.0, "a job's shape on paper");
		assert_eq!(ENTRY.paper().light, PAPER);
		assert_eq!(OPENBUDGET.paper().light, NEWSPRINT_PAPER);
	}
}

#[cfg(test)]
mod tests {
	use std::path::Path;

	/// Every line of the app's source, as `(location, line)`.
	fn source_lines(directory: &Path, lines: &mut Vec<(String, String)>) {
		for entry in std::fs::read_dir(directory).unwrap() {
			let path = entry.unwrap().path();
			if path.is_dir() {
				source_lines(&path, lines);
				continue;
			}
			if path.extension().is_none_or(|extension| extension != "rs") {
				continue;
			}
			let source = std::fs::read_to_string(&path).unwrap();
			for (number, line) in source.lines().enumerate() {
				lines.push((
					format!("{}:{}", path.display(), number + 1),
					line.to_owned(),
				));
			}
		}
	}

	fn app_source() -> Vec<(String, String)> {
		let mut lines = Vec::new();
		source_lines(
			&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
			&mut lines,
		);
		lines
	}

	/// Text grows with the reader's text size only when it is sized in `rem`.
	#[test]
	fn no_text_is_sized_in_fixed_pixels() {
		let mut offenders = Vec::new();
		for (location, line) in app_source() {
			let mut rest = line.as_str();
			while let Some(start) = rest.find("text-[") {
				rest = &rest[start + "text-[".len()..];
				let value = rest.split(']').next().unwrap_or_default();
				if value.ends_with("px") {
					offenders.push(format!("{location}: {value}"));
				}
			}
		}
		assert!(offenders.is_empty(), "{offenders:#?}");
	}

	/// The Android, iOS and macOS hosts drop one-sided borders, so rules are
	/// drawn with `calm::rule` instead.
	#[test]
	fn no_rule_is_a_one_sided_border() {
		let offenders: Vec<_> = app_source()
			.into_iter()
			.filter(|(_, line)| !line.trim_start().starts_with("//"))
			.filter(|(_, line)| {
				["\"border-", " border-"].iter().any(|start| {
					["t", "b", "l", "r", "x", "y", "s", "e"].iter().any(|edge| {
						line.contains(&format!("{start}{edge} "))
							|| line.contains(&format!("{start}{edge}\""))
							|| line.contains(&format!("{start}{edge}-"))
					})
				})
			})
			.map(|(location, _)| location)
			.collect();
		assert!(offenders.is_empty(), "{offenders:#?}");
	}

	/// Colours are named here, so a new palette changes this file only. A
	/// transparent fill is not a palette colour.
	#[test]
	fn colours_live_in_the_theme() {
		let offenders: Vec<_> = app_source()
			.into_iter()
			.filter(|(location, _)| !location.contains("theme.rs") && !location.contains("tests"))
			.filter(|(_, line)| {
				line.match_indices("-[#")
					.any(|(at, _)| !line[at..].starts_with("-[#00000000]"))
			})
			.map(|(location, _)| location)
			.collect();
		assert!(offenders.is_empty(), "{offenders:#?}");
	}

	/// One spelling: the app writes UK English ("Uncategorised"). API fields
	/// such as `uncategorizedMinor` keep the server's spelling.
	#[test]
	fn copy_uses_uk_spelling() {
		let us = concat!("Uncategori", "z");
		let offenders: Vec<_> = app_source()
			.into_iter()
			.filter(|(_, line)| line.contains(us))
			.map(|(location, _)| location)
			.collect();
		assert!(offenders.is_empty(), "{offenders:#?}");
	}

	/// WCAG relative luminance of a `#rrggbb` colour.
	fn luminance(hex: &str) -> f64 {
		let channel = |at: usize| {
			let value = f64::from(u8::from_str_radix(&hex[at..at + 2], 16).unwrap()) / 255.0;
			if value <= 0.039_28 {
				value / 12.92
			} else {
				((value + 0.055) / 1.055).powf(2.4)
			}
		};
		0.2126 * channel(1) + 0.7152 * channel(3) + 0.0722 * channel(5)
	}

	fn contrast(a: &str, b: &str) -> f64 {
		let (a, b) = (luminance(a), luminance(b));
		(a.max(b) + 0.05) / (a.min(b) + 0.05)
	}

	/// The colour the web sheet gives the first rule whose selector contains
	/// `selector`.
	fn sheet_colour(selector: &str, property: &str) -> String {
		let sheet = std::fs::read_to_string(
			Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/app.css"),
		)
		.unwrap();
		let rule = sheet
			.split('}')
			.find(|rule| {
				rule.split('{')
					.next()
					.unwrap_or_default()
					.contains(selector)
			})
			.unwrap_or_else(|| panic!("no rule for {selector}"));
		let body = rule.split('{').nth(1).unwrap_or_default();
		let value = body
			.split(';')
			.find_map(|line| line.trim().strip_prefix(property))
			.unwrap_or_else(|| panic!("no {property} in {selector}"));
		value
			.split_whitespace()
			.find(|word| word.starts_with('#'))
			.unwrap()
			.to_owned()
	}

	/// Placeholder text passes 4.5:1 on the paper, and the focus ring passes
	/// 3:1 on the paper and on the coral primary.
	#[test]
	fn the_web_sheet_draws_placeholders_and_focus_in_readable_ink() {
		const PAPER: &str = "#fff4de";
		const CORAL: &str = "#ff6b4a";
		let placeholder = sheet_colour("::placeholder", "color:");
		assert!(contrast(&placeholder, PAPER) >= 4.5, "{placeholder}");
		assert_eq!(placeholder, super::MUTED[6..13]);
		let ring = sheet_colour(":focus-visible", "outline:");
		for ground in [PAPER, CORAL] {
			assert!(contrast(&ring, ground) >= 3.0, "{ring} on {ground}");
		}
	}
}
