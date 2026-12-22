//! The paths in brand/mark.svg, split at the joints. Bake the sleeping tilt
//! into the paths so every layer has the same axes, scale and stacking order.
use std::sync::LazyLock;

use leptoskit::native::Color;
use leptoskit::native::vector::{
	Affine, Drawing, Paint, PathData, Stroke, StrokeScaling, VectorPath, ViewBox,
};

pub(super) const SIZE: f32 = 248.0;
const FUR: Color = Color::rgba(255, 117, 44, 255);
const INK: Color = Color::rgba(50, 22, 51, 255);
const CREAM: Color = Color::rgba(255, 240, 198, 255);
const GOLD: Color = Color::rgba(255, 190, 0, 255);
pub(super) const CHEEKS: &str = "M44 99Q59 78 89 89Q99 80 108 89Q141 78 151 98Q141 133 95 139Q52 129 44 99Z";
pub(super) const LIDS: &str = "M61 78Q71 90 81 78M116 78Q126 90 136 78";

fn tilt() -> Affine {
	Affine::translate(100., 100.)
		.then(Affine::rotate(-9.))
		.then(Affine::translate(-100., -100.))
}

fn path(data: &str, fill: Color) -> VectorPath {
	VectorPath::new(PathData::parse(data).expect("Nest path").transform(tilt())).fill(fill)
}

fn oval(x: f32, y: f32, rx: f32, ry: f32, fill: Color) -> VectorPath {
	VectorPath::new(
		PathData::ellipse(x, y, rx, ry)
			.expect("Nest ellipse")
			.transform(tilt()),
	)
	.fill(fill)
}

fn eyes(data: &str) -> VectorPath {
	eyelids(data, 6.)
}

fn eyelids(data: &str, width: f32) -> VectorPath {
	VectorPath::new(PathData::parse(data).expect("Nest eyes").transform(tilt())).stroke(
		Stroke::new(INK, width)
			.unwrap()
			.round()
			.scaling(StrokeScaling::Drawing),
	)
}

fn drawing() -> Drawing {
	Drawing::new(ViewBox::new(-24., -36., SIZE, SIZE).unwrap())
}

pub(super) static BACK: LazyLock<Drawing> = LazyLock::new(|| {
	drawing().path(path(
		"M15 104C15 51 59 11 107 11C152 11 189 44 189 100C189 149 151 188 102 188Q17 188 15 104Z",
		Color::rgba(196, 65, 26, 255),
	))
});

pub(super) static HEAD: LazyLock<Drawing> = LazyLock::new(|| {
	drawing()
		.path(path(
			"M69 141Q29 125 39 62Q24 21 46 21Q64 23 80 35Q98 30 117 35Q160 3 160 32L157 62Q178 89 155 124Z",
			FUR,
		))
		.path(path(
			"M47 50Q37 21 65 39ZM132 40Q159 20 148 52Z",
			Color::rgba(163, 48, 32, 255),
		))
		.path(path(CHEEKS, CREAM))
		.path(path("M90 90Q99 85 107 90Q105 96 99 98Q92 95 90 90", INK))
});

pub(super) static CLOSED: LazyLock<Drawing> =
	LazyLock::new(|| drawing().path(eyes(LIDS)));

pub(super) static OPEN: LazyLock<Drawing> = LazyLock::new(|| {
	let mut face = drawing();
	for x in [71., 126.] {
		face.push(oval(x, 76., 8., 10., INK));
		face.push(oval(x + 2., 72., 3., 3., CREAM));
	}
	face
});

pub(super) static HAPPY: LazyLock<Drawing> = LazyLock::new(|| {
	drawing()
		.path(eyes("M61 79Q71 65 81 79M116 79Q126 65 136 79"))
		.path(path(
			"M88 98Q99 103 109 98Q108 112 99 112Q90 112 88 98",
			INK,
		))
		.path(path(
			"M92 108Q99 102 106 108Q99 117 92 108",
			Color::rgba(255, 128, 128, 255),
		))
});

pub(super) static COIN: LazyLock<Drawing> = LazyLock::new(|| {
	drawing().path(oval(106., 130., 30., 30., GOLD)).path(path(
		"M106 109Q108 123 120 125Q108 128 106 140Q103 128 92 125Q104 123 106 109",
		Color::rgba(255, 242, 167, 255),
	))
});

