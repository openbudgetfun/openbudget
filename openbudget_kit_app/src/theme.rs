//! The typography and light and dark colour tokens of the ledger.

use leptoskit_skribble::Palette;
use leptoskit_skribble::Theme;
use leptoskit_skribble::Tone;
use leptoskit_skribble::colorway::Rgba;
use leptoskit_skribble::ink::tone_class;

/// The text voice: Skribble Noto for body copy, tables, forms, navigation
/// and buttons, everywhere a person reads.
///
/// Noto ships one weight, and the native hosts never synthesise bold, so the
/// family takes Skribble Linear Playful Bold as its bold (see
/// `leptoskit.toml`). `font-semibold` and `font-bold` therefore draw strong
/// labels, row titles and button labels in Playful Bold on every host: the
/// regular weight reads, the bold one marks.
pub const BODY: &str = "font-[var(--body)]";

/// Page titles and headlines: the text family at its regular weight, so a
/// title is set apart by size, never by a heavier pen.
pub const DISPLAY: &str = "font-[var(--display)] font-normal";

/// Amounts of money: Skribble Linear Playful Bold, whose figures all share
/// one width, so a column of amounts lines up digit for digit.
pub const FIGURES: &str = "font-[var(--figures)] font-bold tabular-nums";

/// Room above and below large text: the hand-drawn faces reach past their
/// declared ascent, and a native label with the font's own line height cuts
/// the tops of the glyphs off. An explicit line height centres them in a
/// taller line, on every host.
pub const LARGE_LEADING: &str = "leading-snug";

/// Every line's height, set once at the root and inherited, relative to each
/// text's own size. Native labels drawn with a font's own line height do not
/// match what layout measured for faces that reach past their ascent, and
/// cut glyphs off; an explicit line height is measured and drawn the same
/// way on every host.
pub const LEADING: &str = "leading-tight";

/// Page titles, a step smaller on phones narrower than 360 points.
pub const TITLE: &str = "text-3xl leading-snug min-[600px]:text-4xl max-[360px]:text-2xl";

/// Sheet and side-panel titles: one size for every form, drawer and sheet,
/// a step under a page title, and smaller again on phones narrower than 360
/// points, where the title shares a row with the sheet's close control.
pub const SHEET_TITLE: &str = "text-3xl leading-snug max-[360px]:text-2xl";

/// Side margins for a page column, narrower on phones under 360 points.
pub const GUTTER: &str = "px-5 min-[600px]:px-6 max-[360px]:px-4";

const fn tone(light: u32, dark: u32) -> Tone {
	Tone {
		light: Rgba::hex(light),
		dark: Rgba::hex(dark),
	}
}

/// Warm paper, a touch off white, so the light page reads as paper and not
/// as a screen; the washes stay stronger than it.
/// Dark appearance retains the original plum surface.
pub const PAPER: Tone = tone(0xff_fc_f6, 0x1a_15_30);
/// The sidebar, table heading and group rows.
pub const MIST: Tone = tone(0xf5_f0_ff, 0x26_1f_46);
/// A sheet of paper laid on the page, such as a letter.
pub const SHEET: Tone = tone(0xff_ff_ff, 0x26_1f_46);
/// Hover and pressed surfaces.
pub const MIST_2: Tone = tone(0xec_e4_ff, 0x33_2a_5a);
/// Decorative hairlines between rows and regions.
pub const RULE: Tone = tone(0xe6_df_f2, 0x45_3b_70);
/// Input, chip and progress track boundaries.
pub const CONTROL: Tone = tone(0x7d_73_99, 0x99_8e_c8);
/// Main text and outlines.
pub const INK: Tone = tone(0x1f_1a_2e, 0xf7_f2_ff);
/// Secondary text.
pub const INK_2: Tone = tone(0x46_3e_5e, 0xd8_d0_f4);
/// Metadata, labels and placeholders.
pub const INK_3: Tone = tone(0x5f_56_77, 0xb8_ae_e0);
/// The brand: the fill of the one primary action on a screen and of the
/// prominent Add tab. Violet in both appearances; in dark it is a light
/// lavender that carries a night-coloured label.
pub const BRAND: Tone = tone(0x5b_3f_e0, 0xa4_8b_ff);
/// The violet ballpoint: your hand. Focus rings, selection marks, notes, and
/// the icon of the current page. In dark it is lighter than [`BRAND`] so
/// that it reads as a line on the paper.
pub const BALLPOINT: Tone = tone(0x5b_3f_e0, 0xb7_a5_ff);
/// The ink a primary button's sticker shadow is drawn in, a few pixels
/// below and right of the button: near-black ink on light paper, a bright
/// violet on dark paper, where black would vanish into the night.
pub const PRIMARY_SHADOW: Tone = tone(0x1f_1a_2e, 0x7c_5c_ff);
/// The inside of a ticked box and a chosen radio mark: bright in both
/// appearances, so the mark on it is dark and stays crisp in twenty points.
pub const TICKED: Tone = tone(0xa4_8b_ff, 0xa4_8b_ff);
/// The edge of a ticked box: the brand on light paper, where near-black
/// round a violet box was one dark lump, and bright ink on the night.
pub const TICKED_EDGE: Tone = tone(0x5b_3f_e0, 0xf7_f2_ff);
/// The edge of an empty box or radio mark: a control's own on light paper,
/// and bright ink on the night.
pub const UNTICKED_EDGE: Tone = tone(0x7d_73_99, 0xf7_f2_ff);
/// The outline around a filled primary button: deep ink on light paper and
/// deep plum night on dark lavender fill, avoiding a stark white wireframe.
pub const PRIMARY_OUTLINE: Tone = tone(0x1f_1a_2e, 0x1a_15_30);
/// The outline around a secondary drawn button: deep ink on light paper and
/// crisp lavender control ink on dark paper, avoiding harsh white wireframes.
pub const SECONDARY_OUTLINE: Tone = tone(0x1f_1a_2e, 0x99_8e_c8);
/// The violet swipe a hand leaves behind a label it marks: pale on white
/// paper, bright with dark text on dark paper, like the status markers.
pub const BALLPOINT_MIST: Tone = tone(0xdd_d3_ff, 0xb7_a5_ff);
/// The selected row and the current navigation item: a visible violet tint.
pub const SELECT: Tone = tone(0xe9_e0_ff, 0x38_2c_66);
/// The navigation's own paper: lavender in light, and in dark a night a
/// step deeper than the page, so the sidebar and rail read as a separate
/// region on both.
pub const SIDEBAR: Tone = tone(0xf5_f0_ff, 0x13_0f_27);

