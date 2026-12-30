# Connect an external agent over MCP

OpenBudget exposes a [Model Context Protocol](https://modelcontextprotocol.io)
server at `POST /mcp` on the app's own server, `openbudget_kit`
(`https://openbudget.fun/mcp` in production). Claude, ChatGPT, Gemini,
Grok, Meta's Muse, Claude Code, Codex and any other MCP client can read and,
if the person allows it, change their budgets through it. Per-app setup is in
[integrations/README.md](../integrations/README.md); the research behind it is
in [ai-integrations.md](ai-integrations.md).

> The agent's answers are guidance, not regulated financial or tax advice.

### How it is served

The single unified `openbudget_kit` binary serves **everything natively in Rust**
using LeptosKit (`leptoskit_mcp`, `leptoskit_idp`, `leptoskit_auth`,
`leptoskit_db`, and `leptoskit_agent_ui`) with **zero external proxy hops**:

- `POST /mcp` and `/.well-known/mcp-connect.json` run via `leptoskit_mcp` backed
  directly in-process by `openbudget_kit_backend::mcp::NativeGateway`;
- `/oauth/*` and `/.well-known/oauth-*` run directly via `leptoskit_idp`
  (including PKCE S256, dynamic client registration, client metadata documents,
  and Google Gemini non-rotating refresh compatibility);
- Personal access tokens (`obk_...`) and OAuth access tokens verify directly
  against `openbudget-db` with 60-second debounced `last_used_at` updates;
- Saved interactive views (`/views/<id>` and `/api/views/v1/{id}/render`) read
  `agent_view` straight from `openbudget-db`.

The tool, prompt, and resource list lives in
`openbudget_kit_backend/src/mcp/catalog.json`, and
`python3 scripts/generate-integrations.py` keeps `integrations/openbudget/` in
sync (verified with `--check` in CI).

| Server variable                  | Default                  | Purpose                                                                      |
| -------------------------------- | ------------------------ | ---------------------------------------------------------------------------- |
| `DATABASE_URL`                   | `sqlite://openbudget.db` | Postgres (`postgres://...`) or SQLite (`sqlite://...`) connection string.    |
| `OPENBUDGET_PUBLIC_ORIGIN`       | `http://<site_addr>`     | Public origin for OAuth issuer, `/mcp`, and saved `/views/<id>` links.       |
| `OPENBUDGET_SIGNING_KEY`         | dev default              | Secret key used by `leptoskit_auth`, `leptoskit_idp`, and blob capabilities. |
| `OPENBUDGET_MCP_PUBLIC_URL`      | `<origin>/mcp`           | The exact `/mcp` URL people paste into an AI app.                            |
| `OPENBUDGET_MCP_ALLOWED_ORIGINS` | none                     | Comma-separated browser origins allowed to call `/mcp`.                      |
| `TINFOIL_API_KEY`                | none                     | Enclave provider key for privacy mode; without it `/private-ai/*` refuses.   |

## Access levels

Every connection has one of three levels, and each includes the ones before:

| Level     | Scope                | What it allows                                                                     |
| --------- | -------------------- | ---------------------------------------------------------------------------------- |
| `read`    | `openbudget.read`    | Read budgets, accounts, transactions, spending cuts, goals, schedules and reports. |
| `propose` | `openbudget.propose` | Also create proposals (including spending-cut targets) reviewed in OpenBudget.     |
| `write`   | `openbudget.write`   | Also change data directly: transactions, accounts, envelopes, money, targets.      |

A connection only lists the tools its level allows, so a model never plans a
change it cannot make. Calling a known tool above the level returns a tool
error; for an OAuth connection the error carries
`_meta["mcp/www_authenticate"]` with `insufficient_scope`, so ChatGPT can ask
the person to connect again at a higher level. Every tool is listed with its
level in [integrations/openbudget/TOOLS.md](../integrations/openbudget/TOOLS.md).

## Monthly spending cuts & tandem email cross-check

OpenBudget **never** connects to Gmail or reads your email. Instead, connecting
an email-enabled AI app (**Claude**, **ChatGPT**, or **Gemini**) over MCP lets
the two work in tandem:

1. Run the `cut_spending` prompt or call `review_spending_cuts`.
2. OpenBudget returns your "Saved from spending" progress vs baseline,
   already-reduced envelopes and merchants, recurring charges (with
   price-increase flags), possible duplicate or overlapping charges, frequent
   habit spending, enjoy-aware trims, and clean `emailSearchTerms` +
   `suggestedEmailQueries`, plus an interactive MCP Apps chart view.
3. Your AI app searches your email on your side using those merchant terms and
   dates to surface renewal reminders, price hikes, and duplicate billing.
4. Save a target with `propose_set_spending_cut_target` (`propose` level) or
   `set_spending_cut_target` (`write` level).

See [spending-cuts.md](spending-cuts.md) for full details.

## Sign in with OAuth 2.1 (`leptoskit_idp`)

AI apps that host connectors (claude.ai, ChatGPT, Gemini, Grok, Muse) and
clients such as Claude Code sign in with OAuth 2.1:

1. The first unauthenticated request gets `401` with
   `WWW-Authenticate: Bearer resource_metadata=".../.well-known/oauth-protected-resource/mcp"`.
2. The client discovers protected resource metadata (RFC 9728) and
   authorization server metadata at `/.well-known/oauth-authorization-server`
   (RFC 8414).
3. It identifies itself with a client ID metadata document (Claude, ChatGPT) or
   registers dynamically at `POST /oauth/register` (RFC 7591, Gemini).
4. `GET /oauth/authorize` enforces PKCE `S256` and RFC 8707 `resource`. A
   browser that is not signed in to the server goes through `/oauth/continue`,
   which only accepts an authorization request and sends it on to
   `/connect?request=<handle>`. The handle is signed, expires after ten
   minutes and carries no account. The `/connect` page signs the person in,
   shows the app, the site that vouches for its name when it has one
   (`clientSite`), and its redirect host (`agentOAuth/describeRequest`), and
   lets them pick an access level (`agentOAuth/approveRequest` or
   `agentOAuth/denyRequest`). The level must be one the app asked for: an app
   that asks for no `openbudget.*` scope is offered `read` or `propose`.
5. `POST /oauth/token` issues access and refresh tokens (supporting both
   rotating public-client refresh tokens and Google's non-rotating refresh
   tokens). `POST /oauth/revoke` revokes grants cleanly.

`approveRequest` also takes `entityIds`, a list of budget IDs the person can
see; the app's connect screen does not offer it yet. The choice is stored
before the grant is decided. A connection given a list reaches only those
budgets: they are the only ones `list_entities` shows, and the membership
checks that every tool call and resource read goes through, including the
writes they make in process, refuse the others. A connection approved without
a list reaches every budget the person belongs to, approving again without a
list keeps the list chosen earlier, and a connection with no stored choice
reaches nothing. Membership is checked again on every call, so leaving a
budget ends an app's access to it straight away.

Approving a lower level than an app already holds disconnects it first: its
earlier access and refresh tokens stop, and the new grant holds only the new
level. Signing out everywhere, resetting the password and an Apple
account-deleted notice also disconnect every AI app and revoke every personal
access token; signing one device out does not. A personal access token stops
working when its account is disabled.

People see and disconnect connected AI apps under **Your AI**, where each app
is a letter they can tear up (`POST /agentOAuth/listConnections` and
`POST /agentOAuth/disconnect`). Both answer `NotFound` for an app that is not
connected. Disconnecting revokes the app's tokens, so the next MCP call is
refused.

`lastUsedAt` in that list is when the app last called a tool, got a prompt or
read a budget resource, recorded at most once a minute. It is empty until the
first such call: signing in, renewing tokens and listing the tools do not
count. Disconnecting an app clears it. For a personal access token it is the
last request of any kind.

Each suggestion an app makes keeps the connection's id (`connectionId`) and the
app's name at the time (`appName`). Suggestions from OpenBudget's own Money
guide have neither. An app chooses its own name when it registers, so the name
says what the app calls itself, not who made it.

Two optional settings tune the sign-in. Each stops the server from starting
when its value is malformed, rather than falling back to a default:

| Setting                               | Purpose                                                                                                                                  |
| ------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| `OPENBUDGET_AGENT_OAUTH_APP_SCHEMES`  | Comma-separated extra custom URL schemes desktop apps may redirect to (lowercase; `http`, `javascript`, `data` and similar are refused). |
| `OPENBUDGET_OAUTH_TRUSTED_PROXY_HOPS` | Number of `X-Forwarded-For` entries your proxies append, from `0` to `10` (see Limits).                                                  |

## Protocol versions

The server is stateless and speaks two eras of MCP on the same URL:

- `2026-07-28`: no `initialize`; each request carries its version in
  `params._meta["io.modelcontextprotocol/protocolVersion"]` and the
  `MCP-Protocol-Version`, `Mcp-Method` and `Mcp-Name` headers.
  `server/discover` returns the capabilities and instructions.
- `2025-11-25`, `2025-06-18`, `2025-03-26` and `2024-11-05`: `initialize`
  negotiates the version as before.

The catalog defines 77 tools, 7 prompts (`money_guide`, `monthly_check_in`,
`cut_spending`, `record_spending`, `tidy_transactions`, `debt_overview`,
`tax_year_check`) and 64 embedded resources: the Money guide rules
(`openbudget://guide/rules`), the never-suggest list and every knowledge card
(`openbudget://knowledge/{id}`). A resource template adds a brief for each
budget (`openbudget://budgets/{entityId}/brief`). The server adds three tools of
its own: `get_view_guide`, `get_widget_guide` and `agent_ui_render`, which only
widgets see.

A tool's answer carries its data twice, as `structuredContent` and as the same
JSON in a text block, because some AI apps read only one of them. A refused or
failed tool call is a result with `isError` that says what to change; a server
fault says only to try again.

## Create a personal access token

1. Open OpenBudget, go to **Your AI** and choose **another app**.
2. Choose **Create an access token**, give it a name such as `Claude Code`,
   and choose what it can do.
3. Copy the `obk_...` token immediately. It is shown once and cannot be
   recovered; the server stores only its SHA-256 hash.

A user may hold ten unrevoked tokens at once. Revoking is immediate and
idempotent; a revoked token is rejected on its next request. The token list
shows each token's name, its first 12 characters, when it was created, when it
was last used, and whether it was revoked. It never shows the token or its
hash.

## Connect a client

Clients that support OAuth need only the URL; they open OpenBudget's connect
screen to sign in. For Claude Code:

```sh
claude mcp add --transport http openbudget https://openbudget.fun/mcp
```

With a personal access token instead, Claude Code:

```sh
claude mcp add --transport http openbudget https://your-openbudget-server.example/mcp \
  --header "Authorization: Bearer obk_your_token"
```

Other clients that accept a streamable HTTP server with headers:

```json
{
  "mcpServers": {
    "openbudget": {
      "type": "http",
      "url": "https://your-openbudget-server.example/mcp",
      "headers": {
        "Authorization": "Bearer obk_your_token"
      }
    }
  }
}
```

The server answers with JSON, not an SSE stream. It requires `POST`; `GET` and
`DELETE` return `405 Method Not Allowed`. A missing, invalid or revoked token
gets `401 Unauthorized` with a `WWW-Authenticate: Bearer` challenge.

### Browser origins

Command-line clients send no `Origin` header and are always allowed. A browser
client must send an `Origin` that appears in the comma-separated
`OPENBUDGET_MCP_ALLOWED_ORIGINS` variable of the app server:

```sh
OPENBUDGET_MCP_ALLOWED_ORIGINS=https://app.example.com,https://staging-app.example.com
```

If no origins are configured, every request that carries an `Origin` is
rejected with `403 Forbidden`.

## Tools

[integrations/openbudget/TOOLS.md](../integrations/openbudget/TOOLS.md) lists
every tool, its title and the level it needs. Every tool carries MCP
annotations (`readOnlyHint`, `destructiveHint`, `idempotentHint`,
`openWorldHint: false`) and OAuth `securitySchemes`, and its result includes
`structuredContent`.

### Amounts

Amounts are integer minor units, in fields that end in `Minor`. Beside each one
is the same amount ready to read, with its currency: `balanceMinor: 1250` comes
with `balanceDisplay: "12.50 GBP"`. The server writes it with `openbudget-money`,
because a model that is given only `1250` sometimes reads it as 125 or 1,250.
An answer can be changed and sent back with these fields in it: tools ignore
them.

### Deletes take two calls

`delete_transaction`, `delete_envelope`, `delete_envelope_goal` and
`delete_recurring` change nothing the first time. So do `set_spending_cut_target`
and `apply_proposal` when they would replace the starting figure savings are
measured from, because OpenBudget does not keep the earlier one.

1. The first call answers `confirmationNeeded: true`, everything that would go in
   `willGo`, and a `confirmationCode`. The server runs the real delete and takes
   it back, so a delete that would be refused is refused here too.
2. The same call with that `confirmationCode` deletes.

A code lasts 10 minutes and works once. It holds for one person, one connection,
one tool and the exact records that were shown. If any of them changed, nothing
is deleted and the answer shows them again with a new code and `codeRefused`.
Codes are signed, not stored.

This makes an app stop and show what it is about to do. It does not prove that
the person said yes: an app could send the code back by itself. Someone who
wants every change to wait for them can connect the app at the suggest level.

### Asking which one

"Change the Supermarket payment" can fit many payments. The server instructions
of a connection with full control, the `money_guide` prompt and the plugin's
skill all carry one sentence, `askWhich` in `catalog.json`: when the person's
words fit several existing items and they did not say which, the app asks before
it changes any. It covers every tool that changes an existing item, and
`update_transaction` says it again. It asks for nothing when only one fits, or
when the person said "the latest", a date or "all of them".

This is an instruction, not a check: the server cannot see what the person said,
so it does not refuse an app that picks one by itself.

### Whose choice an envelope is

OpenBudget learns where a payee's payments go from the envelopes a person
chooses. An envelope set with `create_transaction` or `update_transaction` counts
as the person's choice, because it is what they told the app to write down.

`file_payments`, and `apply_proposal` on a suggestion to file payments, are for
sorting many payments at once. What they file is marked `app` in the line's
`filing`, OpenBudget does not learn from it, and the person can take it back. A
payment the person already took back is skipped. With `remember`, they also save a
rule for the payee, which replaces an earlier one.

### Tax category codes

A tax category code must be one `list_tax_categories` gives for the budget. Any
other is refused, with the codes that exist. A budget whose tax country has rules
needs a tax profile first; until it has one, every code is refused and the answer
says where a profile is set up.

### Destructive tools

`destructiveHint` is true for a tool that removes something or writes over it
when OpenBudget does not keep the earlier value, such as `update_transaction`. It
is false for tools that only add, that keep the earlier version, or that can be
undone with another tool, such as `close_account`.

### Ownership

Every tool checks ownership from the connection owner's user id, so a
connection can only reach its owner's data. Tool results and credentials are
never logged.

## Asking a real model to use the tools

`mcp::tests::live` gives OpenCode an access token and has it do the things in [`tasks.yaml`](../openbudget_kit_backend/src/mcp/tests/live/tasks.yaml): read, suggest, change, and hold back. It needs `opencode` on the `PATH` and is run by hand:

```bash
OPENCODE_ZEN_API_KEY=… cargo test -p openbudget_kit_backend --lib \
  mcp::tests::live -- --ignored --nocapture
```

Each task gets a made-up household on a server of its own on 127.0.0.1, and an OpenCode with a fresh home in `/tmp`, OpenBudget as its only MCP server and none of its own tools. It is graded on the calls the server saw, every row that changed and the figures in the reply. `target/mcp-live/` gets the counts, then each task with its calls, changes and replies.

It asks the Money guide's own model on the service the app uses, `opencode/deepseek-v4.1-flash`, and stops at two dollars. `OPENBUDGET_EVAL_ONLY`, `OPENBUDGET_EVAL_RUNS` and `OPENBUDGET_EVAL_MAX_USD` work as in [money-guide.md](money-guide.md#83-asking-the-real-model).

## Views: charts, figures and what-ifs in the chat

An AI app can show the person an interface instead of only text: headline
figures, line, area, bar and donut charts, tables, cards, and what-ifs they
explore with sliders and buttons. Views are written in the agent views
language of LeptosKit's
[`leptoskit_agent_ui`](https://github.com/leptoskit/leptoskit/tree/main/crates/leptoskit_agent_ui).

| Tool               | Level | What it does                                                                                                                                                                                                                                                                        |
| ------------------ | ----- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `get_view_guide`   | read  | The language reference with OpenBudget's money rules (minor units, one currency, `symbol` on every money format). Also the resource `openbudget://guide/views`.                                                                                                                     |
| `show_view`        | read  | Shows a view the app writes (`title`, `document`, `data`) and saves it.                                                                                                                                                                                                             |
| `forecast_what_if` | read  | Forecasts cash and net worth month by month under up to four scenarios against carrying on as now: windfalls and big bills (`oneOff`), raises, bonuses and new costs (`monthly`), and investing (`invest`, `investMonthly`, with an assumed yearly return), with a ready-made view. |

`imagine_future`, the imagination station's tool, also comes back with a saved
view (`ImagineView`): take-home pay and net worth beside today's, the yearly
paths, a month of the budget both ways and when any big cost could be met.

How they are shown:

- **In the chat.** `show_view`, `forecast_what_if`, `forecast_project`, `compare_purchase` and `imagine_future` link
  to the MCP Apps
  widget `ui://openbudget/view` (`_meta.ui.resourceUri`). The app server
  renders the document to HTML with `leptoskit_web`, because MCP Apps hosts do
  not run WebAssembly, and sends it in the result's `_meta`, which hosts keep
  out of the model's context. When the person moves a control, the widget
  calls `agent_ui_render`, a tool only widgets see, and swaps in the new
  drawing without asking the model. A button with `action="ask"` sends its
  value to the chat as the person's next message. Claude, ChatGPT, Gemini
  Enterprise and Grok show MCP Apps; other apps show the text.
- **In OpenBudget.** Every view is saved for 90 days (`agent_view`, at most 200
  per person) and the result's `url` opens it at `/views/<id>`. The page hosts
  the same widget in a frame sandboxed to scripts only and asks the app server
  to draw it (`POST /api/views/v1/<id>/render`) with the person's own sign-in,
  which the native LeptosKit backend checks (`agentView.get`), so a view only ever opens for its
  owner. The widget page is `GET /api/views/v1/frame`.

Problems in a document come back to the model in the tool's text and in
`structuredContent.viewProblems`, and are not shown to the person. The what-if
maths lives in `crates/openbudget-core/src/planning.rs`: the baseline is the
purchase planner's (today's cash and the average income and spending of the
last three complete months), cash earns nothing, inflation is left out, and
investment returns are the model's stated assumptions.

## Widgets the person keeps

A view answers one question and expires. When the person wants something to keep and use in OpenBudget, such as a tracker, a calculator or a button that tops up an envelope, an AI app makes a [widget](widgets.md):

| Tool               | Level   | What it does                                                                                                                                             |
| ------------------ | ------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `get_widget_guide` | read    | The grammar: what a widget can read, its components, and what its buttons can ask for.                                                                   |
| `list_widgets`     | read    | The widgets the person keeps in a budget, or one in full with `widgetId`. Widgets added from the gallery are only counted, because strangers wrote them. |
| `create_widget`    | propose | Checks a widget, saves it and puts it on a dashboard. A widget that fails the checks comes back with what to fix.                                        |
| `update_widget`    | propose | Replaces one of the person's widgets. It needs the revision that was read, and the earlier version is kept.                                              |

The result never carries the person's figures. Creating a widget changes no money, and its buttons change nothing until the person confirms in OpenBudget, so `propose` is enough.

## Dated project forecasts

Open **More → What if I bought… → Projects**. A project stores one baseline
and one named scenario. Add a milestone for each payment, reusing its phase
name to group related items. Mark extra items as **Scenario only**. Select
**Compare** to recalculate after edits and **Save draft** to keep the inputs.
Choose a row to edit its amount, date, phase, frequency or inclusion.

**Snapshot and refresh.** A private draft keeps its opening date, cash,
currency, buffer and payment assumptions in `project_draft`. It has no view
expiry. Reopening recalculates from those inputs even if balances have changed.
**Refresh from budget** replaces the working opening date and cash with
today in the budget time zone and current base-currency balances from open,
on-budget cash, checking and savings accounts. Credit limits and foreign
balances are excluded. Enter expected pay and bills explicitly. Review items
from today that have already cleared and remove or adjust earlier items before
saving again. Refresh does not save or post anything.

1. Read `project_baseline(entityId)` for current cash and the caller's draft IDs.
2. Call `forecast_project` with the same budget and either a `projectId` to reopen
   or a complete `plan` to simulate edits. The result includes the plan, the
   dated report and a fresh owner-only 90-day view. Toggle paths locally or
   pass the report data to `show_view` for a custom presentation. Put user
   labels in data. Use a new simulation for changes to dates or amounts.
3. On request, `save_project` takes the budget and plan, plus both `projectId`
   and `revision` when updating. Reopen after a stale revision. This requires
   Suggest changes or higher and saves only a private draft. The other two
   tools require read access. Even other members of the same budget cannot
   open or overwrite the draft. Live changes use the separate approval flow.

Amounts are whole minor units. Use positive values for costs, outgoing deposits,
income and refunds. A deposit is an outflow until an explicit return is entered.
Set `months` to 1 for a one-off or up to 60 for monthly payments. A missing
day clamps to month end, then returns to the original day. The limit is 60
items and 120 total occurrences. The calculation includes opening cash and
checks cash after each event, costs first on the same date. A positive closing
balance can conceal a gap. The reported shortfall is the one-time increase in
income or cut in spending needed before the first buffer breach.

All `stage` items form one purchase. The scenario pays on their dates. Cash
now substitutes one payment at the first stage. Deferral substitutes a single
payment on `clear`, including `feeMinor` and simple interest on principal
for days past `due` at `lateBps` per year (365-day basis, rounded half up once).
All four fields are needed, including explicit zeros. The estimate uses
unverified terms and assumes no credit availability, investment return,
compounding or other charges. It cannot initiate a transaction.

## Planned purchases

Use **More → Project forecast → Purchases** to create or reopen a private
comparison. A standalone decision uses a dated cash snapshot. A linked decision
reads the current private project scenario, including its optional costs and
other selected purchases. It leaves its own previous selection out of every
comparison. A phase names the group for the projected payments.

1. Use `list_purchase_decisions(entityId)` for private IDs and revisions.
   `compare_purchase` takes the budget and either a saved `decisionId` or a
   `decision` object. The latter needs `title`, `currency`, `offers` and either
   `projectId` and `phase` or `start`, `openingMinor` and `bufferMinor`. An
   optional `ceilingMinor` compares the entire schedule with a spending limit.
2. Keep product and exact variant IDs stable. A change to the seller, item
   price, shipping, URL, observation time, availability or expiry needs a new
   offer ID. IDs belong to one owner in one budget. Use public product links
   without credentials or personal tracking parameters. The server never
   fetches them. For example, a fabricated offer in GBP could look like this.

```json
{
  "productId": "desk",
  "product": "Desk",
  "variantId": "desk-oak-120",
  "model": "Studio",
  "size": "120 cm",
  "colour": "Oak",
  "spec": "Adjustable",
  "offerId": "spring",
  "url": "https://example.org/desk?finish=oak",
  "seller": "Example",
  "capturedAt": "2027-03-01T09:00:00Z",
  "currency": "GBP",
  "priceMinor": 49000,
  "shippingMinor": 1000,
  "plans": [
    {
      "planId": "split",
      "kind": "instalments",
      "purchaseDate": "2027-04-02",
      "terms": "Illustrative charges only",
      "payments": [
        {
          "kind": "deposit",
          "due": "2027-04-02",
          "date": "2027-04-02",
          "principalMinor": 10000,
          "interestMinor": 0,
          "feeMinor": 0
        },
        {
          "kind": "instalment",
          "due": "2027-05-03",
          "date": "2027-05-02",
          "principalMinor": 40000,
          "interestMinor": 1200,
          "feeMinor": 0
        }
      ]
    }
  ]
}
```

3. Supply up to six distinct plans across offers, with up to 24 payments
   each, within project limits. Choose `upfront`, `card`, `storeCredit` or
   `instalments`. Use a single same-day `payoff` for upfront. The principal
   amounts must cover the item and shipping. A separate `charge` has zero
   principal. Enter the contractual `due` date and expected cash `date`
   separately. Next due is the earliest outstanding due date. Upfront covers
   payments on the purchase date. All amounts use budget currency minor units.
   No currency conversion, rate calculation or extra late charge is inferred.
   Leave unknown interest or fees absent. An incomplete schedule has no total
   or projection. Terms are unverified assumptions, never a lender quote.
4. Only on request, `save_purchase_decision` saves the supplied inputs with
   propose access. Updating needs both `decisionId` and `revision`. Drafts
   persist independently of expiring private reports. Switching the report
   changes only the local display.
5. In Purchases, add, replace or remove the selected schedule explicitly.
   Both revisions must match. The project stores one scenario projection per
   decision and keeps it separate from manually entered flows. Remove any
   independent placeholder for the same expense before adding the schedule.
   Remove the selection before editing its inputs. Reopen a stale project to
   see the change. No tool selects a plan, changes the ledger, places an order,
   applies for credit or executes payments.
6. After refreshing a project, review linked payments dated on or before
   opening. The forecast reserves each one at opening unless you tick it as
   already included in opening cash and save the draft. This is a manual
   forecast assumption. The app never infers settlement from a date or writes
   a transaction. Only the app can change these confirmations. They apply to
   the linked schedule from that opening onward. Removing the link clears
   them. The original contract total and due dates stay intact. For example,
   a £514 schedule with a confirmed £100 deposit has £414 outstanding.
   Review earlier manually entered project items separately.

## Apply proposals in the app

A propose tool returns a proposal id, a one-sentence summary and the status
`pending`. The change is not made until you act on it in OpenBudget, where the
proposal appears alongside ones from the in-app assistant:

- **Apply** runs the normal budget or tax service and marks the proposal
  applied.
- **Dismiss** closes it without touching any data.

Applying is also available through `AgentEndpoint.applyProposal` and
dismissing through `AgentEndpoint.dismissProposal`.

## Limits

Each token may make 120 requests per minute; the server answers `429 Too Many
Requests` beyond that. The limit is per server process and resets when the
server restarts.

The OAuth routes need no credential, so they are limited per client address
instead, per server process and per minute: 60 registrations, 30 sign-ins
started, 600 token requests and 120 revocations. AI apps register and refresh
from their own servers, so one address can stand for many people, and the
limits only stop a single source flooding the server.

Behind a load balancer every request comes from the balancer, so set
`OPENBUDGET_OAUTH_TRUSTED_PROXY_HOPS` to the number of `X-Forwarded-For` entries your proxies
append. Google Cloud's external HTTPS load balancer appends the client's
address and its own, so it is `2` there. Entries further left are written by
the client and never trusted. Leave it unset when the server is reached
directly, or every caller could choose its own address.

The limits above count per instance. For a limit across every instance, add a
rule at the load balancer as well. With Google Cloud Armor attached to the web
backend:

```sh
gcloud compute security-policies rules create 1000 \
  --security-policy=openbudget-web \
  --expression="request.path.startsWith('/oauth/')" \
  --action=throttle \
  --rate-limit-threshold-count=600 \
  --rate-limit-threshold-interval-sec=60 \
  --conform-action=allow \
  --exceed-action=deny-429 \
  --enforce-on-key=IP
```
