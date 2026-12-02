//! The typography and light and dark colour tokens of the ledger.

use leptoskit_skribble::Palette;
use leptoskit_skribble::Theme;
use leptoskit_skribble::Tone;
use leptoskit_skribble::colorway::Rgba;
use leptoskit_skribble::ink::tone_class;

/// Linear Playful for buttons and handwritten notes.
pub const HAND: &str = "font-[var(--hand)]";

/// Atkinson Hyperlegible Next for body copy, tables and forms.
pub const BODY: &str = "font-[var(--body)]";

/// Skribble Noto for page titles and headlines.
pub const DISPLAY: &str = "font-[var(--display)] font-normal";

/// Linear Playful with fixed-width digits.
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

const fn tone(light: u32, dark: u32) -> Tone {
	Tone {
		light: Rgba::hex(light),
		dark: Rgba::hex(dark),
	}
}

/// The page, table and inspector surface in each appearance.
pub const PAPER: Tone = tone(0xff_ff_ff, 0x101116);
/// The sidebar, table heading and group rows.
pub const MIST: Tone = tone(0xf6_f7_f9, 0x16_18_1f);
/// Hover and pressed surfaces.
pub const MIST_2: Tone = tone(0xee_f0_f4, 0x1d_20_29);
/// Decorative hairlines between rows and regions.
pub const RULE: Tone = tone(0xe3_e6_ec, 0x27_2a_34);
/// Input, chip and progress track boundaries.
pub const CONTROL: Tone = tone(0x86_8a_98, 0x6e_73_83);
/// Main text, outlines and the primary action fill.
pub const INK: Tone = tone(0x15_13_1d, 0xf2_f2_f5);
/// Secondary text.
pub const INK_2: Tone = tone(0x4b_4d_5c, 0xbc_bf_cb);
/// Metadata, labels and placeholders.
pub const INK_3: Tone = tone(0x64_67_76, 0x9e_a2_b1);
/// Focus, annotations, selection and drag marks.
pub const BALLPOINT: Tone = tone(0x23_42_c8, 0x93_a6_ff);
/// The focus halo and drag token fill.
pub const BALLPOINT_MIST: Tone = tone(0xd5_dd_ff, 0x2b_35_6b);
/// The selected row surface.
pub const SELECT: Tone = tone(0xee_f2_fe, 0x1a_21_42);
/// The flat overlay behind a sheet.
pub const SCRIM: Tone = Tone {
	light: Rgba::new(INK.light.red, INK.light.green, INK.light.blue, 97),
	dark: Rgba::new(0, 0, 0, 140),
};

/// The highlighter behind funded and available amounts.
pub const FUNDED_MARKER: Tone = tone(0xb6_ed_b0, 0x86_db_8f);
/// The pen for funded and available amounts.
pub const FUNDED_PEN: Tone = tone(0x12_81_3d, 0x5f_d3_7e);
/// The highlighter behind an amount that needs more money.
pub const NEEDS_MONEY_MARKER: Tone = tone(0xff_cf_8a, 0xff_c1_6e);
/// The pen for an amount that needs more money.
pub const NEEDS_MONEY_PEN: Tone = tone(0xb3_54_00, 0xff_ae_52);
/// The highlighter behind an overspent amount.
pub const OVERSPENT_MARKER: Tone = tone(0xff_b8_be, 0xff_9a_a4);
/// The pen for an overspent amount.
pub const OVERSPENT_PEN: Tone = tone(0xcc_1f_36, 0xff_7a_86);
/// The highlighter behind an amount with nothing left.
pub const NOTHING_LEFT_MARKER: Tone = tone(0xe7_e9_ee, 0x3a_3e_4a);
/// The pen for an amount with nothing left.
pub const NOTHING_LEFT_PEN: Tone = INK_3;