/// Pre-formatted Tailwind utility classes matching `tone_class(...)` with zero
/// runtime `format!` allocations or `String` drop glue in WASM. Verified against
/// `tone_class(...)` in unit tests.
pub const TEXT_INK: &str = "text-[#1f1a2e] dark:text-[#f7f2ff]";
pub const TEXT_INK_2: &str = "text-[#463e5e] dark:text-[#d8d0f4]";
pub const TEXT_INK_3: &str = "text-[#5f5677] dark:text-[#b8aee0]";
pub const TEXT_BRAND: &str = "text-[#5b3fe0] dark:text-[#a48bff]";
pub const TEXT_BALLPOINT: &str = "text-[#5b3fe0] dark:text-[#b7a5ff]";
pub const TEXT_PAPER: &str = "text-[#fffcf6] dark:text-[#1a1530]";
pub const TEXT_FUNDED_PEN: &str = "text-[#08633c] dark:text-[#5ee6b0]";
pub const TEXT_NEEDS_MONEY_PEN: &str = "text-[#8f4c00] dark:text-[#ffd45c]";
pub const TEXT_OVERSPENT_PEN: &str = "text-[#a8202f] dark:text-[#ff8fa0]";
pub const TEXT_NOTHING_LEFT_PEN: &str = TEXT_INK_3;
pub const BG_PAPER: &str = "bg-[#fffcf6] dark:bg-[#1a1530]";
pub const BG_MIST: &str = "bg-[#f5f0ff] dark:bg-[#261f46]";
pub const BG_MIST_2: &str = "bg-[#ece4ff] dark:bg-[#332a5a]";
pub const BG_SELECT: &str = "bg-[#e9e0ff] dark:bg-[#382c66]";
pub const BG_SIDEBAR: &str = "bg-[#f5f0ff] dark:bg-[#130f27]";
pub const BG_RULE: &str = "bg-[#e6dff2] dark:bg-[#453b70]";
pub const BG_CONTROL: &str = "bg-[#7d7399] dark:bg-[#998ec8]";
pub const BG_BRAND: &str = "bg-[#5b3fe0] dark:bg-[#a48bff]";
pub const BG_BALLPOINT: &str = "bg-[#5b3fe0] dark:bg-[#b7a5ff]";
pub const HOVER_BG_MIST: &str = "hover:bg-[#f5f0ff] dark:hover:bg-[#261f46]";
pub const HOVER_BG_MIST_2: &str = "hover:bg-[#ece4ff] dark:hover:bg-[#332a5a]";
pub const HOVER_BG_SELECT: &str = "hover:bg-[#e9e0ff] dark:hover:bg-[#382c66]";
pub const HOVER_TEXT_INK: &str = "hover:text-[#1f1a2e] dark:hover:text-[#f7f2ff]";
pub const BORDER_RULE: &str = "border-[#e6dff2] dark:border-[#453b70]";
pub const BORDER_CONTROL: &str = "border-[#7d7399] dark:border-[#998ec8]";
pub const BORDER_BALLPOINT: &str = "border-[#5b3fe0] dark:border-[#b7a5ff]";
pub const BORDER_OVERSPENT_PEN: &str = "border-[#a8202f] dark:border-[#ff8fa0]";
pub const BG_SUN_WASH: &str = "bg-[#ffedb0] dark:bg-[#3b2b1d]";
pub const TEXT_SUN_PEN: &str = "text-[#94560a] dark:text-[#ffd45c]";
pub const BORDER_SUN_PEN: &str = "border-[#94560a] dark:border-[#ffd45c]";
pub const BG_CORAL_WASH: &str = "bg-[#ffdcd2] dark:bg-[#421c32]";
pub const PLACEHOLDER_INK_3: &str = "placeholder:text-[#5f5677] dark:placeholder:text-[#b8aee0]";

/// One of the app's named colours: a pen that reads as text, icon or chart
/// stroke on the paper, the mist and the sidebar, and a wash that tints a
/// surface while the ink on it stays readable. In dark a wash is a deep,
/// saturated night of its hue (never the hue greyed down, which turns
/// yellows and corals into mud); sun takes a deep amber rather than a brown.
/// Small things (badges, monograms, ticks) take the
/// hue as a solid fill instead (see [`Hue::badge`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hue {
	/// Strokes, icons, chart lines and coloured words.
	pub pen: Tone,
	/// The tint behind a selected item, a chip or a card that wears the hue.
	pub wash: Tone,
	/// A bright solid fill for bars, slices and swatches: the hue at full
	/// strength on the light paper (where the pen is darkened to read as
	/// text), and the pen itself on the night.
	pub fill: Tone,
}

const fn hue(pen: (u32, u32), wash: (u32, u32), fill: u32) -> Hue {
	Hue {
		pen: tone(pen.0, pen.1),
		wash: tone(wash.0, wash.1),
		fill: tone(fill, pen.1),
	}
}

impl Hue {
	/// A small solid badge (a monogram, a category tile, a tick): the wash
	/// with the pen's words on the light paper, and on the night the bright
	/// hue itself with night-coloured words, so dark mode gets its colour
	/// from small saturated things.
	pub const fn badge(self) -> (Tone, Tone) {
		(
			Tone {
				light: self.wash.light,
				dark: self.fill.dark,
			},
			Tone {
				light: self.pen.light,
				dark: PAPER.dark,
			},
		)
	}
}

/// Pink identifies the Plan.
pub const PINK: Hue = hue((0xb8_1a_5c, 0xff_7a_b6), (0xff_dc_ea, 0x3a_1c_44), 0xff_5c_9e);
/// Mint: money that came in and money with a job; the accounts.
pub const MINT: Hue = hue((0x0a_70_48, 0x5e_e6_b0), (0xcf_f5_e3, 0x14_3a_34), 0x2d_d4_a0);
/// Grape, the brand's own violet: looking back in Reflect.
pub const GRAPE: Hue = hue((0x6a_43_d9, 0xb9_a6_ff), (0xe6_dd_ff, 0x2e_24_5c), 0x8b_6c_f6);
/// Sun, from the coin in the mark: what repeats, and what money kept.
pub const SUN: Hue = hue((0x94_56_0a, 0xff_d4_5c), (0xff_ed_b0, 0x3b_2b_1d), 0xff_c8_3d);
/// Sky: the Money Guide and anything it suggests.
pub const SKY: Hue = hue((0x17_67_b8, 0x6c_c8_ff), (0xd6_ec_ff, 0x15_2d_4e), 0x4d_a8_ff);
/// Coral: money going out, and the taxes.
pub const CORAL: Hue = hue(
	(0xa8_2f_1d, 0xff_8a_6b),
	(0xff_dc_d2, 0x42_1c_32_u32),
	0xff_7a_59,
);
/// Teal identifies the books.
pub const TEAL: Hue = hue((0x08_73_7f, 0x5a_df_e8), (0xcb_f2_f4, 0x12_36_44), 0x2c_c7_d1);
/// Lime: a spare hue for a seventh group or chart series.
pub const LIME: Hue = hue((0x4d_7a_00, 0xb8_eb_5a), (0xe6_f7_c4, 0x22_36_2c), 0x9b_d9_3c);

/// Orange: a category hue, between sun and coral.
pub const ORANGE: Hue = hue((0x9a_45_00, 0xff_b0_66), (0xff_e6_cc, 0x42_23_26), 0xff_93_2e);
/// Magenta: a category hue, deeper and bluer than pink.
pub const MAGENTA: Hue = hue((0x96_1e_a3, 0xf0_99_ff), (0xf7_dd_fa, 0x36_18_46), 0xd2_5b_e0);
/// Indigo: a category hue, between sky and grape.
pub const INDIGO: Hue = hue((0x33_46_c2, 0xa3_b0_ff), (0xdf_e4_ff, 0x1e_24_5e), 0x5b_6e_ff);
/// Slate: a quiet category hue for a budget with many categories.
pub const SLATE: Hue = hue((0x41_55_72, 0xb3_c6_e0), (0xe1_e8_f2, 0x22_2c_40), 0x7d_93_b5);

/// The hues a budget's categories are dealt from: the eight section hues
/// and four more, so a dozen categories never share a colour.
pub const CATEGORY_HUES: [Hue; 12] = [
	PINK, SKY, SUN, MINT, GRAPE, CORAL, TEAL, LIME, ORANGE, MAGENTA, INDIGO, SLATE,
];

/// The hues in the order categories, groups and chart series take them, so
/// neighbours never share a colour.
pub const HUES: [Hue; 8] = [PINK, SKY, SUN, MINT, GRAPE, CORAL, TEAL, LIME];

/// The hue at `index`, wrapping round the eight.
pub const fn hue_at(index: usize) -> Hue {
	HUES[index % HUES.len()]
}

