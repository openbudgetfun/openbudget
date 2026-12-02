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

/// Page titles, a step smaller on phones narrower than 360 points.
pub const TITLE: &str = "text-4xl max-[360px]:text-3xl";

/// Side margins for a page column, narrower on phones under 360 points.
pub const GUTTER: &str = "px-6 max-[360px]:px-4";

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
}
