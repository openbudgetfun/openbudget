// Uses widgets the way two people do, in Chromium, against a server on this
// computer: describe one, press its buttons, change it, keep it, browse the
// gallery, keep one from the Money guide, share it, and have someone else add
// it to a budget in another currency.
//
//   node tools/widgets/people.mjs
//   node tools/widgets/browser.mjs [--size phone|desktop] [--theme light|dark]
//     [--shots <folder>]
//
// The AI's answers are written here, so no model is asked. Everything else is
// the real server. It moves money in the two budgets people.mjs made, and
// fails on any console error, failed request or page that scrolls sideways.
// Needs Playwright (`npx playwright install chromium`).

import { mkdirSync, readFileSync } from "node:fs";
import { chromium } from "playwright";
import { onlyHere } from "./here.mjs";
import { call, month, option, signIn, state, url } from "./people.mjs";

const size = option("size", "phone");
const theme = option("theme", "light");
const shots = option("shots");
if (shots) mkdirSync(shots, { recursive: true });
const { ada, bo } = JSON.parse(readFileSync(state, "utf8"));
const token = await signIn(ada);

const phone = size === "phone";
const browser = await chromium.launch();
const problems = new Set();
async function context() {
  const made = await browser.newContext({
    viewport: phone ? { width: 390, height: 844 } : { width: 1440, height: 900 },
    hasTouch: phone,
    isMobile: phone,
    colorScheme: theme,
    locale: "en-GB",
    timezoneId: "Europe/London",
  });
  await onlyHere(made, (address) => problems.add(`asked for ${address}`));
  return made;
}

let taken = 0;
let failed = false;

async function open(person, name) {
  const page = await (await context()).newPage();
  page.setDefaultTimeout(15_000);
  page.on("console", (message) => {
    if (["error", "warning"].includes(message.type())) problems.add(`${name}: ${message.text()}`);
  });
  page.on("pageerror", (error) => problems.add(`${name}: ${error}`));
  page.on("response", (answer) => {
    if (answer.status() >= 400) problems.add(`${name}: ${answer.status()} ${answer.url()}`);
  });
  return {
    page,
    id: (id) => page.getByTestId(id),
    button: (label) => page.getByRole("button", { name: label }),
    /** Types key by key, since setting a box at once hides one that forgets. */
    async type(box, words) {
      await box.click();
      await box.pressSequentially(words, { delay: 15 });
      if ((await box.inputValue()) !== words) throw new Error(`the box shows "${await box.inputValue()}"`);
    },
    card: (title) => page.getByTestId("widget-card").filter({ hasText: title }).first(),
    go: (screen) => page.goto(`${url}/budgets/${person.entity}/${screen}`),
    /** Checks that the page fits, and keeps a picture of it. */
    async look(what) {
      await page.waitForTimeout(350);
      const picture = `${size}-${theme}-${String(++taken).padStart(2, "0")}-${what}.png`;
      if (shots) await page.screenshot({ path: `${shots}/${picture}` });
      const over = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
      if (over > 1) throw new Error(`${what} scrolls sideways by ${over} pixels`);
    },
    async signIn() {
      await page.goto(`${url}/login`);
      await page.waitForLoadState("networkidle");
      await page.locator("input[type=email]").fill(person.email);
      await page.locator("input[type=password]").fill(person.password);
      await page.getByRole("button", { name: /^sign in$/i }).first().click();
      await page.waitForURL((at) => !at.pathname.endsWith("/login"));
    },
  };
}

async function step(name, body) {
  if (failed) return;
  const started = Date.now();
  try {
    await body();
    console.log(`ok   ${name} (${Date.now() - started} ms)`);
  } catch (error) {
    failed = true;
    console.log(`FAIL ${name}: ${error}`);
    if (shots) await me.page.screenshot({ path: `${shots}/${size}-${theme}-FAIL.png` });
  }
}

/** What is left in Ada's envelopes this month, by name. */
async function left() {
  const { envelopes } = await call("budget/getMonth", { entityId: ada.entity, month: month() }, token);
  return Object.fromEntries(envelopes.map((row) => [row.envelope.name, row.availableMinor]));
}