/// The hue a category wears wherever it appears (its tile on Plan, its bar
/// in Reflect, its slice of a chart), chosen from its name so it stays the
/// same on every screen and every device.
pub fn hue_for(name: &str) -> Hue {
	// FNV-1a: small, stable across builds and hosts.
	let hash = name.trim().to_lowercase().bytes().fold(0x811c_9dc5_u32, |hash, byte| {
		(hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
	});
	// Coral is the ink of money out and debt, so no account, category or
	// budget wears it as its own colour: it would read as a warning.
	match hue_at(hash as usize) {
		hue if hue == CORAL => INDIGO,
		hue => hue,
	}
}

/// Hues for categories shown together in one chart or list: each keeps its
/// own [`hue_for`] unless an earlier one already wears it, and then takes the
/// next of the [`CATEGORY_HUES`] nobody nearby wears, so no two of any twelve
/// in a row match.
pub fn distinct_hues<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<Hue> {
	let mut chosen: Vec<Hue> = Vec::new();
	let all = &CATEGORY_HUES;
	for name in names {
		let recent = &chosen[chosen.len().saturating_sub(all.len() - 1)..];
		let own = hue_for(name);
		let start = all.iter().position(|hue| *hue == own).unwrap_or(0);
		let hue = (0..all.len())
			.map(|step| all[(start + step) % all.len()])
			.find(|hue| !recent.contains(hue))
			.unwrap_or(own);
		chosen.push(hue);
	}
	chosen
}

/// The hue each of a budget's categories wears, dealt over all of them in
/// name order with [`distinct_hues`], so a category keeps one colour on every
/// screen while neighbours in a chart still differ.
pub fn category_hues<'a>(names: impl IntoIterator<Item = &'a str>) -> std::collections::BTreeMap<String, Hue> {
	let mut names: Vec<&str> = names.into_iter().collect();
	names.sort_unstable();
	names.dedup();
	let dealt = distinct_hues(names.iter().copied());
	names.into_iter().map(str::to_owned).zip(dealt).collect()
}

/// The letters on a category's tile. When two of `names` start with the
/// same letter every tile gets two, so Energy and Eating out read as "En"
/// and "Ea" and Groceries as "Gr" beside them: one way of marking per list,
/// never a mix of one and two letters.
pub fn category_mark<'a>(name: &str, names: impl IntoIterator<Item = &'a str>) -> String {
	let initial = |text: &str| text.trim().chars().find(|c| c.is_alphanumeric()).and_then(|c| c.to_lowercase().next());
	let letters: Vec<char> = name.trim().chars().filter(|c| c.is_alphanumeric()).collect();
	let Some(first) = letters.first() else {
		return String::new();
	};
	let mut seen = std::collections::BTreeSet::new();
	let shared = names
		.into_iter()
		.map(|other| other.trim().to_owned())
		.chain(std::iter::once(name.trim().to_owned()))
		.collect::<std::collections::BTreeSet<_>>()
		.iter()
		.filter_map(|other| initial(other))
		.any(|letter| !seen.insert(letter));
	let mut mark: String = first.to_uppercase().collect();
	if shared {
		if let Some(second) = letters.get(1) {
			mark.extend(second.to_lowercase());
		}
	}
	mark
}

/// A clear fill that exposes the surface beneath a control in both appearances.
pub const TRANSPARENT: Tone = Tone::fixed(Rgba::new(0, 0, 0, 0));
/// Takes away the colour a widget's button has behind it. Two backgrounds on
/// one element go by the order of the style sheet, which sorts them as text.
/// A widget's colours are `var(--accent…` and `var(--surface…`, so the name
/// here, which nothing sets, comes after both.
pub const UNPAINTED: &str =
	"bg-[var(--unpainted,#00000000)] dark:bg-[var(--unpainted,#00000000)]";
/// The flat overlay behind a sheet.
pub const SCRIM: Tone = Tone {
	// The brand's deep ink, lightly: over cream a neutral ink dims to a
	// grey fog, and this keeps a trace of the ink's violet instead.
	light: Rgba::new(0x24, 0x16, 0x52, 60),
	dark: Rgba::new(0x00, 0x00, 0x00, 140),
};

/// The face of a drawn button that cannot be pressed yet: a pale wash of
/// the brand, so the button keeps its place and shape.
pub const DISABLED_FILL: Tone = tone(0xdd_d4_fc, 0x34_2b_6e);
/// The label and outline of a drawn button that cannot be pressed yet,
/// readable on [`DISABLED_FILL`].
pub const DISABLED_INK: Tone = tone(0x4d_3f_a0, 0xd4_ca_ff);

/// The soft shadow under Jot's floating note, which lifts it off the page
/// it floats over without a scrim.
pub const NOTE_SHADOW: Tone = Tone {
	light: Rgba::new(INK.light.red, INK.light.green, INK.light.blue, 89),
	dark: Rgba::new(0, 0, 0, 166),
};

/// The wash over the window while a file is held over it: the page stays
/// faintly visible beneath the drop frame.
pub const DROP_WASH: Tone = Tone {
	light: Rgba::new(PAPER.light.red, PAPER.light.green, PAPER.light.blue, 242),
	dark: Rgba::new(PAPER.dark.red, PAPER.dark.green, PAPER.dark.blue, 242),
};

/// The highlighter behind funded and available amounts.
pub const FUNDED_MARKER: Tone = tone(0xa8_ef_cb, 0x5e_e6_b0);
/// The highlighter behind money that is there but has no job yet, such as
/// Ready to assign above zero: the coin's yellow, never the mint of "done".
pub const WAITING_MARKER: Tone = SUN.fill;
/// The pen for funded and available amounts, and the colour of money notes.
pub const FUNDED_PEN: Tone = tone(0x08_63_3c, 0x5e_e6_b0);
/// The highlighter behind an amount that needs more money.
pub const NEEDS_MONEY_MARKER: Tone = tone(0xff_d8_6b, 0xff_d4_5c);
/// The pen for an amount that needs more money.
pub const NEEDS_MONEY_PEN: Tone = tone(0x8f_4c_00, 0xff_d4_5c);
/// The highlighter behind an overspent amount.
pub const OVERSPENT_MARKER: Tone = tone(0xff_b3_b8, 0xff_8f_a0);
/// The pen for an overspent amount and for a balance below zero.
pub const OVERSPENT_PEN: Tone = tone(0xa8_20_2f, 0xff_8f_a0);
/// The highlighter behind an amount with nothing left, and the tint of an
/// empty envelope.
pub const NOTHING_LEFT_MARKER: Tone = tone(0xec_e6_f5, 0x3e_35_66);
/// The pen for an amount with nothing left.
pub const NOTHING_LEFT_PEN: Tone = INK_3;

/// The body of an open envelope on the welcome that is still waiting for
/// money: paper in light, and clearly lighter than the ground in dark, so
/// an empty envelope reads as open and inviting rather than disabled.
pub const ENVELOPE_OPEN: Tone = tone(0xff_ff_ff, 0x4c_40_80);

/// The one decorative exception: the lining and stamp of the welcome's three
/// envelopes (Rent, Food, Fun), so they read as three different things. They
/// stay off the status hues (green, apricot, red-pink), the brand blue and
/// grey, and never cover an envelope's body, which is green only when funded.
pub const CATEGORY_ACCENTS: [Tone; 3] = [
	// Lilac.
	tone(0xb4_9c_f7, 0xb3_9d_ff),
	// Aqua.
	tone(0x7f_d6_df, 0x56_d4_e0),
	// Orchid.
	tone(0xe5_8b_d9, 0xf0_8b_e6),
];

/// Brand colours offered for invoices and their emails, named for the
/// owner. They print on white paper, so each is dark enough for white text;
/// the owner can type any other.
pub const INVOICE_ACCENTS: [(&str, &str); 8] = [
	("Teal", "#0F766E"),
	("Blue", "#2342C8"),
	("Grape", "#7C3AED"),
	("Pink", "#BE185D"),
	("Coral", "#C2410C"),
	("Gold", "#A16207"),
	("Green", "#15803D"),
	("Charcoal", "#1F2937"),
];

