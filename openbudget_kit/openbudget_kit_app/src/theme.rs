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
