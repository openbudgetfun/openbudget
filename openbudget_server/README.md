# openbudget_server

This is the starting point for your Serverpod server.

To run your server, you first need to start Postgres and Redis. It's easiest to do with Docker.

    docker compose up --build --detach

Then you can start the Serverpod server.

    dart bin/main.dart

When you are finished, you can shut down Serverpod with `Ctrl-C`, then stop Postgres and Redis.

    docker compose stop

## Reader usage

The Kit reader calls `POST /internal/reader/usage` on Serverpod's web listener over private TLS. Configure the same random `readerUsageServiceKey` of at least 32 characters on both services and send it in `X-Reader-Usage-Key`. Restrict this path to the reader at ingress, and omit its request bodies and credential header from proxy logs. The route reads the asserted `userId` from the authenticated service. Kit must take that UUID from the owner returned by its authorized `entity.get` request and omit the end-user bearer from metering requests.

Send a UTF-8 `application/json` object of at most 1,024 bytes with `operation`, `attemptId`, `userId` and `purpose`. Set `purpose` to `reader` and use hyphenated UUID strings. Only `settle` takes `promptTokens` (1–1,000,000), `cachedTokens` (0 through `promptTokens`), and `completionTokens` (0–16,384). All counts are JSON integers. The server rejects repeated and extra fields and computes the charge from its Zen model rate card.

- `reserve` holds 319,661 micro-USD for five minutes, the price of the maximum accepted counts with all input uncached. Multiple outstanding attempts can coexist when the balance covers their holds. Dispatch only on an unexpired `reserved` response, and retry reserve only before dispatch.
- `settle` charges a successful response that reports usage, including a response rejected by the reader's output validation. Replay with the same attempt and counts after an ambiguous response. Settlement replays remain valid after expiry when the original settlement succeeded.
- `release` frees an unused hold. Releasing again returns the saved terminal state. Use it after a failed provider call with no reported usage.

All successful operations return HTTP 200 and `{"state":"reserved|settled|released","expiresAt":"<UTC timestamp>"}`. The server retains attempt IDs for replay protection. Expired holds are excluded immediately and marked released on the owner's next successful reserve transaction, including a reserve replay. A call crossing renewal settles against the period that admitted it. Charges and reservations in the previous period leave the new allowance available.

Errors return a single `code` field.

| Status | Code                     | Meaning                                                                                                                                           |
| ------ | ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| 400    | `invalid_request`        | The body fails validation.                                                                                                                        |
| 401    | `unauthorized`           | The service credential is absent, invalid, or unconfigured.                                                                                       |
| 403    | `entitlement_required`   | The user lacks an active paid plan for managed inference.                                                                                         |
| 403    | `byo_required`           | Chat uses the user's own provider at zero plan cost. The reader's managed Zen path must stop for this user, including when they have a paid plan. |
| 404    | `reservation_missing`    | Settle or release refers to an unknown attempt.                                                                                                   |
| 409    | `attempt_conflict`       | The owner, purpose, state, or previously recorded usage conflicts with the request.                                                               |
| 409    | `reservation_expired`    | The first settlement arrived at or after expiry.                                                                                                  |
| 413    | `request_too_large`      | The body exceeds 1,024 bytes.                                                                                                                     |
| 415    | `unsupported_media_type` | The request requires `application/json`.                                                                                                          |
| 429    | `allowance_exhausted`    | Settled spend and outstanding holds leave too little for the reader's reservation.                                                                |

Existing chat turns use the same holds for each managed completion and still admit one final call on a positive balance when it is the only outstanding attempt. Chat keeps BYO credentials in Dart. The current Rust reader has only a managed provider, so BYO reader inference requires a separate credential-safe provider path before Kit can offer it.