pub(super) static PAW: LazyLock<Drawing> = LazyLock::new(|| {
	drawing().path(path(
		"M59 114Q62 101 84 110C100 116 89 138 76 131Z",
		Color::rgba(255, 112, 41, 255),
	))
});

pub(super) static TAIL: LazyLock<Drawing> = LazyLock::new(|| {
	drawing()
	.path(path("M26 63Q23 138 108 142C154 144 166 114 149 108Q136 103 136 119Q122 106 136 91C159 68 202 94 181 141C168 172 135 190 98 190C28 190 -16 117 26 63Z",Color::rgba(255,92,32,255)))
	.path(path("M95 155Q143 156 151 133Q166 106 143 107Q135 108 136 119Q122 106 136 91C157 70 196 93 184 134Q178 145 156 154Q166 145 167 138Q149 164 95 155Z",Color::rgba(255,171,64,255)))
});

pub(super) static HEART: LazyLock<Drawing> = LazyLock::new(|| {
	drawing().path(path(
		"M101 1C81 -19 63 11 101 29C139 11 121 -19 101 1",
		Color::rgba(247, 51, 107, 255),
	))
});

pub(super) static STARS: LazyLock<Drawing> = LazyLock::new(|| {
	drawing()
	.path(path("M18 6Q21 22 35 24Q21 27 18 42Q15 27 1 24Q15 22 18 6M194 42Q197 56 209 58Q197 61 194 75Q191 61 179 58Q191 56 194 42",GOLD))
	.path(oval(164.,6.,6.,6.,Color::rgba(255,61,139,255)))
	.path(oval(0.,139.,6.,6.,Color::rgba(0,194,168,255)))
});

pub(super) static MARK: LazyLock<Drawing> = LazyLock::new(|| {
	let mut mark = Drawing::new(ViewBox::new(0., 0., 200., 200.).unwrap());
	for part in [&BACK, &HEAD, &CLOSED, &COIN, &TAIL, &PAW] {
		for path in part.paths() {
			mark.push(path.clone());
		}
	}
	mark
});

/// brand/mark-small.svg: no ears, muzzle or glint to blur, and heavier lids.
pub(super) static SMALL: LazyLock<Drawing> = LazyLock::new(|| {
	let mut mark = Drawing::new(ViewBox::new(0., 0., 200., 200.).unwrap());
	for path in BACK.paths().iter().chain(&HEAD.paths()[..1]) {
		mark.push(path.clone());
	}
	mark.push(path(CHEEKS, CREAM));
	mark.push(eyelids(LIDS, 9.));
	mark.push(path("M89 94Q99 89 109 94Q107 102 99 104Q91 102 89 94", INK));
	mark.push(oval(106., 130., 30., 30., GOLD));
	for path in PAW.paths().iter().chain(TAIL.paths()) {
		mark.push(path.clone());
	}
	mark
});

/// The name from brand/lockup.svg, in the text colour. The box is as tall as
/// the lockup's mark and starts at its right edge, so a mark of the same
/// height set directly beside it makes the lockup.
pub(super) static NAME: LazyLock<Drawing> = LazyLock::new(|| {
	let outline = include_str!("../../../../brand/lockup.svg")
		.rsplit_once(" d=\"")
		.and_then(|(_, rest)| rest.split_once('"'))
		.expect("the lockup ends with its wordmark")
		.0;
	Drawing::new(ViewBox::new(128., 6., 530., 128.).unwrap())
		.path(VectorPath::new(PathData::parse(outline).expect("wordmark")).fill(Paint::CurrentColor))
});

pub(super) static PADS: LazyLock<Drawing> = LazyLock::new(|| {
	let pink = Color::rgba(255, 197, 145, 255);
	drawing()
		.path(oval(76., 119., 6., 5., pink))
		.path(oval(76., 111., 2., 2., pink))
		.path(oval(83., 114., 2., 2., pink))
		.path(oval(85., 121., 2., 2., pink))
});

pub(super) static DOTS: LazyLock<Drawing> = LazyLock::new(|| {
	drawing()
		.path(oval(94., 0., 5., 5., Color::rgba(255, 122, 31, 255)))
		.path(oval(113., 3., 5., 5., Color::rgba(255, 61, 139, 255)))
		.path(oval(132., 6., 5., 5., Color::rgba(0, 194, 168, 255)))
});
