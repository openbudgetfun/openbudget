// The launch animation for iOS and Android, drawn from the brand masters.
//
//   node tools/brand/splash.cjs write     regenerate the native artwork
//   node tools/brand/splash.cjs check     fail when it no longer matches brand/
//
// The motion is described once, below. Android gets animated vector drawables,
// which its render thread plays while the main thread starts the app. iOS gets
// the same layers and segments as JSON for the player in ios/App.swift. See
// docs/branding.md.
const assert = require("node:assert/strict");
const { existsSync, mkdirSync, readFileSync, writeFileSync } = require("node:fs");
const { join } = require("node:path");

const root = join(__dirname, "../..");
const read = (path) => readFileSync(join(root, path), "utf8");

// The artboard shares the mark's units: the mark is the 200 x 200 box at the
// origin. MARK_DP is the launch screen's image_size in leptoskit.toml, so the
// first frame lands exactly on the launch image.
const MARK_DP = 192;
const BOARD = { x: -60, y: -110, width: 320, height: 420 };
const GROUND = "#1A1530";

// ---------------------------------------------------------------- Artwork

const number = (value) => String(Math.round(value * 100) / 100 || 0);

/** Applies an affine map to a path made of absolute M, L, Q, C and Z. */
function mapped(path, [a, b, c, d, e, f]) {
  assert.match(path, /^[MLQCZ\d\s.,-]+$/, "Only absolute M, L, Q, C and Z are read");
  return path.replace(/([MLQC])([^MLQCZ]*)/g, (_, command, rest) => {
    const n = rest.match(/-?\d*\.?\d+/g).map(Number);
    // One letter for every segment, so the players need no path grammar.
    assert.equal(n.length, { M: 2, L: 2, Q: 4, C: 6 }[command]);
    const out = [];
    for (let i = 0; i < n.length; i += 2) {
      out.push(`${number(a * n[i] + c * n[i + 1] + e)} ${number(b * n[i] + d * n[i + 1] + f)}`);
    }
    return command + out.join(" ");
  });
}

const radians = (degrees) => (degrees * Math.PI) / 180;

/** The mark's sleeping tilt, baked in so every layer shares upright axes. */
const TILT = (() => {
  const [sin, cos] = [Math.sin(radians(-9)), Math.cos(radians(-9))];
  return [cos, sin, -sin, cos, 100 - 100 * cos + 100 * sin, 100 - 100 * sin - 100 * cos];
})();

const SAME = [1, 0, 0, 1, 0, 0];

const at = ([x, y]) => [TILT[0] * x + TILT[2] * y + TILT[4], TILT[1] * x + TILT[3] * y + TILT[5]];

const K = 0.5522847498;
const oval = (x, y, rx, ry) =>
  `M${x - rx} ${y}C${x - rx} ${y - ry * K} ${x - rx * K} ${y - ry} ${x} ${y - ry}`
  + `C${x + rx * K} ${y - ry} ${x + rx} ${y - ry * K} ${x + rx} ${y}`
  + `C${x + rx} ${y + ry * K} ${x + rx * K} ${y + ry} ${x} ${y + ry}`
  + `C${x - rx * K} ${y + ry} ${x - rx} ${y + ry * K} ${x - rx} ${y}Z`;

const star = (x, y, r) => {
  const n = r * 0.16;
  return `M${x} ${y - r}Q${x + n} ${y - n} ${x + r} ${y}Q${x + n} ${y + n} ${x} ${y + r}`
    + `Q${x - n} ${y + n} ${x - r} ${y}Q${x - n} ${y - n} ${x} ${y - r}Z`;
};

/** The night mark's shapes, in the order brand/mark-night.svg draws them. */
function markParts() {
  const svg = read("brand/mark-night.svg");
  const parts = [...svg.matchAll(/<(path|circle) ([^>]*)\/>/g)].map(([, tag, attributes]) => {
    const value = (name) => attributes.match(new RegExp(`(?:^| )${name}="([^"]*)"`))?.[1];
    const d = tag === "circle"
      ? oval(...["cx", "cy", "r", "r"].map((name) => Number(value(name))))
      : value("d");
    const part = { d: mapped(d.replace(/([a-z])/g, assert.fail), TILT) };
    if (value("stroke")) return { ...part, stroke: value("stroke"), width: Number(value("stroke-width")) };
    return { ...part, fill: value("fill") };
  });
  assert.equal(parts.length, 11, "brand/mark-night.svg has other layers now: update the splash");
  const [back, face, ears, cheeks, lids, nose, coin, glint, paw, tail, tip] = parts;
  return { back, face, ears, cheeks, lids, nose, coin, glint, paw, tail, tip };
}

