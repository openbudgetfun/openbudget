// Two people with budgets, for trying widgets against a server on this
// computer. See docs/widgets.md.
//
//   node tools/widgets/people.mjs [--url http://127.0.0.1:3100] [--state <file>]
//
// Start the server with a disposable database, and with sign-up codes sent
// here: OPENBUDGET_SMTP_URL=smtp://127.0.0.1:2525. Ada keeps her budget in
// pounds and Bo in euros. How to sign in as them is written to the state file.

import { writeFileSync } from "node:fs";
import { createServer } from "node:net";
import { tmpdir } from "node:os";
import { join as path } from "node:path";
import { pathToFileURL } from "node:url";

const args = process.argv.slice(2);
export const option = (name, fallback) => {
  const index = args.indexOf(`--${name}`);
  return index === -1 ? fallback : args[index + 1];
};
export const url = option("url", "http://127.0.0.1:3100");
export const state = option("state", path(tmpdir(), "openbudget-widget-people.json"));
if (!["127.0.0.1", "localhost", "[::1]"].includes(new URL(url).hostname)) {
  console.error("This makes and changes budgets, so it only talks to a server on this computer.");
  process.exit(2);
}

const DAY = 86_400_000;
const now = new Date();
const daysAgo = (days) => new Date(Date.now() - days * DAY).toISOString().slice(0, 10);

/** The month `back` months ago, as the API writes it: 202612. */
export function month(back = 0) {
  const start = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() - back, 1));
  return start.getUTCFullYear() * 100 + start.getUTCMonth() + 1;
}

/** Calls one endpoint, such as `budget/getMonth`. */
export async function call(endpoint, body, token) {
  const headers = { "content-type": "application/json", accept: "application/json" };
  if (token) headers.authorization = `Bearer ${token}`;
  const answer = await fetch(`${url}/${endpoint}`, {
    method: "POST",
    headers,
    body: JSON.stringify(body),
  });
  const text = await answer.text();
  if (!answer.ok) throw new Error(`${endpoint}: ${answer.status} ${text}`);
  return text ? JSON.parse(text) : null;
}

export async function signIn(person) {
  const { email, password } = person;
  return (await call("emailIdp/login", { email, password })).token;
}

/** Takes the server's mail and hands over each letter. */
function mailbox(port) {
  const letters = [];
  const server = createServer((socket) => {
    let letter = null;
    let rest = "";
    // The server may keep the line open, which must not keep this running.
    socket.unref();
    const say = (line) => socket.write(`${line}\r\n`);
    say("220 widgets");
    socket.on("error", () => {});
    socket.on("data", (data) => {
      const lines = (rest + data).split("\r\n");
      rest = lines.pop();
      for (const line of lines) {
        if (letter && line !== ".") {
          letter.push(line);
        } else if (letter) {
          letters.push(letter.join("\n"));
          letter = null;
          say("250 ok");
        } else if (/^EHLO/i.test(line)) {
          say("250-widgets");
          say("250 8BITMIME");
        } else if (/^DATA/i.test(line)) {
          letter = [];
          say("354 go on");
        } else if (/^QUIT/i.test(line)) {
          say("221 bye");
          socket.end();
        } else {
          say("250 ok");
        }
      }
    });
  });
  return new Promise((resolve, reject) => {
    server.once("error", reject);
    server.listen(port, "127.0.0.1", () => resolve({ letters, close: () => server.close() }));
  });
}

async function signUp(mail, email, password) {
  const accountRequestId = await call("emailIdp/startRegistration", { email });
  let letter;
  for (let tries = 0; !letter && tries < 50; tries++) {
    await new Promise((resolve) => setTimeout(resolve, 100));
    letter = mail.letters.findLast((text) => text.includes(email));
  }
  if (!letter) throw new Error("No code came. Is OPENBUDGET_SMTP_URL smtp://127.0.0.1:2525?");
  const registrationToken = await call("emailIdp/verifyRegistrationCode", {
    accountRequestId,
    verificationCode: letter.match(/\b(\d{6})\b/)[1],
  });
  return (await call("emailIdp/finishRegistration", { registrationToken, password })).token;
}