/// An owner's brand colour, the same in both appearances: it is what the
/// customer will see on paper.
pub fn accent_tone(red: u8, green: u8, blue: u8) -> Tone {
	Tone::fixed(Rgba::new(red, green, blue, 255))
}

/// The state of an amount of money, each with one colour in both
/// appearances: green for money with a job, apricot for money a target still
/// needs, red-pink for overspent, grey for nothing left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MoneyState {
	/// Positive and covering its target, if it has one.
	Funded,
	/// Short of its target by a positive amount.
	NeedsMoney,
	/// Below zero.
	Overspent,
	/// Exactly zero.
	NothingLeft,
}

impl MoneyState {
	/// The state of `available_minor`, with no target to compare it against:
	/// positive is funded, negative overspent, zero nothing left.
	pub const fn of(available_minor: i64) -> Self {
		if available_minor > 0 {
			Self::Funded
		} else if available_minor < 0 {
			Self::Overspent
		} else {
			Self::NothingLeft
		}
	}

	/// The state of an envelope from its available amount and the amount
	/// its target is still short by, as the server reports them.
	pub const fn of_envelope(available_minor: i64, underfunded_minor: i64) -> Self {
		if available_minor < 0 {
			Self::Overspent
		} else if underfunded_minor > 0 {
			Self::NeedsMoney
		} else {
			Self::of(available_minor)
		}
	}

	/// The highlighter behind an amount in this state.
	pub const fn marker(self) -> Tone {
		match self {
			Self::Funded => FUNDED_MARKER,
			Self::NeedsMoney => NEEDS_MONEY_MARKER,
			Self::Overspent => OVERSPENT_MARKER,
			Self::NothingLeft => NOTHING_LEFT_MARKER,
		}
	}

	/// The pen for words and bars in this state.
	pub const fn pen(self) -> Tone {
		match self {
			Self::Funded => FUNDED_PEN,
			Self::NeedsMoney => NEEDS_MONEY_PEN,
			Self::Overspent => OVERSPENT_PEN,
			Self::NothingLeft => NOTHING_LEFT_PEN,
		}
	}

	/// A name for tests and test ids.
	pub const fn name(self) -> &'static str {
		match self {
			Self::Funded => "funded",
			Self::NeedsMoney => "needs-money",
			Self::Overspent => "overspent",
			Self::NothingLeft => "nothing-left",
		}
	}
}