/** The wordmark's letters from the night lockup, centred on x = 100. */
function letters() {
  const svg = read("brand/lockup-night.svg");
  const word = svg.match(/<\/g>\s*<path d="([^"]+)"(?: fill="([^"]+)")?|<\/g>\s*<path fill="([^"]+)" d="([^"]+)"/);
  const d = word[1] ?? word[4];
  const subpaths = d.match(/M[^M]*/g);
  assert.equal(subpaths.length, 18, "The wordmark's outlines changed: update the splash");
  const scale = 0.5;
  const place = [scale, 0, 0, scale, 100 - scale * 400, WORD_Y - scale * 90];
  return [[0, 1], [2, 3], [4], [5, 6], [7, 8], [9, 10], [11, 12], [13, 14], [15], [16, 17]].map((group) => {
    const path = mapped(group.map((index) => subpaths[index]).join(""), place);
    const n = path.match(/-?\d*\.?\d+/g).map(Number);
    const xs = n.filter((_, index) => index % 2 === 0);
    return { d: path, x: (Math.min(...xs) + Math.max(...xs)) / 2 };
  });
}

// ----------------------------------------------------------------- Motion

const EASE = {
  linear: [0, 0, 1, 1],
  in: [0.5, 0, 0.9, 0.5],
  out: [0.15, 0.6, 0.35, 1],
  both: [0.45, 0, 0.55, 1],
  // Gravity: a thrown coin slows to its peak and speeds up from it.
  rise: [0.33, 0.667, 0.667, 1],
  fall: [0.333, 0, 0.667, 0.333],
  back: [0.3, 1.5, 0.5, 1],
};

const WORD_Y = 250;
/** How far Nest rises to make room for the name. */
const LIFT = 24;
const TOSS = 170;
const PEAK = 400;
const CATCH = 630;
/** When the whole mark, wordmark and underline are drawn. */
const END = 1040;

/**
 * A track is [time, value, easing towards it]. It holds its first value before
 * the first time and its last value after the last one.
 */
