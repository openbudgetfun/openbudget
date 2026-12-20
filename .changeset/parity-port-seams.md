---
openbudget: feat
---

# Add shared seams for porting the remaining server features

`BackendState::secret` reads server-held provider settings (billing rails, bank links, wallet data sources, enclave keys) under the same signing-key gate as sign-in providers. `secret_box` seals tokens, wallet descriptors and AI provider keys with AES-256-GCM in the stored shape earlier rows used, so recovered rows still open with the same key. `billing`, `plaid` and `wallets` get empty modules with RPC dispatch, a router hook for webhooks and a background hook started by the server, and the budgeting dispatcher falls through to `register`, `household` and `reports` extension modules. Nothing changes for a client yet: each new endpoint still answers not found until its module lands.
