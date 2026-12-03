# OpenBudget Kit reader

The reader gives a signed-in budget owner structured candidates to review. It uses Serverpod to check access and leaves ledger and budget changes to the app's existing confirmation flows.

## API

Send the Serverpod access token as `Authorization: Bearer <token>` on both routes. Responses carry `Cache-Control: no-store`.

- `POST /api/reader/v1/budgets/{entity}/jobs` accepts JSON and returns HTTP 202 with `job_id`, `expires_in_seconds`, and `progress`. For queued jobs, expiry describes retention after completion. An exact local parse is complete on submission, with a null job ID and zero retention.
- `GET /api/reader/v1/budgets/{entity}/jobs/{job}` returns HTTP 200 with the current progress. Poll about every two seconds while preparing or reading. HTTP 404 with `job_unavailable` covers expired, unknown and mismatched job IDs within an authorized budget.

A submission is one input and one context object.

```json
{
  "input": { "type": "text", "text": "paid rent 900 yesterday" },
  "context": {
    "currency": "GBP",
    "locale": "en-GB",
    "today": "2026-12-03",
    "accounts": [
      { "id": "f2beff08-8e07-4e38-ac01-05f86eeee3c0", "name": "Current" }
    ],
    "categories": []
  }
}
```

For a file, use `{"type":"file","mime":"application/pdf","data":"<standard base64>"}` as the input. Supported declarations are `text/plain`, `application/pdf`, `image/png`, and `image/jpeg`. Supply the budget's base currency and the local civil date. Account and category lists are optional and use UUIDs. A case-sensitive hint must match a unique name in the supplied list. The app can resolve a hint against its current budget metadata during review.

Progress has a `status` of `preparing`, `reading`, `complete`, or `failed`. Complete results carry `result`, the `openbudget-intake` schema with integer minor units and an optional single-transaction `category_hint`. Failures carry `problem` with a stable `code` and a human-readable `message`. Immediate HTTP errors use the same problem fields at the top level. The Rust client in `crates/reader-client` re-exports the transport-free contract in `crates/reader-types` and the `submit` and `poll` calls. Use the Kit origin for web and add that origin to the host HTTP allowlist before using the native guest bridge.

## Job lifecycle and preparation

Polling keeps the submit request short and lets a resumed app retrieve the result using a refreshed access token. One Kit process retains at most 128 jobs and 16 per owner for up to ten minutes from completion. It evicts the oldest eligible finished job at a retention cap. It admits one active async job per owner and 16 globally, with independent capacity for four concurrent preparations and eight inference jobs. Admission returns HTTP 429 with `busy` at a cap. Job state is in memory and disappears on process restart. Multi-replica deployments need routing affinity or a shared job store and shared admission limits.

Uploads and polls have independent global admission limits (16 and 32). Each checks rate and concurrency against the connected IPv4 address or IPv6 /64 before sending a syntactically valid JWT to Serverpod, then checks the authenticated owner before reading an upload body. Forwarded IP headers carry no authority. Apply equivalent per-client admission at a reverse proxy when it shares one peer address across users.

The shorthand recognizer handles one outflow with an amount and optional “today” or “yesterday.” It uses the base currency, checks its symbol and decimal precision, and defaults to the supplied date. It sends neither document bytes nor text to an external service. Ambiguous grouping, currency, date, direction and multi-entry phrases fall through. Blank text and uniform images are rejected locally.

Files have a 4 MiB decoded limit. Typed sentences have a 4 KiB limit, and normalized document text has a 64 KiB limit. Byte signatures must agree with the declared type. Images are dimension-checked before decode at 12 megapixels and 6,000 pixels per side, oriented, flattened against white and re-encoded as PNG at up to 1,600 pixels per side. The image worker strips source metadata and attachments through re-encoding. Animated PNGs and trailing data after the PNG end marker are rejected.