/** Fills a budget with four months of ordinary spending. */
async function budget(token, name, currency) {
  const { id: entityId } = await call("entity/create", {
    name,
    kind: "individual",
    countryCode: "GB",
    baseCurrencyCode: currency,
    timeZone: "Europe/London",
  }, token);

  const accounts = {};
  for (
    const [account, kind, openingBalanceMinor] of [
      ["Current", "checking", 240_000],
      ["Card", "creditCard", 0],
      ["Rainy day", "savings", 150_000],
    ]
  ) {
    const made = await call("account/create", {
      entityId,
      name: account,
      kind,
      currencyCode: currency,
      onBudget: true,
      openingBalanceMinor,
      openingDate: daysAgo(120),
    }, token);
    accounts[account] = made.id;
  }

  const allocated = {
    Home: { Rent: 95_000, Groceries: 32_000, Bills: 14_000 },
    Fun: { "Eating out": 9_000, Holiday: 12_000 },
    Later: { "Emergency fund": 10_000 },
  };
  const envelopes = {};
  const allocations = [];
  for (const [group, names] of Object.entries(allocated)) {
    const { id: categoryId } = await call("category/create", { entityId, name: group }, token);
    for (const [envelope, allocatedMinor] of Object.entries(names)) {
      const made = await call("envelope/create", { entityId, categoryId, name: envelope }, token);
      envelopes[envelope] = made.id;
      allocations.push({ envelopeId: made.id, allocatedMinor });
    }
  }

  const everyMonth = [
    [1, 265_000, "Acme Ltd", null],
    [1, -95_000, "Landlord", "Rent"],
    [3, -6_240, "Corner shop", "Groceries"],
    [6, -4_310, "Tapas bar", "Eating out"],
    [9, -7_120, "Supermarket", "Groceries"],
    [12, -8_800, "Energy Co", "Bills"],
    [14, -5_230, "Pizza place", "Eating out"],
    [17, -9_105, "Supermarket", "Groceries"],
    [20, -3_780, "Corner shop", "Groceries"],
  ];
  for (let back = 3; back >= 0; back--) {
    await call("budget/setAllocations", { entityId, month: month(back), allocations }, token);
    for (const [day, amountMinor, payeeName, envelope] of everyMonth) {
      const date = new Date(Date.UTC(now.getUTCFullYear(), now.getUTCMonth() - back, day));
      if (date > now) continue;
      const input = {
        accountId: accounts[day % 2 ? "Current" : "Card"],
        date: date.toISOString().slice(0, 10),
        amountMinor,
        payeeName,
        description: payeeName,
        lines: [{ amountMinor, envelopeId: envelope && envelopes[envelope] }],
      };
      await call("transaction/create", { input }, token);
    }
  }
  await call("recurringTransaction/create", {
    accountId: accounts.Current,
    description: "Rent",
    amountMinor: -95_000,
    frequency: "monthly",
    nextDate: daysAgo(-10),
  }, token);
  return { entity: entityId, accounts, envelopes };
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const mail = await mailbox(Number(option("mail-port", "2525")));
  const people = {};
  for (const [name, title, currency] of [["ada", "Ada's home", "GBP"], ["bo", "Bo's home", "EUR"]]) {
    // A new address each time, so it can run again on the same database.
    const email = `${name}-${Date.now()}@example.test`;
    const password = `Local-only-${crypto.randomUUID()}`;
    const token = await signUp(mail, email, password);
    people[name] = { email, password, ...await budget(token, title, currency) };
    console.log(`${title}: ${email}`);
  }
  mail.close();
  writeFileSync(state, JSON.stringify(people, null, 2), { mode: 0o600 });
  console.log(`Written to ${state}`);
}