const LIGHT: Palette = Palette {
	paper: PAPER.light,
	ink: INK.light,
	muted_ink: INK_3.light,
	error: OVERSPENT_PEN.light,
	marker: FUNDED_MARKER.light,
	accent: BRAND.light,
	active: BRAND.light,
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
	error: OVERSPENT_PEN.dark,
	marker: FUNDED_MARKER.dark,
	accent: BRAND.dark,
	active: BRAND.dark,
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
///
/// The focus ring is two-tone: a band of paper hugs the control, and the
/// ballpoint ring sits outside it. The paper band keeps the ring apart from
/// a blue primary button, and the ring stands clear of paper, mist and the
/// selected tint around it.
///
/// A hand-drawn control draws its own focus, redrawing its outline in the
/// ballpoint, so the ring skips it and the frame around a drawn field.
#[cfg(any(
	test,
	feature = "ssr",
	feature = "extension",
	all(feature = "web", not(feature = "hydrate"))
))]
pub(crate) fn budget_chrome_css() -> String {
	// LeptosKit marks a control that draws its own focus with this attribute.
	const DRAWN: &str = "[data-lk-focus-ring=drawn]";
	use leptoskit_skribble::colorway::Appearance;
	let palette = |root: &str, appearance: Appearance| {
		format!(
			"{root}{{--budget-focus:{};--budget-focus-gap:{};--budget-placeholder:{};--budget-note-shadow:{};--budget-scrim:{};--budget-disabled-fill:{};--budget-disabled-ink:{};--budget-lift:{}}}",
			BALLPOINT.get(appearance).css_hex(),
			PAPER.get(appearance).css_hex(),
			INK_3.get(appearance).css_hex(),
			NOTE_SHADOW.get(appearance).css_hex(),
			SCRIM.get(appearance).css_hex(),
			DISABLED_FILL.get(appearance).css_hex(),
			DISABLED_INK.get(appearance).css_hex(),
			PRIMARY_SHADOW.get(appearance).css_hex(),
		)
	};
	// The device's dark setting applies unless the person chose light in
	// Settings, and a choice of dark applies whatever the device says, as
	// LeptosKit's own `dark:` utilities do.
	let light = palette(":root", Appearance::Light);
	let device_dark = palette(":root:not([data-lk-appearance=light])", Appearance::Dark);
	let chosen_dark = palette(":root[data-lk-appearance=dark]", Appearance::Dark);
	// `field-sizing` makes the guide's message box as tall as its text. It can
	// go once LeptosKit's web `TextArea` sizes itself, as its native one does.
	format!(
		"body{{margin:0;font-family:var(--body)}}{light}@media(prefers-color-scheme:dark){{{device_dark}}}{chosen_dark}
		 [data-lk-root] :focus-visible:not({DRAWN}),
		 [data-lk-root] :has(> :is(input, textarea):focus-visible:not({DRAWN})){{
		     outline:3px solid var(--budget-focus);outline-offset:2px;
		     box-shadow:0 0 0 2px var(--budget-focus-gap);border-radius:6px
		 }}
		 [data-lk-root] :is(input, textarea, h1, h2, h3, h4, h5, h6, [role=heading]):focus-visible{{
		     outline:none;box-shadow:none
		 }}
		 [data-testid=jot-pad]:not(dialog){{z-index:20;box-shadow:4px 4px 0 var(--budget-lift),0 18px 40px -20px var(--budget-note-shadow)}}
		 [data-testid=jot-notice]{{z-index:19}}
		 [data-testid=sheet-edge]{{z-index:1;pointer-events:none}}
		 [data-testid=primary-shadow]:is([aria-disabled=true] *,:has(+ [aria-disabled=true])){{display:none}}
		 @media(min-width:600px){{[data-testid=jot-pad]:not(dialog){{left:50%!important;right:auto!important;top:12vh!important;width:min(600px,calc(100% - 2rem));transform:translateX(-50%)}}}}
		 [data-lk-root]:has([data-testid=jot-pad]:not(dialog))::after{{content:'';position:fixed;inset:0;background:var(--budget-scrim);z-index:18;pointer-events:none}}
		 [data-testid=jot-toast]{{animation:plan-expire 0s 9s both}}
		 [data-testid=gallery-look-clip]{{-webkit-mask-image:linear-gradient(to bottom,#000 calc(100% - 32px),transparent);mask-image:linear-gradient(to bottom,#000 calc(100% - 32px),transparent)}}
		 [data-testid=gallery-fade]{{display:none}}
		 [data-testid=widget-notice][data-passing]{{animation:plan-expire 0s 9s both}}
		 [data-testid=widget-notice]:is(:hover,:focus-within){{animation-play-state:paused}}
		 [data-lk-root] select{{appearance:none;padding-right:2.25rem;background-repeat:no-repeat;background-size:6px 6px;background-image:linear-gradient(45deg,transparent 50%,currentColor 50%),linear-gradient(135deg,currentColor 50%,transparent 50%);background-position:right 19px center,right 13px center}}
		 [data-testid=jot-toast]:is(:hover,:focus-within){{animation-play-state:paused}}
		 [data-lk-root] ::placeholder{{color:var(--budget-placeholder);opacity:1;font-weight:400}}
		 [data-lk-root] textarea{{resize:none}}
		 [data-testid=guide-composer] textarea{{field-sizing:content}}
		 [data-testid=plan-month-title]:focus-visible{{outline:none!important;box-shadow:none!important;text-decoration:underline wavy var(--budget-focus) 2px;text-underline-offset:6px}}
		 [data-lk-root] :is(:disabled,[aria-disabled=true]){{cursor:not-allowed}}
		 [data-lk-root] :is(:disabled,[aria-disabled=true]):not([aria-disabled=true] *,button{DRAWN}){{opacity:.85}}
		 [data-lk-root] button{DRAWN}[aria-disabled=true]{{color:var(--budget-disabled-ink)!important}}
		 [data-lk-root] button{DRAWN}[aria-disabled=true]>div>span:has(path[fill=currentColor]){{color:var(--budget-disabled-fill)!important}}
		 [data-lk-root] button{DRAWN}[aria-disabled=true]>div>span:has(path[fill=none]){{color:var(--budget-disabled-ink)!important;opacity:.7}}
		 @supports(height:100dvh){{[data-testid=budget-shell]{{height:100dvh!important}}}}
		 @keyframes plan-show{{from{{visibility:hidden}}to{{visibility:visible}}}}
		 @keyframes plan-expire{{from{{visibility:visible}}to{{visibility:hidden}}}}
		 @keyframes plan-tick{{from{{stroke-dashoffset:22}}to{{stroke-dashoffset:0}}}}
		 @keyframes plan-ink{{from{{filter:grayscale(1);opacity:.65}}to{{filter:none;opacity:1}}}}
		 :is([data-testid=plan-skip],[data-testid=register-skip]):focus{{position:relative!important;width:auto;height:auto;overflow:visible;max-width:max-content}}
		 [data-testid=register-skip]:not(:focus){{clip-path:inset(50%)}}
		 [data-testid=plan-drag-token]{{touch-action:none;cursor:grab;user-select:none}}
		 [data-testid=invite-link],[data-testid=access-token-secret],[data-testid=monzo-redirect],[data-testid=your-ai]{{overflow-wrap:anywhere}}
		 @media(max-width:599px){{
		   [data-testid=plan-ready]{{container-type:inline-size}}
		   [data-testid=plan-ready] [data-testid^=money-]{{max-width:100cqi}}
		   [data-testid=plan-ready] [data-testid^=money-] > :not(:last-child){{width:min(1.25rem,6cqi);flex-shrink:0}}
		   [data-testid=plan-ready-regular] [data-testid^=money-] > :last-child{{font-size:min(2rem,16cqi)}}
		   [data-testid=plan-ready] [data-testid^=money-] > :last-child,
		   [data-testid=plan-drag-token] > :last-child,
		   [data-testid=plan-month-title] > :last-child{{min-width:0;overflow-wrap:anywhere}}
		 }}
		 @media(max-width:599px){{
		   [data-testid=accounts-total],[data-testid=accounts-row],[data-testid=plan-phone-row-heading],[data-testid=reflect-figure]{{container-type:inline-size}}
		   [data-testid=accounts-total] > :nth-child(2){{font-size:min(1.5rem,16cqi)}}
		   [data-testid=accounts-row] > :last-child{{font-size:min(1.125rem,16cqi)}}
		   [data-testid=plan-phone-available] [data-testid^=money-] > :last-child{{font-size:min(.875rem,11cqi)}}
		 }}
		 @media(max-width:14rem){{
		   [data-testid=plan-phone-figures]{{display:contents}}
		   [data-testid=plan-phone-row-heading] > :first-child{{order:-2;min-width:5.5rem}}
		   [data-testid=plan-phone-figures] > [data-testid=plan-row-menu]{{order:-1}}
		 }}
		 @media(max-width:429px){{
		   [data-testid=plan-month-title] > :last-child{{font-size:min(1.5rem,10vw)}}
		 }}
		 [data-testid^=plan-bar-]{{cursor:grab}}
		 @media(min-width:900px){{
		   [data-testid=plan-scroll]{{scroll-padding-top:2.5rem}}
		 }}
		 [data-testid=plan-saving]{{animation:plan-show 0s 600ms both}}
		 [data-testid=plan-toast]{{animation:plan-expire 0s 8s both}}
		 [data-testid=plan-toast]:is(:hover,:focus-within){{animation-play-state:paused}}
		 [data-testid$=-pencil]{{animation:plan-show 0s 150ms both}}
		 [data-testid$=-pencil-slow]{{animation:plan-show 0s 1500ms both}}
		 [data-testid=intake-overlay]{{position:fixed!important;inset:0;z-index:2147483000;pointer-events:none}}
		 [data-testid=register-inline-options]{{z-index:3}}
		 [data-testid=register-add-footer]{{padding-bottom:max(.5rem,env(safe-area-inset-bottom))}}
		 [data-testid=register-cell-text]{{display:block;overflow:hidden;text-overflow:ellipsis;white-space:nowrap}}
		 @media(min-width:900px){{
		   [data-testid=register-grid]{{--register-clearance-width:3.5rem}}
		   [data-testid=register-grid]:has([data-testid=register-entry-cells]){{--register-clearance-width:11rem}}
		   [data-testid=register-grid] :is([data-testid=register-columns],[data-testid^=register-row-],[data-testid=register-entry-cells],[data-testid=register-edit-cells]){{
		     display:grid!important;grid-template-columns:1.125rem 5.25rem minmax(0,3fr) repeat(4,minmax(0,2fr)) var(--register-clearance-width)
		   }}
		 }}
		 [data-testid^=register-row-]:focus-visible{{
		   outline-offset:-3px;box-shadow:inset 0 0 0 5px var(--budget-focus-gap);border-radius:0
		 }}
		 @media(max-width:899px){{
		   [data-testid^=register-row-]{{touch-action:pan-y}}
		 }}
		 :is([data-testid^=register-row-],[data-testid=widget-canvas]) input[type=checkbox]{{
		   color-scheme:light dark;accent-color:var(--budget-focus)
		 }}
		 @media(prefers-reduced-motion:reduce){{
		   :is([data-testid^=nest-],[data-testid=brand-mark]) *,[data-testid=welcome-cursor]{{animation:none!important}}
		 }}
		 [data-testid=budget-tabs],[data-testid=guide-composer]{{box-shadow:0 -10px 14px -4px var(--budget-focus-gap)}}
		 @media(hover:hover){{
		   [data-testid^=register-row-]:not(:hover):not(:focus-within) [data-testid=register-check]{{opacity:0}}
		   [data-testid^=plan-row-]:not(:hover):not(:focus-within) [data-testid=plan-row-menu]{{opacity:.86;transition:opacity 140ms ease}}
		 }}
		 @media(prefers-reduced-motion:no-preference){{
		   [data-testid=plan-banner], [data-testid=plan-list], [data-testid=register-rows]{{animation:plan-ink 320ms ease-out both}}
		   [data-testid=every-unit-has-a-job] svg path{{stroke-dasharray:22;animation:plan-tick 450ms 100ms both}}
		 }}"
	)
}

#[cfg(all(
	target_arch = "wasm32",
	feature = "web",
	any(feature = "extension", not(feature = "hydrate"))
))]
pub(crate) fn install_budget_chrome_css() {
	if let Some(document) = web_sys::window().and_then(|window| window.document())
		&& let Ok(Some(head)) = document.query_selector("head")
		&& let Ok(style) = document.create_element("style")
	{
		style.set_text_content(Some(&budget_chrome_css()));
		let _ = head.append_child(&style);
	}
}

#[cfg(test)]
mod tests {
	use leptoskit_skribble::colorway::Appearance;

	use super::*;