function scene() {
  const mark = markParts();
  const base = [100, 192];
  const coinAt = at([106, 130]);
  const pawAt = at([62, 124]);
  const headAt = at([98, 140]);
  const tailAt = at([98, 190]);
  const eyes = [71, 126].flatMap((x) => [
    { d: mapped(oval(x, 76, 8, 10), TILT), fill: "#321633" },
    { d: mapped(oval(x + 2, 72, 3, 3), TILT), fill: "#FFF0C6" },
  ]);
  const smile = [
    { d: mapped("M61 79Q71 65 81 79M116 79Q126 65 136 79", TILT), stroke: "#321633", width: 6 },
  ];
  // Seven half turns on the way up and down: the width follows the cosine.
  const turns = 4;
  // The darker rim behind it never gets thinner than the coin's edge.
  const spin = [];
  const rim = [];
  for (let step = 0; step <= turns * 6; step++) {
    const t = step / (turns * 6);
    const width = Math.abs(Math.cos(Math.PI * turns * t));
    spin.push([TOSS + t * (CATCH - TOSS), Math.max(0.04, width), "linear"]);
    rim.push([TOSS + t * (CATCH - TOSS), Math.max(0.24, width), "linear"]);
  }
  const flight = (lift) => [
    [0, 0],
    [110, 7, "both"],
    [TOSS, -14, "in"],
    [PEAK, -lift, "rise"],
    [CATCH, 5, "fall"],
    [CATCH + 90, 10, "out"],
    [CATCH + 250, 0, "both"],
  ];
  const roll = [[TOSS, 0], [CATCH, -14, "linear"], [CATCH + 250, 0, "both"]];
  const sparkle = (id, x, y, r, fill, delay, dx, dy) => ({
    id,
    pivot: [x, y],
    tracks: {
      x: [[CATCH + delay, 0], [CATCH + delay + 420, dx, "out"]],
      y: [[CATCH + delay, 0], [CATCH + delay + 420, dy, "out"]],
      scaleX: [[CATCH + delay, 0], [CATCH + delay + 170, 1, "back"], [CATCH + delay + 420, 0, "in"]],
      scaleY: [[CATCH + delay, 0], [CATCH + delay + 170, 1, "back"], [CATCH + delay + 420, 0, "in"]],
      rotation: [[CATCH + delay, -30], [CATCH + delay + 420, 25, "out"]],
    },
    paths: [{ d: mapped(star(x, y, r), SAME), fill }],
  });
  const nest = {
    id: "nest",
    pivot: base,
    tracks: {
      y: [[CATCH + 60, 0], [CATCH + 380, -LIFT, "both"]],
      scaleX: [
        [0, 1],
        [110, 1.05, "both"],
        [220, 0.96, "out"],
        [360, 1, "both"],
        [CATCH, 1, "linear"],
        [CATCH + 80, 1.07, "out"],
        [CATCH + 210, 0.98, "both"],
        [CATCH + 330, 1, "both"],
      ],
      scaleY: [
        [0, 1],
        [110, 0.92, "both"],
        [220, 1.06, "out"],
        [360, 1, "both"],
        [CATCH, 1, "linear"],
        [CATCH + 80, 0.9, "out"],
        [CATCH + 210, 1.03, "both"],
        [CATCH + 330, 1, "both"],
      ],
    },
    // Asleep again while a slow start finishes.
    idle: { from: END + 150, half: 1300, scaleY: 1.025 },
    children: [
      { id: "back", paths: [mark.back] },
      {
        id: "head",
        pivot: headAt,
        tracks: {
          y: [[70, 0], [230, -7, "out"], [CATCH - 60, -5, "both"], [CATCH + 80, 5, "out"], [CATCH + 300, 0, "both"]],
          rotation: [[70, 0], [240, 8, "out"], [CATCH - 70, 6, "both"], [CATCH + 80, -4, "out"], [
            CATCH + 320,
            0,
            "both",
          ]],
        },
        paths: [mark.face, mark.ears, mark.cheeks, mark.nose],
        children: [
          {
            id: "lids",
            alpha: [[90, 1], [120, 0, "linear"], [CATCH + 330, 0, "linear"], [CATCH + 360, 1, "linear"]],
            paths: [mark.lids],
          },
          {
            id: "eyes",
            tracks: { y: [[120, 2], [260, -3, "out"], [PEAK, -3, "linear"], [CATCH - 20, 3, "in"]] },
            alpha: [[90, 0], [120, 1, "linear"], [CATCH + 10, 1, "linear"], [CATCH + 40, 0, "linear"]],
            paths: eyes,
          },
          {
            id: "smile",
            alpha: [[CATCH + 10, 0], [CATCH + 40, 1, "linear"], [CATCH + 330, 1, "linear"], [CATCH + 360, 0, "linear"]],
            paths: smile,
          },
        ],
      },
      {
        id: "rim",
        pivot: coinAt,
        tracks: { y: flight(182), scaleX: rim, rotation: roll },
        alpha: [[TOSS, 0], [TOSS + 10, 1, "linear"], [CATCH - 10, 1, "linear"], [CATCH, 0, "linear"]],
        paths: [{ ...mark.coin, fill: "#E08A00" }],
      },
      {
        id: "coin",
        pivot: coinAt,
        tracks: { y: flight(182), scaleX: spin, rotation: roll },
        paths: [mark.coin, mark.glint],
      },
      {
        id: "tail",
        pivot: tailAt,
        tracks: {
          rotation: [[60, 0], [250, 7, "out"], [CATCH - 90, 6, "both"], [CATCH + 90, -1.5, "out"], [
            CATCH + 300,
            0,
            "both",
          ]],
        },
        paths: [mark.tail, mark.tip],
      },
      {
        id: "paw",
        pivot: pawAt,
        tracks: {
          x: [[0, 0], [TOSS + 40, 14, "in"], [PEAK, 6, "both"], [CATCH, 10, "both"], [CATCH + 250, 0, "both"]],
          y: [[0, 0], [110, 6, "both"], [TOSS + 40, -30, "in"], [PEAK, -6, "both"], [CATCH, -4, "both"], [
            CATCH + 90,
            9,
            "out",
          ], [CATCH + 250, 0, "both"]],
          rotation: [[0, 0], [110, 8, "both"], [TOSS + 40, -34, "in"], [PEAK, -8, "both"], [CATCH, -10, "both"], [
            CATCH + 90,
            6,
            "out",
          ], [CATCH + 250, 0, "both"]],
        },
        paths: [mark.paw],
      },
    ],
  };
  const glint = {
    id: "peak",
    pivot: [146, -72],
    tracks: {
      scaleX: [[PEAK - 60, 0], [PEAK + 60, 1, "back"], [PEAK + 230, 0, "in"]],
      scaleY: [[PEAK - 60, 0], [PEAK + 60, 1, "back"], [PEAK + 230, 0, "in"]],
      rotation: [[PEAK - 60, -20], [PEAK + 230, 40, "linear"]],
    },
    paths: [{ d: mapped(star(146, -72, 15), SAME), fill: "#FFF2A7" }],
  };
  const burst = [
    glint,
    sparkle("spark-1", 4, 28, 15, "#FFBE00", 20, -20, -16),
    sparkle("spark-2", 196, 16, 18, "#FF5C9E", 0, 20, -16),
    sparkle("spark-3", 216, 112, 11, "#1FE0C4", 60, 18, 4),
    sparkle("spark-4", -14, 118, 10, "#FFF6E5", 80, -18, 4),
  ];
  const word = letters().map(({ d, x }, index) => {
    const start = CATCH - 40 + index * 18;
    return {
      id: `letter-${index}`,
      pivot: [x, WORD_Y + 12],
      tracks: {
        y: [[start, 30], [start + 190, -5, "out"], [start + 290, 0, "both"]],
        scaleX: [[start, 0.6], [start + 190, 1.04, "out"], [start + 290, 1, "both"]],
        scaleY: [[start, 0.6], [start + 190, 1.08, "out"], [start + 290, 1, "both"]],
      },
      alpha: [[start, 0], [start + 70, 1, "linear"]],
      paths: [{ d, fill: "#FFF6E5" }],
    };
  });
  const underline = {
    id: "underline",
    draw: [[CATCH + 110, 0], [END, 1, "both"]],
    alpha: [[CATCH + 100, 0], [CATCH + 110, 1, "linear"]],
    paths: [{ d: "M-6 285C32 278 74 276 110 279C142 281 174 282 206 275", stroke: "#FF5C9E", width: 5 }],
  };
  return { nest: [nest, ...burst], word: [...word, underline] };
}

