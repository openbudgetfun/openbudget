# openbudget_server

This is the starting point for your Serverpod server.

To run your server, you first need to start Postgres and Redis. It's easiest to do with Docker.

    docker compose up --build --detach

Then you can start the Serverpod server.

    dart bin/main.dart

When you are finished, you can shut down Serverpod with `Ctrl-C`, then stop Postgres and Redis.

    docker compose stop

## Reader usage

The Kit reader calls `POST /internal/reader/usage` through a private TLS proxy colocated with Serverpod. Set `OPENBUDGET_READER_USAGE_PORT` to a dedicated port for the loopback listener and configure the same random URL-safe `readerUsageServiceKey` (32–256 characters) on both services. The listener stays closed without both settings. Use network policy to restrict the private proxy to the reader and keep the loopback port outside all public ingress routes. Omit request bodies and `X-Reader-Usage-Key` from proxy logs. Anyone with the key and network access can check any asserted owner's plan and spend their allowance.

Kit sends the key in `X-Reader-Usage-Key` and the owner UUID from its authorized `entity.get` request in `userId`. The listener declines requests containing `Authorization`. It limits accepted traffic to 600 requests per minute and 32 concurrent requests per process. Failed authentication has a separate 60-request window. It opens a Serverpod session with logging disabled only after validating the request. The public listener carries no metering route, including for normalized variants of the path.

Send a UTF-8 `application/json` object of at most 1,024 bytes with `operation`, `attemptId`, `userId` and `purpose`. Set `purpose` to `reader` for reading or `speech` for writing a spoken note down, and use hyphenated UUID strings. Only `settle` takes counts: a `reader` settlement takes `promptTokens` and `cachedTokens` (0–2,000,000 each) and `completionTokens` (0–131,072), and a `speech` settlement takes only `audioSeconds` (0–600). All counts are JSON integers. The server rejects repeated and extra fields, prices at most one cached token per prompt token, and computes the charge from its Zen model rate card, or for speech at `gpt-transcribe`'s $0.0045 a minute. A `speech` hold covers ten minutes, and an owner holds at most two at once.

- `reserve` normally holds 319,661 micro-USD for five minutes. Multiple outstanding attempts can coexist when the balance covers them. With no holds in the billing window, a final call can use its remaining positive balance. Dispatch only on an unexpired `reserved` response, and retry reserve only before dispatch.
- `settle` charges a response that reports usage, including a response rejected by the reader's output validation. The charge can exceed the hold. Replay with the same attempt and counts after an ambiguous response. Expiry frees admission capacity but still permits a first settlement unless the attempt was released.
- `release` frees an unused hold. Releasing again returns the saved terminal state. Use it after a failed provider call with no reported usage.

All successful operations return HTTP 200 and `{"state":"reserved|settled|released","expiresAt":"<UTC timestamp>"}`. An expired attempt can still report `reserved` with its original expiry. A call crossing renewal settles against the period that admitted it. Overlapping entitlement windows share spend and holds.

Retry late settlement promptly, including after reconnects. Replay records are retained until at least 30 days after lease expiry, when an hourly future call prunes them. Settled usage remains in the allowance ledger. Callers must never reserve an old attempt again after its replay window.

Errors return a single `code` field.

| Status | Code                     | Meaning                                                                                                                                           |
| ------ | ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| 400    | `invalid_request`        | The body fails validation.                                                                                                                        |
| 401    | `unauthorized`           | The service credential is absent, invalid, or unconfigured.                                                                                       |
| 403    | `entitlement_required`   | The user lacks an active paid plan for managed inference.                                                                                         |
| 403    | `byo_required`           | Chat uses the user's own provider at zero plan cost. The reader's managed Zen path must stop for this user, including when they have a paid plan. |
| 404    | `reservation_missing`    | Settle or release refers to an unknown attempt.                                                                                                   |
| 409    | `attempt_conflict`       | The owner, purpose, state, or previously recorded usage conflicts with the request.                                                               |
| 408    | `request_timeout`        | The request body did not arrive within five seconds.                                                                                              |
| 413    | `request_too_large`      | The body exceeds 1,024 bytes.                                                                                                                     |
| 415    | `unsupported_media_type` | The request requires `application/json`.                                                                                                          |
| 429    | `allowance_exhausted`    | Settled spend and outstanding holds leave too little for the reader's reservation.                                                                |
| 429    | `rate_limited`           | The private listener reached its request or concurrency limit.                                                                                    |
| 503    | `metering_unavailable`   | Metering could not reach or update the database.                                                                                                  |

Managed chat checks settled spend and estimates each hold at 67,661 micro-USD. Reader holds cannot refuse a chat dispatch. A second chat waits for the preceding chat attempt, then rechecks spend and entitlement. Chat keeps BYO credentials in Dart. The current Rust reader has only a managed provider, so BYO reader inference requires a credential-safe provider path before Kit can offer it.
