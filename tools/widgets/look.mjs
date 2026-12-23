// Takes a picture of every widget in a file, on a dashboard filled with Ada's
// figures, and names the ones that do not fit their card.
//
//   node tools/widgets/people.mjs
//   node tools/widgets/look.mjs <widgets.json>... --shots <folder>
//     [--size phone|desktop] [--theme light|dark] [--only <part of a name>]
//
// A file is a list of {"name", "spec"}, as the live tests write to
// target/widgets-live/. With no file it is OpenBudget's own widgets. Needs
// Playwright, like browser.mjs. The widgets are deleted again at the end.

import { mkdirSync, readFileSync } from "node:fs";
import { chromium } from "playwright";
import { onlyHere } from "./here.mjs";
import { call, option, signIn, state, url } from "./people.mjs";

const size = option("size", "phone");
const theme = option("theme", "light");
const shots = option("shots", "target/widgets-look");
const only = option("only", "");
mkdirSync(shots, { recursive: true });
const { ada } = JSON.parse(readFileSync(state, "utf8"));
const token = await signIn(ada);
const phone = size === "phone";

const files = process.argv.slice(2).filter((arg, at, all) => arg.endsWith(".json") && all[at - 1] !== "--state");
let widgets = files.flatMap((file) => JSON.parse(readFileSync(file, "utf8")));
if (files.length === 0) {
  const { entries } = await call("gallery/list", {}, token);
  for (const { id } of entries.filter((entry) => !entry.publisher)) {
    const { widgets: [{ spec }] } = await call("gallery/get", { listingId: id }, token);
    widgets.push({ name: id.replace(/\W+/g, "-"), spec });
  }
}
widgets = widgets.filter(({ name }) => name.includes(only));

const browser = await chromium.launch();
const context = await browser.newContext({
  // Taller than a phone, so the tab bar covers none of a long widget.
  viewport: phone ? { width: 390, height: 1900 } : { width: 1440, height: 1200 },
  deviceScaleFactor: phone ? 2 : 1,
  hasTouch: phone,
  isMobile: phone,
  colorScheme: theme,
  locale: "en-GB",
  timezoneId: "Europe/London",
});
const problems = [];
await onlyHere(context, (address) => problems.push(`asked for ${address}`));
const page = await context.newPage();
page.on("pageerror", (error) => problems.push(String(error)));
page.on("console", (message) => {
  if (message.type() === "error") problems.push(message.text());
});
await page.goto(`${url}/login`);
await page.waitForLoadState("networkidle");
await page.locator("input[type=email]").fill(ada.email);
await page.locator("input[type=password]").fill(ada.password);
await page.getByRole("button", { name: /^sign in$/i }).first().click();
await page.waitForURL((at) => !at.pathname.endsWith("/login"));

/** What sticks out of a card, and words cut off inside it. */
const misfits = (card) => {
  const edge = card.getBoundingClientRect();
  const found = new Set();
  const words = document.createTreeWalker(card, NodeFilter.SHOW_TEXT);
  while (words.nextNode()) {
    const text = words.currentNode.textContent.trim();
    if (!text) continue;
    const range = document.createRange();
    range.selectNodeContents(words.currentNode);
    let clip = edge;
    // A list that scrolls sideways on purpose is not a misfit.
    let scrolls = false;
    for (let box = words.currentNode.parentElement; box && box !== card; box = box.parentElement) {
      const { overflowX } = getComputedStyle(box);
      if (overflowX === "auto" || overflowX === "scroll") scrolls = true;
      if (overflowX === "hidden") {
        const inner = box.getBoundingClientRect();
        if (inner.width > 1 && inner.right < clip.right) clip = inner;
      }
    }
    if (scrolls) continue;
    for (const line of range.getClientRects()) {
      if (line.width > 1 && (line.right > clip.right + 1 || line.left < edge.left - 1)) {
        found.add(text.slice(0, 60));
      }
    }
  }
  return [...found];
};

const dashboard = await call("dashboard/save", {
  entityId: ada.entity,
  title: `Look ${Date.now() % 1_000_000}`,
  items: [],
}, token);
let bad = 0;
for (const { name, spec } of widgets) {
  let saved;
  try {
    // One that asks which envelope it is for gets the first there is, and
    // the next question of the kind the next one.
    const { options, unanswered } = await call(
      "widget/getFigures",
      { entityId: ada.entity, spec, settings: {} },
      token,
    );
    const settings = {};
    const asked = {};
    for (const { name: setting, kind } of spec.settings ?? []) {
      if (!unanswered?.includes(setting)) continue;
      const at = asked[kind] ?? 0;
      settings[setting] = options[kind][at % options[kind].length].id;
      asked[kind] = at + 1;
    }
    saved = await call("widget/save", { entityId: ada.entity, spec, settings, request: "Look" }, token);
  } catch (error) {
    console.log(`REFUSED ${name}: ${error.message}`);
    bad += 1;
    continue;
  }
  await call("dashboard/save", {
    entityId: ada.entity,
    dashboardId: dashboard.id,
    title: dashboard.title,
    items: [{ widgetId: saved.id, width: "half" }],
  }, token);
  problems.length = 0;
  await page.goto(`${url}/budgets/${ada.entity}/more/dashboards?open=${dashboard.id}`);
  const card = page.getByTestId("widget-card").first();
  await card.getByTestId("widget-canvas").or(card.getByTestId("widget-instead")).first().waitFor();
  await page.waitForTimeout(500);
  const picture = `${name}-${size}-${theme}.png`;
  await card.screenshot({ path: `${shots}/${picture}` });
  const cut = await card.evaluate(misfits);
  const sideways = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
  if (sideways > 1) problems.push(`the page scrolls sideways by ${sideways} pixels`);
  const said = [...cut.map((text) => `does not fit: ${text}`), ...problems];
  if (said.length > 0) bad += 1;
  console.log(`${said.length > 0 ? "LOOK" : "ok  "} ${picture}${said.map((line) => `\n       ${line}`).join("")}`);
  await call("widget/delete", { widgetId: saved.id }, token);
}
await call("dashboard/delete", { dashboardId: dashboard.id }, token);
await browser.close();
console.log(`${widgets.length} widgets, ${bad} to look at, in ${shots}`);