// ---------------------------------------------------------------- Android

const REST = { x: 0, y: 0, rotation: 0, scaleX: 1, scaleY: 1 };
const ANDROID = { x: "translateX", y: "translateY", rotation: "rotation", scaleX: "scaleX", scaleY: "scaleY" };
const HEADER = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n"
  + "<!-- Generated by tools/brand/splash.cjs from brand/. Do not edit. -->\n";

const name = (id) => id.replaceAll("-", "_");
const curve = ([a, b, c, d]) => `M0,0 C${a},${b} ${c},${d} 1,1`;

function animators(property, track, out) {
  for (let i = 1; i < track.length; i++) {
    const [[from, before], [to, after, ease]] = [track[i - 1], track[i]];
    if (before === after) continue;
    out.push(
      `<objectAnimator android:propertyName="${property}" android:startOffset="${Math.round(from)}" android:duration="${
        Math.round(to) - Math.round(from)
      }" android:valueFrom="${number4(before)}" android:valueTo="${number4(after)}" android:valueType="floatType">
                    <aapt:attr name="android:interpolator"><pathInterpolator android:pathData="${
        curve(EASE[ease])
      }"/></aapt:attr>
                </objectAnimator>`,
    );
  }
}

const number4 = (value) => String(Math.round(value * 1e4) / 1e4 || 0);