/** A widget as an AI writes one: it moves money between two envelopes. */
function widget(title, { chart = false, asks = false } = {}) {
  const lines = [
    "<Var name=\"from\" value={null} />",
    "<Var name=\"to\" value={null} />",
    "<Var name=\"amount\" value={20} />",
    "",
    "<Select bind=\"from\" label=\"Take it from\" placeholder=\"Choose an envelope\" options={pluck(pots, \"id\")} labels={pluck(pots, \"name\")} />",
    "<Select bind=\"to\" label=\"Give it to\" placeholder=\"Choose an envelope\" options={pluck(pots, \"id\")} labels={pluck(pots, \"name\")} />",
    "<Slider bind=\"amount\" min={5} max={200} step={5} label=\"How much\" format=\"money\" />",
    "<Button action=\"move_money\" value={{from: from, to: to, amount: amount}}>Move {money(amount)}</Button>",
  ];
  if (asks) {
    lines.push(
      "<Button action=\"ask\" value=\"Which envelope can spare some money?\" variant=\"secondary\">Ask the guide</Button>",
    );
  }
  if (chart) {
    lines.push(
      "<Show when={len(pots) > 0}>",
      "<Chart type=\"bar\" labels={pluck(pots, \"name\")} values={pluck(pots, \"available\")} title=\"Left in each envelope\" format=\"money\" height={160} />",
      "</Show>",
    );
  }
  return {
    spec: {
      title,
      summary: "Moves money between two envelopes you pick.",
      source: lines.join("\n"),
      queries: { pots: { from: "envelopes" } },
      settings: [],
    },
    permissions: { reads: ["envelopes"], edits: ["move_money"], opens: false, asks },
  };
}

const me = await open(ada, "Ada");
const { page, id, button } = me;

// The gallery refuses a second copy of the same widget, so each run has its own.
const compare = `Move and compare ${Date.now() % 1_000_000}`;
const answers = [widget("Move some money", { asks: true }), widget(compare, { chart: true })];
await page.route("**/widget/compose", async (route) => {
  const made = answers.shift();
  const figures = await call("widget/getFigures", { entityId: ada.entity, spec: made.spec, settings: {} }, token);
  await route.fulfill({ json: { made: { ...made, figures }, cannot: null } });
});
await page.route("**/agent/chat", (route) => {
  const made = widget("Top up an envelope", { asks: true });
  const view = {
    version: 1,
    dataset: "widget",
    source: { type: "budget_widget", entityId: ada.entity },
    ...made,
    textFallback: made.spec.summary,
    documentTrust: "model",
  };
  const text = "Here is a widget that moves money between two envelopes.";
  return route.fulfill({
    json: [
      { kind: "toolCall", conversationId: "c1", toolName: "make_widget" },
      {
        kind: "textDelta",
        conversationId: "c1",
        text,
        viewsJson: JSON.stringify([view]),
        citations: [],
        touchesTaxOrInvestment: false,
      },
      { kind: "done", conversationId: "c1" },
    ],
  });
});

await step("sign in", me.signIn);

await step("describe a widget", async () => {
  await me.go("more/widget");
  await me.type(page.getByRole("textbox").first(), "Move money between two envelopes with a slider");
  await id("widget-ask").click();
  await id("widget-canvas").waitFor();
  await me.look("made");
});

await step("press its button, say no, then yes", async () => {
  const before = await left();
  const canvas = id("widget-canvas");
  await canvas.getByLabel("Take it from").selectOption({ label: "Emergency fund" });
  await canvas.getByLabel("Give it to").selectOption({ label: "Eating out" });
  await button(/^Move £20/).click();
  await id("widget-confirm-yes").waitFor();
  await me.look("confirm");
  await id("widget-confirm-no").click();
  await id("widget-confirm-yes").waitFor({ state: "detached" });
  if (JSON.stringify(await left()) !== JSON.stringify(before)) throw new Error("no changed the budget");

  await button(/^Move £20/).click();
  await id("widget-confirm-yes").click();
  await id("widget-notice").waitFor();
  await me.look("moved");
  const after = await left();
  const moved = [before["Emergency fund"] - after["Emergency fund"], after["Eating out"] - before["Eating out"]];
  if (moved.join() !== "2000,2000") throw new Error(`moved ${moved}`);
  // It starts again, ready for another.
  for (const label of ["Take it from", "Give it to"]) {
    if (await canvas.getByLabel(label).inputValue()) throw new Error(`${label} kept its choice`);
  }
});

