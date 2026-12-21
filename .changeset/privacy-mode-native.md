---
openbudget: feat
---

# Bring privacy mode back on the native server

The Private plan's sealed conversation with the Money guide works again. `/private-ai/v1/chat/completions` and `/v1/audio/transcriptions` forward only EHBP-sealed bodies to a `*.tinfoil.sh` enclave whose host resolves to public addresses, with the model, a one-completion and 8,192-token output cap and usage metrics pinned by the relay, the provider key added from `TINFOIL_API_KEY`, and nothing the caller sent as a credential, cookie or forwarding header passed on. Each call holds allowance on the Money guide's usage ledger (at most four at once), is charged the cost the enclave reports (or the reported tokens at ceiling rates, or the whole hold when it reports nothing) and is released when it fails, even if the caller has left. `/private-ai/attestation` is served from a five-minute cache only when the provider is configured. `privateAi.status`, `setEnabled`, `guide` and `runTool` read the plan, the stored switch and the budget role; `runTool` runs only the guide's tools, bound to the guide's budget, with arguments up to 64 KiB. The document reader now meters on the same ledger, so a plan has one allowance, and a guide turn whose caller leaves mid-call is still settled. Without the provider key or the Private plan every route refuses and the app says privacy mode is not available on this server or plan.