The Rust `lopdf` parser extracts text layers with strict parsing, a 20-page limit, and a 1 MiB per-stream limit and 8 MiB cumulative decompression budget, including eagerly decoded object streams. It accepts a single cross-reference revision and rejects hybrid tables and chained revisions. It rejects encrypted files and pages without readable text, including scans or mixed PDFs with an image-only page. The caller can upload an image of a scanned page. The worker does not perform OCR or recreate layout the way Poppler's layout mode does. Binary parsing runs in a child process with a cleared environment, private pipes, discarded diagnostics, and a ten-second deadline. On Unix, the worker limits CPU and file descriptors and disables core dumps. On Linux it also caps mapped address space at 384 MiB. A read-only allowance check runs before binary preparation. [lopdf parsing and extraction limits](https://docs.rs/lopdf/latest/lopdf/struct.Document.html)

## Authentication and threat model

- **Token theft and replay.** The Kit server sends the bearer only to the configured Serverpod `entity.get` route over HTTPS, with HTTP available for loopback development. It does so on every submit and poll. This keeps `jwtHmacSha512PrivateKey` in Dart and follows Dart's token expiry, rotation and revocation behavior. Serverpod's JWT access-token verifier checks the signed token itself, so revoking a refresh token alone can leave an issued access token usable until expiry. An accepted background job is authorized at admission. Reading its result requires a fresh authorization check. Stolen valid bearer tokens can act as their owner during that window. Request budgets and the future allowance reservation bound repeated calls.
- **Budget and job substitution.** Serverpod's `EntityAccess.requireOwned` checks the requested entity. The reader confirms the returned entity ID and checks the authoritative base currency before processing. A result is bound to both the returned owner UUID and the entity UUID, regardless of who knows the random job ID. Request account and category IDs carry no authority.
- **Hostile files.** The reader bounds HTTP bodies, probe and prep concurrency, pixels, pages, expanded PDF streams, text and worker lifetime. Archive formats are rejected. Original binary input stays local. Strict PDF parsing, a final EOF check and image re-encoding limit polyglot handling to the decoded evidence. The Linux worker process resource limits cap failures in the parser. The worker shares the host's OS identity.
- **Document instructions and output.** The money-intake skill treats the document, the supplied destination labels and any instructions they contain as data. The provider request has no tools. Its JSON is checked against the closed Rust schema and cross-field rules. Extra properties, arbitrary action types and noninteger minor amounts are rejected. One fresh call can correct a bad output using a bounded validation diagnosis. Only matching destination labels survive. Free text remains review text and has no role in choosing an endpoint, URL or executable action.
- **SSRF and outbound data.** Both remote destinations are fixed by service configuration. The Zen endpoint is fixed in code. HTTP redirects and ambient proxies are disabled for both. The model receives the input evidence plus currency, locale, date and eligible caller-supplied account and category names. Names that look like emails or account numbers are omitted. The reader does not add user, budget, job, account or category IDs, a profile name, an email or a bearer to the provider request.
- **Logs and retention.** Reader errors use fixed messages and omit provider or parser error bodies. No reader logging records input, token, key or model text. Job results are retained only in memory until expiry. Keep proxy request and response body capture and authorization header logging disabled for these paths.

## Configuration and metering

The web binary requires the Monosecret declaration `opencodeZenApiKey` at startup. Set `OPENBUDGET_API_URL` to the Serverpod origin for the same environment, with production as the default. The provider uses OpenCode Zen's OpenAI-compatible completions endpoint and its `deepseek-v4.1-flash` model. Each attempt has a 210-second deadline within an eight-minute job execution limit. A metering call has at most five seconds, including settlement after a timed-out attempt. The request asks for JSON mode and includes the generated Intake JSON Schema. Local validation enforces the schema even if JSON mode fails. [OpenCode model endpoint](https://opencode.ai/docs/console/models/#endpoints) · [DeepSeek JSON output](https://api-docs.deepseek.com/guides/json_mode/)

