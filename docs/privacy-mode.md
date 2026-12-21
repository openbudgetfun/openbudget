# Privacy mode

Privacy mode keeps the Money guide's conversation out of OpenBudget's reach. It is part of the Private plan (`openbudget_private_monthly`, $30 a month, with the same $5 model allowance as Plus).

## What it protects, and what it does not

| Who can read it                             | Standard guide | Privacy mode                      |
| ------------------------------------------- | -------------- | --------------------------------- |
| The person's messages                       | OpenBudget     | Only the device and the enclave   |
| The guide's replies                         | OpenBudget     | Only the device and the enclave   |
| Stored conversation history                 | OpenBudget     | Kept on the device only           |
| The budget brief the guide starts from      | OpenBudget     | OpenBudget (it builds it)         |
| The tools the model calls and their results | OpenBudget     | OpenBudget (it runs them)         |
| A suggestion the guide makes                | OpenBudget     | OpenBudget (stored until handled) |
| The budget, transactions and accounts       | OpenBudget     | OpenBudget (unchanged)            |
| Which model, when, how big, what it cost    | OpenBudget     | OpenBudget (metering)             |

The ledger is still OpenBudget's data: privacy mode does not encrypt the budget. It hides the conversation, which is where people say the things that are not in the numbers. Three things still reach OpenBudget in the clear, and the app says so where the mode is switched on:

- **The budget brief.** The server builds the summary of the budget the guide starts from and hands it to the device, which seals it into the question.
- **Tool calls and their results.** The server runs each tool the model asks for, so it sees the arguments and what it answered. A model that asks `search_transactions` for "rehab clinic" reveals that query.
- **Suggestions.** A suggestion the guide makes (a goal, a saved plan, a move between envelopes, a tax category) is stored on the server, in the model's words, until the person accepts or dismisses it.

The one tool that would store the person's own words, `propose_remember_preference`, is not offered in privacy mode, and `privateAi.runTool` refuses it: what someone says about themselves stays sealed. The guide is told it cannot remember preferences here; `list_preferences` still reads what was saved outside privacy mode.

## How a turn runs

1. The device loads `privateAi.guide(entityId)`: the guide's rules, the entity brief and the tool definitions.
2. The device fetches `<origin>/private-ai/attestation` and verifies it. `<origin>` is the web app's own: the LeptosKit backend handles `/private-ai/*` directly. The bundle is signed by the hardware vendor and checked against the code published in the provider's transparency log, so the relay passing it along cannot forge it.
3. The device seals the chat request to the verified enclave key (EHBP: HPKE X25519, HKDF-SHA256, AES-256-GCM) and posts it to `<origin>/private-ai/v1/chat/completions` with `Authorization: Bearer <session>`, `Ehbp-Encapsulated-Key`, `X-Tinfoil-Enclave-Url`, `X-Tinfoil-Model` and optionally `X-Tinfoil-Max-Output-Tokens`. It must send `stream: false`.
4. The relay checks the person, the model, the enclave host and that the request carries an EHBP key, then the plan, all before it reads the body. The enclave must be one an attestation bundle the relay fetched named. It holds allowance for the most the request can cost, adds the provider key, sets one completion and an output cap of 8,192 tokens, asks for usage metrics, and forwards the bytes. The completion count and output cap are headers the enclave applies; the relay cannot read the sealed body to check them.
5. The enclave answers with a sealed body and `Ehbp-Response-Nonce`. The relay reads `X-Tinfoil-Usage-Metrics`, charges the reported cost as an `enclave` usage record, and passes the sealed body back.
6. When the model asks for a tool, the device calls `privateAi.runTool(entityId, name, argumentsJson)` and sends the result in the next sealed request.

While the mode is on, `agent.chat` refuses, so a guide conversation can never be stored on the server by mistake.

## In the app