function android(layers, box, animated) {
  const targets = [];
  const target = (id, list) => {
    if (list.length === 0) return;
    targets.push(`    <target android:name="${id}">
        <aapt:attr name="android:animation">
            <set android:ordering="together">
                ${list.join("\n                ")}
            </set>
        </aapt:attr>
    </target>`);
  };
  const draw = (layer, depth) => {
    const pad = "    ".repeat(depth);
    const tracks = animated ? layer.tracks ?? {} : {};
    const list = [];
    const attributes = [`android:name="${name(layer.id)}"`];
    if (layer.pivot) {
      attributes.push(`android:pivotX="${number(layer.pivot[0])}"`, `android:pivotY="${number(layer.pivot[1])}"`);
    }
    for (const [property, track] of Object.entries(tracks)) {
      if (track[0][1] !== REST[property]) attributes.push(`android:${ANDROID[property]}="${number4(track[0][1])}"`);
      animators(ANDROID[property], track, list);
    }
    if (animated && layer.idle) {
      list.push(
        `<objectAnimator android:propertyName="scaleY" android:startOffset="${layer.idle.from}" android:duration="${layer.idle.half}" android:valueFrom="1" android:valueTo="${layer.idle.scaleY}" android:valueType="floatType" android:repeatCount="infinite" android:repeatMode="reverse" android:interpolator="@android:interpolator/fast_out_slow_in"/>`,
      );
    }
    target(name(layer.id), list);
    const lines = [`${pad}<group ${attributes.join(" ")}>`];
    (layer.paths ?? []).forEach((path, index) => {
      const id = `${name(layer.id)}_${index}`;
      const kind = path.fill ? "fill" : "stroke";
      const own = [
        `android:name="${id}"`,
        `android:pathData="${path.d}"`,
        `android:${kind}Color="${path.fill ?? path.stroke}"`,
      ];
      if (path.stroke) own.push(`android:strokeWidth="${path.width}"`, "android:strokeLineCap=\"round\"");
      const moves = [];
      if (animated && layer.alpha) {
        if (layer.alpha[0][1] !== 1) own.push(`android:${kind}Alpha="${layer.alpha[0][1]}"`);
        animators(`${kind}Alpha`, layer.alpha, moves);
      } else if (!animated && layer.alpha && layer.alpha.at(-1)[1] === 0) {
        return;
      }
      if (animated && layer.draw) {
        own.push(`android:trimPathEnd="${layer.draw[0][1]}"`);
        animators("trimPathEnd", layer.draw, moves);
      }
      lines.push(`${pad}    <path ${own.join(" ")}/>`);
      target(id, moves);
    });
    for (const child of layer.children ?? []) lines.push(...draw(child, depth + 1));
    lines.push(`${pad}</group>`);
    return lines;
  };
  const dp = (units) => number((units * MARK_DP) / 200);
  const body = layers.flatMap((layer) => draw(layer, 4));
  const vector = `<vector${
    animated ? "" : " xmlns:android=\"http://schemas.android.com/apk/res/android\""
  } android:width="${dp(box.width)}dp" android:height="${
    dp(box.height)
  }dp" android:viewportWidth="${box.width}" android:viewportHeight="${box.height}">
            <group android:translateX="${-box.x}" android:translateY="${-box.y}">
${body.join("\n")}
            </group>
        </vector>`;
  if (!animated) return `${HEADER}${vector}\n`;
  return `${HEADER}<animated-vector xmlns:android="http://schemas.android.com/apk/res/android" xmlns:aapt="http://schemas.android.com/aapt">
    <aapt:attr name="android:drawable">
        ${vector}
    </aapt:attr>
${targets.join("\n")}
</animated-vector>
`;
}

// -------------------------------------------------------------------- iOS

function apple(layers) {
  const track = (steps) =>
    steps.map(([time, value, ease]) => [Math.round(time), Number(number4(value)), ...EASE[ease ?? "linear"]]);
  const layer = ({ id, pivot, tracks, alpha, draw, idle, paths, children }) => ({
    id,
    pivot: pivot?.map((value) => Number(number(value))),
    tracks: Object.fromEntries([
      ...Object.entries(tracks ?? {}).map(([property, steps]) => [property, track(steps)]),
      ...(alpha ? [["alpha", track(alpha)]] : []),
      ...(draw ? [["draw", track(draw)]] : []),
    ]),
    idle,
    paths: paths ?? [],
    children: (children ?? []).map(layer),
  });
  return layers.map(layer);
}