const LIGHT: Palette = Palette {
	paper: PAPER.light,
	ink: INK.light,
	muted_ink: INK_3.light,
	marker: FUNDED_MARKER.light,
	accent: INK.light,
	washes: &[
		FUNDED_MARKER.light,
		BALLPOINT_MIST.light,
		NEEDS_MONEY_MARKER.light,
		OVERSPENT_MARKER.light,
		NOTHING_LEFT_MARKER.light,
	],
};

const DARK: Palette = Palette {
	paper: PAPER.dark,
	ink: INK.dark,
	muted_ink: INK_3.dark,
	marker: FUNDED_MARKER.dark,
	accent: INK.dark,
	washes: &[
		FUNDED_MARKER.dark,
		BALLPOINT_MIST.dark,
		NEEDS_MONEY_MARKER.dark,
		OVERSPENT_MARKER.dark,
		NOTHING_LEFT_MARKER.dark,
	],
};

/// The same ledger palette on every screen, following the system appearance.
pub const OPENBUDGET: Theme = Theme {
	light: LIGHT,
	dark: DARK,
	..Theme::SKRIBBLE
};

/// The page surface and its default text colour.
pub fn paper_ground() -> String {
	format!("{} {}", tone_class("bg", PAPER), tone_class("text", INK))
}

/// Browser focus and dynamic viewport behaviour outside the native utilities.
#[cfg(feature = "web")]
pub(crate) fn budget_chrome_css() -> String {
	let light = BALLPOINT.light.css_hex();
	let dark = BALLPOINT.dark.css_hex();
	let focus = "[data-testid=budget-nav-link]:focus-visible,[data-testid=budget-sidebar-toggle]:focus-visible";
	format!(
		"{focus}{{outline:2px solid {light};outline-offset:-2px}}\
		 @media(prefers-color-scheme:dark){{{focus}{{outline-color:{dark}}}}}\
		 @supports(height:100dvh){{[data-testid=budget-shell]{{height:100dvh!important}}}}"
	)
}

#[cfg(test)]
mod tests {
	use leptoskit_skribble::colorway::Appearance;

	use super::*;

	#[test]
	fn ledger_colours_keep_readable_contrast_in_both_appearances() {
		for appearance in Appearance::ALL {
			let check = |name: &str, foreground: Tone, background: Tone, minimum| {
				let ratio = foreground
					.get(appearance)
					.contrast(background.get(appearance));
				assert!(ratio >= minimum, "{appearance:?} {name}: {ratio:.2}:1");
			};

			for (name, surface) in [
				("paper", PAPER),
				("mist", MIST),
				("mist-2", MIST_2),
				("select", SELECT),
			] {
				check(&format!("ink on {name}"), INK, surface, 4.5);
				check(&format!("ink-2 on {name}"), INK_2, surface, 4.5);
				check(&format!("ink-3 on {name}"), INK_3, surface, 4.5);
				check(&format!("control on {name}"), CONTROL, surface, 3.0);
			}

			check("ballpoint on paper", BALLPOINT, PAPER, 4.5);
			check("ballpoint on its halo", BALLPOINT, BALLPOINT_MIST, 4.5);
			check(
				"primary text on its fill",
				OPENBUDGET.on_accent(),
				OPENBUDGET.accent(),
				4.5,
			);

			let marker_text = Tone {
				light: INK.light,
				dark: PAPER.dark,
			};
			for (name, marker, pen, text) in [
				("funded", FUNDED_MARKER, FUNDED_PEN, marker_text),
				(
					"needs money",
					NEEDS_MONEY_MARKER,
					NEEDS_MONEY_PEN,
					marker_text,
				),
				("overspent", OVERSPENT_MARKER, OVERSPENT_PEN, marker_text),
				("nothing left", NOTHING_LEFT_MARKER, NOTHING_LEFT_PEN, INK),
			] {
				check(&format!("{name} text on marker"), text, marker, 4.5);
				check(&format!("{name} pen on paper"), pen, PAPER, 4.5);
			}
		}
	}
}

#[cfg(test)]
mod source_tests {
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