- **The bridge.** `public/private-ai/tinfoil-bridge-1.4.0.js` is Tinfoil's browser SDK (`tinfoil@1.4.0`, only its `SecureClient` and what that needs), bundled with `tools/private-ai/build.sh` from the exact versions in that folder's `package-lock.json`. The app imports it from its own origin the first time privacy mode is used, so the content security policy stays `script-src 'self'`. Its licences are listed beside it in `LICENSES.md`. To upgrade, bump `tinfoil` in `tools/private-ai/package.json`, run `npm install` and the script, and change `BRIDGE` in `openbudget_kit_app/src/services/private_ai.rs`.
- **The relay through the app.** The LeptosKit server serves `POST /private-ai/v1/chat/completions`, `POST /private-ai/v1/audio/transcriptions` and `GET /private-ai/attestation` itself (`openbudget_kit_backend::PrivateAiRelay`, `openbudget_kit_backend/src/private_ai/`). It authenticates the session, checks the model, enclave host, EHBP key and plan before reading the body (which it gives a minute to arrive), holds allowance on the Money guide's usage ledger, and sends the enclave only the headers it chose: never the caller's session, cookies or forwarding headers. The provider key goes only to an enclave domain an attestation bundle the relay fetched named (the bundle's `domain`; a domain stays allowed for an hour after a refresh, so a device holding the previous bundle keeps working), never to any other `*.tinfoil.sh` name. The enclave host must resolve to public addresses (the guide's egress rule), and the call connects only to the addresses it checked. The attestation bundle is read from `https://atc.tinfoil.sh/attestation` once for all waiting callers, kept for five minutes, and a failed read is answered from for thirty seconds. Replies are served as `application/octet-stream` (the bundle as `application/json`) with `X-Content-Type-Options: nosniff`, whatever the provider labelled them.
- **With the switch off.** The relay serves anyone on the Private plan whether or not the switch is on. The switch exists to stop the standard guide storing a conversation; a relayed call is sealed, plan-gated and metered whichever way it is set, so serving it costs no privacy.
- **Settings → Privacy mode.** Reads `privateAi.status` when opened, lists what stays private and what OpenBudget still sees, and turns the mode on only after `SecureClient.ready()` verified the enclave on this device. It shows the enclave and the code fingerprint the hardware reported.
- **The Money guide.** When the status says the mode is on, a question reads `privateAi.guide` once, then loops on the device: up to six sealed calls, each tool through `privateAi.runTool`, at most three views. Citation keys that no tool offered are removed, as the server's resolver does, and the sources of the rest are shown. The conversation lives in the page's memory: starting a new conversation or opening another one forgets it. A refused or failed question hands the words back.
- **Where it works.** The web app over HTTPS. Native builds and the browser extension say privacy mode works in the web app for now; `http://` pages cannot pass the SDK's HTTPS check for the attestation bundle.

## Metering

- The hold is every request byte as an input token plus the output cap, at the ceiling rates in `private_ai::config::CHAT_MODELS`. Audio holds $0.05. At most four sealed requests per person are in flight at once.
- As on the earlier server, any positive balance allows one more call: its hold is capped by what is left, and it is charged what it actually cost, so the last call of a period can spend past the allowance by up to its own cost. Reader holds never block a guide turn.
- The charge is the cost the enclave reports. Without a cost it prices the reported tokens at the ceiling rates. Without any usage, or with a report naming another model than the one asked for, it charges the whole hold, so a client that hides usage only costs itself.
- Once a request may have reached the enclave and the model may have run, it is charged, because the provider bills for it either way: a reply lost to a time-out or a broken connection, a time-out answer (408 or 504) without usage, and a reply over 4 MiB each cost the whole hold. A request that never left (the connection or TLS handshake failed), and an error answer without usage, release the hold, as on the earlier server.
- The call and its settlement run on their own, so a caller who closes the page mid-call is still charged what the enclave reported. When the charge cannot be recorded, the reply is still passed back, the charge is retried, and a background job (`usage-hold-charge`, every ten minutes) charges any privacy or reader hold that expired unsettled at its whole amount.
- Holds and charges share the Money guide's allowance with guide turns and the document reader: one plan, one allowance.
- Streaming replies carry usage in HTTP trailers, which the relay cannot read yet, so a streamed call costs its whole hold.

## Owner steps

1. Create a Tinfoil account and set `TINFOIL_API_KEY`. Without it, `privateAi.status` reports `available: false`, `privateAi.setEnabled(true)` is refused and the relay answers 503.
2. Create the Stripe price for Private and set `STRIPE_PRIVATE_PRICE_ID`. Create the App Store and Play products with the id `openbudget_private_monthly` in RevenueCat.
3. Add Tinfoil to the privacy policy as a processor that receives sealed requests it serves inside attested enclaves.
4. Recheck the ceiling rates against the provider's price list when it changes.

## Limits of the web app

On the web, the code that verifies the enclave and seals requests is served by OpenBudget. Someone who controls the web server could serve code that skips the check. Native apps, whose code is signed and reviewed by the stores, close that gap once they can seal requests (not built yet). The bridge is a pinned, reproducible build of Tinfoil's published package, so anyone can rebuild it and compare; publishing its hash where people can check it would narrow the gap further and is not built yet. Say this in the help text rather than promising more than the design gives.
