# Privacy mode

Privacy mode keeps the Money guide's conversation out of OpenBudget's reach. It is part of the Private plan (`openbudget_private_monthly`, $30 a month, with the same $5 model allowance as Plus).

## What it protects, and what it does not

| Who can read it                             | Standard guide | Privacy mode                    |
| ------------------------------------------- | -------------- | ------------------------------- |
| The person's messages                       | OpenBudget     | Only the device and the enclave |
| The guide's replies                         | OpenBudget     | Only the device and the enclave |
| Stored conversation history                 | OpenBudget     | Kept on the device only         |
| The tools the model calls and their results | OpenBudget     | OpenBudget (it runs them)       |
| The budget, transactions and accounts       | OpenBudget     | OpenBudget (unchanged)          |
| Which model, when, how big, what it cost    | OpenBudget     | OpenBudget (metering)           |

The ledger is still OpenBudget's data: privacy mode does not encrypt the budget. It hides the conversation, which is where people say the things that are not in the numbers. Tool calls are visible because the server answers them, so a model that asks `search_transactions` for "rehab clinic" reveals that query. The app should say this plainly where the mode is switched on.

## How a turn runs

1. The device loads `privateAi.guide(entityId)`: the guide's rules, the entity brief and the tool definitions.
2. The device fetches `<origin>/private-ai/attestation` and verifies it. The bundle is signed by the hardware vendor and checked against the code published in the provider's transparency log, so the relay passing it along cannot forge it.
3. The device seals the chat request to the verified enclave key (EHBP: HPKE X25519, HKDF-SHA256, AES-256-GCM) and posts it to `<origin>/private-ai/v1/chat/completions` with `Authorization: Bearer <session>`, `Ehbp-Encapsulated-Key`, `X-Tinfoil-Enclave-Url`, `X-Tinfoil-Model` and optionally `X-Tinfoil-Max-Output-Tokens`. It must send `stream: false`.
4. The relay checks the person, the plan, the model, the enclave host and that the body is sealed. It holds allowance for the most the request can cost, adds the provider key, forces one completion and an output cap of 8,192 tokens, asks for usage metrics, and forwards the bytes.
5. The enclave answers with a sealed body and `Ehbp-Response-Nonce`. The relay reads `X-Tinfoil-Usage-Metrics`, charges the reported cost as an `enclave` usage record, and passes the sealed body back.
6. When the model asks for a tool, the device calls `privateAi.runTool(entityId, name, argumentsJson)` and sends the result in the next sealed request.

While the mode is on, `agent.chat` refuses, so a guide conversation can never be stored on the server by mistake.

## Metering

- The hold is every request byte as an input token plus the output cap, at the ceiling rates in `PrivateAiConfig.chatModels`. Audio holds $0.05.
- The charge is the cost the enclave reports. Without a cost it prices the reported tokens at the ceiling rates. Without any usage it charges the whole hold, so a client that hides usage only costs itself.
- A failed call that reports no usage releases the hold.
- Streaming replies carry usage in HTTP trailers, which the relay cannot read yet, so a streamed call costs its whole hold.

## Owner steps

1. Create a Tinfoil account and set the `tinfoilApiKey` password. Without it, `privateAi.status` reports `available: false` and the relay answers 503.
2. Create the Stripe price for Private and set `stripePrivatePriceId`. Create the App Store and Play products with the id `openbudget_private_monthly` in RevenueCat.
3. Add Tinfoil to the privacy policy as a processor that receives sealed requests it serves inside attested enclaves.
4. Recheck the ceiling rates against the provider's price list when it changes.

## Limits of the web app

On the web, the code that verifies the enclave and seals requests is served by OpenBudget. Someone who controls the web server could serve code that skips the check. Native apps, whose code is signed and reviewed by the stores, close that gap. Publishing a hash of the web verifier bundle would narrow it on the web; that is not built yet. Say this in the help text rather than promising more than the design gives.