	/// Every pair the ledger draws, measured with the WCAG formula in both
	/// appearances: 4.5:1 for text, 3:1 for strokes, fills and focus rings.
	#[test]
	fn category_marks_use_one_or_two_letters_for_the_whole_list() {
		let names = ["Energy", "Eating out", "Groceries", "Bills"];
		assert_eq!(category_mark("Energy", names), "En");
		assert_eq!(category_mark("Eating out", names), "Ea");
		assert_eq!(category_mark("Groceries", names), "Gr");
		assert_eq!(category_mark("", names), "");
		let apart = ["Energy", "Groceries", "Bills"];
		assert_eq!(category_mark("Energy", apart), "E");
		assert_eq!(category_mark("Groceries", apart), "G");
	}

	#[test]
	fn ledger_colours_keep_readable_contrast_in_both_appearances() {
		for appearance in Appearance::ALL {
			let check = |name: &str, foreground: Tone, background: Tone, minimum| {
				let ratio = foreground
					.get(appearance)
					.contrast(background.get(appearance));
				assert!(ratio >= minimum, "{appearance:?} {name}: {ratio:.2}:1");
			};

			check("project action and report selection", PAPER, BRAND, 4.5);
			for hue in [GRAPE, CORAL, MINT] {
				check("forecast value", hue.pen, hue.wash, 4.5);
				check("forecast caption", INK_2, hue.wash, 4.5);
			}
			check("setup note on its sticker", INK_3, GRAPE.wash, 4.5);

			let surfaces = [
				("paper", PAPER),
				("mist", MIST),
				("mist-2", MIST_2),
				("select", SELECT),
				("sidebar", SIDEBAR),
			];
			for (name, surface) in surfaces {
				check(&format!("ink on {name}"), INK, surface, 4.5);
				check(&format!("ink-2 on {name}"), INK_2, surface, 4.5);
				check(&format!("ink-3 on {name}"), INK_3, surface, 4.5);
				check(&format!("control on {name}"), CONTROL, surface, 3.0);
				check(&format!("ballpoint on {name}"), BALLPOINT, surface, 4.5);
			}

			// The primary action: its label on the brand fill, and the fill
			// against the paper it sits on.
			assert_eq!(OPENBUDGET.accent(), BRAND);
			check(
				"primary text on the brand",
				OPENBUDGET.on_accent(),
				BRAND,
				4.5,
			);
			check("brand fill on paper", BRAND, PAPER, 3.0);
			// A checkbox shows by its edge, on paper and on any card, and its
			// tick by the fill, which a row's box takes from its own hue.
			check("tick on its box", OPENBUDGET.on(TICKED), TICKED, 4.5);
			for ground in CATEGORY_HUES.map(|hue| hue.wash).into_iter().chain([PAPER, MIST]) {
				check("ticked edge on its ground", TICKED_EDGE, ground, 3.0);
				check("empty edge on its ground", UNTICKED_EDGE, ground, 3.0);
			}
			for hue in CATEGORY_HUES {
				check("tick on a row's box", OPENBUDGET.on(hue.fill), hue.fill, 3.0);
			}
			check("brand fill on mist", BRAND, MIST, 3.0);
			check(
				"text on the ballpoint swipe",
				OPENBUDGET.on(BALLPOINT_MIST),
				BALLPOINT_MIST,
				4.5,
			);

			// The focus ring: the paper gap against the control it hugs
			// (a brand button or a paper field), and the ring against the
			// gap and every surface outside it.
			let gap = PAPER;
			check("focus gap against a brand button", gap, BRAND, 3.0);
			check("focus ring against its gap", BALLPOINT, gap, 3.0);
			for (name, surface) in surfaces {
				check(&format!("focus ring on {name}"), BALLPOINT, surface, 3.0);
			}

			for state in [
				MoneyState::Funded,
				MoneyState::NeedsMoney,
				MoneyState::Overspent,
				MoneyState::NothingLeft,
			] {
				let name = state.name();
				let marker = state.marker();
				check(
					&format!("{name} text on its marker"),
					OPENBUDGET.on(marker),
					marker,
					4.5,
				);
				for (surface_name, surface) in [("paper", PAPER), ("mist", MIST)] {
					check(
						&format!("{name} pen on {surface_name}"),
						state.pen(),
						surface,
						4.5,
					);
				}
			}
			// The welcome's notes and funded envelopes: a pen-green note
			// outlined in the ink that reads on it.
			check(
				"note outline on a funded note",
				OPENBUDGET.on(FUNDED_PEN),
				FUNDED_PEN,
				3.0,
			);
			// An open envelope: lighter than the ground in dark, outlined and
			// labelled at full strength, with its accent showing on it.
			check(
				"open envelope outline and label",
				OPENBUDGET.on(ENVELOPE_OPEN),
				ENVELOPE_OPEN,
				4.5,
			);
			if appearance == Appearance::Dark {
				check("open envelope body on paper", ENVELOPE_OPEN, PAPER, 1.8);
			}
			for accent in CATEGORY_ACCENTS {
				check(
					"accent lining on an open envelope",
					accent,
					ENVELOPE_OPEN,
					1.5,
				);
				check(
					"stamp frame on its accent",
					OPENBUDGET.on(accent),
					accent,
					4.5,
				);
				for state in [
					MoneyState::Funded,
					MoneyState::NeedsMoney,
					MoneyState::Overspent,
				] {
					assert!(
						accent != state.marker() && accent != state.pen(),
						"an accent must not borrow a status colour"
					);
				}
			}
			// The colour markers must stay saturated in the dark: each
			// marker keeps at least the contrast against the paper that it
			// has in the light appearance, so nothing dims at night.
			if appearance == Appearance::Dark {
				for state in [
					MoneyState::Funded,
					MoneyState::NeedsMoney,
					MoneyState::Overspent,
				] {
					let light = state.marker().light.contrast(PAPER.light);
					let dark = state.marker().dark.contrast(PAPER.dark);
					assert!(dark >= light, "{} marker dims in dark", state.name());
				}
			}
		}
	}

	/// Every hue's pen reads as text on the paper, the mist and the sidebar,
	/// the ink reads on its wash, and the pen still shows on the wash it
	/// sits on when a section is current.
	#[test]
	fn every_hue_reads_on_every_surface_in_both_appearances() {
		for appearance in Appearance::ALL {
			for (index, hue) in CATEGORY_HUES.iter().enumerate() {
				let check = |name: &str, foreground: Tone, background: Tone, minimum| {
					let ratio = foreground
						.get(appearance)
						.contrast(background.get(appearance));
					assert!(ratio >= minimum, "{appearance:?} hue {index} {name}: {ratio:.2}:1");
				};
				for (name, surface) in [("paper", PAPER), ("mist", MIST), ("sidebar", SIDEBAR)] {
					check(&format!("pen on {name}"), hue.pen, surface, 4.5);
				}
				check("ink on the wash", INK, hue.wash, 4.5);
				// Setup puts forms, links and notes straight on a wash, and
				// a category's strip on its group's.
				check("ink-2 on the wash", INK_2, hue.wash, 4.5);
				check("placeholder on the wash", INK_3, hue.wash, 4.5);
				check("link on the wash", BALLPOINT, hue.wash, 4.5);
				check("control on the wash", CONTROL, hue.wash, 3.0);
				check("problem on the wash", OVERSPENT_PEN, hue.wash, 4.5);
				for other in &CATEGORY_HUES {
					check("pen on another hue's wash", hue.pen, other.wash, 3.0);
				}
				check("pen on its wash", hue.pen, hue.wash, 3.0);
				check("label on a pen fill", OPENBUDGET.on(hue.pen), hue.pen, 4.5);
				let (badge, words) = hue.badge();
				check("words on its badge", words, badge, 4.5);
			}
		}
	}

