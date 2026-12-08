---
openbudget_server: feat
---

# Privacy mode: a sealed relay to an attested enclave

A new Private plan (`openbudget_private_monthly`, $30 a month, the same $5 model allowance) adds privacy mode. Entitlements gain a `planId` (one migration, `private-ai`, which also adds `user_settings.privateGuide`); Stripe checkouts carry the plan as subscription metadata through the new `billing.createStripeCheckoutForPlan`, and store products use the plan id as their product id. The web server mounts `/private-ai/v1/chat/completions`, `/private-ai/v1/audio/transcriptions` and `/private-ai/attestation`: the relay forwards only EHBP-sealed bodies to a `*.tinfoil.sh` enclave, adds the `tinfoilApiKey`, pins the model, the output cap and one completion by header, holds allowance by body size, and settles the cost the enclave reports in `X-Tinfoil-Usage-Metrics` as an `enclave` usage record (the whole hold when a reply hides its usage). `PrivateAiEndpoint` reports status, switches the mode, hands a device the guide's rules, brief and tools, and runs one tool at a time for it. While the mode is on, `AgentService.chat` refuses, so no guide conversation is stored. See `docs/privacy-mode.md`.
