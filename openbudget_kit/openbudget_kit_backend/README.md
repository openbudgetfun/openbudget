# OpenBudget Kit reader

The reader gives a signed-in budget owner structured candidates to review. It uses Serverpod to check access and leaves ledger and budget changes to the app's existing confirmation flows.

## API

Send the Serverpod access token as `Authorization: Bearer <token>` on every route. Responses carry `Cache-Control: no-store`.

- `POST /api/reader/v1/budgets/{entity}/jobs` accepts JSON and returns HTTP 202 with `job_id`, `expires_in_seconds`, and `progress`. For queued jobs, expiry describes retention after completion. An exact local parse is complete on submission, with a null job ID and zero retention.
- `GET /api/reader/v1/budgets/{entity}/jobs/{job}` returns HTTP 200 with the current progress. Poll about every two seconds while preparing or reading. HTTP 404 with `job_unavailable` covers expired, unknown and mismatched job IDs within an authorized budget.
- `POST /api/reader/v1/budgets/{entity}/transcriptions` takes a recorded spoken note as the raw body, declared as `audio/webm`, `audio/ogg` or `audio/mp4` (codec parameters are ignored), and returns HTTP 200 with `{"text": "..."}`. See [Spoken notes](#spoken-notes).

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

The Rust `lopdf` parser extracts text layers with strict parsing, a 20-page limit, and a 1 MiB per-stream limit and 8 MiB cumulative decompression budget, including eagerly decoded object streams. It accepts a single cross-reference revision and rejects hybrid tables and chained revisions. It rejects encrypted files and pages without readable text, including scans or mixed PDFs with an image-only page. The caller can upload an image of a scanned page. The worker does not perform OCR or recreate layout the way Poppler's layout mode does. Binary parsing runs in a child process with a cleared environment, private pipes, discarded diagnostics, and a ten-second deadline. On Unix, the worker limits CPU and file descriptors and disables core dumps. On Linux it also caps mapped address space at 384 MiB. An authoritative Dart allowance reservation runs before binary preparation and is reused for the first inference attempt. [lopdf parsing and extraction limits](https://docs.rs/lopdf/latest/lopdf/struct.Document.html)

## Spoken notes

The app records a note of up to a minute at 32 kbit/s and sends the recording. The route checks the bearer and budget like the reader, then its own admission lane (16 global, two concurrent and 30 a minute per peer, two concurrent and 20 a minute per owner). It reads at most 1 MiB, checks the file's opening bytes against the declared type, and refuses anything under 256 bytes before reserving allowance. It then reserves a `speech` attempt with Dart, sends the audio to OpenAI's `gpt-transcribe` model with a 60-second deadline, and settles the seconds the provider reports, rounded up. A reply without a duration is a metering anomaly, as for the reader. A refused recording (HTTP 400 from the provider) is released unbilled; silence the provider listened to is billed and answered with `blank_input`. [OpenAI speech to text](https://developers.openai.com/api/docs/guides/speech-to-text) · [gpt-transcribe pricing](https://developers.openai.com/api/docs/models/gpt-transcribe)

The text goes back to the app, which writes spoken amounts as figures (`openbudget_intake::spoken`) and reads it with the same on-device sentence reader as typed text. Nothing changes money until the person presses the note's action. Audio is not stored. The provider receives only the recording, with no user, budget or job identifiers. The app asks for a separate yes before the first recording is sent.

## Authentication and threat model

- **Token theft and replay.** The Kit server sends the bearer only to the configured Serverpod `entity.get` route over HTTPS, with HTTP available for loopback development. It does so on every submit and poll. This keeps `jwtHmacSha512PrivateKey` in Dart and follows Dart's token expiry, rotation and revocation behavior. Serverpod's JWT access-token verifier checks the signed token itself, so revoking a refresh token alone can leave an issued access token usable until expiry. An accepted background job is authorized at admission. Reading its result requires a fresh authorization check. Stolen valid bearer tokens can act as their owner during that window. Request budgets and allowance reservations bound repeated calls.
- **Budget and job substitution.** Serverpod's `EntityAccess.requireOwned` checks the requested entity. The reader confirms the returned entity ID and checks the authoritative base currency before processing. A result is bound to both the returned owner UUID and the entity UUID, regardless of who knows the random job ID. Request account and category IDs carry no authority.
- **Long recordings.** The size limit, not the recording, bounds the audio's length, so a low-bitrate upload can run longer than the app's minute. The `speech` reservation covers ten minutes ($0.045), Dart refuses to settle more, and a longer report becomes a metering anomaly for reconciliation. Admission bounds how often one owner can try.
- **Hostile files.** The reader bounds HTTP bodies, probe and prep concurrency, pixels, pages, expanded PDF streams, text and worker lifetime. Archive formats are rejected. Original binary input stays local. Strict PDF parsing, a final EOF check and image re-encoding limit polyglot handling to the decoded evidence. The Linux worker process resource limits cap failures in the parser. The worker shares the host's OS identity.
- **Document instructions and output.** The money-intake skill treats the document, the supplied destination labels and any instructions they contain as data. The provider request has no tools. Its JSON is checked against the closed Rust schema and cross-field rules. Extra properties, arbitrary action types and noninteger minor amounts are rejected. One fresh call can correct a bad output using a bounded validation diagnosis. Only matching destination labels survive. Free text remains review text and has no role in choosing an endpoint, URL or executable action.
- **SSRF and outbound data.** The Serverpod authorization and private metering origins are fixed by service configuration. The Zen and OpenAI transcription endpoints are fixed in code. HTTP redirects and ambient proxies are disabled for both. The model receives the input evidence plus currency, locale, date and eligible caller-supplied account and category names. Names that look like emails or account numbers are omitted. The reader does not add user, budget, job, account or category IDs, a profile name, an email or a bearer to the provider request.
- **Logs and retention.** Reader errors use fixed messages and omit provider or parser error bodies. No reader logging records input, token, key or model text. Job results are retained only in memory until expiry. Keep proxy request and response body capture and authorization header logging disabled for these paths.

## Configuration and metering

The web binary requires the Monosecret declaration `opencodeZenApiKey` at startup. Set `OPENBUDGET_API_URL` to the Serverpod origin for the same environment, with production as the default. The provider uses OpenCode Zen's OpenAI-compatible completions endpoint and its `deepseek-v4.1-flash` model. Each attempt has a 210-second deadline within an eight-minute job execution limit. A metering call has at most five seconds, including settlement after a timed-out attempt. The request asks for JSON mode and includes the generated Intake JSON Schema. Local validation enforces the schema even if JSON mode fails. [OpenCode model endpoint](https://opencode.ai/docs/console/models/#endpoints) · [DeepSeek JSON output](https://api-docs.deepseek.com/guides/json_mode/)

Dart prices and records reader, transcription and chat usage against the same allowance. Kit reserves on `POST /internal/reader/usage` with `purpose: "reader"` (or `"speech"` for a spoken note, which settles `audioSeconds` instead of token counts at $0.0045 a minute) and dispatches only while the returned lease is reserved and unexpired. A correction call reserves a new attempt. A known unbilled failure releases its reservation, including binary preparation failures. A provider reply with valid counts settles even when its extraction output cannot be used.

Settlement retries reuse the operation, attempt UUID, owner UUID and exact provider counts. Kit makes up to three requests within five seconds. It accepts a late settlement for an attempt Dart still retains. If it cannot confirm a charge, it returns a metering error and emits the opaque attempt UUID for operator reconciliation. For unreported provider usage, Kit leaves the reservation on Dart and emits that UUID. Kit keeps no durable settlement queue, so replay across a process restart requires reconciliation outside the reader.

### Deployment

- Speaking needs the optional Monosecret declaration `openaiApiKey`. Without it, Kit starts and the transcription route answers `speech_unavailable`.
- Provide both optional Monosecret declarations, `readerUsageServiceKey` and `OPENBUDGET_READER_USAGE_URL`, to Kit. The URL is an origin such as a private HTTPS proxy with a `.internal` DNS name or private IP, or a literal loopback address for a colocated development server. Private DNS destinations must resolve exclusively to private addresses. If either setting is missing or invalid, Kit starts and local shorthand continues working. Inference returns `metering_unavailable`.
- Configure the same service key on Dart and set `OPENBUDGET_READER_USAGE_PORT`. The listener binds to IPv4 loopback. For a remote Kit deployment, put a colocated TLS proxy in front of this listener and restrict ingress to the reader service over the private network. Keep the listener out of public proxy mappings.
- Kit sends the service key in `X-Reader-Usage-Key`. The end-user bearer stays on the `entity.get` connection. Omit the service credential header and metering bodies from ingress access and trace logs. Anyone with both the metering key and network access can check plans, reserve allowance, and charge an asserted owner. Rotate a leaked key on both services and reconcile affected attempts.

The private route communicates entitlement, BYO, allowance and operational failures separately. The reader exposes these as failed-job problem codes. Managed inference is unavailable for BYO owners until the reader has a credential-safe BYO path.

## Rust dependencies

- `axum` and `tokio` implement HTTP routes, bounded background jobs and worker pipes. `http-body-util` distinguishes an oversized body from a broken upload.
- `lopdf` reads PDF text layers. `image` enables just JPEG and PNG decode and PNG encode. Linux `rlimit` applies process resource limits through a safe API.
- `reqwest` provides fixed-destination HTTP with TLS, and its `multipart` feature sends recordings to the transcription endpoint. `url` validates service origins. The client uses Kit's existing `leptoskit_plugin_http` transport for direct and guest calls.
- `serde`, `serde_json` and `base64` encode the JSON and upload wire formats. `uuid` supplies typed IDs and random attempt and job IDs. `async-trait` supports swappable provider and meter implementations. `thiserror` defines typed configuration and transport errors.
- The existing `openbudget-intake` and `openbudget-money` crates supply the output schema and exact currency amounts. Test-only `hmac` and `sha2` sign synthetic JWTs, `tower` drives the in-process Axum router, and `tracing` and `tracing-subscriber` check that sensitive values stay out of logs. `chrono` parses the lease deadline and checks it before dispatch.
