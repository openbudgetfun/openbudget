# Connect an external agent over MCP

OpenBudget exposes a [Model Context Protocol](https://modelcontextprotocol.io)
server at `POST /mcp` on the app's own server, `openbudget_kit`
(`https://app.openbudget.app/mcp` in production). Claude, ChatGPT, Gemini,
Grok, Meta's Muse, Claude Code, Codex and any other MCP client can read and,
if the person allows it, change their budgets through it. Per-app setup is in
[integrations/README.md](../integrations/README.md); the research behind it is
in [ai-integrations.md](ai-integrations.md).

> The agent's answers are guidance, not regulated financial or tax advice.

## How it is served

The app server speaks MCP with LeptosKit's
[`leptoskit_mcp`](https://github.com/leptoskit/leptoskit/tree/main/crates/leptoskit_mcp)
(`openbudget_kit/openbudget_kit_backend/src/mcp/`): protocol versions,
`server/discover`, tool lists filtered by level, step-up challenges, browser
origin checks, body limits and the audit trail. The Serverpod web server keeps
everything that needs the database:

- the OAuth authorization server (`/oauth/*`, `/.well-known/oauth-*`), the
  personal access tokens and the connect screen's endpoints;
- every tool, prompt and resource, run through a token-authenticated gateway
  at `POST /agent/v1/mcp-gateway`
  (`openbudget_server/lib/src/agent/mcp/agent_mcp_gateway.dart`).

The app server sends each call's bearer token on to the gateway, which checks
the token and its level again before it runs anything, so the gateway is safe
to reach from outside. The tool, prompt and resource list is
`openbudget_kit_backend/src/mcp/catalog.json`, which
`dart run tool/generate_integrations.dart` writes from the server and CI checks
with `--check`.

In production the load balancer sends `/mcp` and
`/.well-known/mcp-connect.json` to the app server, and `/oauth/*`,
`/.well-known/oauth-*` and `/agent/v1/mcp-gateway` to the Serverpod web server.

| App server variable              | Default                          | Purpose                                                                                       |
| -------------------------------- | -------------------------------- | --------------------------------------------------------------------------------------------- |
| `OPENBUDGET_MCP_PUBLIC_URL`      | `https://app.openbudget.app/mcp` | The exact MCP URL people paste into an app. Must equal Serverpod's `mcpPublicUrl`.            |
| `OPENBUDGET_MCP_GATEWAY_URL`     | `https://app.openbudget.app`     | Where the app server reaches the Serverpod web server; a private address works as well.       |
| `OPENBUDGET_MCP_ALLOWED_ORIGINS` | none                             | Comma-separated browser origins allowed to call `/mcp`.                                       |
| `OPENBUDGET_API_URL`             | `https://api.openbudget.app`     | The Serverpod API, where the `/views/<id>` page reads a saved view with the person's sign-in. |
| `OPENBUDGET_PRIVATE_AI_URL`      | the gateway URL                  | Where `/private-ai/*` (privacy mode's relay) is forwarded; see `docs/privacy-mode.md`.        |

## Access levels

Every connection has one of three levels, and each includes the ones before:

| Level     | Scope                | What it allows                                                       |
| --------- | -------------------- | -------------------------------------------------------------------- |
| `read`    | `openbudget.read`    | Read budgets, accounts, transactions, goals, schedules and reports.  |
| `propose` | `openbudget.propose` | Also create proposals the person applies or dismisses in OpenBudget. |
| `write`   | `openbudget.write`   | Also change data directly: transactions, accounts, envelopes, money. |

A connection only lists the tools its level allows, so a model never plans a
change it cannot make. Calling a known tool above the level returns a tool
error; for an OAuth connection the error carries
`_meta["mcp/www_authenticate"]` with `insufficient_scope`, so ChatGPT can ask
the person to connect again at a higher level. Every tool is listed with its
level in [integrations/openbudget/TOOLS.md](../integrations/openbudget/TOOLS.md),
which `openbudget_server/tool/generate_integrations.dart` writes from the
server.

## Sign in with OAuth

AI apps that host connectors (claude.ai, ChatGPT, Gemini, Grok, Muse) and
clients such as Claude Code sign in with OAuth 2.1:

1. The first unauthenticated request gets `401` with
   `WWW-Authenticate: Bearer resource_metadata=".../.well-known/oauth-protected-resource/mcp"`.
2. The client reads the protected resource metadata (RFC 9728) and the
   authorization server metadata at
   `/.well-known/oauth-authorization-server` (RFC 8414).
3. It identifies itself with a client ID metadata document (an HTTPS URL, as
   Claude and ChatGPT do) or registers at `POST /oauth/register` (RFC 7591,
   as Gemini does). Clients are public unless they register with a client
   secret method. Redirect URIs must be HTTPS or loopback HTTP, as the MCP
   spec requires, or use the scheme of a known desktop app: `cursor`,
   `vscode`, `vscode-insiders` or `windsurf`. The `agentOAuthAppSchemes`
   password adds more, such as `zed`. Every other scheme is refused, and a
   stored redirect that no longer qualifies gets an error page at sign-in.
4. `GET /oauth/authorize` needs PKCE `S256` and `resource` equal to the MCP
   URL (RFC 8707). It sends the browser to the app's connect screen
   (`/connect?request=<handle>`), where the person signs in if needed, sees
   the app's name and where it returns to, and picks a level. The level
   starts at what the app asked for, capped at `propose`.
5. The redirect back carries `code`, `state` and `iss` (RFC 9207). The client
   exchanges the code at `POST /oauth/token` for a one-hour access token and
   a 90-day refresh token. A public client's refresh token rotates on every
   use, as the MCP spec requires, and a rotated-out token that comes back
   ends the connection. A client that registered with `client_secret_post` or
   `client_secret_basic` must present its secret at the token endpoint; if
   every redirect it registered is Google's
   `oauth-redirect*.googleusercontent.com`, it keeps one refresh token, which
   Google's connected apps require. A reused authorization code revokes the
   grant.
6. `POST /oauth/revoke` (RFC 7009) revokes a refresh token.

Access tokens are `oba_` strings signed with HMAC-SHA256 and bound to the MCP
URL; the server stores only hashes of refresh tokens and codes. People see
and disconnect their apps under **Settings → AI apps**, which calls
`AgentOAuthEndpoint.listConnections` and `disconnect`.

### Server passwords

| Password                | Default                            | Purpose                                     |
| ----------------------- | ---------------------------------- | ------------------------------------------- |
| `mcpPublicUrl`          | `<web server public URL>/mcp`      | The exact MCP URL people paste into an app. |
| `agentOAuthConsentUrl`  | `<origin of mcpPublicUrl>/connect` | The app's connect screen.                   |
| `agentOAuthSigningKey`  | derived from `serviceSecret`       | HMAC key for access tokens.                 |
| `agentOAuthAppSchemes`  | none                               | Extra desktop app redirect schemes.         |
| `oauthTrustedProxyHops` | `0`                                | Proxies appending to `X-Forwarded-For`.     |

OAuth turns off (its routes answer `404`) when no signing key can be found.

## Protocol versions

The server is stateless and speaks two eras of MCP on the same URL:

- `2026-07-28`: no `initialize`; each request carries its version in
  `params._meta["io.modelcontextprotocol/protocolVersion"]` and the
  `MCP-Protocol-Version`, `Mcp-Method` and `Mcp-Name` headers.
  `server/discover` returns the capabilities and instructions.
- `2025-11-25`, `2025-06-18`, `2025-03-26` and `2024-11-05`: `initialize`
  negotiates the version as before.

It offers tools, prompts (`money_guide`, `monthly_check_in`,
`record_spending`, `tidy_transactions`, `debt_overview`, `tax_year_check`)
and resources: the Money guide rules (`openbudget://guide/rules`), the
never-suggest list, every knowledge card (`openbudget://knowledge/{id}`) and
a per-budget brief (`openbudget://budgets/{entityId}/brief`). The server
instructions and the rules are the in-app Money guide's, with a Changes
section for the connection's level, so every model answers the same way.

## Create a personal access token

1. Open OpenBudget and go to the assistant's **External agents** settings.
2. Create a token, give it a name such as `Claude Code`, and choose its level.
3. Copy the token immediately. It is shown once and cannot be recovered; the
   server stores only its SHA-256 hash.

Token creation and revocation go through `AgentTokenEndpoint`, which the app
calls with your signed-in session. When the External agents screen is not in
your build, the same call is available from any signed-in `Client`:

```dart
final created = await client.agentToken.createAccessToken(
  'Claude Code',
  true, // allow propose tools; false makes the token read-only
);
print(created.token);

// Or with a level: read, propose or write.
final full = await client.agentToken.createAccessTokenWithLevel(
  'Home server',
  AgentAccessLevel.write,
);

final tokens = await client.agentToken.listAccessTokens();
await client.agentToken.revokeAccessToken(created.view.id);
```

A user may hold ten unrevoked tokens at once. Revoking is immediate and
idempotent; a revoked token is rejected on its next request. The token list
shows each token's name, its first 12 characters, when it was created, when it
was last used, and whether it was revoked. It never shows the token or its
hash.

## Connect a client

Clients that support OAuth need only the URL; they open OpenBudget's connect
screen to sign in. For Claude Code:

```sh
claude mcp add --transport http openbudget https://app.openbudget.app/mcp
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

Every tool checks ownership from the connection owner's user id, so a
connection can only reach its owner's data. Tool results and credentials are
never logged.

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

- **In the chat.** `show_view`, `forecast_what_if`, `forecast_project` and `imagine_future` link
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
  which Serverpod checks (`agentView.get`), so a view only ever opens for its
  owner. The widget page is `GET /api/views/v1/frame`.

Problems in a document come back to the model in the tool's text and in
`structuredContent.viewProblems`, and are not shown to the person. The what-if
maths lives in `openbudget_core/lib/src/forecast/`: the baseline is the
purchase planner's (today's cash and the average income and spending of the
last three complete months), cash earns nothing, inflation is left out, and
investment returns are the model's stated assumptions.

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
`oauthTrustedProxyHops` to the number of `X-Forwarded-For` entries your proxies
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
