# Recovery decisions for remaining records

At [707c4b5](https://github.com/openbudgetfun/openbudget/tree/707c4b5/openbudget_server/lib/src), 64 application tables were in scope. The [inventory](../openbudget_kit/recovery/inventory.sql) defines supported variants in 49. The rehearsal separately counts all 15 tables below in one snapshot. A positive count stops extraction even for possibly expired or rebuildable data. Unknown tables and schema changes also stop it. The synthetic test populates all 15 at once with different counts and then tests each refusal separately. The per-table test uses ID-only doubles. A separate refusal test links a typed network state and settled reservation to the historical rows. Neither test proves the operator actions below.

Do not truncate tables to satisfy the checks. Keep an immutable protected source and independent backup manifest. For each affected tenant record the decision, accountable reviewer, source count, destination or protected retention location, verification, lawful retention period and unresolved differences. Never include keys, addresses, token material or customer records in review artifacts. A future approved converter or adjudicated exclusion must be reviewed and tested before opening the gate.

| Blocked table | Operator decision and acceptance evidence |
| --- | --- |
| `agent_access_token` | Inventory scope and owner. Revoke old personal grants, verify rejected access, then have each owner issue only the grants they still need. Never copy hashes. |
| `agent_oauth_client` | Verify registration authority, redirect URLs, client ownership and rotation policy. Re-register approved clients and preserve a mapping. Quarantine unknown registrations. |
| `agent_oauth_grant` | Revoke access and refresh families. Confirm revocation at the old resource server. Require consent for the new resource and scopes. Retain a revocation record. |
| `agent_oauth_request` | Stop new authorizations. Cancel outstanding requests and codes or demonstrate expiry and single-use enforcement. Preserve the decision log under the approved policy. |
| `agent_provider_settings` | Securely retire encrypted keys under owner control. Require explicit consent for the endpoint and model before entering a new key. Respect the private Guide preference throughout. |
| `entity_invite` | Reconcile every accepted invite to a verified member and role. Revoke pending invites and issue replacements only on owner approval. Confirm expired links fail. |
| `plaid_connection` | Freeze synchronization and reconcile account IDs, imported external IDs, pending entries, cursor and reported balances. Review revocation and re-link order with the bank provider. Test the overlap for omissions and duplicates. A directory association alone conveys no bank authority. |
| `agent_usage_reservation` | Match each attempt and usage record. Resolve held, committed, failed and expired amounts exactly once. Require the remaining allowance to agree before accepting another charge. |
| `data_import_blob` | Reassemble file parts in order, verify lengths and checksums, reconcile the job and imported IDs, and finish or archive under explicit consent. Never equate a missing file with a discarded job. |
| `wallet_network_state` | Freeze scanners. Preserve per-network cursor, last successful read and failure state. Require a verified overlap and deduplication test before resuming. |
| `entitlement` | Verify provider, external ID, plan, access status and period boundaries against receipts. Test renewal, cancellation, refunds and expiry before honoring paid access. |
| `stripe_customer` | Match each provider customer to one verified user, resolve duplicate mappings and replay test webhooks idempotently. Never create replacement customers during import. |
| `asset_price` | Verify provider, asset, currency, decimal price, fetch and expiry dates. Retain a protected copy until a rebuild reproduces required historical marks and all dependent valuations reconcile. |
| `solana_billing_challenge` | Reconcile used challenges with settled entitlements and preserve anti-replay evidence. Prove expiry of the rest and refusal of old messages before retirement. |
| `wallet_preview_rate_window` | Carry active request counts and start times forward or keep previews closed through verified window expiry. Obtain an explicit retirement decision before removal. |

## Partially supported history

Four tables now have [read-only conversions](cutover.md#archived-wallets-and-guide-usage). The following decisions still apply to variants outside that boundary and before enabling any live features.

| Table | Reconciliation required |
| --- | --- |
| `agent_usage_record` | Reconcile prompt, cached and completion tokens, micro-USD cost and allowance windows by user and provider. Retain the billable ledger under the approved policy. |
| `wallet` | Retain a private wallet-to-account mapping. Review descriptor custody and owner authorization before re-enrollment. Do not transfer ciphertext or start a scan implicitly. |
| `wallet_holding` | Reconcile units from raw integer quantity and decimals by network, asset and position. Compare price dates, marked values, cost basis, realized profit and missing prices to the account snapshots. |
| `wallet_transaction` | Reconcile signatures, times, transfer legs, user categories, tags, memos, basis, proceeds and realized profit. Preserve source evidence for ambiguous interpretations. Rescanning cannot recreate user annotations. |

## Outside the application table list

Framework identities, sessions, recovery codes, jobs, storage records and objects require their own scoped inventory. Map identities one-to-one through verified Kit enrollment. Stop writers, delivery queues, callbacks and scanners on both sides. Revoke old sessions and challenges, test denial with synthetic identities and require fresh login. Sign out and revoke on both systems before any failback. Keep keys in the approved private store, separate from the archives. Confirm restored files, unapplied jobs and external effects independently. A successful application replay alone cannot establish any of those conditions.

## Work that can continue offline

1. Extend the archive adapters with multi-network fixtures, provider-total rounding, older usage without allowance dates and exactly-once reservation settlement under a separate custody boundary. Exercise interrupted multipart imports, tax and invoice writes and legal exports.
2. Compare more historical FX and reporting cases, including linked entities, post-revaluation corrections, stale quotes, multi-account rounding and transfer edits. Add evidence for reversals, newly issued documents and every other write outside the current replay allowlist.
3. Test the full schema and framework retention plan, authenticated encrypted backups, restart and concurrency, broad role matrices, native clients and the remaining [method inventory](port-inventory.md).

## External evidence the owner must authorize

- Use separate sandbox applications for OAuth, bank, payment, wallet and model providers. Verify real revocation, consent, disconnect, callback, duplicate delivery and settlement behavior. Confirm sender delivery and private inference guarantees with authorized test configurations. Validate the market provider and historical rate coverage independently before enabling refresh.
- Approve identity and retention decisions with the relevant accounting, privacy and security reviewers. Provide signing accounts and devices for distribution tests.
- Authorize isolated staging and a second managed restore target. Follow the [Cloud rehearsal runbook](cutover.md#owner-runbook-for-a-future-non-production-rehearsal) with synthetic data. Require an explicit backup ID, point in time, archive and object manifests, elapsed recovery time, row and account comparisons, access tests, rollback rehearsal and recovery sign-off. No production switch is authorized here.