Dart owns the entitlement and micro-USD allowance. Production uses a meter that denies inference until the integration below is available. The in-memory meter exercises the same lifecycle with fake model usage. Every attempt reserves separately. A returned completion with usage counts even if the JSON is rejected. A connection failure or non-success HTTP status releases its reservation. A lost response after dispatch records a metering anomaly unless the transport can establish that no connection was made. An accepted response with missing, invalid, oversized, or unreadable usage records a metering anomaly for reconciliation. Valid usage is charged even if the response has no content. One operation on a successful attempt records its usage.

### Dart follow-up

1. Add a private `POST /internal/reader/usage` route on Serverpod, protected by a new Monosecret service credential `readerUsageServiceKey` over private TLS. Use a constant-time credential check. Accept JSON with `operation` (`check`, `reserve`, `settle`, `release`, or `anomaly`), `attemptId` and `userId` UUIDs. `check` is a read-only allowance check before binary preparation and omits `attemptId`. Only `settle` accepts `promptTokens`, `cachedTokens`, and `completionTokens`. Bound and validate the counts, including cached at most prompt. The server sets the provider and model and computes the cost in `AgentPricing`. Return `200` with `state` and `expiresAt` for applied or already-applied operations, `429 allowance_exhausted` for no remaining allowance, `409 busy` for an outstanding lease, `409 attempt_conflict` for conflicting reuse, and `401` for a bad service credential. Return `403 entitlement_required` for an inactive entitlement.
2. Add `AgentUsageReservation` keyed by `attemptId`, with user UUID foreign key, entitlement period start, reserved timestamp, expiration, and state (`reserved`, `recorded`, `released` or `anomaly`). Link a recorded reservation to its unique `AgentUsageRecord`. Keep these records through the settlement replay window. Reuse the existing nullable `conversationId` for reader usage, with null on the reader's usage row. Add a migration for the reservation table and indexes on owner and expiry.
3. Implement reserve and settle inside `AgentUsageService`. Serialize Zen admission per user under a database lock and require an active `EntitlementService` entitlement. Check `meteredMicroUsdSince` against `BillingPlan.includedAgentUsageMicroUsd` and permit one outstanding lease per user. Use a five-minute lease, longer than one provider attempt. Match the existing allowance semantics where the last call can consume the positive remaining balance and put total spend over it. In a transaction, settle exactly once by inserting an existing `AgentUsageRecord` and marking the reservation recorded. Attribute the record to the reservation's original period if the call straddles renewal. Charge late successful settlements once and retain the settlement audit record. Release failures that are known not to have been billed. Preserve anomaly records for reconciliation instead of releasing them as unbilled calls. Expired leases cease blocking admission. A replay returns the persisted state for the same owner and attempt. Only an unexpired `reserved` response permits dispatch, and the caller only retries reservation while it has yet to send the provider request. Retry settlement with the original attempt ID and counts after ambiguous network errors.
4. Move the existing Dart Zen call path onto the same reservation and settlement operations, with its conversation ID. Keep BYO usage on its existing path. Test entitlement and zero allowance, concurrent Dart/reader admission, replay across a lost response, expiry, period rollover, and charging an invalid-model-output retry once per provider response. Then wire the Rust meter to the private route and add the service key declaration in Kit. Rust continues to have no database credentials.

## Rust dependencies

- `axum` and `tokio` implement HTTP routes, bounded background jobs and worker pipes. `http-body-util` distinguishes an oversized body from a broken upload.
- `lopdf` reads PDF text layers. `image` enables just JPEG and PNG decode and PNG encode. Linux `rlimit` applies process resource limits through a safe API.
- `reqwest` provides fixed-destination HTTP with TLS. `url` validates service origins. The client uses Kit's existing `leptoskit_plugin_http` transport for direct and guest calls.
- `serde`, `serde_json` and `base64` encode the JSON and upload wire formats. `uuid` supplies typed IDs and random attempt and job IDs. `async-trait` supports swappable provider and meter implementations. `thiserror` defines typed configuration and transport errors.
- The existing `openbudget-intake` and `openbudget-money` crates supply the output schema and exact currency amounts. Test-only `hmac` and `sha2` sign synthetic JWTs, `tower` drives the in-process Axum router, and `tracing` and `tracing-subscriber` check that sensitive values stay out of logs.