	#[test]
	fn a_category_keeps_its_hue_and_neighbours_differ() {
		assert_eq!(hue_for("Groceries"), hue_for(" groceries "));
		let names = [
			"Rent or mortgage", "Eating out", "Phone", "Groceries", "Transport", "Fun", "Gifts", "Travel",
			"Council tax", "Energy", "Water", "Holidays",
		];
		let hues = distinct_hues(names);
		for (index, hue) in hues.iter().enumerate() {
			assert!(!hues[..index].contains(hue), "{} repeats a hue above it", names[index]);
		}
		let names = ["Rent", "Groceries", "Transport", "Eating out", "Holidays"];
		let distinct: std::collections::BTreeSet<_> = names
			.iter()
			.map(|name| hue_for(name).pen.light.css_hex())
			.collect();
		assert!(distinct.len() >= 3, "{distinct:?}");
	}

	#[test]
	fn money_states_follow_the_sign_and_the_target() {
		assert_eq!(MoneyState::of(1), MoneyState::Funded);
		assert_eq!(MoneyState::of(0), MoneyState::NothingLeft);
		assert_eq!(MoneyState::of(-1), MoneyState::Overspent);
		assert_eq!(MoneyState::of_envelope(500, 0), MoneyState::Funded);
		assert_eq!(MoneyState::of_envelope(500, 100), MoneyState::NeedsMoney);
		assert_eq!(MoneyState::of_envelope(0, 100), MoneyState::NeedsMoney);
		assert_eq!(MoneyState::of_envelope(0, 0), MoneyState::NothingLeft);
		assert_eq!(MoneyState::of_envelope(-1, 100), MoneyState::Overspent);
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

	/// The native hosts run the app without a browser, so a clock read through
	/// chrono's JavaScript glue stops the app there. Screens ask
	/// `services::entity_today`, which reads the host's time on native.
	#[test]
	fn no_screen_reads_the_clock_through_the_browser() {
		let offenders: Vec<_> = app_source()
			.into_iter()
			.filter(|(location, _)| {
				let file = location.rsplit_once(':').unwrap().0;
				!(file.ends_with("/src/services/mod.rs")
					|| file.ends_with("_tests.rs")
					|| file.ends_with("/tests.rs"))
			})
			.filter(|(_, line)| {
				[concat!("Utc", "::now()"), concat!("Local", "::now()")]
					.iter()
					.any(|call| line.contains(call))
			})
			.map(|(location, _)| location)
			.collect();
		assert!(offenders.is_empty(), "{offenders:#?}");
	}

	/// Files reach the app through one door. Only its browser module listens
	/// for files dragged or pasted onto the window, so no screen grows a drop
	/// target of its own that the door would contradict.
	#[test]
	fn only_the_file_door_listens_for_dropped_and_pasted_files() {
		let offenders: Vec<_> = app_source()
			.into_iter()
			.filter(|(location, _)| {
				let file = location.rsplit_once(':').unwrap().0;
				!file.ends_with("/src/components/intake/browser.rs")
			})
			.filter(|(_, line)| {
				[
					concat!("Drag", "Event"),
					concat!("Data", "Transfer"),
					concat!("Clipboard", "Event"),
					concat!("\"drag", "over\""),
					concat!("\"dr", "op\""),
					concat!("\"pa", "ste\""),
				]
				.iter()
				.any(|api| line.contains(api))
			})
			.map(|(location, _)| location)
			.collect();
		assert!(offenders.is_empty(), "{offenders:#?}");
	}

	/// The macOS host applies a view's corner radius as given and masks the
	/// view to it, so the unbounded radius of `rounded-full` hides the whole
	/// view, text and fill alike. A pill or circle states half its height.
	#[test]
	fn no_view_asks_for_an_unbounded_radius() {
		let offenders: Vec<_> = app_source()
			.into_iter()
			.filter(|(_, line)| !line.trim_start().starts_with("//"))
			.filter(|(_, line)| line.contains(concat!("rounded-", "full")))
			.map(|(location, _)| location)
			.collect();
		assert!(offenders.is_empty(), "{offenders:#?}");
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

	/// The hand-drawn faces have a small x-height, and at 12 points their
	/// strokes run together, so no text is drawn smaller than 13 points
	/// (0.8125rem): labels, hints and table headings included.
	#[test]
	fn no_text_is_smaller_than_thirteen_points() {
		let mut offenders = Vec::new();
		for (location, line) in app_source() {
			if line.contains(concat!("text-", "xs")) {
				offenders.push(format!("{location}: 0.75rem"));
			}
			let mut rest = line.as_str();
			while let Some(start) = rest.find("text-[") {
				rest = &rest[start + "text-[".len()..];
				let value = rest.split(']').next().unwrap_or_default();
				if let Some(rem) = value.strip_suffix("rem")
					&& rem.parse::<f32>().is_ok_and(|size| size < 0.8125)
				{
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

	/// A browser sets a text box back to the value last drawn whenever it
	/// changes, so a box drawn from an untracked read forgets every key.
	/// `bind_value` follows the signal without drawing the screen again.
	#[test]
	fn every_text_box_follows_its_value() {
		let offenders: Vec<_> = app_source()
			.into_iter()
			.filter(|(_, line)| {
				line.contains(concat!(".val", "ue(")) && line.contains("get_untracked")
			})
			.map(|(location, _)| location)
			.collect();
		assert!(offenders.is_empty(), "{offenders:#?}");
	}

	/// A number is typed into `NumberField`, which works sums out, steps and
	/// has the app's keypad on a phone. A field drawn or read without it
	/// fails here, unless it is named below: these hold a name or a code, or
	/// are not fields at all, so they must not calculate.
	#[test]
	fn every_number_is_typed_into_the_number_field() {
		const LEFT_OUT: [(&str, &str); 6] = [
			// The one-time code from a sign-in email.
			("components/entry_form.rs", concat!("Keyboard::", "Number")),
			// The next invoice's number, which names the invoice.
			("invoices/view.rs", concat!("Keyboard::", "Number")),
			// The shared field itself, and the helper that masks amounts.
			("components/number_field.rs", ""),
			("services/display.rs", concat!("Keyboard::", "Number")),
			// Amounts read from a bank's file.
			("services/import_csv.rs", concat!("parse_money", "_input")),
			// Words typed into the register's search, some of them amounts.
			("components/account_register/table.rs", concat!("parse_minor", "_units")),
		];
		let marks = [
			concat!("Keyboard::", "Number"),
			concat!("Keyboard::", "Decimal"),
			concat!("amount_", "keyboard("),
			concat!("parse_money", "_input"),
			concat!("parse_minor", "_units"),
		];
		let offenders: Vec<_> = app_source()
			.into_iter()
			.filter(|(location, line)| {
				let file = location.rsplit_once(':').unwrap().0;
				let test = file.ends_with("tests.rs") || file.contains("tests/");
				!test
					&& marks.iter().any(|mark| line.contains(mark))
					&& !LEFT_OUT
						.iter()
						.any(|(name, mark)| file.ends_with(name) && line.contains(mark))
			})
			.map(|(location, line)| format!("{location}: {}", line.trim()))
			.collect();
		assert!(offenders.is_empty(), "{offenders:#?}");
	}

	/// Every colour literal in the app source belongs in the palette.
	#[test]
	fn colours_live_in_the_theme() {
		let offenders: Vec<_> = app_source()
			.into_iter()
			.filter(|(location, _)| {
				!location
					.rsplit_once(':')
					.unwrap()
					.0
					.ends_with("/src/theme.rs")
			})
			.filter(|(_, line)| {
				line.match_indices('#').any(|(at, _)| {
					let digits = line[at + 1..]
						.bytes()
						.take_while(u8::is_ascii_hexdigit)
						.count();
					matches!(digits, 3 | 4 | 6 | 8)
				}) || line.match_indices("0x").any(|(at, _)| {
					let digits = line[at + 2..]
						.bytes()
						.take_while(|byte| byte.is_ascii_hexdigit() || *byte == b'_')
						.filter(u8::is_ascii_hexdigit)
						.count();
					matches!(digits, 6 | 8)
				})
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

	/// A hand-drawn control draws its own focus, so the app's ring skips it
	/// and the frame around a drawn field. The navigation and Jot draw all
	/// their focus by hand, so the sheet keeps no rule of its own for them.
	#[test]
	fn the_web_ring_leaves_hand_drawn_controls_to_draw_their_own_focus() {
		use super::*;

		let css = budget_chrome_css();
		for selector in [
			"[data-lk-root] :focus-visible:not([data-lk-focus-ring=drawn])",
			"[data-lk-root] :has(> :is(input, textarea):focus-visible:not([data-lk-focus-ring=drawn]))",
		] {
			assert!(css.contains(selector), "missing {selector}");
		}
		assert!(!css.contains("[data-lk-root] :focus-visible,"));
		for id in [
			"[data-testid=budget-nav-link]",
			"[data-testid=budget-sidebar-toggle]",
			"[data-testid=jot",
		] {
			let ringed = css
				.lines()
				.find(|line| line.contains(id) && line.contains("focus-visible"));
			assert_eq!(ringed, None, "the sheet still styles the focus of {id}");
		}
	}

	#[test]
	fn android_window_and_fields_follow_the_page_palette() {
		use super::*;
		use leptoskit_skribble::colorway::Appearance;

		for (mode, xml) in [
			(
				Appearance::Light,
				include_str!("../../android/app/src/main/res/values/colors.xml"),
			),
			(
				Appearance::Dark,
				include_str!("../../android/app/src/main/res/values-night/colors.xml"),
			),
		] {
			for (name, tone) in [("ground", PAPER), ("hint", INK_3)] {
				let hex = tone.get(mode).css_hex();
				assert!(
					xml.to_lowercase()
						.contains(&format!("<color name=\"openbudget_{name}\">{hex}</color>"))
				);
			}
		}
	}

	/// The placeholder and two-tone focus ring remain legible on both
	/// browser palettes, including on a blue primary button.
	#[test]
	fn the_web_sheet_draws_placeholders_and_focus_in_readable_ink() {
		use leptoskit_skribble::colorway::Appearance;

		use super::*;

		let css = budget_chrome_css();
		assert!(css.contains("::placeholder{color:var(--budget-placeholder);opacity:1;font-weight:400}"));
		assert!(css.contains("outline:3px solid var(--budget-focus);outline-offset:2px"));
		assert!(css.contains("box-shadow:0 0 0 2px var(--budget-focus-gap)"));
		assert!(css.contains("box-shadow:inset 0 0 0 5px var(--budget-focus-gap)"));
		// Light on the root; dark where the device is dark and the person did
		// not choose light, and wherever they chose dark.
		let (_, device_dark) = css
			.split_once("@media(prefers-color-scheme:dark){")
			.unwrap();
		assert!(device_dark.starts_with(":root:not([data-lk-appearance=light]){"));
		for (appearance, root) in [
			(Appearance::Light, ":root{"),
			(Appearance::Dark, ":root:not([data-lk-appearance=light]){"),
			(Appearance::Dark, ":root[data-lk-appearance=dark]{"),
		] {
			let (placeholder, ring, gap) = (
				INK_3.get(appearance),
				BALLPOINT.get(appearance),
				PAPER.get(appearance),
			);
			let palette = css.split_once(root).unwrap().1.split_once('}').unwrap().0;
			for (name, colour) in [
				("placeholder", placeholder),
				("focus", ring),
				("focus-gap", gap),
			] {
				assert!(palette.contains(&format!("--budget-{name}:{}", colour.css_hex())));
			}
			assert!(placeholder.contrast(gap) >= 4.5);
			assert!(DISABLED_INK.get(appearance).contrast(DISABLED_FILL.get(appearance)) >= 4.5);
			assert!(palette.contains(&format!("--budget-disabled-ink:{}", DISABLED_INK.get(appearance).css_hex())));
			assert!(ring.contrast(gap) >= 3.0);
			assert!(gap.contrast(BRAND.get(appearance)) >= 3.0);
			for surface in [MIST, MIST_2, SELECT] {
				assert!(ring.contrast(surface.get(appearance)) >= 3.0);
			}
		}
	}

	/// A loading sketch shows nothing for its first 150 ms and says why it is
	/// slow only after 1.5 s, on every screen that sketches in pencil.
	#[test]
	fn every_pencil_sketch_waits_then_says_it_is_slow() {
		let css = crate::theme::budget_chrome_css();
		assert!(css.contains("[data-testid$=-pencil]{animation:plan-show 0s 150ms both}"));
		assert!(css.contains("[data-testid$=-pencil-slow]{animation:plan-show 0s 1500ms both}"));

		let sketch = crate::components::ledger_layout::sketch(
			"picker",
			"Loading budgets",
			"Sketching your budgets while they arrive…",
			leptoskit::prelude::View(),
		);
		assert_eq!(sketch.props.test_id(), Some("picker-pencil"));
		assert_eq!(
			sketch.props.accessibility_label.as_deref(),
			Some("Loading budgets")
		);
		let slow = &sketch.children[0];
		assert_eq!(slow.props.test_id(), Some("picker-pencil-slow"));
		assert!(format!("{slow:?}").contains("Sketching your budgets while they arrive…"));
	}

	#[test]
	fn static_tone_class_constants_match_tone_class() {
		use super::*;

		for (actual, expected) in [
			(TEXT_INK, tone_class("text", INK)),
			(TEXT_INK_2, tone_class("text", INK_2)),
			(TEXT_INK_3, tone_class("text", INK_3)),
			(TEXT_BRAND, tone_class("text", BRAND)),
			(TEXT_BALLPOINT, tone_class("text", BALLPOINT)),
			(TEXT_PAPER, tone_class("text", PAPER)),
			(TEXT_FUNDED_PEN, tone_class("text", FUNDED_PEN)),
			(TEXT_NEEDS_MONEY_PEN, tone_class("text", NEEDS_MONEY_PEN)),
			(TEXT_OVERSPENT_PEN, tone_class("text", OVERSPENT_PEN)),
			(BG_PAPER, tone_class("bg", PAPER)),
			(BG_MIST, tone_class("bg", MIST)),
			(BG_MIST_2, tone_class("bg", MIST_2)),
			(BG_SELECT, tone_class("bg", SELECT)),
			(BG_SIDEBAR, tone_class("bg", SIDEBAR)),
			(BG_RULE, tone_class("bg", RULE)),
			(BG_CONTROL, tone_class("bg", CONTROL)),
			(BG_BRAND, tone_class("bg", BRAND)),
			(BG_BALLPOINT, tone_class("bg", BALLPOINT)),
			(HOVER_BG_MIST, tone_class("hover:bg", MIST)),
			(HOVER_BG_MIST_2, tone_class("hover:bg", MIST_2)),
			(HOVER_BG_SELECT, tone_class("hover:bg", SELECT)),
			(HOVER_TEXT_INK, tone_class("hover:text", INK)),
			(BORDER_RULE, tone_class("border", RULE)),
			(BORDER_CONTROL, tone_class("border", CONTROL)),
			(BORDER_BALLPOINT, tone_class("border", BALLPOINT)),
			(BORDER_OVERSPENT_PEN, tone_class("border", OVERSPENT_PEN)),
			(BG_SUN_WASH, tone_class("bg", SUN.wash)),
			(TEXT_SUN_PEN, tone_class("text", SUN.pen)),
			(BORDER_SUN_PEN, tone_class("border", SUN.pen)),
			(BG_CORAL_WASH, tone_class("bg", CORAL.wash)),
			(PLACEHOLDER_INK_3, tone_class("placeholder:text", INK_3)),
		] {
			assert_eq!(actual, expected);
		}
	}
}
