// Measures how long the API takes to answer the app's main reads and writes
// for one budget, against a running server and its PostgreSQL database.
//
//   PERF_TOKEN=<bearer token> node tools/perf/api_latency.mjs \
//     --url http://127.0.0.1:3100 --database "$DATABASE_URL" --budget <id>
//     [--month 202612] [--runs 40] [--only budget/getMonth,report/spending]
//
// Use a disposable local database, such as one filled by large_budget.sql:
// the measurement edits the budget. Each read is timed three ways:
//
// - unchanged: the budget is as it was at the last read,
// - after edit: one of its transactions changed just before every read,
// - first: the first time the server is asked, one sample.
//
// Writes are timed as the app sends them. Times are milliseconds. When the
// database has pg_stat_statements, `statements` is how many it ran for one
// request. Needs `psql` on the PATH. Results feed docs/performance.md.

import { execFileSync } from "node:child_process";

const args = process.argv.slice(2);
const option = (name, fallback) => {
  const index = args.indexOf(`--${name}`);
  return index === -1 ? fallback : args[index + 1];
};
const url = option("url");
const database = option("database");
const budget = option("budget");
const token = process.env.PERF_TOKEN;
if (!url || !database || !/^[0-9a-f-]{36}$/.test(budget ?? "") || !token) {
  console.error(
    "usage: PERF_TOKEN=... node tools/perf/api_latency.mjs --url <server> --database <postgres url> --budget <id>",
  );
  process.exit(2);
}
if (!["127.0.0.1", "localhost", "[::1]"].includes(new URL(url).hostname)) {
  console.error("This edits the budget it measures, so it only talks to a server on this computer.");
  process.exit(2);
}
const month = Number(option("month", "202612"));
const runs = Number(option("runs", "40"));
const only = option("only", null)?.split(",");

const sql = (statement) => execFileSync("psql", [database, "-Atc", statement], { encoding: "utf8" }).trim();
const counts = sql("SELECT count(*) FROM pg_extension WHERE extname = 'pg_stat_statements'") === "1";
const [account] = sql(`SELECT id FROM account WHERE entity_id = '${budget}' ORDER BY sort_order LIMIT 1`).split("\n");
const [from, to] = sql(`SELECT id FROM envelope WHERE entity_id = '${budget}' ORDER BY sort_order, id LIMIT 2`).split(
  "\n",
);
const edited = sql(
  `SELECT id FROM "transaction" WHERE entity_id = '${budget}' AND kind = 'standard' ORDER BY date DESC, id LIMIT 1`,
);
const edit = () =>
  sql(`UPDATE transaction_line SET base_amount_minor = base_amount_minor - 1 WHERE transaction_id = '${edited}'`);

async function call(path, body) {
  const began = performance.now();
  const response = await fetch(`${url}/${path}`, {
    method: "POST",
    headers: { "content-type": "application/json", accept: "application/json", authorization: `Bearer ${token}` },
    body: JSON.stringify(body),
  });
  const text = await response.text();
  const ms = performance.now() - began;
  if (!response.ok) throw new Error(`${path}: ${response.status} ${text.slice(0, 200)}`);
  return { ms, text };
}

const at = (samples, share) => samples[Math.min(samples.length - 1, Math.floor(samples.length * share))];

/** Times `runs` calls, each after `before`, and counts their statements. */
async function time(path, body, before = () => {}, after = () => {}) {
  for (let warm = 0; warm < 4; warm++) {
    before();
    after(await call(path, body()));
  }
  if (counts) sql("SELECT pg_stat_statements_reset()");
  const samples = [];
  for (let run = 0; run < runs; run++) {
    before();
    const reply = await call(path, body());
    after(reply);
    samples.push(reply.ms);
  }
  let statements;
  if (counts) {
    const ran = sql(`SELECT coalesce(sum(calls), 0) FROM pg_stat_statements s JOIN pg_database d ON d.oid = s.dbid
      WHERE d.datname = current_database() AND toplevel AND query NOT ILIKE '%pg_stat_statements%'
      AND query NOT LIKE 'UPDATE transaction_line SET base_amount_minor = base_amount_minor -%'`);
    statements = Math.round((Number(ran) / runs) * 10) / 10;
  }
  samples.sort((a, b) => a - b);
  return { p50: Number(at(samples, 0.5).toFixed(2)), p95: Number(at(samples, 0.95).toFixed(2)), statements };
}

const entity = { entityId: budget };
const year = { ...entity, fromMonth: month - (month % 100) + 1, toMonth: month };
const reads = {
  "entity/listSummaries": {},
  "budget/open": { ...entity, month },
  "budget/getMonth": { ...entity, month },
  "account/list": entity,
  "transaction/list": { query: { ...entity, limit: 50 } },
  "transaction/list (one account)": { query: { ...entity, accountId: account, limit: 50 } },
  "transaction/list (search)": { query: { ...entity, search: "tesco", limit: 50 } },
  "report/spending": { ...year, grouping: "category", byMonth: false },
  "report/monthSummaries": year,
  "report/ageOfMoney": entity,
  "report/netWorth": {},
  "report/netWorthHistory": {
    fromDate: "2026-01-01T00:00:00.000Z",
    toDate: "2026-12-20T00:00:00.000Z",
    granularity: "month",
  },
  "ledger/trialBalance": { ...entity, asOf: "2026-12-20T00:00:00.000Z" },
  "ledger/listJournals": entity,
  "entity/changes": entity,
};
const created = [];
const day = `${Math.floor(month / 100)}-${String(month % 100).padStart(2, "0")}-01T00:00:00.000Z`;
let step = 0;
const writes = {
  "budget/setAllocations": () => ({
    ...entity,
    month,
    allocations: [{ envelopeId: from, allocatedMinor: 10_000 + step++ }],
  }),
  "budget/moveMoney": () => ({ ...entity, month, fromEnvelopeId: from, toEnvelopeId: to, amountMinor: 1 }),
  "transaction/create": () => ({
    input: {
      accountId: account,
      date: day,
      amountMinor: -(1000 + step++),
      description: "Measured",
      status: "uncleared",
      lines: [{ envelopeId: from, amountMinor: -(1000 + step - 1) }],
    },
  }),
  "transaction/delete": () => ({ transactionId: created.pop() }),
};

const wanted = (name) => !only || only.includes(name);
const rows = [];
for (const [name, body] of Object.entries(reads).filter(([name]) => wanted(name))) {
  const path = name.split(" ")[0];
  let first;
  try {
    first = (await call(path, body)).ms;
  } catch (error) {
    // An older server may not know the call.
    console.error(error.message);
    continue;
  }
  const unchanged = await time(path, () => body);
  const changed = await time(path, () => body, edit);
  rows.push({
    call: name,
    first: Number(first.toFixed(1)),
    "unchanged p50": unchanged.p50,
    "unchanged p95": unchanged.p95,
    statements: unchanged.statements,
    "after edit p50": changed.p50,
    "after edit p95": changed.p95,
    "statements ": changed.statements,
  });
}
console.table(rows);

const written = [];
for (const [name, body] of Object.entries(writes).filter(([name]) => wanted(name))) {
  const keep = (reply) => {
    if (name !== "transaction/create") return;
    const made = JSON.parse(reply.text);
    created.push(made.transaction?.id ?? made.id);
  };
  written.push({ call: name, ...(await time(name, body, undefined, keep)) });
}
if (written.length > 0) console.table(written);