await step("change it, undo, redo and keep it", async () => {
  await me.type(page.getByRole("textbox").last(), "Add a chart");
  await id("widget-ask").click();
  await page.getByText(compare).first().waitFor();
  if (await page.getByRole("textbox").last().inputValue()) throw new Error("the box kept its words");
  await me.look("changed");
  await button("Undo").click();
  await page.getByText("Move some money").first().waitFor();
  await button("Redo").click();
  await page.getByText(compare).first().waitFor();
  await id("widget-save").click();
  await page.waitForURL(/more\/dashboards/);
  await me.card(compare).waitFor();
  await me.look("kept");
});

await step("add widgets from the gallery", async () => {
  // Tab moves from card to card, never into the controls a card's picture draws.
  await me.go("more/gallery");
  await id("gallery-card").first().waitFor();
  for (let press = 0; press < 16; press++) {
    await page.keyboard.press("Tab");
    const inside = await page.evaluate(
      () => (document.activeElement?.closest("[data-testid=\"gallery-look-widget\"]")
        ? document.activeElement.outerHTML.slice(0, 400)
        : null),
    );
    if (inside) throw new Error("Tab reached a control inside a card's picture: " + inside);
  }
  for (const title of ["Plan the month", "Where it went", "Left for each day"]) {
    await me.go("more/gallery");
    await id("gallery-card").filter({ hasText: title }).first().click();
    await id("widget-canvas").waitFor();
    await me.look(title.toLowerCase().replaceAll(" ", "-"));
    await id("gallery-add").click();
    await id("gallery-add").waitFor({ state: "detached" });
  }
  await me.go("more/dashboards");
  await me.card("Left for each day").waitFor();
  await me.look("dashboard");
});

await step("keep a widget from the Money guide", async () => {
  await me.go("assistant");
  const box = page.getByLabel("Message Money Guide");
  await me.type(box, "Give me something to move money with");
  await button("Send").click();
  await id("widget-canvas").waitFor();
  await me.look("guide");
  // A question from a widget is typed for the person, never sent for them.
  await button("Ask the guide").click();
  await page.waitForTimeout(300);
  if (!(await box.inputValue()).startsWith("Which envelope")) throw new Error("the question was not typed");
  await id("guide-widget-keep").click();
  await page.getByText(/^Kept on/).waitFor();
  await me.look("guide-kept");
});

const share = async (title) => {
  await me.go("more/dashboards");
  await me.card(title).getByRole("button", { name: /options/i }).first().click();
  await button(/^Share this widget/).click();
};

await step("a widget that writes to the guide cannot be shared", async () => {
  await share("Top up an envelope");
  await page.getByText(/cannot write to an AI/).waitFor();
  await me.look("share-refused");
});

await step("share a widget", async () => {
  await share(compare);
  await me.type(page.getByLabel("Name to share under"), "Ada");
  await me.look("share");
  await id("gallery-share-go").click();
  await button("Done").click();
  await me.go("more/gallery");
  await button("Shared by you").click();
  await button(`Take back ${compare}`).waitFor();
  await me.look("shared-by-you");
});

await step("someone else adds it and uses it in euros", async () => {
  const other = await open(bo, "Bo");
  await other.signIn();
  await other.go("more/gallery");
  await other.type(other.page.getByRole("textbox").first(), compare);
  await other.button("Search").click();
  await other.id("gallery-card").filter({ hasText: compare }).first().click();
  await other.id("widget-canvas").waitFor();
  await other.look("bo-looks");
  await other.id("gallery-add").click();
  await other.id("gallery-add").waitFor({ state: "detached" });
  await other.go("more/dashboards");
  const card = other.card(compare);
  await card.getByLabel("Take it from").selectOption({ label: "Holiday" });
  await card.getByLabel("Give it to").selectOption({ label: "Groceries" });
  await card.getByRole("button", { name: /^Move €20/ }).click();
  await other.look("bo-confirms");
  await other.id("widget-confirm-yes").click();
  await other.id("widget-notice").waitFor();
  await other.look("bo-moved");
});

// Take it back, so a later run starts from the same gallery.
await step("take it back", async () => {
  await button(`Take back ${compare}`).click();
  await id("gallery-withdraw-yes").click();
  await button(`Take back ${compare}`).waitFor({ state: "detached" });
});

for (const problem of problems) console.log(`FAIL ${problem}`);
await browser.close();
process.exit(failed || problems.size ? 1 : 0);