// ---------------------------------------------------------------- Outputs

function outputs() {
  const { nest, word } = scene();
  const res = "android/app/src/main/res/drawable";
  // Two drawables, so the letters are not redrawn with every frame of Nest.
  const upper = { ...BOARD, height: 310 };
  const lower = { ...BOARD, y: 200, height: 110 };
  return {
    [`${res}/splash_nest.xml`]: android(nest, upper, true),
    [`${res}/splash_word.xml`]: android(word, lower, true),
    [`${res}/splash_word_still.xml`]: android(word, lower, false),
    "assets/splash.json": `${
      JSON.stringify({
        markPoints: MARK_DP,
        end: END,
        lift: LIFT,
        nest: apple(nest),
        word: apple(word),
      })
    }\n`,
  };
}

function check() {
  const config = read("leptoskit.toml");
  const launch = config.slice(config.indexOf("[app.launch_screen]")).split("\n\n")[0];
  assert.ok(launch.includes("image = \"brand/mark-night.svg\""), "The launch screen shows another mark");
  assert.ok(launch.includes(`image_size = ${MARK_DP}`), "The launch image and the splash differ in size");
  assert.ok(launch.includes(`background = "${GROUND}"`), "The launch screen has another ground");
  const overlay = read("android/app/src/main/java/SplashOverlay.kt");
  assert.ok(overlay.includes(`COMPLETE_MS = ${END}L`), "SplashOverlay.kt leaves at another moment than END");
  for (const [path, content] of Object.entries(outputs())) {
    assert.ok(
      existsSync(join(root, path)) && read(path) === content,
      `${path} is stale: run node tools/brand/splash.cjs write`,
    );
  }
}

// ---------------------------------------------------------------- Preview

/** Samples a cubic-bezier easing, as both platforms evaluate it. */
function eased([x1, y1, x2, y2], t) {
  const bezier = (a, b, u) => 3 * a * u * (1 - u) ** 2 + 3 * b * u * u * (1 - u) + u ** 3;
  let [low, high] = [0, 1];
  for (let i = 0; i < 40; i++) {
    const middle = (low + high) / 2;
    if (bezier(x1, x2, middle) < t) low = middle;
    else high = middle;
  }
  return bezier(y1, y2, low);
}

function valueAt(track, time) {
  if (time <= track[0][0]) return track[0][1];
  for (let i = 1; i < track.length; i++) {
    const [to, after, ease] = track[i];
    if (time > to) continue;
    const [from, before] = track[i - 1];
    return before + (after - before) * eased(EASE[ease], (time - from) / (to - from));
  }
  return track.at(-1)[1];
}

function svgAt(layers, time) {
  const draw = (layer) => {
    const value = (property) => layer.tracks?.[property] ? valueAt(layer.tracks[property], time) : REST[property];
    const [px, py] = layer.pivot ?? [0, 0];
    const alpha = layer.alpha ? valueAt(layer.alpha, time) : 1;
    const transform = `translate(${value("x") + px} ${value("y") + py}) rotate(${value("rotation")}) scale(${
      value("scaleX")
    } ${value("scaleY")}) translate(${-px} ${-py})`;
    const paths = (layer.paths ?? []).map((path) => {
      if (path.fill) return `<path d="${path.d}" fill="${path.fill}"/>`;
      const trim = layer.draw ? ` pathLength="1" stroke-dasharray="${valueAt(layer.draw, time)} 2"` : "";
      return `<path d="${path.d}" fill="none" stroke="${path.stroke}" stroke-width="${path.width}" stroke-linecap="round"${trim}/>`;
    });
    return `<g transform="${transform}" opacity="${alpha}">${paths.join("")}${
      (layer.children ?? []).map(draw).join("")
    }</g>`;
  };
  return layers.map(draw).join("");
}

module.exports = { BOARD, CATCH, END, GROUND, MARK_DP, scene, svgAt };

if (require.main === module) {
  const [action] = process.argv.slice(2);
  assert.ok(["check", "write"].includes(action), "Run with write or check");
  if (action === "write") {
    for (const [path, content] of Object.entries(outputs())) {
      mkdirSync(join(root, path, ".."), { recursive: true });
      writeFileSync(join(root, path), content);
    }
  }
  check();
}
