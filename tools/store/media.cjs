// Run from the repository root. See docs/store/media.md for device setup.
const assert = require("node:assert/strict");
const { execFileSync } = require("node:child_process");
const { mkdirSync, readFileSync, realpathSync, writeFileSync } = require("node:fs");
const { join, resolve } = require("node:path");

const read = (path) => readFileSync(path, "utf8");
const run = (cmd, ...args) => execFileSync(cmd, args, { encoding: "utf8" }).trim();
const icon = read("brand/app-icon-ios.svg");
const compact = (svg) => svg.replace(/>\s+</g, "><").trim();

// Check the drawing inside each wrapper, including the fill and path order.
function checkBrand() {
  assert.match(read("brand/mark-small.svg"), /rotate\(-9 100 100\)/);
  assert.equal(read("assets/mark-small.svg"), read("brand/mark-small.svg"), "App favicon drifted");
  const config = read("leptoskit.toml");
  assert.match(config, /^icon = "brand\/mark\.svg"$/m);
  for (const variant of ["", "-night", "-mono"]) {
    const mark = read(`brand/mark${variant}.svg`);
    const art = compact(mark.slice(mark.indexOf("</title>") + 8, mark.lastIndexOf("</svg>")));
    assert.ok(art.includes("rotate(-9 100 100)"), "Missing Nest");
    const copies = [`brand/lockup${variant}.svg`];
    if (variant === "-mono") copies.push("brand/app-icon-android-mono.svg");
    if (variant === "-night") {
      for (const platform of ["ios", "macos"]) {
        const file = `brand/app-icon-${platform}.svg`;
        assert.ok(config.includes(`[app.icons.${platform}]\nimage = "${file}"`));
        copies.push(file);
      }
      copies.push("brand/app-icon-android.svg");
    }
    for (const file of copies) {
      if (file.includes("android")) assert.ok(config.includes(`"${file}"`), `${file} is not in leptoskit.toml`);
    }
    for (const file of copies) assert.ok(compact(read(file)).includes(art), `Stale mark in ${file}`);
  }
}

function featureGraphic() {
  const lockup = read("brand/lockup.svg").replace("<svg ", "<svg x=\"147\" y=\"173\" width=\"730\" height=\"154\" ");
  return `<svg xmlns="http://www.w3.org/2000/svg" width="1024" height="500">
    <rect width="1024" height="500" fill="#FFF4DE"/>
    <g fill="none" stroke-linecap="round">
      <path stroke="#B9EBD9" stroke-width="66" d="M-23 178Q114 141 169 -44M876 536Q934 395 1068 367"/>
      <path stroke="#1A1233" stroke-width="4" stroke-dasharray="11 17"
        d="M-23 178Q114 141 169 -44M876 536Q934 395 1068 367"/>
      <path stroke="#FF5C9E" stroke-width="8" d="M373 338Q488 324 641 336T818 335"/>
    </g>
    <path fill="#FFBE00" d="M833 83Q839 119 870 122Q837 126 833 161Q829 126 796 122Q829 118 833 83Z
      M165 342Q169 364 190 367Q169 370 165 394Q162 370 140 367Q162 364 165 342Z"/>
    ${lockup}
  </svg>`;
}

async function artwork(dir) {
  const sharp = require("sharp");
  for (
    const [name, svg, width] of [
      ["ios-icon", icon, 1024],
      ["play-icon", icon, 512],
      ["play-feature", featureGraphic(), 1024],
    ]
  ) {
    const png = await sharp(Buffer.from(svg)).resize(width).removeAlpha().png().toBuffer();
    writeFileSync(join(dir, name + ".png"), png);
  }
}

const app = "com.openbudget.app";

function deviceScreen(platform, device, version, build) {
  if (platform === "ios") {
    const bundle = run("xcrun", "simctl", "get_app_container", device, app, "app");
    const value = (key) => run("plutil", "-extract", key, "raw", "-o", "-", join(bundle, "Info.plist"));
    assert.equal(value("CFBundleShortVersionString"), version);
    assert.equal(value("CFBundleVersion"), build);
    return execFileSync("xcrun", ["simctl", "io", device, "screenshot", "--type=png", "-"], { maxBuffer: 32 << 20 });
  }
  assert.equal(platform, "android");
  const adb = (...args) =>
    execFileSync("adb", ["-s", device, "shell", ...args], { encoding: "utf8", maxBuffer: 8 << 20 });
  const info = adb("dumpsys", "package", app);
  assert.equal(info.match(/\bversionName=(\S+)/)?.[1], version);
  assert.equal(info.match(/\bversionCode=(\d+)/)?.[1], build);
  assert.match(adb("dumpsys", "window"), /mCurrentFocus=.*com\.openbudget\.app\//);
  return execFileSync("adb", ["-s", device, "exec-out", "screencap", "-p"], { maxBuffer: 32 << 20 });
}

// The legacy envelope and a blank page both lack Nest's orange face and tail.
async function checkScreen(png, screen) {
  const sharp = require("sharp");
  const { data, info } = await sharp(png).removeAlpha().raw().toBuffer({ resolveWithObject: true });
  assert.ok(info.width < info.height && info.channels === 3, "Expected a portrait colour capture");
  const colours = new Set();
  let fur = 0;
  let tail = 0;
  for (let i = 0; i < data.length; i += 3) {
    const rgb = data.readUIntBE(i, 3);
    if (colours.size < 64) colours.add(rgb);
    // Allow a little colour conversion in native screenshot output.
    if (data[i] > 245 && Math.abs(data[i + 1] - 117) < 8 && Math.abs(data[i + 2] - 44) < 8) fur++;
    if (data[i] > 245 && Math.abs(data[i + 1] - 92) < 8 && Math.abs(data[i + 2] - 32) < 8) tail++;
  }
  assert.ok(colours.size >= 64, "Screen appears blank");
  if (screen === "welcome") assert.ok(fur > 32 && tail > 32, "Missing Nest on welcome screen");
}

async function main([action, out, platform, device, screen]) {
  checkBrand();
  if (action === "check") return;
  assert.ok(["capture", "export"].includes(action) && out, "See docs/store/media.md");
  assert.equal(run("git", "status", "--porcelain", "--untracked-files=no"), "", "Export from a clean release checkout");
  const revision = run("git", "rev-parse", "HEAD");
  const [version, build] = run("bash", "scripts/check-release-version.sh", "--format", "values").split(/\s+/);
  const dir = join(resolve(out), `${version}-${build}-${revision}`);
  mkdirSync(dir, { recursive: true });
  assert.ok(!realpathSync(dir).startsWith(realpathSync(".") + "/"), "Keep media outside the checkout");
  if (action === "export") return artwork(dir);
  assert.ok(["welcome", "plan", "goals", "reflect"].includes(screen) && device, "See docs/store/media.md");
  const png = deviceScreen(platform, device, version, build);
  await checkScreen(png, screen);
  writeFileSync(join(dir, `${platform}-${screen}.png`), png, { flag: "wx" });
}

main(process.argv.slice(2)).catch((error) => {
  console.error(error.message);
  process.exitCode = 1;
});
